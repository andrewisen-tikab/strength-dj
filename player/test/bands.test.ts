import { expect, test } from "bun:test"

import { against, BANDS, levelsAt, measure } from "../src/bands"

const RATE = 44100
/** Each tone sounds for a second in turn, all as loud. */
const tones = (...hz: number[]) =>
  Float32Array.from(
    { length: RATE * hz.length },
    (_, i) => 0.5 * Math.sin((2 * Math.PI * i * (hz[Math.floor(i / RATE)] ?? 0)) / RATE),
  )

test("bass, middle and treble each show in their own band, in either channel", () => {
  const heard = tones(60, 900, 9000)
  for (const channels of [[heard], [heard, new Float32Array(heard.length)]]) {
    const spectrum = measure(channels, RATE, 0, 3)
    BANDS.forEach((band, second) => {
      const levels = levelsAt(spectrum, second + 0.8)
      for (const other of BANDS)
        if (other === band) expect(levels[other]).toBeGreaterThan(0.8)
        else expect(levels[other]).toBeLessThan(0.1)
      const more = against(spectrum, second, second + 1)
      expect(Math.max(...Object.values(more))).toBe(more[band])
      expect(more[band]).toBeGreaterThan(2)
    })
  }
})

test("a part from inside a track is measured where it is", () => {
  const spectrum = measure([tones(0, 60, 0, 9000)], RATE, 1, 4)
  expect(levelsAt(spectrum, 1.5).low).toBeGreaterThan(0.8)
  expect(levelsAt(spectrum, 2.8).low).toBeLessThan(0.1)
  expect(levelsAt(spectrum, 3.5).high).toBeGreaterThan(0.8)
  // Outside it there is nothing to show.
  expect(levelsAt(spectrum, 0.5)).toEqual({ low: 0, mid: 0, high: 0 })
  expect(levelsAt(spectrum, 9)).toEqual({ low: 0, mid: 0, high: 0 })
})

test("a hit rises at once and rings out", () => {
  const kick = tones(60, 0)
  const spectrum = measure([kick], RATE, 0, 2)
  expect(levelsAt(spectrum, 0.03).low).toBeGreaterThan(0.5)
  expect(levelsAt(spectrum, 1.05).low).toBeGreaterThan(0.3)
  expect(levelsAt(spectrum, 1.5).low).toBeLessThan(0.05)
})

test("silence stays still", () => {
  const spectrum = measure([new Float32Array(RATE)], RATE, 0, 1)
  expect(levelsAt(spectrum, 0.5)).toEqual({ low: 0, mid: 0, high: 0 })
  expect(against(spectrum, 0, 1)).toEqual({ low: 0, mid: 0, high: 0 })
})
