import { expect, test } from "bun:test"

import { FTPError } from "basic-ftp"

import { leaving, MISSING, putUp, removeAll } from "../scripts/clean-up"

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

test("a deploy can stop anywhere, and the next one puts everything right", async () => {
  type Files = Record<string, string>
  const first: Files = { "index.html": "1", "library.json": "1", "assets/a.js": "1" }
  for (let i = 0; i < 25; i++) first[`audio/${i}.mp3`] = "1"
  const second: Files = { ...first, "index.html": "2", "library.json": "2", "audio/3.mp3": "2" }
  delete second["audio/7.mp3"]
  delete second["assets/a.js"]
  second["assets/b.js"] = "2"

  let stops = 0
  for (let limit = 0; ; limit++) {
    const there: Files = {}
    let list: Files = {}
    let steps = Infinity
    const step = () => {
      if (steps-- <= 0) throw new Error("Connection lost")
    }
    let now = first
    const server = {
      upload: (paths: string[]) =>
        Promise.try(() => {
          for (const path of paths) {
            step()
            there[path] = now[path] ?? ""
          }
        }),
      remove: (path: string) =>
        Promise.try(() => {
          step()
          if (!(path in there)) throw new FTPError({ code: MISSING, message: "550" })
          delete there[path]
        }),
      remember: (files: Files) =>
        Promise.try(() => {
          step()
          list = { ...files }
        }),
    }
    await putUp(server, list, first)
    steps = limit
    now = second
    const stopped = await putUp(server, list, second).then(
      () => false,
      () => true,
    )
    steps = Infinity
    // Going back to how it was is the hardest, since the list from before the stop said just that.
    now = first
    await putUp(server, list, first)
    for (const [path, hash] of Object.entries(first))
      expect([limit, path, there[path]]).toEqual([limit, path, hash])
    if (!stopped) break
    stops++
  }
  expect(stops).toBeGreaterThan(8)
})
