// Writes public/library.json with ten invented tracks. Run it with: bun scripts/demo-library.ts
import { BARS_PER_PHRASE, barSec } from "../src/lead-in"
import { Library } from "../src/schema"
import { measure, sketch } from "../src/sketch"

const color = [
  "#ff4a1c",
  "#8fb51f",
  "#1438e8",
  "#c8447c",
  "#7a62d6",
  "#a31b1b",
  "#a88b00",
  "#b8475a",
  "#00897e",
  "#6d6a62",
]
// Title, artist, BPM, key, feel, then in phrases:
// rest loop, build-up, drop, end of the main section, second build-up, second drop, its end, length.
type Row = readonly [string, string, number, number, number, ...marks: number[]]
const rows: Row[] = [
  ["Iron Hours", "Kessler Vane", 128, 41, 0, 4, 10, 12, 20, 22, 23, 27, 30],
  ["Low Ceiling", "Nattlinje", 140, 38, 1, 6, 12, 14, 20, 25, 26, 32, 35],
  ["Chalk", "Ode Marrow", 126, 43, 2, 2, 8, 9, 17, 21, 23, 29, 32],
  ["Ninth Rep", "Pallas Grid", 132, 40, 1, 8, 14, 16, 22, 26, 27, 31, 33],
  [
    "Concrete Bloom (Extended Warehouse Mix)",
    "Fjärde Våningen",
    124,
    36,
    0,
    4,
    12,
    14,
    24,
    29,
    30,
    36,
    40,
  ],
  ["Static Hold", "Kessler Vane", 138, 45, 2, 2, 6, 8, 14, 18, 20, 26, 28],
  ["Grip", "Halden", 130, 39, 1, 5, 9, 11, 21, 23, 24, 28, 31],
  ["Long Pause", "Mira Holt", 122, 42, 0, 8, 16, 18, 24, 30, 32, 38, 42],
  ["Heavy Water (VIP)", "Ode Marrow", 134, 37, 2, 3, 9, 10, 19, 22, 23, 30, 33],
  ["Plate Math", "Pallas Grid", 128, 44, 1, 6, 13, 15, 21, 24, 26, 30, 34],
]

const tracks = rows.map(([title, artist, bpm, key, feel, ...marks], id) => {
  const [rest = 0, build = 0, drop = 0, end = 0, build2 = 0, drop2 = 0, end2 = 0, phrases = 0] =
    marks
  return {
    id,
    title,
    artist,
    grid: [{ bar: 0, at: 0, bpm }],
    duration: phrases * BARS_PER_PHRASE * barSec({ bpm }),
    drops: [
      {
        rest: [rest * 4, rest * 4 + 16],
        build: [build * 4, drop * 4],
        section: [drop * 4, drop * 4 + 16],
      },
      {
        // The quiet part between the drops, up to 16 bars of it.
        rest: [Math.max(end, build2 - 4) * 4, build2 * 4],
        build: [build2 * 4, drop2 * 4],
        section: [drop2 * 4, drop2 * 4 + 16],
      },
    ],
    cover: `./covers/${id}.jpg`,
    thumb: `./covers/s/${id}.jpg`,
    color: color[id],
    peaks: [0],
    audio: {
      kind: "sketch",
      phrases,
      key,
      feel,
      main: [drop, end],
      again: { build: [build2, drop2], drop: [drop2, end2] },
    },
  }
})

const library = Library.parse({ version: 2, tracks })
for (const t of library.tracks)
  if (t.audio.kind === "sketch") t.peaks = measure(sketch(t, t.audio), 900)
await Bun.write("public/library.json", JSON.stringify(library))
console.log(`Wrote ${library.tracks.length} tracks`)
