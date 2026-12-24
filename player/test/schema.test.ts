import { beforeEach, describe, expect, test } from "bun:test"

import { LeadInTarget, Library } from "../src/schema"
import { load, save } from "../src/storage"

const raw: unknown = await Bun.file("public/library.json").json()
const library = Library.parse(raw)
const [first] = library.tracks
const withTrack = (change: object) => ({ version: 1, tracks: [{ ...first, ...change }] })

describe("Library", () => {
  test("accepts the bundled library", () => {
    expect(library.tracks).toHaveLength(10)
  })

  test.each([
    ["nothing", undefined],
    ["an HTML error page", "<!doctype html>"],
    ["another version", { version: 2, tracks: [first] }],
    ["no tracks", { version: 1, tracks: [] }],
    ["two tracks with one id", { version: 1, tracks: [first, first] }],
    ["a BPM sent as text", withTrack({ bpm: "128" })],
    ["a part that ends before it starts", withTrack({ rest: [32, 16] })],
    ["a gap between build-up and drop", withTrack({ build: [40, 44] })],
    ["a drop past the end", withTrack({ duration: 60 })],
    ["a colour that could carry other CSS", withTrack({ color: "red;}" })],
    ["a loop that is not whole phrases", withTrack({ rest: [16, 30] })],
    ["an unknown kind of audio", withTrack({ audio: { kind: "stream" } })],
  ])("rejects %s", (_, value) => {
    expect(Library.safeParse(value).success).toBe(false)
  })
})

describe("saved lead-in", () => {
  const items = new Map<string, string>()
  beforeEach(() => {
    items.clear()
    Object.assign(globalThis, {
      localStorage: {
        getItem: (key: string) => items.get(key) ?? null,
        setItem: (key: string, value: string) => items.set(key, value),
      },
    })
  })

  test("comes back as it was saved", () => {
    save("target", 45)
    expect(load("target", LeadInTarget, 30)).toBe(45)
  })

  test.each([[undefined], ["{"], ['"45"'], ["null"], ["500"], ["33"]])(
    "falls back to 30 for %p",
    (text) => {
      if (text !== undefined) items.set("target", text)
      expect(load("target", LeadInTarget, 30)).toBe(30)
    },
  )
})
