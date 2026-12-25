import { createEffect, createSignal, For, onSettled, Show, untrack } from "solid-js"

import type { Engine } from "./engine"
import { barAt, barOf, BARS_PER_PHRASE, beats, lasts } from "./lead-in"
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

/** How tall each bar is, 0 to 1. */
function heights({ peaks }: Track, PX: number): number[] {
  const n = Math.floor(PX / STEP)
  return Array.from({ length: n }, (_, i) => {
    // Mostly the average, so the track keeps its outline, with some of the peak for texture.
    const from = Math.floor((i / n) * peaks.length)
    const part = peaks.slice(from, Math.max(from + 1, Math.floor(((i + 1) / n) * peaks.length)))
    return ((0.6 * part.reduce((a, b) => a + b, 0)) / part.length + 0.4 * Math.max(...part)) / 100
  })
}

/** How much taller a bar gets from a beat: a kick at the playhead, and a ring that runs outwards. */
const swell = (hit: number, away: number) =>
  hit *
  (0.4 * Math.exp(-((away / 45) ** 2)) + 0.45 * Math.exp(-(((away - (1 - hit) * 240) / 30) ** 2)))

/** How far a bar has grown, this long after the waveform appeared. It overshoots a little. */
const grown = (ms: number, away: number) => {
  const t = Math.min(1, Math.max(0, (ms - away * 0.8) / 420)) - 1
  return 1 + 2.4 * t ** 3 + 1.4 * t ** 2
}

/** Milliseconds to slide to another place in the track. */
const GLIDE = 350

/** Scrolls under a fixed playhead: orange is played, white is still to come. It moves to the beat. */
export function Waveform(props: {
  engine: Engine
  track: Track
  /** Which of the track's drops the next set leads to. */
  chosen: number
  seekable: boolean
  ref: (move: (sec: number) => void) => void
}) {
  let canvas!: HTMLCanvasElement, marks!: HTMLDivElement, box!: HTMLDivElement
  const [PX, setPX] = createSignal(620)
  let x0 = 0,
    start = 0,
    drag = 0,
    down = false,
    moved = false,
    heard = 0,
    gap = 0,
    left = 0,
    width = 390,
    bars: number[] = [],
    drawn = ""
  const born = calm() ? -Infinity : performance.now()
  const draw = (x: number) => {
    const g = canvas.getContext("2d")
    if (!g) return
    const age = performance.now() - born
    const hit = props.seekable && !calm() ? Math.max(...beats(props.track, heard)) ** 2 : 0
    // Nothing to do while it stands still.
    const now = `${x.toFixed(2)} ${hit.toFixed(3)} ${Math.min(age, 1200)} ${canvas.width} ${bars.length}`
    if (now === drawn) return
    drawn = now
    const half = width / 2,
      dpr = canvas.width / width
    g.setTransform(dpr, 0, 0, dpr, 0, 0)
    g.clearRect(0, 0, width, HEAD + UP + LOW)
    // Hottest where the music is right now.
    const heat = g.createLinearGradient(half - 170, 0, half, 0)
    heat.addColorStop(0, "#ff5500")
    heat.addColorStop(1, "#ffb020")
    const first = Math.max(0, Math.floor((x - half) / STEP)),
      last = Math.min(bars.length, Math.ceil((x + half) / STEP))
    for (let i = first; i < last; i++) {
      const edge = half - x + i * STEP,
        away = Math.abs(edge - half),
        played = edge < half
      const v = (bars[i] ?? 0) * grown(age, away) * (1 + swell(hit, away))
      const up = Math.min(UP - 1, Math.max(2, v * (UP - 1)))
      g.fillStyle = played ? heat : "#fff"
      g.fillRect(edge, HEAD + UP - 1 - up, 2, up)
      g.fillStyle = played ? "rgba(255,170,128,.8)" : "rgba(255,255,255,.5)"
      g.fillRect(edge, HEAD + UP, 2, Math.min(LOW, Math.max(1, v * LOW)))
    }
  }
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
    const half = width / 2
    start = sec
    const x =
      ((down ? sec - (drag / PX()) * props.track.duration : sec) / props.track.duration) * PX()
    marks.style.transform = `translate3d(${half - x}px,0,0)`
    draw(x)
  }
  props.ref((s) => {
    if (!down) follow(s)
  })
  onSettled(() => {
    const o = new ResizeObserver(() => {
      width = box.clientWidth || width
      const dpr = Math.min(2, devicePixelRatio || 1)
      canvas.width = width * dpr
      canvas.height = (HEAD + UP + LOW) * dpr
      setPX(Math.max(620, Math.round(width * 1.6)))
      untrack(() => place(start))
    })
    o.observe(box)
    return () => o.disconnect()
  })
  createEffect(
    () => [props.track, PX()] as const,
    ([t, px]) => {
      bars = heights(t, px)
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
      <canvas ref={canvas} class="absolute inset-0 size-full" />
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
                data-out="fade"
                class={`absolute top-0 flex h-[22px] animate-appear items-center ${mark.aimed ? "" : "opacity-60"}`}
                style={{ left: `${px(barAt(props.track, mark.bars[0]))}px`, width: `${wide()}px` }}
              >
                <Show when={wide() > (mark.drop ? 42 : 64)}>
                  <span
                    class={`flex h-full shrink-0 items-center px-1.5 text-xs font-bold whitespace-nowrap ${mark.drop && mark.aimed ? "bg-played text-black" : "bg-black text-white"}`}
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
      class={`bounce absolute inset-0 size-full origin-[50%_64%] ${props.enter ? "rise" : ""}`}
    />
  )
}
