import { createEffect, createSignal, For, onSettled, Show, untrack } from "solid-js"

import type { Engine } from "./engine"
import { barAt, barOf, BARS_PER_PHRASE, lasts } from "./lead-in"
import { calm } from "./motion"
import type { Drop, Track } from "./schema"

const STEP = 3,
  UP = 66,
  LOW = 40,
  HEAD = 28
const level = (t: Track, sec: number) => {
  const p = t.peaks
  return (
    ((p[Math.min(p.length - 1, Math.max(0, Math.floor((sec / t.duration) * p.length)))] ?? 0) /
      100) **
    0.85
  )
}
const PARTS = [
  ["rest", "Rest loop"],
  ["build", "Build-up"],
  ["section", "Drop"],
] as const
type Mark = { name: string; bars: Drop["rest"]; drop: boolean; aimed: boolean }
const whole = (name: string, bars: Drop["rest"] | undefined): Mark[] =>
  bars ? [{ name, bars, drop: false, aimed: false }] : []
/** The parts of the drop being aimed for, and where the track's other drops are. */
function marksFor({ drops, intro, outro }: Track, chosen: number): Mark[] {
  const aim = drops[chosen] ?? drops[0]
  const named = (i: number) => (drops.length > 1 ? `Drop ${i + 1}` : "Drop")
  return [
    ...whole("Intro", intro),
    ...whole("Outro", outro),
    ...drops.flatMap((d, i) =>
      d === aim ? [] : [{ name: named(i), bars: d.section, drop: true, aimed: false }],
    ),
    ...PARTS.map(([k, name]) => ({
      name: k === "section" ? named(drops.indexOf(aim)) : name,
      bars: aim[k],
      drop: k === "section",
      aimed: true,
    })),
  ]
}

function paint(canvas: HTMLCanvasElement, t: Track, PX: number, upper: string, lower: string) {
  const dpr = Math.min(2, devicePixelRatio || 1),
    g = canvas.getContext("2d"),
    p = t.peaks,
    n = Math.floor(PX / STEP)
  if (!g) return
  canvas.width = PX * dpr
  canvas.height = (UP + LOW) * dpr
  g.scale(dpr, dpr)
  for (let i = 0; i < n; i++) {
    // Mostly the average, so the track keeps its outline, with some of the peak for texture.
    const part = p.slice(
      Math.floor((i / n) * p.length),
      Math.max(Math.floor((i / n) * p.length) + 1, Math.floor(((i + 1) / n) * p.length)),
    )
    const v =
      ((0.6 * part.reduce((a, b) => a + b, 0)) / part.length + 0.4 * Math.max(...part)) / 100
    g.fillStyle = upper
    const y = Math.max(2, v * (UP - 1))
    g.fillRect(i * STEP, UP - 1 - y, 2, y)
    g.fillStyle = lower
    g.fillRect(i * STEP, UP, 2, Math.max(1, v * LOW))
  }
}

/** Milliseconds to slide to another place in the track. */
const GLIDE = 350

/** Scrolls under a fixed playhead: orange is played, white is still to come. */
export function Waveform(props: {
  engine: Engine
  track: Track
  /** Which of the track's drops the next set leads to. */
  chosen: number
  seekable: boolean
  /** Whether the bars grow as they appear. */
  enter: boolean
  ref: (move: (sec: number) => void) => void
}) {
  let past!: HTMLCanvasElement,
    ahead!: HTMLCanvasElement,
    marks!: HTMLDivElement,
    box!: HTMLDivElement
  const [PX, setPX] = createSignal(620)
  let x0 = 0,
    start = 0,
    drag = 0,
    down = false,
    moved = false,
    heard = 0,
    gap = 0,
    left = 0
  /** Follows the music. Jumps, and the loop starting over, slide instead of cutting. */
  const follow = (sec: number) => {
    const now = performance.now()
    if (Math.abs(sec - heard) > 0.5) {
      gap = calm() ? 0 : start - sec
      left = now
    }
    heard = sec
    place(sec + gap * Math.max(0, 1 - (now - left) / GLIDE) ** 4)
  }
  const place = (sec: number) => {
    const half = (box?.clientWidth ?? 390) / 2
    start = sec
    const x =
      ((down ? sec - (drag / PX()) * props.track.duration : sec) / props.track.duration) * PX()
    past.style.transform = marks.style.transform = `translate3d(${half - x}px,0,0)`
    ahead.style.transform = `translate3d(${-x}px,0,0)`
  }
  props.ref((s) => {
    if (!down) follow(s)
  })
  onSettled(() => {
    const o = new ResizeObserver(() => setPX(Math.max(620, Math.round(box.clientWidth * 1.6))))
    o.observe(box)
    return () => o.disconnect()
  })
  createEffect(
    () => [props.track, PX()] as const,
    ([t, px]) => {
      paint(past, t, px, "#ff5500", "rgba(255,170,128,.8)")
      paint(ahead, t, px, "#fff", "rgba(255,255,255,.5)")
      gap = 0
      untrack(() => place((heard = props.engine.pos())))
    },
  )
  const finish = (e: PointerEvent) => {
    if (!down) return
    down = false
    const r = box.getBoundingClientRect(),
      px = moved ? -drag : e.clientX - r.left - r.width / 2
    const to = Math.min(
      barAt(props.track, barOf(props.track, props.track.duration) - BARS_PER_PHRASE),
      Math.max(0, start + (px / PX()) * props.track.duration),
    )
    // Slide on from where the finger left it.
    if (moved) start -= (drag / PX()) * props.track.duration
    drag = 0
    props.engine.seek(to)
  }
  const size = () => ({ width: `${PX()}px`, height: `${UP + LOW}px`, top: `${HEAD}px` })
  return (
    <div
      ref={box}
      class="relative w-full touch-none overflow-hidden outline-none focus-visible:outline-2 focus-visible:outline-white"
      style={{ height: `${HEAD + UP + LOW}px` }}
      role={props.seekable ? "slider" : "img"}
      tabindex={props.seekable ? 0 : undefined}
      aria-label={props.seekable ? "Position in track. Drag or tap to jump" : "Waveform"}
      aria-valuemin="0"
      aria-valuemax={Math.round(props.track.duration)}
      aria-valuenow={Math.round(start)}
      onKeyDown={(e) => {
        const d = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0
        if (d && props.seekable) {
          e.preventDefault()
          const bar = barOf(props.track, props.engine.pos()) + d * BARS_PER_PHRASE
          props.engine.seek(Math.max(0, barAt(props.track, bar)))
        }
      }}
      onPointerDown={(e) => {
        if (!props.seekable) return
        down = true
        moved = false
        drag = 0
        x0 = e.clientX
        box.setPointerCapture(e.pointerId)
      }}
      onPointerMove={(e) => {
        if (!down) return
        drag = e.clientX - x0
        if (Math.abs(drag) > 4) moved = true
        if (moved) place(start)
      }}
      onPointerUp={finish}
      onPointerCancel={() => {
        down = false
        drag = 0
      }}
    >
      <div
        class={`absolute inset-y-0 left-0 w-1/2 origin-[50%_70%] overflow-hidden ${props.enter ? "rise" : ""}`}
      >
        <canvas
          ref={past}
          class="absolute left-0 max-w-none will-change-transform"
          style={size()}
        />
      </div>
      <div
        class={`absolute inset-y-0 left-1/2 w-1/2 origin-[50%_70%] overflow-hidden ${props.enter ? "rise" : ""}`}
      >
        <canvas
          ref={ahead}
          class="absolute left-0 max-w-none will-change-transform"
          style={size()}
        />
      </div>
      <div
        ref={marks}
        class="absolute top-0 left-0 h-[22px] will-change-transform"
        style={{ width: `${PX()}px` }}
      >
        <For each={marksFor(props.track, props.chosen)}>
          {(mark) => {
            const px = (sec: number) => (sec / props.track.duration) * PX()
            const wide = () => px(lasts(props.track, mark.bars)) - 3
            return (
              <span
                class={`absolute top-0 flex h-[22px] items-center ${mark.aimed ? "" : "opacity-60"}`}
                style={{ left: `${px(barAt(props.track, mark.bars[0]))}px`, width: `${wide()}px` }}
              >
                <Show when={wide() > (mark.drop ? 42 : 64)}>
                  <span
                    class={`flex h-full shrink-0 items-center px-1.5 text-xs font-bold whitespace-nowrap ${mark.drop && mark.aimed ? "bg-white text-black" : "bg-black text-white"}`}
                  >
                    {mark.name}
                  </span>
                </Show>
                <span class="h-0.5 flex-1 bg-white" />
              </span>
            )
          }}
        </For>
      </div>
    </div>
  )
}

/** The bars about to be heard, from one moment to another, at the full width of the card. */
export function Ahead(props: {
  engine: Engine
  from: number
  to: number
  ink: string
  soft: string
  /** Whether the bars grow as they appear. */
  enter: boolean
}) {
  let canvas!: HTMLCanvasElement
  const draw = () => {
    const w = canvas.clientWidth,
      h = canvas.clientHeight
    if (!w || !h) return
    const dpr = Math.min(2, devicePixelRatio || 1),
      g = canvas.getContext("2d"),
      step = w > 600 ? 7 : 5,
      n = Math.floor(w / step),
      up = Math.round(h * 0.64)
    if (!g) return
    canvas.width = w * dpr
    canvas.height = h * dpr
    g.scale(dpr, dpr)
    for (let i = 0; i < n; i++) {
      const a = props.from + ((props.to - props.from) * i) / n,
        b = (props.to - props.from) / n
      const v =
        Math.max(
          ...[0.1, 0.35, 0.6, 0.85].map((k) =>
            level(props.engine.track, props.engine.pos(a + b * k)),
          ),
        ) ** 1.6
      g.fillStyle = props.ink
      g.fillRect(i * step, up - 1 - Math.max(3, v * up), step - 2, Math.max(3, v * up))
      g.fillStyle = props.soft
      g.fillRect(i * step, up, step - 2, Math.max(2, v * (h - up)))
    }
  }
  createEffect(
    () => [props.from, props.to, props.ink] as const,
    () => untrack(draw),
  )
  onSettled(() => {
    const o = new ResizeObserver(() => untrack(draw))
    o.observe(canvas)
    return () => o.disconnect()
  })
  return (
    <canvas
      ref={canvas}
      aria-hidden="true"
      class={`absolute inset-0 size-full origin-[50%_64%] ${props.enter ? "rise" : ""}`}
    />
  )
}
