import type { Part, Track } from "./schema"

/** A phrase is four bars of four beats. */
export const phraseSec = (t: Pick<Track, "bpm">) => (16 * 60) / t.bpm
export const length = (t: Pick<Track, "bpm" | "phrases">) => t.phrases * phraseSec(t)

export type Plan = {
  /** Seconds until the build-up starts. */
  join: number
  /** Seconds until the drop. */
  drop: number
  /** Phrases of the build-up left out, when it is longer than the target. */
  skip: number
}

/** Too close to a phrase line to schedule a join on it. */
const TOO_SOON = 0.15

/** Leaves the rest loop on the phrase line that puts the drop closest to the target. */
export function planLeadIn(
  track: { bpm: number; build: Part },
  position: number,
  target: number,
): Plan {
  const phrase = phraseSec(track)
  const all = track.build[1] - track.build[0]
  const line = (phrase - (position % phrase)) % phrase
  const first = line < TOO_SOON ? line + phrase : line
  // A build-up longer than the target is entered partway, on a phrase line.
  const keep =
    all * phrase > target ? Math.max(1, Math.min(all, Math.round((target - first) / phrase))) : all
  const build = keep * phrase
  const miss = (join: number) => Math.abs(join + build - target)
  let join = first
  while (miss(join + phrase) < miss(join)) join += phrase
  return { join, drop: join + build, skip: all - keep }
}
