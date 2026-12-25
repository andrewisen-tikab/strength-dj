import { hashKey, type QueryClient, queryOptions } from "@tanstack/solid-query"

import { readLibrary, type Track } from "./schema"
import { sketch, SKETCH_RATE } from "./sketch"

async function get(url: string, signal: AbortSignal, cache: RequestCache = "default") {
  const response = await fetch(url, { signal, cache })
  if (!response.ok) throw new Error(`${url} answered ${response.status}`)
  return response
}

/**
 * A song can be replaced by another version under the same name, and the old one would not fit the
 * new beatgrid. So the server is asked, unless it doesn't answer and the phone has the song.
 */
export async function getSong(url: string, signal: AbortSignal, patience = 4000) {
  const late = new AbortController()
  const timer = setTimeout(() => late.abort(), patience)
  try {
    return await get(url, AbortSignal.any([signal, late.signal]), "no-cache")
  } catch (error) {
    const silent = late.signal.aborted || error instanceof TypeError
    if (signal.aborted || !silent) throw error
    return await get(url, signal, "force-cache")
  } finally {
    // It only limits the wait for an answer, not the download.
    clearTimeout(timer)
  }
}

async function getLibrary(signal: AbortSignal) {
  // Asks the server whether it changed, or a phone keeps showing the old tracks after a deploy.
  const body: unknown = await (await get("./library.json", signal, "no-cache")).json()
  return readLibrary(body)
}

export const libraryQuery = () =>
  queryOptions({
    queryKey: ["library"],
    queryFn: ({ signal }) => getLibrary(signal),
    staleTime: Infinity,
  })

const AUDIO_KEY = ["audio"] as const
export const allAudio = { queryKey: AUDIO_KEY }

/**
 * Downloads a track and drops any older download. Of the others, only the one that plays stays
 * decoded: each takes tens of megabytes, and an iPhone closes a page that uses too many.
 */
export async function loadAudio(client: QueryClient, track: Track, playing: Track) {
  await client.cancelQueries(allAudio)
  const keep = [track, playing].map((t) => hashKey(audioQuery(t).queryKey))
  client.removeQueries({ ...allAudio, predicate: (q) => !keep.includes(q.queryHash) })
  return client.query(audioQuery(track))
}

/** How much of each track has been downloaded, 0 to 1, by its id. The frame loop reads it. */
export const downloaded = new Map<Track["id"], number>()
/** Decoding has no progress to show, so the last bit is kept for it. */
const DECODING = 0.06

async function download(track: Track, response: Response) {
  if (!response.body) return response.arrayBuffer()
  const size = Number(response.headers.get("content-length"))
  const parts: Uint8Array<ArrayBuffer>[] = []
  let got = 0
  for (const reader = response.body.getReader(); ;) {
    const { done, value } = await reader.read()
    if (done) break
    parts.push(value)
    got += value.length
    // Without a size, it slows down as it nears the end instead of claiming to be there.
    const share = size > 0 ? Math.min(1, got / size) : 1 - Math.exp(-got / 4e6)
    downloaded.set(track.id, share * (1 - DECODING))
  }
  return new Blob(parts).arrayBuffer()
}

/** The whole track, decoded, so that losing signal cannot interrupt it. */
export const audioQuery = (track: Track) =>
  queryOptions({
    queryKey: [...AUDIO_KEY, track.id],
    queryFn: async ({ signal }): Promise<AudioBuffer> => {
      downloaded.set(track.id, 0)
      if (track.audio.kind === "file") {
        const bytes = await download(track, await getSong(track.audio.src, signal))
        signal.throwIfAborted()
        // Decodes without a tap, which a live AudioContext would need.
        return new OfflineAudioContext(2, 1, 44100).decodeAudioData(bytes)
      }
      await new Promise((done) => setTimeout(done, 30)) // Lets the spinner paint first.
      signal.throwIfAborted()
      const samples = sketch(track, track.audio)
      const buffer = new AudioBuffer({ length: samples.length, sampleRate: SKETCH_RATE })
      buffer.copyToChannel(samples, 0)
      return buffer
    },
    staleTime: Infinity,
    // Decoded audio is tens of megabytes a track, so let go of it soon after use.
    gcTime: 60_000,
    // Fail when offline instead of waiting without a word.
    networkMode: "always",
    retry: 2,
  })
