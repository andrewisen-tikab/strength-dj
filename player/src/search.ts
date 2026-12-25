// Forgiving search. The Mac app has the same in `prep/src/search.rs`, checked by `shared/search.json`.

/** Without accents, in lower case. */
const plain = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase()
/** What was typed, word by word. Signs only count as nothing: AC/DC is acdc. */
const typed = (query: string) =>
  plain(query)
    .split(/\s+/)
    .map((word) => Array.from(word.replace(/[^\p{L}\p{N}]/gu, "")))
    .filter((word) => word.length > 0)

/** How many mistakes a word may have. Short ones would soon be like anything. */
const allowed = (length: number) => (length < 4 ? 0 : length < 8 ? 1 : 2)

/**
 * The fewest letters to add, drop, change or swap with the next one to make `word` into the start
 * of `text`. It is only the start because the rest may not have been typed yet.
 */
function mistakes(word: readonly string[], text: readonly string[]) {
  let before: number[] = []
  let last = Array.from({ length: text.length + 1 }, (_, i) => i)
  word.forEach((letter, i) => {
    const row = [i + 1]
    text.forEach((other, j) => {
      const swapped = letter === text[j - 1] && word[i - 1] === other
      row.push(
        Math.min(
          (last[j] ?? 0) + (letter === other ? 0 : 1),
          (last[j + 1] ?? 0) + 1,
          (row[j] ?? 0) + 1,
          swapped ? (before[j - 1] ?? 0) + 1 : Infinity,
        ),
      )
    })
    before = last
    last = row
  })
  return Math.min(...last)
}

/** How many mistakes there are in what was typed, or none at all if it is something else. */
function distance(words: readonly (readonly string[])[], text: string) {
  const parts = plain(text)
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean)
  // From the start of each word and on into the next ones, which may have been typed as one.
  const starts = parts.map((_, i) => Array.from(parts.slice(i).join("")))
  let sum = 0
  for (const word of words) {
    const whole = word.join("")
    if (parts.some((part) => part.includes(whole))) continue
    const most = allowed(word.length)
    const fewest = Math.min(
      ...starts.map((start) => mistakes(word, start.slice(0, word.length + most))),
    )
    if (fewest > most) return undefined
    sum += fewest
  }
  return sum
}

/** The items whose text is closest to what was typed. Those with a mistake only if none is right. */
export function search<T>(items: readonly T[], textOf: (item: T) => string, query: string): T[] {
  const words = typed(query)
  const found = items.flatMap((item) => {
    const far = distance(words, textOf(item))
    return far === undefined ? [] : [{ item, far }]
  })
  const closest = Math.min(...found.map(({ far }) => far))
  return found.filter(({ far }) => far === closest).map(({ item }) => item)
}
