// Presses whatever is on the screen, with a bad connection and a phone that rings, and checks that
// the page keeps up. Run it with: bun run e2e. Set SEED to repeat one that failed.
import { afterAll, beforeAll, expect, test } from "bun:test"

import { z } from "zod"

import { Phone, serve } from "./browser"

const seed = Number(process.env["SEED"] ?? Math.floor(Math.random() * 1e6))
const seconds = Number(process.env["SECONDS"] ?? 25)

/** Runs in the page before anything else: songs come as files, late or not at all. */
const world = `(() => {
  let last = ${seed}
  const random = () => (last = (last * 1664525 + 1013904223) % 2 ** 32) / 2 ** 32
  const real = window.fetch.bind(window)
  const wait = (ms, signal) => new Promise((done, fail) => {
    const id = setTimeout(done, ms)
    signal?.addEventListener("abort", () => { clearTimeout(id); fail(signal.reason) })
  })
  const song = (length) => {
    const rate = 8000, n = Math.floor(length * rate), b = new DataView(new ArrayBuffer(44 + n * 2))
    const text = (at, s) => [...s].forEach((c, i) => b.setUint8(at + i, c.charCodeAt(0)))
    text(0, "RIFF"); b.setUint32(4, 36 + n * 2, true); text(8, "WAVEfmt "); b.setUint32(16, 16, true)
    b.setUint16(20, 1, true); b.setUint16(22, 1, true); b.setUint32(24, rate, true)
    b.setUint32(28, rate * 2, true); b.setUint16(32, 2, true); b.setUint16(34, 16, true)
    text(36, "data"); b.setUint32(40, n * 2, true)
    for (let i = 0; i < n; i += 7) b.setInt16(44 + i * 2, Math.sin(i / 9) * 9000, true)
    return b.buffer
  }
  window.fetch = async (url, options) => {
    if (String(url).includes("library.json")) {
      const library = await (await real(url, options)).json()
      for (const t of library.tracks) t.audio = { kind: "file", src: "./song/" + t.duration }
      const [a, b, c, d] = library.tracks.map((t) => t.id)
      library.playlists = [{ id: 0, name: "Legs", tracks: [a, b, c] }, { id: 1, name: "Arms", tracks: [d, b] }]
      return Response.json(library)
    }
    const [, length] = String(url).split("/song/")
    if (!length) return real(url, options)
    await wait(random() < 0.6 ? random() * 300 : random() * 4000, options?.signal)
    if (random() < 0.25) return new Response("", { status: 503 })
    return new Response(song(Number(length)))
  }
  const Real = window.AudioContext
  window.AudioContext = class extends Real {
    constructor(o) { super(o); window.world.context = this }
    // During a call, asking for the sound does nothing.
    resume() { return window.world.calling ? Promise.resolve() : super.resume() }
  }
  window.world = { random, calling: false, pressed: [] }
  window.world.press = async () => {
    const w = window.world, chance = random()
    const note = (s) => w.pressed.push(s)
    if (chance < 0.03 && w.context) {
      note("(the phone rings)")
      w.calling = true
      await w.context.suspend()
      await wait(random() * 1500)
      w.calling = false
      note("(the call is over)")
      document.dispatchEvent(new Event("visibilitychange"))
      return
    }
    if (chance < 0.08) {
      const field = [...document.querySelectorAll("input")].find((e) => e.checkVisibility())
      if (!field) return
      const text = ["chalk", "grpi", "zzz", ""][Math.floor(random() * 4)]
      note("types " + text)
      field.focus(); field.select()
      document.execCommand("insertText", false, text) || document.execCommand("delete")
      return
    }
    const all = [...document.querySelectorAll("button, [role=button], a[href]")].filter((e) => {
      if (e.disabled || e.closest("[inert]") || !e.checkVisibility({ opacityProperty: true })) return false
      const b = e.getBoundingClientRect(), x = b.x + b.width / 2, y = b.y + b.height / 2
      return b.width > 0 && e.contains(document.elementFromPoint(x, y))
    })
    const e = all[Math.floor(random() * all.length)]
    if (!e) return
    note((e.getAttribute("aria-label") || e.textContent).trim().slice(0, 30))
    e.click()
  }
  /** What the page says, and what is really going on. */
  window.world.look = () => {
    const { engine, picks } = session
    const main = [...document.querySelectorAll("main button")].map((e) => e.textContent.trim())
    return {
      mode: engine.mode, playing: session.playing, action: session.action,
      sound: window.world.context?.state ?? "none",
      loading: picks.loading?.title ?? "", next: picks.next?.track.title ?? "",
      track: (session.waiting ?? engine.track).title,
      opening: session.opening, main,
      text: document.body.innerText,
    }
  }
})()`
const Look = z.object({
  mode: z.string(),
  playing: z.boolean(),
  action: z.string(),
  sound: z.string(),
  loading: z.string(),
  next: z.string(),
  track: z.string(),
  opening: z.boolean(),
  main: z.array(z.string()),
  text: z.string(),
})
const LABEL: Record<string, string> = {
  play: "Play",
  startSet: "Start set",
  cancel: "Cancel",
  startRest: "Start rest",
  resume: "Resume",
  tryAgain: "Try again",
  giveUp: "Cancel",
}

let phone: Phone | undefined
let vite: Bun.Subprocess | undefined

beforeAll(async () => {
  const site = await serve()
  vite = site.vite
  // Presses from a script are no real taps, and Chrome plays sound only after one.
  phone = await Phone.open("about:blank", ["--autoplay-policy=no-user-gesture-required"])
  await phone.send("Page.addScriptToEvaluateOnNewDocument", { source: world })
  await phone.send("Page.navigate", { url: site.url })
  await phone.sees(`document.body.innerText.includes("Iron Hours")`, 40)
}, 80_000)

afterAll(async () => {
  await phone?.close()
  vite?.kill()
  await vite?.exited
})

test(
  "the page keeps up with whatever is pressed",
  async () => {
    if (!phone) throw new Error("No page")
    const page = phone
    const about = async () => {
      const pressed = await page.read(z.array(z.string()), "world.pressed")
      return `SEED=${seed}, the last of ${pressed.length} presses: ${pressed.slice(-25).join(" | ")}`
    }
    const end = Date.now() + seconds * 1000
    while (Date.now() < end) {
      for (let i = 0; i < 12; i++) {
        await page.read(z.unknown(), "world.press()")
        await Bun.sleep((await page.read(z.number(), "world.random()")) * 180)
      }
      expect(page.errors, await about()).toEqual([])
      // Everything has a moment to arrive, and then the page has to say what is really going on.
      const settled = async () => {
        const look = await page.read(Look, "world.look()")
        const { action, text } = look
        const right =
          !look.opening &&
          !look.loading &&
          look.main.some((label) => label.startsWith(LABEL[action] ?? "?")) &&
          (look.playing ? look.sound === "running" : true) &&
          (!look.next || text.includes(`Next: ${look.next}`)) &&
          // The small player has no room for its name beside the countdown and the next one.
          (action === "play" || look.next !== "" || text.includes(look.track))
        return { right, look }
      }
      const until = Date.now() + 9000
      let now = await settled()
      while (!now.right && Date.now() < until) {
        await Bun.sleep(100)
        now = await settled()
      }
      expect(now.right, `${await about()}\n${JSON.stringify(now.look, null, 1)}`).toBe(true)
    }
  },
  seconds * 1000 + 30_000,
)
