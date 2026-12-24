import solid from "@solidjs/vite-plugin"
import tailwindcss from "@tailwindcss/vite"
import { defineConfig } from "vite"
export default defineConfig({
  resolve: { tsconfigPaths: true },
  base: "./",
  plugins: [solid(), tailwindcss()],
  build: { target: "es2022", modulePreload: false },
})
