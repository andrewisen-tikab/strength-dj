export const BARS_PER_PHRASE = 4
/** From this bar on, which starts `at` seconds into the audio, the track runs at `bpm`. */
export type Tempo = { bar: number; at: number; bpm: number }
/** The beatgrid: at least one tempo, in order. */
export type Gridded = { grid: readonly [Tempo, ...Tempo[]] }
export type Bars = readonly [from: number, to: number]

export const barSec = (t: { bpm: number }) => (4 * 60) / t.bpm

const tempoWhere = ({ grid }: Gridded, reached: (t: Tempo) => boolean) =>
  grid.findLast(reached) ?? grid[0]
/** Where a bar starts, in seconds from the start of the audio. */
export function barAt(track: Gridded, bar: number) {
  const tempo = tempoWhere(track, (t) => t.bar <= bar)
  return tempo.at + (bar - tempo.bar) * barSec(tempo)
}
/** The bar at a moment, counting the part of it that has passed. */
export function barOf(track: Gridded, sec: number) {
  const tempo = tempoWhere(track, (t) => t.at <= sec)
  const next = track.grid[track.grid.indexOf(tempo) + 1]
  // A tempo change can come a little later than the bars before it add up to.
  return Math.min(tempo.bar + (sec - tempo.at) / barSec(tempo), next?.bar ?? Infinity)
}
/** How long some bars last. */
export const lasts = (track: Gridded, [from, to]: Bars) => barAt(track, to) - barAt(track, from)
/** Rounding can put a moment on a line a hair before or after it. */
const HAIR = 1e-6
/** The first line at or after a bar, when lines are `every` bars apart and one falls on `origin`. */
const lineFrom = (bar: number, every: number, origin = 0) =>
  origin + Math.ceil((bar - origin) / every - HAIR) * every
/** Seconds until the next bar line. */
export const untilBar = (track: Gridded, sec: number) =>
  Math.max(0, barAt(track, lineFrom(barOf(track, sec), 1)) - sec)

/** Seconds to fade from one track to the next. */
const CROSSFADE = 4
/**
 * Where a track starts, and how many seconds it fades in for. It comes in over the last bars of the
 * intro, so that the first verse begins just as the track before it is gone. Without an intro ahead
 * of the rest loop, it starts in the rest loop.
 */
export function entry(track: Gridded, intro: Bars | undefined, rest: Bars) {
  if (!intro || intro[1] > rest[0]) return { at: barAt(track, rest[0]), fade: CROSSFADE }
  const verse = intro[1]
  let from = verse
  while (from > 0 && lasts(track, [from, verse]) < CROSSFADE - HAIR) from--
  return { at: barAt(track, from), fade: Math.max(CROSSFADE, lasts(track, [from, verse])) }
}

const BEATS = [0, 1, 2, 3] as const
/** How hard each beat of the bar is still ringing: 1 as it hits, then down towards 0. */
export function beats(track: Gridded, position: number) {
  const beat = barOf(track, position) * BEATS.length
  return BEATS.map((i) => {
    const since = (beat - i) % BEATS.length
    return Math.exp(-1.8 * (since < 0 ? since + BEATS.length : since))
  })
}

/** Bars from one flare to the next in the drop section. */
export const FLARE_BARS = 2
/** Which flare of the drop section a moment belongs to, counted from 0 at the drop, and its bar. */
export function flareAt(track: Gridded, [from, to]: Bars, position: number) {
  const reached = Math.floor((barOf(track, position) - from) / FLARE_BARS + HAIR)
  const nth = Math.max(0, Math.min(reached, Math.ceil((to - from) / FLARE_BARS) - 1))
  return { nth, bar: from + nth * FLARE_BARS }
}

/** The slowest and fastest tempo, such as "128 BPM" or "93–128 BPM". */
export function tempoText({ grid }: Gridded) {
  const all = grid.map((t) => Math.round(t.bpm))
  const [low, high] = [Math.min(...all), Math.max(...all)]
  return `${low === high ? low : `${low}–${high}`} BPM`
}

export type Plan = {
  /** Seconds until the build-up starts. */
  join: number
  /** Seconds until the drop. */
  drop: number
  /** Bars of the build-up left out, when all of it would make the lead-in longer than needed. */
  skip: number
  /** Seconds until the rest loop starts over, for a track that has played on past it. */
  back?: number
}

/** Too close to a phrase line to schedule a join on it. */
const TOO_SOON = 0.15

/**
 * Rests on in whole phrases until the lead-in lasts at least `least` seconds, and then goes into the
 * build-up. `position` is in seconds in the track. Phrases count from the start of the rest loop,
 * which starts over at its end if `looping`. A track that plays on past it goes back to it only when
 * there is time to fill.
 * A build-up that is longer than needed is entered partway, though never too late.
 */
export function planLeadIn(
  track: Gridded,
  { rest, build }: { rest: Bars; build: Bars },
  position: number,
  least: number,
  looping: boolean,
): Plan {
  let line = lineFrom(barOf(track, position), BARS_PER_PHRASE, rest[0])
  let join = Math.max(0, barAt(track, line) - position)
  const restOn = () => {
    join += lasts(track, [line, line + BARS_PER_PHRASE])
    line += BARS_PER_PHRASE
  }
  if (join < TOO_SOON) {
    if (looping && line >= rest[1]) line = rest[0]
    restOn()
  }
  const enough = (from: number) => join + lasts(track, [from, build[1]]) >= least - HAIR
  let from = build[0]
  let back: number | undefined
  if (enough(from)) {
    // Whole phrases before the drop, so that the build-up still starts on a phrase line.
    let later = lineFrom(build[0], BARS_PER_PHRASE, build[1])
    for (; later < build[1] && enough(later); later += BARS_PER_PHRASE) from = later
  }
  while (!enough(from)) {
    if (line >= rest[1]) {
      if (!looping) back ??= join
      line = rest[0]
    }
    restOn()
  }
  const plan = { join, drop: join + lasts(track, [from, build[1]]), skip: from - build[0] }
  return back === undefined ? plan : { ...plan, back }
}
