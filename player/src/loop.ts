/** Seconds of blending at the end of a loop. Too short to hear, long enough to hide the cut. */
const BLEND = 0.008

/**
 * Copies `from` to the end of the loop, all in samples. The last few milliseconds turn into the
 * ones that lead up to the start of the loop, so that jumping back there makes no click.
 */
export function cutLoop(
  samples: Float32Array,
  from: number,
  loop: readonly [start: number, end: number],
  rate: number,
): Float32Array<ArrayBuffer> {
  const [start, end] = loop
  const blend = Math.round(BLEND * rate)
  const spare = 2 // For players that read just past the end.
  const out = new Float32Array(end - from + spare)
  out.set(samples.subarray(from, end))
  for (let at = end - blend; at < end + spare; at++) {
    const share = Math.min(1, (at - (end - blend)) / blend)
    out[at - from] = (samples[at] ?? 0) * (1 - share) + (samples[at - end + start] ?? 0) * share
  }
  return out
}
