import { describe, expect, test } from "bun:test"

import { beats, phraseSec, planLeadIn } from "../src/lead-in"

// At 128 BPM a phrase lasts 7.5 seconds. Positions count from the start of the rest loop.
const track = { bpm: 128, build: [40, 48] as const }

describe("planLeadIn", () => {
  test.each([
    { name: "leaves on the next phrase line", at: 32.5, longest: 30, join: 5, drop: 20, skip: 0 },
    {
      name: "waits a phrase when on the line",
      at: 30,
      longest: 30,
      join: 7.5,
      drop: 22.5,
      skip: 0,
    },
    {
      name: "keeps a build-up that just fits",
      at: 36,
      longest: 15,
      join: 1.5,
      drop: 16.5,
      skip: 0,
    },
    { name: "enters a long build-up partway", at: 36, longest: 10, join: 1.5, drop: 9, skip: 4 },
  ])("$name", ({ at, longest, ...expected }) => {
    const plan = planLeadIn(track, at, longest)
    expect(plan.join).toBeCloseTo(expected.join)
    expect(plan.drop).toBeCloseTo(expected.drop)
    expect(plan.skip).toBe(expected.skip)
  })

  test("always joins on a phrase line, within one phrase", () => {
    for (const bpm of [122, 128, 140])
      for (const bars of [4, 6, 8, 16])
        for (let longest = 10; longest <= 90; longest += 5)
          for (let at = 0; at < 40; at += 0.37) {
            const phrase = phraseSec({ bpm })
            const plan = planLeadIn({ bpm, build: [32, 32 + bars] }, at, longest)
            const line = (at + plan.join) / phrase
            expect(Math.abs(line - Math.round(line))).toBeLessThan(1e-6)
            expect(plan.join).toBeGreaterThanOrEqual(0.15)
            expect(plan.join).toBeLessThanOrEqual(phrase + 0.15)
            expect(plan.drop - plan.join).toBeLessThanOrEqual(longest + 1e-6)
          }
  })
})

test("beats ring in turn through the bar, from the first beat of the track", () => {
  const song = { bpm: 120, firstBeat: 0.25 }
  for (const bar of [0, 7])
    for (const beat of [0, 1, 2, 3]) {
      const at = song.firstBeat + bar * 2 + beat * 0.5
      const hits = beats(song, at + 0.01)
      expect(hits.indexOf(Math.max(...hits))).toBe(beat)
      expect(Math.max(...hits)).toBeGreaterThan(0.95)
      expect(Math.max(...beats(song, at + 0.45))).toBeLessThan(0.25)
    }
})
