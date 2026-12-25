// Adds one of your own MP3s to music/, which the Player then uses instead of the invented tracks.
// Runs on a Mac, whose afconvert and sips decode the audio and resize the cover.
import { mkdir, mkdtemp, rm } from "node:fs/promises"
import { tmpdir } from "node:os"
import { basename, join } from "node:path"
import { parseArgs } from "node:util"

import { $ } from "bun"
import { parseBuffer, selectCover } from "music-metadata"
import { z } from "zod"

import { barAt, barOf, tempoText } from "../src/lead-in"
import { Genre, Library, Track } from "../src/schema"
import { measure } from "../src/sketch"
import { nearestHit, readWav } from "./audio"
import { gridFrom } from "./grid"

const USAGE = `Usage: bun run add-track <file.mp3> --rest 0:30 --build 1:15 --drop 1:30.2 [options]

Give times as minutes:seconds. Only the drop needs care: the beatgrid is lined up with it.
For more drops, repeat --build and --drop in order. Repeat --rest too, or they share the last one.

  --bpm 128         Tempo at the start. Needed unless the file is tagged with it
  --tempo 1:36.5=96 Where the tempo changes: the first beat of the first bar at the new one.
                    Repeat it for each change
  --first-beat 0.1  First beat of any bar before the first change, if the drop comes after it
  --rest-bars 16    Length of the rest loop, in whole phrases of 4 bars. Repeat it for each drop
  --drop-bars 16    Length of the drop section, in the same way
  --title, --artist Replace what the file is tagged with
  --genre rock      edm, pop, rock or hiphop. Without it, edm
  --cover art.jpg   Picture to use instead of the artwork in the file
  --exact           Use the drop and tempo times as given, without moving them onto the nearest hit`

const Time = z
  .string()
  .regex(/^(\d+:)?\d+(\.\d+)?$/, "Use minutes:seconds, such as 1:30.2")
  .transform((text) => text.split(":").reduce((sum, part) => sum * 60 + Number(part), 0))
const Bpm = z.coerce.number<string>().positive()
/** A time and the tempo from then on, such as 1:36.5=96. */
const Change = z
  .string()
  .transform((text) => {
    const [at, bpm] = text.split("=")
    return { at, bpm }
  })
  .pipe(z.object({ at: Time, bpm: Bpm }))
const Lengths = z.tuple([z.coerce.number()], z.coerce.number()).default([16])
const Options = z.object({
  file: z.string().regex(/\.mp3$/i, "Give the path of an MP3 file"),
  rest: z.tuple([Time], Time),
  build: z.tuple([Time], Time),
  drop: z.tuple([Time], Time),
  bpm: z.coerce.number().optional(),
  tempo: z.array(Change).default([]),
  "first-beat": Time.optional(),
  "rest-bars": Lengths,
  "drop-bars": Lengths,
  title: z.string().optional(),
  artist: z.string().optional(),
  genre: Genre.optional(),
  cover: z.string().optional(),
  exact: z.boolean().default(false),
})
const Tags = z.object({
  title: z.string().optional().catch(undefined),
  artist: z.string().optional().catch(undefined),
  bpm: z.coerce.number().positive().optional().catch(undefined),
})

function stop(message: string): never {
  console.error(message)
  process.exit(1)
}

function readOptions() {
  const text = { type: "string" } as const
  const several = { type: "string", multiple: true } as const
  try {
    const { values, positionals } = parseArgs({
      allowPositionals: true,
      options: {
        rest: several,
        build: several,
        drop: several,
        bpm: text,
        tempo: several,
        "first-beat": text,
        "rest-bars": several,
        "drop-bars": several,
        title: text,
        artist: text,
        genre: text,
        cover: text,
        exact: { type: "boolean" },
      },
    })
    const parsed = Options.safeParse({ ...values, file: positionals[0] })
    if (parsed.success) return parsed.data
    return stop(`${z.prettifyError(parsed.error)}\n\n${USAGE}`)
  } catch (error) {
    return stop(`${error instanceof Error ? error.message : String(error)}\n\n${USAGE}`)
  }
}

const escape = (text: string) =>
  text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll('"', "&quot;")

/** The one given for a drop, or else the last one given. */
const nth = <T>(all: readonly [T, ...T[]], i: number) => all[i] ?? all.at(-1) ?? all[0]

const options = readOptions()
if (options.build.length !== options.drop.length) stop("Give one --build for each --drop.")
const source = Bun.file(options.file)
if (!(await source.exists())) stop(`There is no file at ${options.file}`)
const picture = options.cover === undefined ? undefined : Bun.file(options.cover)
if (picture && !(await picture.exists())) stop(`There is no picture at ${options.cover}`)
const bytes = new Uint8Array(await source.arrayBuffer())
const { common } = await parseBuffer(bytes, { mimeType: "audio/mpeg" })
const tags = Tags.parse(common)
const bpm = options.bpm ?? tags.bpm
if (!bpm) stop("The file isn't tagged with a BPM. Add --bpm.")
const title = options.title ?? tags.title ?? basename(options.file).replace(/\.mp3$/i, "")
const artist = options.artist ?? tags.artist ?? "Unknown artist"
const name = `${artist} ${title}`
const slug =
  name
    .normalize("NFKD")
    .replaceAll(/\p{M}/gu, "")
    .toLowerCase()
    .replaceAll(/[^a-z0-9]+/g, "-")
    .replaceAll(/^-|-$/g, "") ||
  // Without Latin letters there is nothing to spell, but each song still needs a name of its own.
  `track-${Bun.hash(name).toString(36)}`

const music = join(import.meta.dir, "../music")
const work = await mkdtemp(join(tmpdir(), "strength-dj-"))
try {
  const wav = join(work, "audio.wav")
  await $`afconvert -f WAVE -d LEI16@44100 -c 1 ${options.file} ${wav}`.quiet()
  const { samples, rate } = readWav(await Bun.file(wav).arrayBuffer())

  const hit = (sec: number) => (options.exact ? sec : nearestHit(samples, rate, sec))
  const changes = options.tempo.map((t) => ({ ...t, at: hit(t.at) }))
  const grid = gridFrom(bpm, changes, hit(options["first-beat"] ?? options.drop[0]))
  const bar = (sec: number) => Math.max(0, Math.round(barOf({ grid }, sec)))
  const drops = options.drop.map((drop, i) => {
    const [rest, section] = [bar(nth(options.rest, i)), bar(drop)]
    return {
      rest: [rest, rest + nth(options["rest-bars"], i)],
      build: [bar(nth(options.build, i)), section],
      section: [section, section + nth(options["drop-bars"], i)],
    }
  })

  const libraryFile = Bun.file(join(music, "library.json"))
  const saved: unknown = (await libraryFile.exists()) ? await libraryFile.json() : undefined
  const library = saved === undefined ? undefined : Library.parse(saved)
  const tracks = library?.tracks ?? []
  const playlists = library?.playlists ?? []
  const src = `./audio/${slug}.mp3`
  const old = tracks.find((t) => t.audio.kind === "file" && t.audio.src === src)

  // Cover: the picture given, the file's own artwork, or a plain one with the title on it.
  await mkdir(join(music, "covers/s"), { recursive: true })
  const art = selectCover(common.picture)
  const original = join(work, picture || art ? "cover" : "cover.svg")
  await Bun.write(
    original,
    picture ??
      art?.data ??
      `<svg xmlns="http://www.w3.org/2000/svg" width="1400" height="1400"><rect width="1400" height="1400" fill="#2b4a5e"/><text x="90" y="1290" font-family="Helvetica" font-weight="bold" font-size="${Math.min(260, Math.round(2000 / title.length))}" fill="#fff">${escape(title)}</text></svg>`,
  )
  const cover = `covers/${slug}.jpg`
  const thumb = `covers/s/${slug}.jpg`
  const pixel = join(work, "pixel.bmp")
  await $`sips -s format jpeg -Z 1400 ${original} --out ${join(music, cover)}`.quiet()
  await $`sips -s format jpeg -Z 192 ${original} --out ${join(music, thumb)}`.quiet()
  await $`sips -s format bmp -z 1 1 ${join(music, thumb)} --out ${pixel}`.quiet()
  const bmp = await Bun.file(pixel).bytes()
  const at = new DataView(bmp.buffer).getUint32(10, true)
  const color = `#${[2, 1, 0].map((i) => (bmp[at + i] ?? 0).toString(16).padStart(2, "0")).join("")}`

  const track = Track.safeParse({
    id: old?.id ?? Math.max(-1, ...tracks.map((t) => t.id)) + 1,
    title,
    artist,
    genre: options.genre ?? old?.genre,
    grid,
    duration: samples.length / rate,
    drops,
    cover: `./${cover}`,
    thumb: `./${thumb}`,
    color,
    peaks: measure(samples, 900),
    audio: { kind: "file", src },
  })
  if (!track.success) {
    await rm(work, { recursive: true, force: true })
    stop(z.prettifyError(track.error))
  }

  const all = old ? tracks.map((t) => (t === old ? track.data : t)) : [...tracks, track.data]
  await Bun.write(join(music, src), bytes)
  await Bun.write(
    libraryFile,
    JSON.stringify(Library.parse({ version: 2, tracks: all, playlists })),
  )

  const time = (n: number) => {
    const sec = barAt({ grid }, n)
    return `${Math.floor(sec / 60)}:${(sec % 60).toFixed(2).padStart(5, "0")}`
  }
  const from = ([a, b]: readonly [number, number]) => `${time(a)} to ${time(b)}`
  console.log(`${old ? "Updated" : "Added"} ${title} by ${artist}, ${tempoText(track.data)}`)
  for (const t of grid.slice(1)) console.log(`  ${t.bpm} BPM from ${time(t.bar)}`)
  for (const [i, d] of track.data.drops.entries())
    console.log(`  Drop ${i + 1}
    Rest loop     ${from(d.rest)}
    Build-up      ${from(d.build)}
    Drop section  ${from(d.section)}`)
} finally {
  await rm(work, { recursive: true, force: true })
}
