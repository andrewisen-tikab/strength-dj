import { FTPError } from "basic-ftp"

/** The server's answer when a file is not there. */
export const MISSING = 550

/** Whether the server said that a file is not there. */
export const isMissing = (error: unknown) => error instanceof FTPError && error.code === MISSING

/** Removes files one by one. One that is gone already, after a stop halfway, is as good as removed. */
export async function removeAll(paths: string[], remove: (path: string) => Promise<unknown>) {
  for (const path of paths) {
    try {
      await remove(path)
    } catch (error) {
      if (!isMissing(error)) throw error
    }
  }
}

const OLD = "old:"
/**
 * What to do with the files of the last deploy that are not in this one. A phone can still open the
 * page it has stored, so the scripts of that page stay until the deploy after this.
 */
export function leaving(before: Record<string, string>, now: Record<string, string>) {
  const kept: Record<string, string> = {}
  const gone: string[] = []
  for (const [path, hash] of Object.entries(before)) {
    if (path in now) continue
    if (path.startsWith("assets/") && !hash.startsWith(OLD)) kept[path] = OLD + hash
    else gone.push(path)
  }
  return { gone, kept }
}

/** Where the site is. Paths start at its root. */
export type Server = {
  upload: (paths: string[]) => Promise<unknown>
  remove: (path: string) => Promise<unknown>
  /** Writes down what is there, by hash, for the next deploy. */
  remember: (there: Record<string, string>) => Promise<unknown>
}

/** How many files go up before the server's list of them is updated, so that a stop loses little. */
const BATCH = 10
/** The list of tracks and then the page go last, so that they never point at files not there yet. */
const LAST = ["library.json", "index.html"]
/** For a file that is being changed. After a stop, nobody knows which version is there. */
const UNKNOWN = "old:?"

export const changedFiles = (before: Record<string, string>, now: Record<string, string>) =>
  Object.keys(now).filter((path) => now[path] !== before[path])

/** Makes the server the same as `now`. It can stop anywhere, and the next deploy puts it right. */
export async function putUp(
  server: Server,
  before: Record<string, string>,
  now: Record<string, string>,
  progress: (sent: number) => void = () => undefined,
) {
  const changed = changedFiles(before, now)
  if (changed.length === 0) return
  const there = { ...before }
  const doubt = async (paths: string[]) => {
    for (const path of paths) there[path] = UNKNOWN
    await server.remember(there)
  }
  const media = changed.filter((path) => !LAST.includes(path))
  const batches = Array.from({ length: Math.ceil(media.length / BATCH) }, (_, i) =>
    media.slice(i * BATCH, (i + 1) * BATCH),
  )
  let sent = 0
  for (const batch of [...batches, LAST.filter((path) => changed.includes(path))]) {
    if (batch.length === 0) continue
    await doubt(batch)
    await server.upload(batch)
    for (const path of batch) there[path] = now[path] ?? UNKNOWN
    sent += batch.length
    progress(sent)
  }
  // Only takes away what an earlier deploy put there.
  const { gone, kept } = leaving(before, now)
  await doubt(gone)
  await removeAll(gone, server.remove)
  await server.remember({ ...now, ...kept })
}
