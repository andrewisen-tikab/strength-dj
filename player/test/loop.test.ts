import { expect, test } from "bun:test"

import { cutLoop } from "../src/loop"

test("cutLoop hides the jump and leaves the rest alone", () => {
  const rate = 1000
  // A ramp, so a plain cut back to the start would jump by 200.
  const ramp = Float32Array.from({ length: 500 }, (_, i) => i)
  const cut = cutLoop(ramp, 50, [100, 300], rate)

  expect(cut.slice(0, 242)).toEqual(ramp.slice(50, 292))
  // What comes at the end of the loop is what comes at its start.
  expect(cut[300 - 50]).toBe(100)
  expect(cut[299 - 50]).toBeLessThan(130)
})
