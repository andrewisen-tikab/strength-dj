// Uploads the built Player in dist/ to the web host over encrypted FTP, sending only what changed.
// Run it with: bun run deploy. The account is read from .env at the root of the repository.
import { dirname, join } from "node:path"
import { Readable, Writable } from "node:stream"

import { Client } from "basic-ftp"
import { z } from "zod"

import { changedFiles, isMissing, putUp } from "./clean-up"

const Env = z.object({
  /** Where the site is opened, such as https://music.example.com. */
  FTP_SITE: z.url({ protocol: /^https$/ }),
  FTP_HOST: z.hostname().default("ftpcluster.loopia.se"),
  FTP_USER: z.string().min(1),
  FTP_PASS: z.string().min(1),
})
/** What the last deploy put there, by its hash. Kept on the server, so any Mac can deploy. */
const Manifest = z.record(z.string(), z.string())
type Manifest = z.infer<typeof Manifest>
const MANIFEST = ".deployed.json"

function stop(message: string): never {
  console.error(message)
  process.exit(1)
}

const parsed = Env.safeParse(process.env)
if (!parsed.success) stop(`Fill in .env, as in .env.example.\n${z.prettifyError(parsed.error)}`)
const env = parsed.data
const dist = join(import.meta.dir, "../dist")

const ftp = new Client()

async function upload(paths: string[]) {
  for (const path of paths) {
    const folder = dirname(path)
    await ftp.cd("/")
    if (folder !== ".") await ftp.ensureDir(folder)
    await ftp.uploadFrom(join(dist, path), path.slice(path.lastIndexOf("/") + 1))
  }
}

/** Writes down what is on the server. */
async function remember(there: Manifest) {
  await ftp.cd("/")
  await ftp.uploadFrom(Readable.from([JSON.stringify(there)]), MANIFEST)
}

/** What the last deploy wrote down, or nothing the first time. */
async function recall(): Promise<Manifest> {
  const parts: Buffer[] = []
  const into = new Writable({
    write(part: Buffer, _encoding, done) {
      parts.push(part)
      done()
    },
  })
  try {
    await ftp.downloadTo(into, MANIFEST)
  } catch (error) {
    if (isMissing(error)) return {}
    throw error
  }
  try {
    return Manifest.parse(JSON.parse(Buffer.concat(parts).toString()))
  } catch {
    // The last deploy stopped while it wrote this. Without it, everything goes up again.
    return {}
  }
}

const files = await Array.fromAsync(new Bun.Glob("**/*").scan({ cwd: dist, onlyFiles: true }))
if (!files.includes("index.html")) stop("There is nothing in dist/ to upload. Run bun run build.")
const now: Manifest = {}
for (const path of files.toSorted())
  now[path] = new Bun.CryptoHasher("sha256")
    .update(await Bun.file(join(dist, path)).bytes())
    .digest("hex")

try {
  await ftp.access({ host: env.FTP_HOST, user: env.FTP_USER, password: env.FTP_PASS, secure: true })
  const before = await recall()

  const changed = changedFiles(before, now)
  const size = changed.reduce((sum, path) => sum + Bun.file(join(dist, path)).size, 0)
  console.log(`Uploading ${changed.length} of ${files.length} files, ${(size / 1e6).toFixed(1)} MB`)
  const server = { upload, remember, remove: (path: string) => ftp.remove(`/${path}`) }
  await putUp(server, before, now, (sent) => {
    console.log(`  ${sent} of ${changed.length}`)
  })
} catch (error) {
  const why = error instanceof Error ? error.message : String(error)
  stop(`The upload stopped: ${why}\nRun it again to send the rest.`)
} finally {
  ftp.close()
}

// The host has several web servers, and it takes a moment before all of them see a new page.
const built = await Bun.file(join(dist, "index.html")).text()
const shown = async () =>
  (await (await fetch(env.FTP_SITE, { cache: "no-store" })).text()) === built
let live = await shown()
for (let i = 0; i < 12 && !live; i++) {
  await Bun.sleep(5000)
  live = await shown()
}
if (!live) stop(`Everything is uploaded, but ${env.FTP_SITE} still shows an older page.`)
console.log(`Done. It is live at ${env.FTP_SITE}`)
