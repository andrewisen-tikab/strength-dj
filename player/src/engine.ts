// Plays a track as rest loop -> build-up -> drop section (looped), joining only on phrase lines.
import { phraseSec, planLeadIn } from "./lead-in"
import type { Part, Track } from "./schema"

export type Mode = "rest" | "free" | "lead" | "drop" | "paused"
type Voice = {
  src: AudioBufferSourceNode
  gain: GainNode
  at: number
  off: number
  loop: Part | undefined
}

const LEVEL = 0.85
/** Seconds to fade from one track to the next. */
const CROSSFADE = 4
const SHORT = 0.05
const CLICK = 0.012

export class Engine {
  mode: Mode = "rest"
  joinAt = 0
  dropAt = 0
  dropFrom = 0
  private ctx: AudioContext | undefined
  private audio: AudioBuffer | undefined
  private a: Voice | undefined
  private b: Voice | undefined
  private timer = 0

  constructor(
    public track: Track,
    private changed: () => void,
  ) {}

  get now() {
    return this.ctx?.currentTime ?? 0
  }

  /** Call this directly from a tap: Safari only starts audio from one. */
  unlock() {
    this.ctx ??= new AudioContext({ latencyHint: "interactive" })
    void this.ctx.resume()
    return this.ctx
  }

  private sec(phrases: number) {
    return phrases * phraseSec(this.track)
  }

  private voice(at: number, off: number, loop?: Part, fade = CLICK): Voice | undefined {
    if (!this.audio) return undefined
    const ctx = this.unlock()
    const src = ctx.createBufferSource()
    const gain = ctx.createGain()
    src.buffer = this.audio
    if (loop) {
      src.loop = true
      src.loopStart = this.sec(loop[0])
      src.loopEnd = this.sec(loop[1])
    }
    src.connect(gain).connect(ctx.destination)
    const start = Math.max(at, ctx.currentTime)
    gain.gain.setValueAtTime(0, start)
    gain.gain.linearRampToValueAtTime(LEVEL, start + fade)
    src.start(start, off + (start - at))
    return { src, gain, at, off, loop }
  }

  private end(v: Voice | undefined, at: number, fade = CLICK) {
    if (!v) return
    const g = v.gain.gain
    const from = Math.max(at, this.now)
    g.cancelScheduledValues(from)
    g.setValueAtTime(LEVEL, from)
    g.linearRampToValueAtTime(0, from + fade)
    v.src.stop(from + fade + 0.02)
  }

  /** Silences the build-up if it has been scheduled but not heard yet. */
  private dropUnheard() {
    if (this.b && this.b.at > this.now) {
      this.b.src.stop()
      this.b = undefined
    }
  }

  private where(v: Voice, at: number) {
    const p = v.off + Math.max(0, at - v.at)
    if (!v.loop) return p
    const from = this.sec(v.loop[0])
    const to = this.sec(v.loop[1])
    return p >= to ? from + ((p - to) % (to - from)) : p
  }

  /** Position in the track, in seconds, as heard now. */
  pos(at = this.now) {
    if (this.b && at >= this.b.at) return this.where(this.b, at)
    if (this.a) return this.where(this.a, at)
    return this.sec(this.track.rest[0])
  }

  private rest(at: number, fade: number) {
    clearTimeout(this.timer)
    this.end(this.a, at, fade)
    this.end(this.b, at, fade)
    this.b = undefined
    this.a = this.voice(at, this.sec(this.track.rest[0]), this.track.rest, fade)
    this.mode = "rest"
    this.changed()
  }

  play(track: Track, audio: AudioBuffer) {
    this.unlock()
    const fresh = !this.a
    const at = this.now + 0.06
    this.dropUnheard()
    this.end(this.a, at, CROSSFADE)
    this.end(this.b, at, CROSSFADE)
    this.a = this.b = undefined
    this.track = track
    this.audio = audio
    this.rest(at, fresh ? SHORT : CROSSFADE)
  }

  plan(target: number) {
    return planLeadIn(this.track, this.a ? this.pos() : 0, target)
  }

  lead(target: number) {
    if (!this.a || (this.mode !== "rest" && this.mode !== "free")) return
    const plan = this.plan(target)
    this.dropFrom = this.now
    this.joinAt = this.now + plan.join
    this.dropAt = this.now + plan.drop
    if (this.mode === "free") this.a.src.loop = false
    this.end(this.a, this.joinAt)
    const from = this.sec(this.track.build[0] + plan.skip)
    this.b = this.voice(this.joinAt, from, this.track.drop)
    this.mode = "lead"
    clearTimeout(this.timer)
    this.timer = window.setTimeout(
      () => {
        this.mode = "drop"
        this.changed()
      },
      (this.dropAt - this.now) * 1000,
    )
    this.changed()
  }

  private nextBar() {
    const bar = phraseSec(this.track) / 4
    return this.now + bar - (this.pos() % bar)
  }

  cancel() {
    if (this.mode !== "lead") return
    if (!this.a || this.now >= this.joinAt - SHORT) {
      this.rest(this.nextBar(), SHORT)
      return
    }
    // The build-up has not started, so carry on from here as if nothing happened.
    const off = this.pos()
    const at = this.now + 0.02
    const resting = off < this.sec(this.track.rest[1])
    clearTimeout(this.timer)
    this.dropUnheard()
    this.end(this.a, at)
    this.a = this.voice(at, off + 0.02, resting ? this.track.rest : undefined)
    this.mode = resting ? "rest" : "free"
    this.changed()
  }

  startRest() {
    if (this.mode === "drop") this.back()
  }

  back() {
    this.rest(this.nextBar(), SHORT)
  }

  seek(sec: number) {
    if (this.mode !== "rest" && this.mode !== "free") return
    const at = this.now + 0.02
    const { rest, phrases } = this.track
    const resting = sec >= this.sec(rest[0]) && sec < this.sec(rest[1])
    this.end(this.a, at)
    this.a = this.voice(at, sec, resting ? rest : [0, phrases])
    this.mode = resting ? "rest" : "free"
    this.changed()
  }

  pause() {
    clearTimeout(this.timer)
    this.end(this.a, this.now, 0.08)
    this.end(this.b, this.now, 0.08)
    this.a = this.b = undefined
    this.mode = "paused"
    this.changed()
  }

  resume() {
    this.rest(this.now + 0.06, SHORT)
  }
}
