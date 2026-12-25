export type Axis = "x" | "y"
/** What a swipe moves. It is told how far the finger has gone, in pixels. */
export type Swipe = {
  move: (by: number) => void
  /** Lets go. `reach` is how far it would have carried on, going by its speed. */
  end: (reach: number) => void
}
export type Sample = { by: number; at: number }

/** Pixels before a touch is a swipe and not a tap. */
const SLACK = 10
/** Only the last of the movement counts as its speed, in milliseconds. */
const RECENT = 90
/** How long a flick carries on for. */
const CARRY = 180

/** Where a finger that lets go now was heading. */
export function reachOf(samples: readonly Sample[], now: number) {
  const last = samples.at(-1)
  if (!last) return 0
  // From just before then, or a finger that is told of seldom would seem to stand still.
  const first = samples.findLast(({ at }) => now - at >= RECENT) ?? samples[0]
  // Held still before letting go.
  if (!first || last.at === first.at) return last.by
  return last.by + ((last.by - first.by) / (now - first.at)) * CARRY
}

const ENDS = ["pointerup", "pointercancel", "lostpointercapture"] as const
/** A mouse would pick up a picture as a file. */
const stay = (e: DragEvent) => e.preventDefault()

/**
 * Follows swipes that start in an element. `begin` is asked once the direction is clear, and answers
 * with what to move, or nothing to leave the touch alone. The element needs a `touch-action` that
 * keeps the browser from scrolling that way.
 */
export function onSwipe(
  element: HTMLElement,
  begin: (axis: Axis, sign: number, from: Element) => Swipe | undefined,
) {
  let start: { id: number; x: number; y: number; at: number; from: Element } | undefined
  let going: { axis: Axis; swipe: Swipe; samples: Sample[] } | undefined
  let swiped = false

  const forget = () => {
    start = undefined
    removeEventListener("pointermove", move)
    for (const name of ENDS) removeEventListener(name, finish)
  }
  const down = (e: PointerEvent) => {
    if (!e.isPrimary || e.button !== 0 || !(e.target instanceof Element)) return
    // One whose end never came must not be left hanging.
    going?.swipe.end(0)
    going = undefined
    swiped = false
    start = { id: e.pointerId, x: e.clientX, y: e.clientY, at: e.timeStamp, from: e.target }
    // A quick mouse is out of a small element before it counts as a swipe.
    addEventListener("pointermove", move)
    for (const name of ENDS) addEventListener(name, finish)
  }
  const move = (e: PointerEvent) => {
    if (e.pointerId !== start?.id) return
    const x = e.clientX - start.x
    const y = e.clientY - start.y
    if (!going) {
      if (Math.hypot(x, y) < SLACK) return
      const axis = Math.abs(x) > Math.abs(y) ? "x" : "y"
      const swipe = begin(axis, Math.sign(axis === "x" ? x : y), start.from)
      if (!swipe) {
        forget()
        return
      }
      going = { axis, swipe, samples: [{ by: 0, at: start.at }] }
      swiped = true
      // Whatever was touched has to let go of it.
      start.from.dispatchEvent(new PointerEvent("pointercancel", { bubbles: true }))
      element.setPointerCapture(e.pointerId)
    }
    const by = going.axis === "x" ? x : y
    going.samples.push({ by, at: e.timeStamp })
    if (going.samples.length > 20) going.samples.shift()
    going.swipe.move(by)
  }
  const finish = (e: PointerEvent) => {
    // Not the ones sent above.
    if (!e.isTrusted || e.pointerId !== start?.id) return
    // What was touched first loses the finger to this element, which is not the end of it.
    if (e.type === "lostpointercapture" && e.target !== element) return
    // A flick can be over before its last movement, or any, was told.
    if (e.type === "pointerup") move(e)
    const last = going
    going = undefined
    forget()
    // Its click follows at once, if there is one. Later ones are meant.
    setTimeout(() => {
      swiped = false
    }, 100)
    last?.swipe.end(e.type === "pointerup" ? reachOf(last.samples, e.timeStamp) : 0)
  }
  /** The end of a swipe over a button is not a tap on it. */
  const click = (e: MouseEvent) => {
    if (!swiped) return
    swiped = false
    e.stopPropagation()
    e.preventDefault()
  }
  element.addEventListener("pointerdown", down)
  element.addEventListener("click", click, true)
  element.addEventListener("dragstart", stay)
}
