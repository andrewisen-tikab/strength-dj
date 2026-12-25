import { expect, test } from "bun:test"

import { nearestHit } from "../scripts/audio"

test("nearestHit moves a time set by ear onto the hit", () => {
  const rate = 44100
  const hit = 2.0371
  const samples = Float32Array.from({ length: rate * 4 }, (_, i) => {
    const since = i / rate - hit
    const tail = since < 0 ? 0.05 : 0.05 + Math.exp(-since * 9)
    return tail * Math.sin(i * 0.05)
  })
  for (const guess of [1.95, 2.03, 2.12])
    expect(Math.abs(nearestHit(samples, rate, guess) - hit)).toBeLessThan(0.005)
})
