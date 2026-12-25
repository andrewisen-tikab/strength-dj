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
