// The Player in a real browser, with the invented tracks. Run it with: bun run e2e
// Each test goes on from where the last one left off, as in the gym.
import { afterAll, afterEach, beforeAll, expect, test } from "bun:test"
import { join } from "node:path"

import { z } from "zod"

import { Phone, until } from "./browser"

/** Set PICTURES to a folder to get a picture of the screen after every test. */
const pictures = process.env["PICTURES"]
const root = join(import.meta.dir, "..")

let phone: Phone
let vite: Bun.Subprocess | undefined
let opened: Phone | undefined
let taken = 0

const State = z.object({
  mode: z.enum(["rest", "lead", "drop", "free", "paused"]),
  title: z.string(),
  chosen: z.number(),
  pos: z.number(),
  now: z.number(),
  joinAt: z.number(),
  dropAt: z.number(),
  rest: z.tuple([z.number(), z.number()]),
  section: z.tuple([z.number(), z.number()]),
  bar: z.number(),
  open: z.boolean(),
})
const state = () =>
  phone.read(
    State,
    `(() => {
      const e = engine, d = e.track.drops[e.chosen], bar = 240 / e.track.grid[0].bpm
      const sec = (bars) => bars.map((b) => e.track.grid[0].at + b * bar)
      return { mode: e.mode, title: e.track.title, chosen: e.chosen, pos: e.pos(), now: e.now,
        joinAt: e.joinAt, dropAt: e.dropAt, rest: sec(d.rest), section: sec(d.section), bar,
        open: !("closed" in document.querySelector("main").dataset) }
    })()`,
  )
/** A test that needs the ones before it, so after a failure the rest say so at once. */
let broken: string | undefined
const step = (name: string, run: () => Promise<void> | void, ms?: number) =>
  test(
    name,
    async () => {
      if (broken) throw new Error(`Not tried, because “${broken}” failed`)
      broken = name
      await run()
      broken = undefined
    },
    ms,
  )
const mode = (wanted: z.infer<typeof State>["mode"], seconds?: number) =>
  phone.sees(`engine.mode === "${wanted}"`, seconds)

beforeAll(async () => {
  const free = Bun.serve({ port: 0, fetch: () => new Response() })
  const { port } = free
  await free.stop(true)
  const url = `http://127.0.0.1:${port}`
  vite = Bun.spawn(
    ["node_modules/.bin/vite", "--host", "127.0.0.1", "--port", String(port), "--strictPort"],
    {
      cwd: root,
      env: { ...process.env, STRENGTH_DJ_DEMO: "1" },
      stdout: "ignore",
      stderr: "ignore",
    },
  )
  await until(
    "the dev server",
    () =>
      fetch(url).then(
        (r) => r.ok || undefined,
        () => undefined,
      ),
    30,
  )
  phone = opened = await Phone.open(url)
  await phone.sees(`document.body.innerText.includes("Iron Hours")`, 40)
}, 80_000)

afterEach(async () => {
  if (!pictures || !opened) return
  // The pictures are of screens, not of the animations between them.
  await Bun.sleep(900)
  await phone.picture(join(pictures, `${String(++taken).padStart(2, "0")}.png`))
})

afterAll(async () => {
  await opened?.close()
  vite?.kill()
  await vite?.exited
})

step("lists every track", async () => {
  const text = await phone.text()
  for (const title of ["Iron Hours", "Low Ceiling", "Chalk", "Ninth Rep", "Concrete Bloom"])
    expect(text).toContain(title)
})

step("finds a track whose name is typed wrong", async () => {
  await phone.tap("Search")
  await phone.tap("Title or artist")
  await phone.type("conrcete blom")
  await phone.sees(`!document.body.innerText.includes("Low Ceiling")`)
  expect(await phone.text()).toContain("Concrete Bloom")
  await phone.type("metallica")
  await phone.sees(`document.body.innerText.includes("Nothing matches “metallica”")`)
  await phone.tap("Clear search")
  await phone.tap("Library")
  await phone.sees(`document.body.innerText.includes("Low Ceiling")`)
})

step("keeps the shortest lead-in that was asked for", async () => {
  await phone.tap("Lead-in")
  const shown = () =>
    phone.read(z.string(), `document.querySelector(".tick:last-child")?.textContent`)
  const before = Number(await shown())
  await phone.tap("Five seconds less")
  await until("five seconds less", async () => Number(await shown()) === before - 5 || undefined)
  // Saving is spaced out, so it may take a moment before a reload finds it.
  await Bun.sleep(1000)
  await phone.send("Page.reload")
  await phone.sees(`document.body.innerText.includes("Iron Hours")`, 20)
  await phone.tap("Lead-in")
  await until("it after a reload", async () => Number(await shown()) === before - 5 || undefined)
  for (let i = 0; i < 12; i++) {
    if (
      await phone.read(
        z.boolean(),
        `document.querySelector("[aria-label='Five seconds less']").disabled`,
      )
    )
      break
    await phone.tap("Five seconds less")
    await Bun.sleep(80)
  }
  await phone.tap("Library")
})

step("plays a track into its rest loop", async () => {
  await phone.tap("Static Hold")
  await phone.sees(`engine.track.title === "Static Hold" && engine.now > 0`, 20)
  await mode("rest")
  const { pos, rest } = await state()
  expect(pos).toBeLessThan(rest[1])
  await until("the music to move", async () => (await state()).pos > pos + 0.3 || undefined)
})

step("goes back to the rest loop when a set is cancelled", async () => {
  await phone.tap("Start set")
  await mode("lead")
  const { now, dropAt } = await state()
  expect(dropAt - now).toBeGreaterThan(5)
  await phone.tap("Cancel")
  await mode("rest")
})

step(
  "lands the drop when it was promised",
  async () => {
    // Close to the end of the rest loop, so that the test does not have to wait for all of it.
    await phone.read(z.unknown(), `engine.seek(${(await state()).rest[1]} - 4)`)
    await phone.tap("Start set")
    await mode("lead")
    const { dropAt, section, now } = await state()
    await mode("drop", dropAt - now + 5)
    const s = await state()
    // Both read at once: the drop section starts at the very moment that was planned.
    expect(s.pos - section[0]).toBeCloseTo(s.now - dropAt, 1)
    expect(await phone.text()).toContain("Start rest")
  },
  60_000,
)

step("rests for the next drop after a set", async () => {
  await phone.tap("Start rest")
  await mode("rest")
  expect((await state()).chosen).toBe(1)
  await until("its rest loop", async () => {
    const { pos, rest } = await state()
    return (pos >= rest[0] && pos < rest[1]) || undefined
  })
  // It is really there, and not only on its way.
  const { pos } = await state()
  await until("the rest loop to move", async () => (await state()).pos > pos + 0.2 || undefined, 1)
})

step("pauses, and resumes in the rest loop", async () => {
  await phone.tap("Pause")
  await mode("paused")
  await phone.tap("Resume")
  await mode("rest")
  const { pos, rest } = await state()
  expect(pos).toBeWithin(rest[0] - 0.1, rest[1])
})

step("swipes shut, open again and on to the next track", async () => {
  const open = (is: boolean) =>
    until(`open: ${is}`, async () => (await state()).open === is || undefined)
  if (!(await state()).open) await phone.tap("Open Static Hold")
  await open(true)
  await Bun.sleep(700)
  await phone.swipe([195, 250], [200, 700])
  await open(false)
  await Bun.sleep(700)
  await phone.swipe([160, 722], [160, 250])
  await open(true)
  await Bun.sleep(700)
  // A small pull is not a swipe.
  await phone.swipe([195, 250], [195, 275], 400)
  await Bun.sleep(400)
  expect((await state()).open).toBe(true)
  await phone.swipe([330, 350], [60, 360])
  await phone.sees(`engine.track.title !== "Static Hold"`, 20)
  expect((await state()).title).toBe("Grip")
})

step("plays a track that was picked during a lead-in once it is cancelled", async () => {
  await mode("rest")
  await phone.tap("Start set")
  await mode("lead")
  await Bun.sleep(700)
  await phone.swipe([195, 250], [200, 700])
  await until("the list", async () => !(await state()).open || undefined)
  // Taken back and picked again, which used to lose it.
  for (let i = 0; i < 3; i++) await phone.tap("Long Pause")
  expect((await state()).title).not.toBe("Long Pause")
  await phone.tap("Cancel")
  await phone.sees(`engine.track.title === "Long Pause" && engine.mode === "rest"`)
  expect(await phone.text()).not.toContain("Couldn’t load")
})

step("resumes into a track that was picked before a pause", async () => {
  await phone.tap("Start set")
  await mode("lead")
  await phone.tap("Chalk")
  await phone.tap("Pause")
  await mode("paused")
  expect((await state()).title).toBe("Long Pause")
  await phone.tap("Resume")
  await phone.sees(`engine.track.title === "Chalk" && engine.mode === "rest"`)
})

step("nothing went wrong on the page", () => {
  expect(phone.errors).toEqual([])
})
