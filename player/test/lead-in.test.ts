import { describe, expect, test } from "bun:test"

import { z } from "zod"

import cases from "../../shared/lead-in.json"
import { gridFrom } from "../scripts/grid"
import {
  barAt,
  barOf,
  type Bars,
  beats,
  entry,
  flareAt,
  type Gridded,
  planLeadIn,
  tempoText,
  untilBar,
} from "../src/lead-in"
import { Grid } from "../src/schema"

const steady = (bpm: number): Gridded => ({ grid: [{ bar: 0, at: 0, bpm }] })
/** Bars of 2 s, then of 2.5 s from bar 16, then of 1.5 s from bar 32. */
const varied: Gridded = {
  grid: [
    { bar: 0, at: 0.5, bpm: 120 },
    { bar: 16, at: 32.5, bpm: 96 },
    { bar: 32, at: 72.5, bpm: 160 },
  ],
}

const BarsSchema = z.tuple([z.number(), z.number()])
const shared = z
  .object({
    tracks: z.record(z.string(), Grid),
    bars: z.array(z.object({ track: z.string(), bar: z.number(), at: z.number() })),
    plans: z.array(
      z.object({
        name: z.string(),
        track: z.string(),
        rest: BarsSchema,
        build: BarsSchema,
        position: z.number(),
        least: z.number(),
        looping: z.boolean(),
        join: z.number(),
        drop: z.number(),
        skip: z.number(),
        back: z.number().optional(),
      }),
    ),
    entries: z.array(
      z.object({
        name: z.string(),
        track: z.string(),
        intro: z.number().nullable(),
        rest: z.number(),
        at: z.number(),
        fade: z.number(),
      }),
    ),
  })
  .parse(cases)

const on = (name: string): Gridded => {
  const grid = shared.tracks[name]
  if (!grid) throw new Error(`There is no track called ${name}`)
  return { grid }
}

describe("planLeadIn", () => {
  // The Mac app is checked against the same cases, so its preview matches this app.
  test.each(shared.plans)("$name", (plan) => {
    const { join, drop, skip, back } = planLeadIn(
      on(plan.track),
      plan,
      plan.position,
      plan.least,
      plan.looping,
    )
    expect(join).toBeCloseTo(plan.join)
    expect(drop).toBeCloseTo(plan.drop)
    expect(skip).toBe(plan.skip)
    if (plan.back === undefined) expect(back).toBeUndefined()
    else expect(back).toBeCloseTo(plan.back)
  })

  test("is never shorter than asked for, nor much longer", () => {
    for (const track of [steady(122), steady(140), varied])
      for (const bars of [2, 4, 6, 8, 16])
        for (const looping of [true, false])
          for (let least = 10; least <= 90; least += 5)
            for (let at = barAt(track, 4); at < barAt(track, looping ? 24 : 36); at += 0.37) {
              const build: Bars = [40 - bars, 40]
              const plan = planLeadIn(track, { rest: [8, 24], build }, at, least, looping)
              expect(plan.drop).toBeGreaterThanOrEqual(least - 1e-6)
              // A phrase is 10 s at most, and one of the build-up is always played.
              expect(plan.drop).toBeLessThanOrEqual(Math.max(least + 10, 20.15) + 1e-6)
              expect(plan.join).toBeGreaterThanOrEqual(0.15)
              // From where it is entered, the build-up lasts exactly until the drop.
              const entered = barAt(track, build[0] + plan.skip)
              expect(plan.drop - plan.join).toBeCloseTo(barAt(track, 40) - entered)
              // Whole phrases follow the first line, wherever they are played.
              if (track.grid.length > 1) continue
              const line = barOf(track, at + plan.join) / 4
              expect(Math.abs(line - Math.round(line))).toBeLessThan(1e-6)
            }
  })
})

describe("entry", () => {
  test.each(shared.entries)("$name", (c) => {
    const start = entry(on(c.track), c.intro === null ? undefined : [0, c.intro], [c.rest, 40])
    expect(start.at).toBeCloseTo(c.at)
    expect(start.fade).toBeCloseTo(c.fade)
  })
})

describe("a changing tempo", () => {
  test.each(shared.bars)("places bar $bar of the $track track", ({ track, bar, at }) => {
    expect(barAt(on(track), bar)).toBeCloseTo(at)
  })

  test("places bars at the tempo they are in", () => {
    expect([0, 15, 16, 17, 32, 33].map((bar) => barAt(varied, bar))).toEqual([
      0.5, 30.5, 32.5, 35, 72.5, 74,
    ])
    for (let bar = 0; bar < 48; bar += 0.25)
      expect(barOf(varied, barAt(varied, bar))).toBeCloseTo(bar)
    expect(untilBar(varied, 33.5)).toBeCloseTo(1.5)
  })

  test("copes with a last bar that is cut short or runs long", () => {
    for (const at of [31.9, 33.2]) {
      const cut: Gridded = {
        grid: [varied.grid[0], { bar: 16, at, bpm: 96 }],
      }
      expect(barAt(cut, 16)).toBe(at)
      expect(barOf(cut, at)).toBe(16)
      expect(barOf(cut, at - 0.01)).toBeLessThanOrEqual(16)
      expect(untilBar(cut, at - 1)).toBeCloseTo(1)
    }
  })

  test("is described by its slowest and fastest", () => {
    expect(tempoText(steady(128))).toBe("128 BPM")
    expect(tempoText(varied)).toBe("96–160 BPM")
  })

  test("is lined up from the times of its changes", () => {
    const changes = varied.grid.slice(1).map(({ at, bpm }) => ({ at, bpm }))
    // Lined up with a drop at either end of the track.
    for (const hit of [16.5, 84.5]) expect(gridFrom(120, changes, hit)).toEqual([...varied.grid])
    expect(gridFrom(120, [], 16.5)).toEqual([varied.grid[0]])
  })
})

test("beats ring in turn through the bar, from the first beat of the track", () => {
  for (const bar of [0, 7, 16, 40])
    for (const beat of [0, 1, 2, 3]) {
      const sec = barAt(varied, bar + beat / 4)
      const hits = beats(varied, sec + 0.01)
      expect(hits.indexOf(Math.max(...hits))).toBe(beat)
      expect(Math.max(...hits)).toBeGreaterThan(0.95)
      expect(Math.max(...beats(varied, barAt(varied, bar + beat / 4 + 0.225)))).toBeLessThan(0.25)
    }
})

test("a flare comes on every second bar of the drop section, through tempo changes", () => {
  for (const [bar, nth] of [
    [8, 0],
    [9.9, 0],
    [10, 1],
    [16, 4],
    [23.9, 7],
  ] as const)
    expect(flareAt(varied, [8, 24], barAt(varied, bar))).toEqual({ nth, bar: 8 + nth * 2 })
  // Rounding at either end of the section starts no flare of its own.
  expect(flareAt(varied, [8, 24], barAt(varied, 8) - 1e-9).nth).toBe(0)
  expect(flareAt(varied, [8, 24], barAt(varied, 24)).nth).toBe(7)
})
