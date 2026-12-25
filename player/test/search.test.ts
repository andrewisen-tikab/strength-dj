import { expect, test } from "bun:test"

import { z } from "zod"

import cases from "../../shared/search.json"
import { search } from "../src/search"

const { tracks, searches } = z
  .object({
    tracks: z.array(z.string()),
    searches: z.array(z.object({ name: z.string(), query: z.string(), finds: z.array(z.int()) })),
  })
  .parse(cases)

for (const { name, query, finds } of searches)
  test(`search finds ${name}`, () => {
    const all = tracks.map((_, i) => i)
    expect(search(all, (i) => tracks[i] ?? "", query)).toEqual(finds)
  })
