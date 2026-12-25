/** The bands of an equaliser, as on a mixer. */
export const BANDS = ["low", "mid", "high"] as const
type Band = (typeof BANDS)[number]
/** How strong each band is, 0 to 1. */
export type Levels = Record<Band, number>
/** The levels through a part of a track, which starts and ends at these seconds. */
export type Spectrum = { from: number; to: number } & Record<Band, Float32Array>

/** Levels a second. */
const STEPS = 100
/** Seconds for a level to fall to about a third, so that a hit rings on for the eye. */
const RELEASE = 0.11
/** Kick and bass, then voices and synths, then hi-hats. In Hz. */
const FILTERS: Record<Band, readonly (readonly [kind: "below" | "above", hz: number])[]> = {
  low: [["below", 140]],
  mid: [
    ["above", 300],
    ["below", 2500],
  ],
  high: [["above", 6000]],
}

/** Leaves what is below or above a frequency, falling off by 12 dB an octave. */
function filter(samples: Float32Array, rate: number, kind: "below" | "above", hz: number) {
  const w = (2 * Math.PI * hz) / rate
  const cos = Math.cos(w)
  const alpha = Math.sin(w) / Math.SQRT2
  const a0 = 1 + alpha
  const b1 = (kind === "below" ? 1 - cos : -1 - cos) / a0
  const b0 = Math.abs(b1) / 2
  const a1 = (-2 * cos) / a0
  const a2 = (1 - alpha) / a0
  const out = new Float32Array(samples.length)
  let [x1, x2, y1, y2] = [0, 0, 0, 0]
  for (let i = 0; i < samples.length; i++) {
    const x = samples[i] ?? 0
    const y = b0 * (x + x2) + b1 * x1 - a1 * y1 - a2 * y2
    x2 = x1
    x1 = x
    y2 = y1
    y1 = y
    out[i] = y
  }
  return out
}

/** From the quietest a band gets to its loudest, so that each one uses all of its range. */
function level(samples: Float32Array, rate: number) {
  const size = rate / STEPS
  const loud = Float32Array.from({ length: Math.ceil(samples.length / size) }, (_, step) => {
    const start = Math.floor(step * size)
    const end = Math.min(samples.length, Math.floor((step + 1) * size))
    let sum = 0
    for (let i = start; i < end; i++) sum += (samples[i] ?? 0) ** 2
    return Math.sqrt(sum / Math.max(1, end - start))
  })
  const sorted = loud.toSorted()
  const floor = sorted[Math.floor(sorted.length * 0.15)] ?? 0
  const top = sorted[Math.floor(sorted.length * 0.95)] ?? 0
  // A band that hardly changes, or isn't there, should not have its noise blown up.
  const range = Math.max(top - floor, top * 0.35, 0.002)
  const fall = Math.exp(-1 / (STEPS * RELEASE))
  let ringing = 0
  return loud.map((now) => {
    ringing = Math.max(Math.min(1, Math.max(0, (now - floor) / range)), ringing * fall)
    return ringing
  })
}

/** Measures the bands between two moments, given in seconds. */
export function measure(
  channels: readonly Float32Array[],
  rate: number,
  from: number,
  to: number,
): Spectrum {
  const start = Math.round(from * rate)
  const mono = new Float32Array(Math.max(0, Math.round(to * rate) - start))
  for (const samples of channels)
    for (let i = 0; i < mono.length; i++)
      mono[i] = (mono[i] ?? 0) + (samples[start + i] ?? 0) / channels.length
  const band = (name: Band) =>
    level(
      FILTERS[name].reduce((left, [kind, hz]) => filter(left, rate, kind, hz), mono),
      rate,
    )
  return { from, to, low: band("low"), mid: band("mid"), high: band("high") }
}

const each = (value: (band: Band) => number): Levels => ({
  low: value("low"),
  mid: value("mid"),
  high: value("high"),
})

/** The levels at a moment in the track. */
export const levelsAt = (s: Spectrum, sec: number) =>
  each((band) => s[band][Math.floor((sec - s.from) * STEPS)] ?? 0)

const mean = (all: Float32Array) => all.reduce((sum, one) => sum + one, 0) / (all.length || 1)
/** The levels of some seconds next to those of the whole part: above 1 where there is more. */
export function against(s: Spectrum, from: number, to: number) {
  const [start, end] = [from, to].map((sec) => Math.round((sec - s.from) * STEPS))
  return each((band) => mean(s[band].subarray(start, end)) / (mean(s[band]) || 1))
}
