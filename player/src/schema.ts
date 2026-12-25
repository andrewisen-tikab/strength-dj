// Every shape that enters the app from outside. Types come from the schemas, never the other way round.
import { z } from "zod"

import { barAt, BARS_PER_PHRASE, barSec } from "./lead-in"

/** Where a part starts and ends, in bars from the first beat. */
const Part = z
  .tuple([z.int().nonnegative(), z.int().positive()])
  .readonly()
  .refine(([from, to]) => from < to, "A part must end after it starts")
export type Part = z.infer<typeof Part>
/** A part that repeats, so it has to be whole phrases long. */
const Loop = Part.refine(
  ([from, to]) => (to - from) % BARS_PER_PHRASE === 0,
  "A loop must be whole phrases of 4 bars",
)

/** An MP3 exported by the Preparation App, relative to the page. */
const FileAudio = z.object({ kind: z.literal("file"), src: z.string().min(1) })

/** Stand-in music made in code, until real tracks are exported. */
const SketchAudio = z.object({
  kind: z.literal("sketch"),
  /** Unlike the track's own parts, these are in phrases. */
  phrases: z.int().positive(),
  key: z.int().min(0).max(127),
  feel: z.int().min(0).max(2),
  main: Part,
  again: z.object({ build: Part, drop: Part }),
})
export type SketchAudio = z.infer<typeof SketchAudio>

/** From this bar on, which starts `at` seconds into the audio, the track runs at `bpm`. */
const Tempo = z.object({
  bar: z.int().nonnegative(),
  at: z.number().nonnegative(),
  bpm: z.number().min(40).max(250),
})
export const Grid = z
  .tuple([Tempo], Tempo)
  .refine(([first]) => first.bar === 0, "The beatgrid must start at bar 0")
  .refine(
    (all) =>
      all.every((t, i) => {
        const last = all[i - 1]
        if (!last) return true
        const bars = t.bar - last.bar
        // Where one song is cut into another, the last bar can come out a little short or long.
        return bars > 0 && Math.abs(t.at - last.at - bars * barSec(last)) < barSec(last)
      }),
    "Each tempo must start where the bars before it end",
  )

/** A drop, with the music that leads to it. Drops may share a rest loop. */
const Drop = z
  .object({ rest: Loop, build: Part, section: Loop })
  .refine((d) => d.build[1] === d.section[0], {
    path: ["build"],
    message: "The build-up must lead straight into the drop",
  })
export type Drop = z.infer<typeof Drop>

/** Decides how the Preparation App finds a track's parts. */
export const Genre = z.enum(["edm", "pop", "rock", "hiphop"])

export const Track = z
  .object({
    id: z.int().nonnegative(),
    title: z.string().trim().min(1),
    artist: z.string().trim().min(1),
    genre: Genre.default("edm"),
    grid: Grid,
    /** Seconds. */
    duration: z.number().positive(),
    drops: z
      .tuple([Drop], Drop)
      .refine(
        (all) => all.every((d, i) => i === 0 || d.section[0] > (all[i - 1]?.section[0] ?? 0)),
        "Drops must be in the order they come",
      ),
    /** Before the first verse, for fading the track in over. Not every track has one. */
    intro: Part.refine(([from]) => from === 0, "The intro must start the track").optional(),
    /** After the last drop. */
    outro: Part.optional(),
    cover: z.string().min(1),
    thumb: z.string().min(1),
    /** The cover's ground colour. */
    color: z.string().regex(/^#[0-9a-f]{6}$/i),
    /** Loudness along the track, 0 to 100. */
    peaks: z.array(z.int().min(0).max(100)).min(1),
    audio: z.discriminatedUnion("kind", [FileAudio, SketchAudio]),
  })
  .refine(
    (t) => t.drops.every((d) => barAt(t, Math.max(d.rest[1], d.section[1])) <= t.duration + 0.01),
    { path: ["duration"], message: "Every part must fit inside the track" },
  )
  .refine((t) => barAt(t, Math.max(t.intro?.[1] ?? 0, t.outro?.[1] ?? 0)) <= t.duration + 0.01, {
    path: ["duration"],
    message: "The intro and outro must fit inside the track",
  })
export type Track = z.infer<typeof Track>

/** Tracks the user has put together, by their ids and in their order. */
const Playlist = z.object({
  id: z.int().nonnegative(),
  name: z.string().trim().min(1),
  tracks: z
    .array(z.int().nonnegative())
    .min(1)
    .refine((all) => new Set(all).size === all.length, "A playlist has each track once"),
})
export type Playlist = z.infer<typeof Playlist>

export const Library = z
  .object({
    version: z.literal(2),
    // At least one track.
    tracks: z
      .tuple([Track], Track)
      .refine(
        (all) => new Set(all.map((t) => t.id)).size === all.length,
        "Track ids must be unique",
      ),
    playlists: z
      .array(Playlist)
      .refine((all) => new Set(all.map((p) => p.id)).size === all.length, "Ids must be unique")
      .default([]),
  })
  .refine(
    (l) => {
      const ids = new Set(l.tracks.map((t) => t.id))
      return l.playlists.every((p) => p.tracks.every((id) => ids.has(id)))
    },
    { path: ["playlists"], message: "Playlists can only have tracks from the library" },
  )
export type Library = z.infer<typeof Library>

const Loose = z.object({
  version: z.literal(2),
  tracks: z.array(z.unknown()),
  playlists: z.array(z.unknown()).default([]),
})
/** Reads a library without the tracks that are not right, so that one can't stop a workout. */
export function readLibrary(body: unknown): Library {
  const whole = Library.safeParse(body)
  if (whole.success) return whole.data
  const loose = Loose.safeParse(body)
  if (!loose.success) throw whole.error
  const tracks = loose.data.tracks.flatMap((t) => Track.safeParse(t).data ?? [])
  const ids = new Set(tracks.map((t) => t.id))
  const playlists = loose.data.playlists.flatMap((p) => {
    const list = Playlist.safeParse(p).data
    const left = list?.tracks.filter((id) => ids.has(id)) ?? []
    return list && left.length > 0 ? [{ ...list, tracks: left }] : []
  })
  return Library.parse({ version: 2, tracks, playlists })
}

export const LEAD_IN = { min: 10, max: 90, step: 5, fallback: 30 } as const
/** The shortest lead-in, from Start set to the drop, in seconds. */
export const LeadInTarget = z.number().min(LEAD_IN.min).max(LEAD_IN.max).multipleOf(LEAD_IN.step)

export const SortOrder = z.enum(["added", "title", "artist", "bpm"])
export type SortOrder = z.infer<typeof SortOrder>
