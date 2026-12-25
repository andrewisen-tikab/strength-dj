import { queryOptions } from "@tanstack/solid-query"
import type { z } from "zod"

import { Library, type Track } from "./schema"
import { sketch, SKETCH_RATE } from "./sketch"

async function get(url: string, signal: AbortSignal, cache: RequestCache = "default") {
  const response = await fetch(url, { signal, cache })
  if (!response.ok) throw new Error(`${url} answered ${response.status}`)
  return response
}

async function getJson<T>(url: string, schema: z.ZodType<T>, signal: AbortSignal): Promise<T> {
  // Asks the server whether it changed, or a phone keeps showing the old tracks after a deploy.
  const body: unknown = await (await get(url, signal, "no-cache")).json()
  return schema.parse(body)
}

export const libraryQuery = () =>
  queryOptions({
    queryKey: ["library"],
    queryFn: ({ signal }) => getJson("./library.json", Library, signal),
    staleTime: Infinity,
  })

const AUDIO_KEY = ["audio"] as const
export const allAudio = { queryKey: AUDIO_KEY }

/** The whole track, decoded, so that losing signal cannot interrupt it. */
export const audioQuery = (track: Track) =>
  queryOptions({
    queryKey: [...AUDIO_KEY, track.id],
    queryFn: async ({ signal }): Promise<AudioBuffer> => {
      if (track.audio.kind === "file") {
        const bytes = await (await get(track.audio.src, signal)).arrayBuffer()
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
