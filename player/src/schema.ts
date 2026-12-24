// Every shape that enters the app from outside. Types come from the schemas, never the other way round.
import { z } from "zod"

import { barAt, BARS_PER_PHRASE } from "./lead-in"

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

export const Track = z
  .object({
    id: z.int().nonnegative(),
    title: z.string().trim().min(1),
    artist: z.string().trim().min(1),
    bpm: z.number().min(40).max(250),
    /** Seconds from the start of the audio to the first beat of bar 0. */
    firstBeat: z.number().nonnegative(),
    /** Seconds. */
    duration: z.number().positive(),
    rest: Loop,
    build: Part,
    drop: Loop,
    cover: z.string().min(1),
    thumb: z.string().min(1),
    /** The cover's ground colour. */
    color: z.string().regex(/^#[0-9a-f]{6}$/i),
    /** Loudness along the track, 0 to 100. */
    peaks: z.array(z.int().min(0).max(100)).min(1),
    audio: z.discriminatedUnion("kind", [FileAudio, SketchAudio]),
  })
  .refine((t) => t.build[1] === t.drop[0], {
    path: ["build"],
    message: "The build-up must lead straight into the drop",
  })
  .refine((t) => barAt(t, Math.max(t.rest[1], t.drop[1])) <= t.duration + 0.01, {
    path: ["duration"],
    message: "Every part must fit inside the track",
  })
export type Track = z.infer<typeof Track>

export const Library = z.object({
  version: z.literal(1),
  // At least one track.
  tracks: z
    .tuple([Track], Track)
    .refine((all) => new Set(all.map((t) => t.id)).size === all.length, "Track ids must be unique"),
})
export type Library = z.infer<typeof Library>

export const LEAD_IN = { min: 10, max: 90, step: 5, fallback: 30 } as const
/** The longest build-up to play, in seconds. */
export const LeadInTarget = z.number().min(LEAD_IN.min).max(LEAD_IN.max).multipleOf(LEAD_IN.step)

export const SortOrder = z.enum(["added", "title", "artist", "bpm"])
export type SortOrder = z.infer<typeof SortOrder>
