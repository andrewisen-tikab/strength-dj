// An app on the home screen has no reload button, and a phone can keep it open for days.
import { type Library, readLibrary } from "./schema"

const fresh = async (url: string) => {
  const response = await fetch(url, { cache: "no-cache" })
  if (!response.ok) throw new Error(`${url} answered ${response.status}`)
  return response
}

/**
 * Whether a page is another version of the Player than the one that runs `script`. Any other page,
 * such as the sign-in of a gym's Wi-Fi, is not.
 */
export const isOther = (page: string, script: string) =>
  /src="[^"]*assets\/index-[^"]+\.js"/.test(page) && !page.includes(script)

/** Whether a newer Player or other tracks have been put up since this page was opened. */
export async function outdated(library: Library): Promise<boolean> {
  const script = document.querySelector<HTMLScriptElement>('script[src*="assets/index-"]')
  const name = script?.src.split("/").at(-1)
  // Only a built Player has one.
  if (!name) return false
  try {
    const [page, tracks] = await Promise.all([fresh("./"), fresh("./library.json")])
    if (isOther(await page.text(), name)) return true
    const body: unknown = await tracks.json()
    return JSON.stringify(readLibrary(body)) !== JSON.stringify(library)
  } catch {
    // No signal. What is here still works, so look again next time.
    return false
  }
}
