// Adds one of your own MP3s to music/, which the Player then uses instead of the invented tracks.
// Runs on a Mac, whose afconvert and sips decode the audio and resize the cover.
import { mkdir, mkdtemp, rm } from "node:fs/promises"
import { tmpdir } from "node:os"
import { basename, join } from "node:path"
import { parseArgs } from "node:util"

import { $ } from "bun"
import { parseBuffer, selectCover } from "music-metadata"
import { z } from "zod"

import { barAt, barSec } from "../src/lead-in"
import { Library, Track } from "../src/schema"
import { measure } from "../src/sketch"
import { nearestHit, readWav } from "./audio"

const USAGE = `Usage: bun run add-track <file.mp3> --rest 0:30 --build 1:15 --drop 1:30.2 [options]

Give times as minutes:seconds. Only the drop needs care: the beatgrid is lined up with it.

  --bpm 128         Tempo. Needed unless the file is tagged with it
  --rest-bars 16    Length of the rest loop, in whole phrases of 4 bars
  --drop-bars 16    Length of the drop section, in whole phrases of 4 bars
  --title, --artist Replace what the file is tagged with
  --cover art.jpg   Picture to use instead of the artwork in the file
  --exact           Use the drop time as given, without moving it onto the nearest hit`

const Time = z
  .string()
  .regex(/^(\d+:)?\d+(\.\d+)?$/, "Use minutes:seconds, such as 1:30.2")
  .transform((text) => text.split(":").reduce((sum, part) => sum * 60 + Number(part), 0))
const Options = z.object({
  file: z.string().regex(/\.mp3$/i, "Give the path of an MP3 file"),
  rest: Time,
  build: Time,
  drop: Time,
  bpm: z.coerce.number().optional(),
  "rest-bars": z.coerce.number().default(16),
  "drop-bars": z.coerce.number().default(16),
  title: z.string().optional(),
  artist: z.string().optional(),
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
  try {
    const { values, positionals } = parseArgs({
      allowPositionals: true,
      options: {
        rest: text,
        build: text,
        drop: text,
        bpm: text,
        "rest-bars": text,
        "drop-bars": text,
        title: text,
        artist: text,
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

const options = readOptions()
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
const slug =
  `${artist} ${title}`
    .normalize("NFKD")
    .replaceAll(/\p{M}/gu, "")
    .toLowerCase()
    .replaceAll(/[^a-z0-9]+/g, "-")
    .replaceAll(/^-|-$/g, "") || "track"

const music = join(import.meta.dir, "../music")
const work = await mkdtemp(join(tmpdir(), "strength-dj-"))
try {
  const wav = join(work, "audio.wav")
  await $`afconvert -f WAVE -d LEI16@44100 -c 1 ${options.file} ${wav}`.quiet()
  const { samples, rate } = readWav(await Bun.file(wav).arrayBuffer())

  const drop = options.exact ? options.drop : nearestHit(samples, rate, options.drop)
  const tempo = { bpm, firstBeat: drop % barSec({ bpm }) }
  const bar = (sec: number) => Math.max(0, Math.round((sec - tempo.firstBeat) / barSec(tempo)))
  const [restBar, buildBar, dropBar] = [bar(options.rest), bar(options.build), bar(drop)]

  const libraryFile = Bun.file(join(music, "library.json"))
  const saved: unknown = (await libraryFile.exists()) ? await libraryFile.json() : undefined
  const tracks = saved === undefined ? [] : Library.parse(saved).tracks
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
    ...tempo,
    duration: samples.length / rate,
    rest: [restBar, restBar + options["rest-bars"]],
    build: [buildBar, dropBar],
    drop: [dropBar, dropBar + options["drop-bars"]],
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
  await Bun.write(libraryFile, JSON.stringify(Library.parse({ version: 1, tracks: all })))

  const time = (n: number) => {
    const sec = barAt(tempo, n)
    return `${Math.floor(sec / 60)}:${(sec % 60).toFixed(2).padStart(5, "0")}`
  }
  const { rest, build, drop: section } = track.data
  console.log(`${old ? "Updated" : "Added"} ${title} by ${artist}, ${bpm} BPM
  Rest loop     ${time(rest[0])} to ${time(rest[1])}
  Build-up      ${time(build[0])} to ${time(build[1])}
  Drop section  ${time(section[0])} to ${time(section[1])}`)
} finally {
  await rm(work, { recursive: true, force: true })
}
