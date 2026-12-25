// Motion that CSS can't time by itself, because it depends on where things were.
const reduced = matchMedia("(prefers-reduced-motion: reduce)")
/** Whether the user asked their device for less movement. */
export const calm = () => reduced.matches

const OUT = "cubic-bezier(.16, 1, .3, 1)"

/** Lets a page or list slide in from this far away, in pixels. */
export function arrive(element: HTMLElement, x: number, y: number) {
  const from = calm() ? { opacity: 0 } : { opacity: 0, transform: `translate(${x}px, ${y}px)` }
  element.animate([from, { opacity: 1, transform: "none" }], { duration: 320, easing: OUT })
}

/** Moves an element from where another one was, so that the two read as the same thing. */
export function fly(element: HTMLElement, from: DOMRect) {
  if (calm() || from.width === 0) return
  const to = element.getBoundingClientRect()
  const transform = `translate(${from.left - to.left}px, ${from.top - to.top}px) scale(${from.width / to.width})`
  element.animate(
    [
      { transform, transformOrigin: "0 0" },
      { transform: "none", transformOrigin: "0 0" },
    ],
    { duration: 420, easing: OUT },
  )
}

/** Runs a change that reorders `list`, then slides its rows from where they were. */
export function reorder(list: HTMLElement, change: () => void) {
  const rows = [...list.children]
  const before = new Map(rows.map((row) => [row, row.getBoundingClientRect().top]))
  change()
  if (calm()) return
  for (const row of rows) {
    const from = before.get(row) ?? 0
    const by = from - row.getBoundingClientRect().top
    if (by === 0) continue
    // Solid while it moves, so that rows pass over each other instead of showing through.
    const backgroundColor = "#121212"
    const path = [
      { transform: `translateY(${by}px)`, backgroundColor },
      { transform: "none", backgroundColor },
    ]
    row.animate(path, {
      duration: 350,
      easing: OUT,
    })
  }
}
