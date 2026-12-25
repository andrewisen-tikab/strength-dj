// A phone-sized Chrome that the end-to-end tests drive with real touches. It talks to Chrome directly,
// so there is nothing to install.
import { existsSync } from "node:fs"
import { mkdtemp, rm } from "node:fs/promises"
import { tmpdir } from "node:os"
import { join } from "node:path"

import { z } from "zod"

const Reply = z.object({
  id: z.int().optional(),
  method: z.string().optional(),
  params: z.unknown().optional(),
  result: z.unknown().optional(),
  error: z.object({ message: z.string() }).optional(),
})
const Targets = z.array(z.object({ type: z.string(), webSocketDebuggerUrl: z.string() }))
const Thrown = z.object({
  text: z.string(),
  exception: z.object({ description: z.string().optional() }).optional(),
})
const Evaluated = z.object({
  result: z.object({ value: z.unknown().optional() }),
  exceptionDetails: Thrown.optional(),
})
const Place = z.tuple([z.number(), z.number()])
type Place = z.infer<typeof Place>

const CHROMES = [
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "/usr/bin/google-chrome",
  "/usr/bin/chromium",
]

/** Asks again until there is an answer, or gives up. */
export async function until<T>(
  what: string,
  ask: () => Promise<T | undefined> | T | undefined,
  seconds = 6,
): Promise<T> {
  const end = Date.now() + seconds * 1000
  for (;;) {
    const answer = await ask()
    if (answer !== undefined && answer !== false) return answer
    if (Date.now() > end) throw new Error(`Waited ${seconds} s for ${what}`)
    await Bun.sleep(50)
  }
}

export class Phone {
  /** Everything that went wrong on the page by itself. */
  readonly errors: string[] = []
  private next = 0
  private readonly waiting = new Map<number, (reply: z.infer<typeof Reply>) => void>()

  private constructor(
    private readonly socket: WebSocket,
    private readonly chrome: Bun.Subprocess,
    private readonly folder: string,
  ) {
    socket.addEventListener("message", (event) => {
      const reply = Reply.parse(JSON.parse(String(event.data)))
      if (reply.id !== undefined) this.waiting.get(reply.id)?.(reply)
      if (reply.method === "Runtime.exceptionThrown") {
        const { exceptionDetails: e } = z.object({ exceptionDetails: Thrown }).parse(reply.params)
        this.errors.push(e.exception?.description ?? e.text)
      }
    })
  }

  static async open(url: string, flags: string[] = []) {
    const program = process.env["CHROME"] ?? CHROMES.find((path) => existsSync(path))
    if (!program) throw new Error("Chrome was not found. Set CHROME to where it is.")
    const folder = await mkdtemp(join(tmpdir(), "strength-dj-"))
    const chrome = Bun.spawn(
      [
        program,
        "--headless=new",
        "--mute-audio",
        "--no-first-run",
        "--remote-debugging-port=0",
        `--user-data-dir=${folder}`,
        ...flags,
        "about:blank",
      ],
      { stdout: "ignore", stderr: "ignore" },
    )
    const file = Bun.file(join(folder, "DevToolsActivePort"))
    const port = await until("Chrome", async () =>
      (await file.exists()) ? (await file.text()).split("\n")[0] || undefined : undefined,
    )
    const target = await until("a page", async () => {
      const list = Targets.parse(await (await fetch(`http://127.0.0.1:${port}/json`)).json())
      return list.find((t) => t.type === "page")
    })
    const socket = new WebSocket(target.webSocketDebuggerUrl)
    await new Promise((done) => socket.addEventListener("open", done))
    const phone = new Phone(socket, chrome, folder)
    await phone.send("Runtime.enable")
    await phone.send("Page.enable")
    const screen = { width: 390, height: 844, deviceScaleFactor: 2, mobile: true }
    await phone.send("Emulation.setDeviceMetricsOverride", screen)
    await phone.send("Emulation.setTouchEmulationEnabled", { enabled: true })
    await phone.send("Page.navigate", { url })
    return phone
  }

  async close() {
    this.socket.close()
    this.chrome.kill()
    await this.chrome.exited
    await rm(this.folder, { recursive: true, force: true, maxRetries: 5 })
  }

  async send(method: string, params: object = {}): Promise<unknown> {
    const id = ++this.next
    const reply = await new Promise<z.infer<typeof Reply>>((done) => {
      this.waiting.set(id, done)
      this.socket.send(JSON.stringify({ id, method, params }))
    })
    this.waiting.delete(id)
    if (reply.error) throw new Error(`${method}: ${reply.error.message}`)
    return reply.result
  }

  /** What an expression on the page comes to. */
  async read<T>(schema: z.ZodType<T>, expression: string): Promise<T> {
    const answer = Evaluated.parse(
      await this.send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true }),
    )
    if (answer.exceptionDetails)
      throw new Error(answer.exceptionDetails.exception?.description ?? expression)
    return schema.parse(answer.result.value)
  }

  /** Waits for an expression on the page to be true. */
  async sees(expression: string, seconds?: number) {
    await until(
      expression,
      async () => (await this.read(z.boolean(), `Boolean(${expression})`)) || undefined,
      seconds,
    )
  }

  /** The text on screen, without what is hidden or on its way out. */
  text() {
    return this.read(z.string(), "document.body.innerText")
  }

  private touch(type: string, at?: Place) {
    const touchPoints = at ? [{ x: at[0], y: at[1] }] : []
    return this.send("Input.dispatchTouchEvent", { type, touchPoints })
  }

  /** Where the first visible button, link or field with this name or text is. */
  private find(name: string) {
    const wanted = JSON.stringify(name)
    let last: Place | undefined
    return until(`“${name}” to tap`, async () => {
      const place = await this.read(
        Place.nullable(),
        `(() => {
          for (const e of document.querySelectorAll("button, a, input, [role=button]")) {
            const names = [e.getAttribute("aria-label"), e.placeholder, e.textContent]
            if (e.disabled || !names.some((n) => n?.trim().startsWith(${wanted}))) continue
            const at = () => {
              const b = e.getBoundingClientRect()
              return [b.x + b.width / 2, b.y + b.height / 2]
            }
            const top = () => { const [x, y] = at(); return e.contains(document.elementFromPoint(x, y)) }
            if (!top()) e.scrollIntoView({ block: "center" })
            if (top()) return at()
          }
          return null
        })()`,
      )
      // Pages and buttons slide into place, and a tap has to wait for that.
      const still = place && last && place.every((v, i) => Math.abs(v - (last?.[i] ?? 0)) < 0.5)
      last = place ?? undefined
      return still ? place : undefined
    })
  }

  async tap(name: string) {
    const at = await this.find(name)
    await this.touch("touchStart", at)
    await Bun.sleep(40)
    await this.touch("touchEnd")
    await Bun.sleep(100)
  }

  async swipe(from: Place, to: Place, ms = 250) {
    await this.touch("touchStart", from)
    const steps = Math.max(2, Math.round(ms / 50))
    for (let i = 1; i <= steps; i++) {
      const at = (k: 0 | 1) => from[k] + ((to[k] - from[k]) * i) / steps
      await this.touch("touchMove", [at(0), at(1)])
      await Bun.sleep(ms / steps / 2)
    }
    await this.touch("touchEnd")
  }

  /** Types over what is in the field that has the focus. */
  async type(text: string) {
    await this.read(z.unknown(), "document.activeElement?.select?.()")
    await this.send("Input.insertText", { text })
  }

  async picture(path: string) {
    const { data } = z
      .object({ data: z.string() })
      .parse(await this.send("Page.captureScreenshot", { format: "png" }))
    await Bun.write(path, Buffer.from(data, "base64"))
  }
}

/** Serves the Player with the invented tracks, on a port of its own. */
export async function serve() {
  const free = Bun.serve({ port: 0, fetch: () => new Response() })
  const { port } = free
  await free.stop(true)
  const url = `http://127.0.0.1:${port}`
  const vite = Bun.spawn(
    ["node_modules/.bin/vite", "--host", "127.0.0.1", "--port", String(port), "--strictPort"],
    {
      cwd: join(import.meta.dir, ".."),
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
  return { url, vite }
}
