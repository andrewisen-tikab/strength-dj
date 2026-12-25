import { barSec, type Tempo } from "../src/lead-in"

/**
 * Lines a beatgrid up with the music. `hit` is a moment known to start a bar, such as the first drop.
 * Each change is the start of the first bar at a new tempo.
 */
export function gridFrom(
  bpm: number,
  changes: readonly { at: number; bpm: number }[],
  hit: number,
): [Tempo, ...Tempo[]] {
  const [change] = changes
  const known = change && change.at < hit ? change.at : hit
  const grid: [Tempo, ...Tempo[]] = [{ bar: 0, at: known % barSec({ bpm }), bpm }]
  let last: Tempo = grid[0]
  for (const next of changes) {
    // Whole bars, so where songs are cut together the last one can be a little short or long.
    const bar = last.bar + Math.round((next.at - last.at) / barSec(last))
    last = { bar, ...next }
    grid.push(last)
  }
  return grid
}
