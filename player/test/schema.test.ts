import { beforeEach, describe, expect, test } from "bun:test"

import { LeadInTarget, Library, readLibrary } from "../src/schema"
import { load, save } from "../src/storage"

const raw: unknown = await Bun.file("public/library.json").json()
const library = Library.parse(raw)
const [first] = library.tracks
const withTrack = (change: object) => ({ version: 2, tracks: [{ ...first, ...change }] })
const legs = { id: 0, name: "Legs", tracks: [first.id] }
const withPlaylist = (change: object) => ({
  ...withTrack({}),
  playlists: [{ ...legs, ...change }],
})
const drop = first.drops[0]
const withDrop = (change: object) => withTrack({ drops: [{ ...drop, ...change }] })
const tempo = { bar: 0, at: 0, bpm: 120 }

describe("Library", () => {
  test("accepts the bundled library", () => {
    expect(library.tracks).toHaveLength(10)
  })

  test("has playlists and genres, or does without", () => {
    expect(Library.parse(withPlaylist({})).playlists).toEqual([legs])
    const old = Library.parse(withTrack({ genre: undefined }))
    expect(old.playlists).toEqual([])
    expect(old.tracks[0].genre).toBe("edm")
  })

  test.each([
    ["nothing", undefined],
    ["an HTML error page", "<!doctype html>"],
    ["another version", { version: 1, tracks: [first] }],
    ["no tracks", { version: 2, tracks: [] }],
    ["two tracks with one id", { version: 2, tracks: [first, first] }],
    ["a BPM sent as text", withTrack({ grid: [{ ...tempo, bpm: "128" }] })],
    ["a part that ends before it starts", withDrop({ rest: [32, 16] })],
    ["a gap between build-up and drop", withDrop({ build: [40, 44] })],
    ["a drop past the end", withTrack({ duration: 60 })],
    ["a colour that could carry other CSS", withTrack({ color: "red;}" })],
    ["a loop that is not whole phrases", withDrop({ rest: [16, 30] })],
    ["no drops", withTrack({ drops: [] })],
    ["drops out of order", withTrack({ drops: first.drops.toReversed() })],
    ["an intro that starts late", withTrack({ intro: [4, 16] })],
    ["an outro past the end", withTrack({ outro: [100, 4000] })],
    ["no tempo", withTrack({ grid: [] })],
    ["a grid that starts late", withTrack({ grid: [{ ...tempo, bar: 4 }] })],
    // Eight bars of 2 seconds each end at 16.
    ["a tempo change off the bar", withTrack({ grid: [tempo, { bar: 8, at: 19, bpm: 100 }] })],
    ["an unknown genre", withTrack({ genre: "jazz" })],
    ["a playlist with a track that is gone", withPlaylist({ tracks: [first.id, 999] })],
    ["a playlist with a track twice", withPlaylist({ tracks: [first.id, first.id] })],
    ["a playlist without a name", withPlaylist({ name: " " })],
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

test("one track that is not right doesn't stop the others", () => {
  const [, second] = library.tracks
  const odd = { ...second, duration: 1 }
  const lists = [
    { ...legs, tracks: [first.id, second?.id] },
    { id: 1, name: "Odd", tracks: [second?.id] },
  ]
  const read = readLibrary({ version: 2, tracks: [first, odd], playlists: lists })
  expect(read.tracks).toEqual([first])
  expect(read.playlists).toEqual([legs])
  expect(readLibrary(raw)).toEqual(library)
  expect(() => readLibrary({ version: 2, tracks: [odd] })).toThrow()
  expect(() => readLibrary("<!doctype html>")).toThrow()
})
