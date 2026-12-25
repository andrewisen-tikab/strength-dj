// Says whether the Player takes a library.json, for the Mac app's tests: bun scripts/check-library.ts <file>
import { z } from "zod"

import { Library } from "../src/schema"

const body: unknown = await Bun.file(process.argv[2] ?? "").json()
const read = Library.safeParse(body)
if (!read.success) {
  console.error(z.prettifyError(read.error))
  process.exit(1)
}
console.log(`${read.data.tracks.length} tracks`)
