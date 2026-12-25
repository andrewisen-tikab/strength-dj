// Makes stand-in tracks in code, so there is real audio to loop. Exported MP3s replace this.
import { BARS_PER_PHRASE, barSec } from "./lead-in"
import type { Part, SketchAudio, Track } from "./schema"

export const SKETCH_RATE = 32000
const SR = SKETCH_RATE
const within = (p: number, [from, to]: readonly [number, number]) => p >= from && p < to
const BASS_LINES = [
  [0, 0, 3, 0],
  [0, 7, 0, 10],
  [0, 3, 5, 3],
] as const

const phrases = ([from, to]: Part) => [from / BARS_PER_PHRASE, to / BARS_PER_PHRASE] as const

export function sketch(
  { id, grid: [tempo], drops: [first] }: Pick<Track, "id" | "grid" | "drops">,
  s: SketchAudio,
): Float32Array<ArrayBuffer> {
  const beat = (60 / tempo.bpm) * SR
  const n = Math.round(s.phrases * BARS_PER_PHRASE * barSec(tempo) * SR)
  const rest = phrases(first.rest)
  const build1 = phrases(first.build)
  const out = new Float32Array(n)
  let seed = 7 + id * 131
  const rnd = () => ((seed = (seed * 16807) % 2147483647) / 2147483647) * 2 - 1
  const shot = (sec: number, f: (sec: number) => number) =>
    Float32Array.from({ length: Math.round(sec * SR) }, (_, i) => f(i / SR))

  let phase = 0
  const kick = shot(0.32, (x) => {
    phase += (2 * Math.PI * (46 + 170 * Math.exp(-x * 34))) / SR
    return Math.tanh(1.7 * Math.sin(phase)) * Math.exp(-x * 9)
  })
  let last = 0
  const hat = shot(0.09, (x) => {
    const white = rnd()
    const high = white - last
    last = white
    return high * 0.5 * Math.exp(-x * 55)
  })
  const clap = shot(
    0.2,
    (x) => rnd() * 0.6 * Math.exp(-x * 22) * (x < 0.03 ? 0.5 + 0.5 * Math.sin(x * 600) : 1),
  )
  const note = (midi: number, sec: number, bright: number) => {
    const hz = 440 * 2 ** ((midi - 69) / 12)
    return shot(sec, (x) => {
      let v = 0
      for (let k = 1; k <= bright; k++) v += Math.sin(2 * Math.PI * hz * k * x) / k
      return v * 0.5 * Math.min(1, x * 200) * Math.min(1, (sec - x) * 60)
    })
  }
  const line = BASS_LINES[s.feel] ?? BASS_LINES[0]
  const bass = line.map((x) => note(s.key + x - 12, (beat * 0.42) / SR, 5))
  const chord = [0, 3, 7, 10].map((x) => note(s.key + 24 + x, (beat * 3.6) / SR, 3))
  const stab = [12, 15, 19].map((x) => note(s.key + 12 + x, (beat * 0.22) / SR, 7))
  const add = (sound: Float32Array | undefined, at: number, gain: number) => {
    const from = Math.round(at)
    sound?.forEach((v, i) => {
      if (from + i < n) out[from + i] = (out[from + i] ?? 0) + v * gain
    })
  }

  const { build: build2, drop: drop2 } = s.again
  for (let b = 0; b < s.phrases * 16; b++) {
    const p = Math.floor(b / 16)
    const at = b * beat
    const intro = p < rest[0]
    const outro = p >= s.phrases - 3
    const drop = within(p, s.main) || within(p, drop2)
    const build = [build1, build2].find((part) => within(p, part))
    const rise = build ? (b / 16 - build[0]) / (build[1] - build[0]) : 0
    const lastBar = build !== undefined && p === build[1] - 1 && b % 16 >= 12
    if (!lastBar && p > 0) add(kick, at, drop ? 0.62 : build ? 0.36 : intro || outro ? 0.3 : 0.4)
    if (p > 0 && p < s.phrases - 2) {
      add(hat, at + beat / 2, drop ? 0.34 : 0.16)
      if (drop) for (const q of [0.25, 0.75]) add(hat, at + beat * q, 0.16)
    }
    if (b % 2 === 1 && (drop || (p >= rest[1] && p < build1[0]))) add(clap, at, drop ? 0.32 : 0.14)
    if (!intro && !build)
      for (let e = 1; e < 4; e++) add(bass[(b + e) % 4], at + (beat * e) / 4, drop ? 0.4 : 0.2)
    if (b % 4 === 0 && !drop) for (const c of chord) add(c, at, intro ? 0.09 : 0.075)
    if (drop && [0, 3, 6].includes(b % 8))
      for (const c of stab) {
        add(c, at + beat * 0.5, 0.13)
        add(c, at + beat * 0.75, 0.08)
      }
    if (build) {
      const hits = rise < 0.5 ? 2 : 4
      for (let e = 0; e < hits; e++) add(clap, at + (beat * e) / hits, 0.06 + 0.24 * rise)
    }
  }

  // A noise riser under each build-up.
  for (const [from, to] of [build1, build2]) {
    const start = Math.round(from * 16 * beat)
    const stop = Math.round(to * 16 * beat)
    let low = 0
    for (let i = start; i < stop; i++) {
      const k = (i - start) / (stop - start)
      low += (rnd() - low) * (0.04 + 0.7 * k * k)
      out[i] = (out[i] ?? 0) + low * 0.42 * k * k
    }
  }
  return out.map((v) => Math.tanh(v * 1.25))
}

/** Loudness in `count` steps along the samples, 0 to 100. */
export function measure(samples: Float32Array, count: number): number[] {
  const width = samples.length / count
  const levels = Array.from({ length: count }, (_, i) => {
    let sum = 0
    let seen = 0
    for (let j = Math.floor(i * width); j < (i + 1) * width; j += 5) {
      sum += (samples[j] ?? 0) ** 2
      seen++
    }
    return Math.sqrt(sum / seen)
  })
  const top = Math.max(...levels)
  return levels.map((x) => Math.round((x / top) * 100))
}
