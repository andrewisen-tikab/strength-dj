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

/** Deals from a shuffled deck: each one comes once before any comes again, and never twice running. */
export function dealer<T>(all: readonly T[], random: () => number = Math.random) {
  let deck: T[] = []
  return (last: T): T => {
    if (deck.every((one) => one === last)) deck = [...deck, ...all]
    const open = deck.filter((one) => one !== last)
    const pick = open[Math.floor(random() * open.length)] ?? last
    deck.splice(deck.indexOf(pick), 1)
    return pick
  }
}
