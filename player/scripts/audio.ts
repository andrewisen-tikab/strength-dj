/** Reads a mono 16-bit WAV file. */
export function readWav(file: ArrayBuffer) {
  const view = new DataView(file)
  let rate = 0
  // Chunks start after the 12-byte RIFF header, each with a 4-letter name and a size.
  for (let at = 12; at + 8 <= view.byteLength;) {
    const name = String.fromCharCode(...new Uint8Array(file, at, 4))
    const size = view.getUint32(at + 4, true)
    if (name === "fmt ") rate = view.getUint32(at + 12, true)
    if (name === "data" && rate > 0) {
      const count = Math.floor(Math.min(size, view.byteLength - at - 8) / 2)
      const samples = new Float32Array(count)
      for (let i = 0; i < count; i++) samples[i] = view.getInt16(at + 8 + i * 2, true) / 32768
      return { samples, rate }
    }
    at += 8 + size + (size % 2)
  }
  throw new Error("The decoded audio isn't a WAV file")
}

/** The sharpest rise in loudness near a moment, to turn a time set by ear into an exact one. */
export function nearestHit(samples: Float32Array, rate: number, sec: number, reach = 0.12) {
  const window = Math.round(rate * 0.02)
  const step = Math.round(rate * 0.001)
  const loud = (from: number) => {
    let sum = 0
    for (let i = from; i < from + window; i++) sum += (samples[i] ?? 0) ** 2
    return sum
  }
  let best = sec
  let sharpest = 0
  const last = (sec + reach) * rate
  for (let i = Math.max(window, Math.round((sec - reach) * rate)); i <= last; i += step) {
    const rise = loud(i) - loud(i - window)
    if (rise > sharpest) {
      sharpest = rise
      best = i / rate
    }
  }
  return best
}
