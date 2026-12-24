import { existsSync } from "node:fs"
import { join } from "node:path"

import solid from "@solidjs/vite-plugin"
import tailwindcss from "@tailwindcss/vite"
import { defineConfig } from "vite"

export default defineConfig({
  resolve: { tsconfigPaths: true },
  base: "./",
  // Your own tracks once there are any, and the invented ones until then.
  publicDir: existsSync(join(import.meta.dirname, "music/library.json")) ? "music" : "public",
  plugins: [solid(), tailwindcss()],
  build: { target: "es2022", modulePreload: false },
})
