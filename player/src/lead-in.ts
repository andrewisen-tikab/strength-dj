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

const BEATS = [0, 1, 2, 3] as const
/** How hard each beat of the bar is still ringing: 1 as it hits, then down towards 0. */
export function beats(track: Tempo & { firstBeat: number }, position: number) {
  const beat = ((position - track.firstBeat) / barSec(track)) * BEATS.length
  return BEATS.map((i) =>
    Math.exp(-1.8 * ((BEATS.length - untilLine(beat - i, BEATS.length)) % BEATS.length)),
  )
}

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
 * Leaves the rest loop on the next phrase line, so that Start set is heard almost at once.
 * `position` is in seconds from the start of the rest loop, which is where its phrases count from.
 * `longest` only matters for a build-up that lasts longer, which is entered partway.
 */
export function planLeadIn(
  track: Tempo & { build: Bars },
  position: number,
  longest: number,
): Plan {
  const phrase = phraseSec(track)
  const bars = track.build[1] - track.build[0]
  const line = untilLine(position, phrase)
  const join = line < TOO_SOON ? line + phrase : line
  // Whole phrases before the drop, so that the build-up still starts on a phrase line.
  const whole = Math.floor(bars / BARS_PER_PHRASE)
  const long = bars * barSec(track) > longest && whole > 0
  const keep = long
    ? BARS_PER_PHRASE * Math.max(1, Math.min(whole, Math.floor(longest / phrase)))
    : bars
  return { join, drop: join + keep * barSec(track), skip: bars - keep }
}
