// Motion that CSS can't do by itself: it depends on where things were, or on things that are gone.
const reduced = matchMedia("(prefers-reduced-motion: reduce)")
/** Whether the user asked their device for less movement. */
export const calm = () => reduced.matches

const OUT = "cubic-bezier(.16, 1, .3, 1)"

/** Which side the next track comes from: 1 is the right, -1 the left, 0 neither. */
let way = 0
export const face = (side: number) => {
  way = side
}

/** How something leaves. The page names one in `data-out`. */
const EXITS = {
  fade: () => [{}, 160],
  pop: () => [{ transform: "scale(.7)" }, 160],
  /** For words that other words take the place of. */
  swap: () => [{ transform: "translateY(-.7em)" }, 160],
  /** The same for a track's name, which leaves to the side. */
  title: () => [{ transform: way ? `translateX(${way * -48}px)` : "translateY(-.7em)" }, 220],
  /** Pushed out by the next cover, or left under it until that has faded in. */
  cover: () => [
    way
      ? { transform: `translateX(${way * -100}%)`, opacity: 1 }
      : { transform: "scale(1.04)", opacity: 1 },
    550,
  ],
  /** Bars sink into their centre line. */
  sink: () => [{ transform: "scaleY(0)", transformOrigin: "50% 70%" }, 200],
  /** Hit from above by the next number. */
  knock: () => [{ transform: "translateY(38%) scale(.55)" }, 200],
  /** Falls out of the picture together with the orange. */
  fall: () => [{ transform: "translateY(45%)" }, 320],
} satisfies Record<string, () => [Keyframe, number]>
const isExit = (name: string | undefined): name is keyof typeof EXITS =>
  name !== undefined && name in EXITS

/** Turns an element into a picture of itself that nobody can reach and that goes away. */
function dismiss(ghost: HTMLElement, to: Keyframe, duration: number) {
  ghost.dataset.ghost = ""
  ghost.inert = true
  ghost.setAttribute("aria-hidden", "true")
  ghost.classList.add("still")
  ghost.style.pointerEvents = "none"
  const end = calm() ? { opacity: 0 } : { opacity: 0, ...to }
  const going = ghost.animate([{}, end], { duration, easing: OUT, fill: "forwards" })
  going.addEventListener("finish", () => ghost.remove())
  going.addEventListener("cancel", () => ghost.remove())
}

/** Takes an element out of the layout without moving it. */
function lift(element: HTMLElement) {
  if (getComputedStyle(element).position === "absolute") return
  const { offsetLeft, offsetTop, offsetWidth, offsetHeight } = element
  Object.assign(element.style, {
    position: "absolute",
    margin: "0",
    left: `${offsetLeft}px`,
    top: `${offsetTop}px`,
    // Offsets are rounded, and a hair too narrow would wrap the words.
    width: `${offsetWidth + 1}px`,
    height: `${offsetHeight}px`,
  })
}

function leave(records: MutationRecord[]) {
  for (const { target, removedNodes, nextSibling } of records) {
    if (!target.isConnected) continue
    for (const node of removedNodes) {
      if (!(node instanceof HTMLElement) || node.isConnected || "ghost" in node.dataset) continue
      const name = node.dataset.out
      if (!isExit(name)) continue
      const [to, duration] = EXITS[name]()
      // Back to where it was, before the screen is drawn again. Covers go under the next one.
      const before = name === "cover" ? target.firstChild : nextSibling
      target.insertBefore(node, before?.parentNode === target ? before : null)
      lift(node)
      dismiss(node, to, duration)
    }
  }
}
const watcher = new MutationObserver(leave)

/** Lets everything in `root` that has a `data-out` leave with motion instead of vanishing. */
export function watchExits(root: HTMLElement) {
  watcher.observe(root, { childList: true, subtree: true })
  return () => watcher.disconnect()
}

/** Lets a page or list slide in from this far away, in pixels. */
export function arrive(element: HTMLElement, x: number, y: number) {
  const from = calm() ? { opacity: 0 } : { opacity: 0, transform: `translate(${x}px, ${y}px)` }
  element.animate([from, { opacity: 1, transform: "none" }], { duration: 380, easing: OUT })
}

/** Lays an element exactly over the page. */
function cover(element: HTMLElement, page: HTMLElement) {
  Object.assign(element.style, {
    position: "absolute",
    left: `${page.offsetLeft}px`,
    top: `${page.offsetTop}px`,
    width: `${page.offsetWidth}px`,
    height: `${page.offsetHeight}px`,
  })
}

/** A picture of what a page shows now, over the page itself. */
function pictureOf(page: HTMLElement): HTMLElement | undefined {
  const old = page.cloneNode(true)
  if (!(old instanceof HTMLElement)) return undefined
  page.after(old)
  cover(old, page)
  old.scrollTop = page.scrollTop
  old.dataset.top = String(page.scrollTop)
  return old
}

/** Runs a change that replaces what `page` shows. A picture of the old page moves off by this far. */
export function turn(page: HTMLElement, change: () => void, x: number, y: number) {
  const old = pictureOf(page)
  if (old) dismiss(old, { transform: `translate(${x}px, ${y}px)` }, 220)
  change()
  // The picture has all of it, so nothing leaves on its own.
  watcher.takeRecords()
}

/**
 * Runs a change that goes into something small on the page, or back out to it. The page grows out
 * of that thing in a circle, or shrinks back into it, with a rim of orange. `find` is asked for the
 * thing while the page that has it is showing.
 */
export function iris(
  page: HTMLElement,
  change: () => void,
  find: () => HTMLElement | null,
  into: boolean,
) {
  const spot = () => {
    const at = find()?.getBoundingClientRect(),
      box = page.getBoundingClientRect()
    const x = at ? at.left + at.width / 2 - box.left : box.width / 2,
      y = at ? at.top + at.height / 2 - box.top : box.height / 2
    const far = Math.hypot(Math.max(x, box.width - x), Math.max(y, box.height - y))
    return [`circle(0px at ${x}px ${y}px)`, `circle(${far}px at ${x}px ${y}px)`] as const
  }
  if (calm()) {
    turn(page, change, 0, 0)
    return
  }
  const before = into ? spot() : undefined
  const old = pictureOf(page)
  change()
  watcher.takeRecords()
  if (!old) return
  const [small, large] = before ?? spot()
  const rim = document.createElement("div")
  rim.style.background = "var(--color-played)"
  cover(rim, page)
  // From the back: the old page, orange and the new page. The other way around when leaving.
  if (into) page.before(old, rim)
  else old.before(rim)
  // Moving it in the page has scrolled it back to the top.
  if (into) old.scrollTop = Number(old.dataset.top)
  for (const [layer, duration] of [
    [into ? page : old, into ? 560 : 420],
    [rim, into ? 440 : 560],
  ] as const) {
    if (layer !== page) {
      layer.dataset.ghost = ""
      layer.inert = true
      layer.setAttribute("aria-hidden", "true")
      layer.classList.add("still")
    }
    const path = into ? [small, large] : [large, small]
    const going = layer.animate(
      path.map((clipPath) => ({ clipPath })),
      {
        duration,
        easing: into ? "cubic-bezier(.3, .1, .2, 1)" : "cubic-bezier(.5, 0, .2, 1)",
        fill: layer === page ? "none" : "forwards",
      },
    )
    going.addEventListener("finish", () => {
      if (layer !== page) layer.remove()
      if (into && layer === page) old.remove()
    })
  }
  if (into) {
    old.inert = true
    old.dataset.ghost = ""
    old.classList.add("still")
  } else
    // It has swallowed a whole page.
    find()?.animate([{ scale: 1 }, { scale: 0.86 }, { scale: 1.1 }, { scale: 1 }], {
      duration: 420,
      delay: 300,
      easing: "ease-out",
    })
}

/**
 * Runs a change to what is in `list` or its order. Rows that stay slide from where they were, new
 * ones come in, and the others fade. `along` moves with the rows.
 */
export function reorder(list: HTMLElement, change: () => void, along: HTMLElement[] = []) {
  const all = () =>
    [...list.children, ...along].filter(
      (row): row is HTMLElement => row instanceof HTMLElement && !("ghost" in row.dataset),
    )
  const before = new Map(all().map((row) => [row, row.getBoundingClientRect()]))
  change()
  const now = all()
  const box = list.getBoundingClientRect()
  for (const [row, from] of before) {
    if (row.isConnected) continue
    list.append(row)
    Object.assign(row.style, {
      position: "absolute",
      left: "0",
      top: `${from.top - box.top}px`,
      height: `${from.height}px`,
    })
    dismiss(row, {}, 140)
  }
  for (const row of now) {
    const from = before.get(row)
    if (!from) {
      arrive(row, 0, 14)
      continue
    }
    const by = from.top - row.getBoundingClientRect().top
    if (by === 0 || calm()) continue
    // Solid while it moves, so that rows pass over each other instead of showing through.
    const backgroundColor = "#121212"
    const path = [
      { transform: `translateY(${by}px)`, backgroundColor },
      { transform: "none", backgroundColor },
    ]
    row.animate(path, { duration: 380, easing: OUT })
  }
}
