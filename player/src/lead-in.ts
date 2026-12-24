export const BARS_PER_PHRASE = 4
type Tempo = { bpm: number }
type Bars = readonly [from: number, to: number]

export const barSec = (t: Tempo) => (4 * 60) / t.bpm
export const phraseSec = (t: Tempo) => BARS_PER_PHRASE * barSec(t)
/** Where a bar starts, in seconds from the start of the audio. */
export const barAt = (t: Tempo & { firstBeat: number }, bar: number) =>
  t.firstBeat + bar * barSec(t)
/** Seconds until the next line, when lines are `every` seconds apart and one falls at zero. */
export const untilLine = (position: number, every: number) =>
  (every - (((position % every) + every) % every)) % every

export type Plan = {
  /** Seconds until the build-up starts. */
  join: number
  /** Seconds until the drop. */
  drop: number
  /** Bars of the build-up left out, when it is longer than the target. */
  skip: number
}

/** Too close to a phrase line to schedule a join on it. */
const TOO_SOON = 0.15

/**
 * Leaves the rest loop on the phrase line that puts the drop closest to the target.
 * `position` is in seconds from the start of the rest loop, which is where its phrases count from.
 */
export function planLeadIn(track: Tempo & { build: Bars }, position: number, target: number): Plan {
  const phrase = phraseSec(track)
  const bars = track.build[1] - track.build[0]
  const line = untilLine(position, phrase)
  const first = line < TOO_SOON ? line + phrase : line
  // A build-up longer than the target is entered partway, whole phrases before the drop.
  const whole = Math.floor(bars / BARS_PER_PHRASE)
  const long = bars * barSec(track) > target && whole > 0
  const keep = long
    ? BARS_PER_PHRASE * Math.max(1, Math.min(whole, Math.round((target - first) / phrase)))
    : bars
  const build = keep * barSec(track)
  const miss = (join: number) => Math.abs(join + build - target)
  let join = first
  while (miss(join + phrase) < miss(join)) join += phrase
  return { join, drop: join + build, skip: bars - keep }
}
