import { expect, test } from "bun:test"

import { dealer, type Flare, FLARES } from "../src/flares"

test("flares come in random order, each once before any comes again, and never twice running", () => {
  const deal = dealer(FLARES)
  let last: Flare = "hoist"
  const dealt = Array.from({ length: FLARES.length * 200 }, () => (last = deal(last)))
  expect(dealt.every((flare, i) => flare !== dealt[i - 1])).toBe(true)
  for (const flare of FLARES) {
    const times = dealt.filter((one) => one === flare).length
    expect(Math.abs(times - 200)).toBeLessThanOrEqual(1)
  }
  const rounds = new Set([0, 1, 2, 3].map((n) => dealt.slice(n * 16, n * 16 + 16).join()))
  expect(rounds.size).toBe(4)
})
