import { existsSync, readFileSync } from "node:fs"
import { join } from "node:path"

import solid from "@solidjs/vite-plugin"
import tailwindcss from "@tailwindcss/vite"
import { defineConfig, type Plugin } from "vite"

/** The icons that the manifest names. Vite doesn't look inside a manifest, so they keep their names. */
const icons = (): Plugin => ({
  name: "icons",
  apply: "build",
  generateBundle() {
    for (const name of ["icon-192.png", "icon-512.png"])
      this.emitFile({
        type: "asset",
        fileName: `assets/${name}`,
        source: readFileSync(join(import.meta.dirname, "src/logo", name)),
      })
  },
})

// The end-to-end tests always use the invented tracks, and keep out of a running dev server's way.
const demo = process.env["STRENGTH_DJ_DEMO"] === "1"
const own = !demo && existsSync(join(import.meta.dirname, "music/library.json"))

export default defineConfig({
  cacheDir: demo ? "node_modules/.vite-demo" : "node_modules/.vite",
  resolve: { tsconfigPaths: true },
  base: "./",
  // Your own tracks once there are any, and the invented ones until then.
  publicDir: own ? "music" : "public",
  plugins: [solid(), tailwindcss(), icons()],
  build: { target: "es2022", modulePreload: false },
})
