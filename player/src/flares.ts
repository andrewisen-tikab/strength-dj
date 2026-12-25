import { BANDS, type Levels } from "./bands"

/** What can happen on every second bar of a set. The first is also how the drop lands. */
export const FLARES = [
  "hoist",
  "spin",
  "tumble",
  "cartwheel",
  "leap",
  "scatter",
  "fall",
  "slam-twice",
  "rep",
  "sway",
  "circle",
  "wipe",
  "split",
  "echo",
  "tunnel",
  "rings",
] as const
export type Flare = (typeof FLARES)[number]

/** The flares each letter does for itself, those of the whole word, and those that swap colors. */
export const LETTERS: readonly Flare[] = [
  "hoist",
  "spin",
  "tumble",
  "cartwheel",
  "leap",
  "scatter",
  "fall",
]
export const WORD: readonly Flare[] = ["slam-twice", "rep", "sway"]
export const SWAPS: readonly Flare[] = ["circle", "wipe", "split"]

/** The flares that suit each band best: heavy ones, floating ones and quick ones. */
const SUITS: Record<keyof Levels, readonly Flare[]> = {
  low: ["hoist", "slam-twice", "rep", "fall", "rings", "leap"],
  mid: ["echo", "tunnel", "scatter", "sway", "circle"],
  high: ["spin", "tumble", "cartwheel", "wipe", "split"],
}
/** A band has to stand out by this much for the flare to follow it. */
const STANDS_OUT = 0.06
/** The flares for some bars, by the band that they have more of than the rest of the section. */
export function suited(more: Levels): readonly Flare[] {
  const [first, second] = BANDS.toSorted((a, b) => more[b] - more[a])
  if (!first || !second || more[first] - more[second] < STANDS_OUT) return FLARES
  return SUITS[first]
}
/** How big a flare is, by how much is going on in its bars. */
export const power = (more: Levels) =>
  Math.min(1.35, Math.max(0.65, 1 + ((more.low * 2 + more.mid + more.high) / 4 - 1) * 2))

/**
 * Deals from a shuffled deck: each one comes once before any comes again, and never twice running.
 * One that is wanted goes first, if there is any left.
 */
export function dealer<T>(all: readonly T[], random: () => number = Math.random) {
  let deck: T[] = []
  return (last: T, wanted: readonly T[] = all): T => {
    if (deck.every((one) => one === last)) deck = [...deck, ...all]
    const left = deck.filter((one) => one !== last)
    const best = left.filter((one) => wanted.includes(one))
    const open = best.length ? best : left
    const pick = open[Math.floor(random() * open.length)] ?? last
    deck.splice(deck.indexOf(pick), 1)
    return pick
  }
}
