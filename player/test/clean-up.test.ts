import { expect, test } from "bun:test"

import { FTPError } from "basic-ftp"

import { leaving, MISSING, removeAll } from "../scripts/clean-up"

test("goes on where an earlier clean-up stopped", async () => {
  const there = new Set(["b", "c"])
  await removeAll(["a", "b", "c"], (path) =>
    there.delete(path)
      ? Promise.resolve()
      : Promise.reject(new FTPError({ code: MISSING, message: "550 No such file" })),
  )
  expect(there.size).toBe(0)
})

test("stops at any other problem", async () => {
  let error: unknown
  await removeAll(["a"], () => Promise.reject(new Error("Connection lost"))).catch((e: unknown) => {
    error = e
  })
  expect(error).toEqual(new Error("Connection lost"))
})

test("the scripts of the page before stay for one more deploy", () => {
  const before = { "index.html": "1", "assets/a.js": "2", "audio/a.mp3": "3" }
  const first = leaving(before, { "index.html": "4", "assets/b.js": "5" })
  expect(first).toEqual({ gone: ["audio/a.mp3"], kept: { "assets/a.js": "old:2" } })
  const now = { "index.html": "6", "assets/c.js": "7" }
  const second = leaving({ "index.html": "4", "assets/b.js": "5", ...first.kept }, now)
  expect(second).toEqual({ gone: ["assets/a.js"], kept: { "assets/b.js": "old:5" } })
  // One that comes back is uploaded again, since what is written down is not its hash.
  expect(leaving(first.kept, { "assets/a.js": "2" })).toEqual({ gone: [], kept: {} })
})
