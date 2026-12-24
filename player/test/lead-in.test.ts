import { describe, expect, test } from "bun:test"

import { phraseSec, planLeadIn } from "../src/lead-in"

// At 128 BPM a phrase lasts 7.5 seconds.
const track = { bpm: 128, build: [10, 12] as const }

describe("planLeadIn", () => {
  test.each([
    {
      name: "repeats the rest loop to fill the target",
      at: 30,
      target: 30,
      join: 15,
      drop: 30,
      skip: 0,
    },
    {
      name: "takes the nearest phrase line from mid-phrase",
      at: 32.5,
      target: 30,
      join: 12.5,
      drop: 27.5,
      skip: 0,
    },
    {
      name: "joins at once when that lands closest",
      at: 36,
      target: 15,
      join: 1.5,
      drop: 16.5,
      skip: 0,
    },
    { name: "enters a long build-up partway", at: 36, target: 10, join: 1.5, drop: 9, skip: 1 },
  ])("$name", ({ at, target, ...expected }) => {
    const plan = planLeadIn(track, at, target)
    expect(plan.join).toBeCloseTo(expected.join)
    expect(plan.drop).toBeCloseTo(expected.drop)
    expect(plan.skip).toBe(expected.skip)
  })

  test("always joins on a phrase line, no more than a phrase from the target", () => {
    for (const bpm of [122, 128, 140])
      for (const phrases of [1, 2, 4])
        for (let target = 10; target <= 90; target += 5)
          for (let at = 0; at < 40; at += 0.37) {
            const phrase = phraseSec({ bpm })
            const plan = planLeadIn({ bpm, build: [8, 8 + phrases] }, at, target)
            const line = (at + plan.join) / phrase
            expect(Math.abs(line - Math.round(line))).toBeLessThan(1e-6)
            expect(plan.join).toBeGreaterThanOrEqual(0.15)
            expect(Math.abs(plan.drop - target)).toBeLessThanOrEqual(phrase + 0.15)
          }
  })
})
