import { afterAll, beforeEach, expect, test } from "bun:test"

import { QueryClient } from "@tanstack/solid-query"

import { allAudio, audioQuery, loadAudio } from "../src/queries"
import type { Track } from "../src/schema"
import { fakeAudio, track } from "./fake-audio"

fakeAudio()

/** The server's songs, and what it was asked. */
let asked: { url: string; cache: string | undefined }[] = []
let online = true
const real = { fetch: globalThis.fetch, OfflineAudioContext: globalThis.OfflineAudioContext }
Object.assign(globalThis, {
  fetch: (url: string, { cache }: RequestInit) => {
    asked.push({ url, cache })
    if (!online && cache !== "force-cache") return Promise.reject(new TypeError("Load failed"))
    return Promise.resolve(new Response(new Uint8Array(8)))
  },
  OfflineAudioContext: class {
    decodeAudioData() {
      return Promise.resolve(new AudioBuffer({ length: 100, sampleRate: 100 }))
    }
  },
})
afterAll(() => {
  Object.assign(globalThis, real)
})
beforeEach(() => {
  asked = []
  online = true
})

const songs = Array.from({ length: 10 }, (_, id): Track => ({
  ...track(id),
  audio: { kind: "file", src: `./audio/${id}.mp3` },
}))
const kept = (client: QueryClient) =>
  songs.filter((t) => client.getQueryData(audioQuery(t).queryKey)).map((t) => t.id)

test("trying many tracks keeps only the last one and the one that plays", async () => {
  const client = new QueryClient()
  for (const t of songs) {
    await loadAudio(client, t, track(0))
    expect(client.getQueryCache().findAll(allAudio).length).toBeLessThanOrEqual(2)
  }
  expect(kept(client)).toEqual([0, 9])
  // Neither of those is downloaded again.
  asked = []
  await loadAudio(client, track(0), track(0))
  expect(asked).toEqual([])
  client.clear()
})

test("a song is checked with the server, and still plays without signal if it is on the phone", async () => {
  const client = new QueryClient()
  const [song = track(0)] = songs
  await loadAudio(client, song, song)
  expect(asked.map((a) => a.cache)).toEqual(["no-cache"])
  client.clear()
  online = false
  asked = []
  await loadAudio(client, song, song)
  expect(asked.map((a) => a.cache)).toEqual(["no-cache", "force-cache"])
  client.clear()
})
