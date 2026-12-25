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
