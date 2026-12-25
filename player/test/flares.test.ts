import { expect, test } from "bun:test"

import { dealer, type Flare, FLARES, power, suited } from "../src/flares"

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

test("a flare that suits the music goes first, while there is one left", () => {
  const heavy = suited({ low: 1.3, mid: 1, high: 0.9 })
  expect(heavy).toContain("slam-twice")
  expect(heavy).not.toContain("spin")
  expect(suited({ low: 1, mid: 1.02, high: 1.01 })).toBe(FLARES)
  // Every flare suits exactly one band.
  const suits = [heavy, suited({ low: 1, mid: 2, high: 1 }), suited({ low: 1, mid: 1, high: 2 })]
  expect(suits.flat().toSorted()).toEqual([...FLARES].toSorted())

  const deal = dealer(FLARES)
  let last: Flare = "echo"
  const dealt = Array.from({ length: FLARES.length }, () => (last = deal(last, heavy)))
  expect(dealt.slice(0, heavy.length).toSorted()).toEqual([...heavy].toSorted())
  expect(new Set(dealt).size).toBe(FLARES.length)
})

const all = (n: number) => power({ low: n, mid: n, high: n })
test("flares grow with the music, within bounds", () => {
  expect(all(1)).toBe(1)
  expect(all(1.1)).toBeGreaterThan(1)
  expect(all(0)).toBe(0.65)
  expect(all(5)).toBe(1.35)
})
