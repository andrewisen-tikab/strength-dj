import { expect, test } from "bun:test"

import { reachOf } from "../src/swipe"

const steady = (speed: number, until: number) =>
  Array.from({ length: until / 10 + 1 }, (_, i) => ({ by: i * 10 * speed, at: i * 10 }))

test("a flick reaches further than the finger went, either way", () => {
  expect(reachOf(steady(1, 200), 200)).toBeCloseTo(200 + 180)
  expect(reachOf(steady(-1, 200), 200)).toBeCloseTo(-380)
  expect(reachOf(steady(0.1, 200), 200)).toBeCloseTo(20 + 18)
})

test("a finger that rests before letting go reaches only where it is", () => {
  expect(reachOf(steady(1, 200), 400)).toBe(200)
  expect(reachOf([], 0)).toBe(0)
})

test("only the last of the movement counts", () => {
  const turned = [...steady(1, 200), { by: 190, at: 250 }, { by: 150, at: 290 }]
  expect(reachOf(turned, 300)).toBeLessThan(150)
})

test("a flick counts even when the finger is told of seldom", () => {
  const seldom = [
    { by: 0, at: 0 },
    { by: 60, at: 60 },
    { by: 120, at: 110 },
    { by: 120, at: 160 },
  ]
  expect(reachOf(seldom, 160)).toBeGreaterThan(200)
})
