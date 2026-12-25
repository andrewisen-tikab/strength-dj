// Plays a track as rest loop -> build-up -> drop section (looped), joining only on phrase lines.
import { measure, type Spectrum } from "./bands"
import { barAt, type Bars, entry, planLeadIn, untilBar } from "./lead-in"
import { cutLoop } from "./loop"
import type { Drop, Track } from "./schema"

export type Mode = "rest" | "free" | "lead" | "drop" | "paused"
/** Seconds in the track. */
type Span = readonly [from: number, to: number]
type Voice = {
  src: AudioBufferSourceNode
  gain: GainNode
  at: number
  off: number
  loop: Span | undefined
  /** When it starts to be heard, and how long it takes to reach its full volume. */
  from: number
  fade: number
  /** The fade out, from the volume it had by then. */
  ending?: { at: number; fade: number; level: number }
}

const LEVEL = 0.85
const SHORT = 0.05
const CLICK = 0.012
/** Moments closer than this are the same one, after rounding. */
const HAIR = 1e-4

/** How loud a voice is at a moment. */
function levelOf(v: Voice, at: number) {
  const up = LEVEL * Math.min(1, Math.max(0, (at - v.from) / v.fade))
  if (!v.ending || at < v.ending.at) return up
  return v.ending.level * Math.max(0, 1 - (at - v.ending.at) / v.ending.fade)
}

/** Asks Safari to keep playing when the phone is locked, and with the silent switch on. */
function playInBackground() {
  if (!("audioSession" in navigator)) return
  const session: unknown = navigator.audioSession
  if (typeof session === "object" && session !== null) Reflect.set(session, "type", "playback")
}

export class Engine {
  mode: Mode = "rest"
  /** Which of the track's drops the next set leads to, or the current one is on. */
  chosen = 0
  joinAt = 0
  dropAt = 0
  dropFrom = 0
  /** The bands of the drop section, once they have been measured. */
  spectrum: Spectrum | undefined
  private ctx: AudioContext | undefined
  private audio: AudioBuffer | undefined
  /** What is heard and what comes after it. Each voice takes over from the one before, at its `at`. */
  private line: Voice[] = []
  /** The last rest loop that was planned, which may still wait for a bar line. */
  private resting: Voice | undefined
  /** Everything that sounds or is going to, also what is fading out after a newer track took over. */
  private readonly voices = new Set<Voice>()
  private timer = 0
  private measuring = 0
  private interrupted = false

  constructor(
    public track: Track,
    private changed: () => void,
    /** Goes on after the phone has stopped the audio. */
    private goOn: () => void = () => this.resume(),
  ) {}

  get now() {
    return this.ctx?.currentTime ?? 0
  }

  /** Seconds before what is playing now reaches the ears, which is a lot over Bluetooth. */
  get delay() {
    return this.ctx && "outputLatency" in this.ctx ? this.ctx.outputLatency : 0
  }

  /** Call this directly from a tap: Safari only starts audio from one. */
  unlock() {
    if (!this.ctx) {
      playInBackground()
      const ctx = new AudioContext({ latencyHint: "interactive" })
      ctx.addEventListener("statechange", () => this.stateChanged(ctx.state === "running"))
      document.addEventListener("visibilitychange", () => {
        // A track that came during a call is not paused, but may not be heard either.
        if (!document.hidden && (this.interrupted || this.mode !== "paused")) void ctx.resume()
      })
      this.ctx = ctx
    }
    void this.ctx.resume()
    return this.ctx
  }

  /** A phone call or another app can stop the audio. Afterwards, pick up in the rest loop. */
  private stateChanged(running: boolean) {
    if (running && this.interrupted) {
      this.interrupted = false
      this.goOn()
    } else if (!running && this.line.length > 0) {
      this.pause()
      this.interrupted = true
    }
  }

  /** Whether anything plays. */
  get sounding() {
    return this.line.length > 0
  }

  get drop(): Drop {
    return this.track.drops[this.chosen] ?? this.track.drops[0]
  }

  private span([from, to]: Bars): Span {
    return [barAt(this.track, from), barAt(this.track, to)]
  }

  /** The fade in that is under way at a moment, or that a new track was just about to begin. */
  private rising(at: number, short: number) {
    const v = this.line.findLast((voice) => voice.at < at) ?? this.line[0]
    if (!v) return undefined
    const from = Math.min(v.from, at)
    return from + v.fade > at + short ? { from, fade: v.fade } : undefined
  }

  private voice(at: number, off: number, loop?: Span, short = CLICK): Voice | undefined {
    if (!this.audio) return undefined
    const ctx = this.unlock()
    const src = ctx.createBufferSource()
    const gain = ctx.createGain()
    // Where the voice's own audio starts in the track.
    let origin = 0
    let buffer = this.audio
    if (loop) {
      // Repeating the whole track needs no blend, and would copy all of it.
      if (loop[0] > 0) [buffer, origin] = this.trim(this.audio, Math.min(off, loop[0]), loop)
      src.loop = true
      src.loopStart = Math.max(0, loop[0] - origin)
      src.loopEnd = loop[1] - origin
    }
    // Can only be set once.
    src.buffer = buffer
    src.connect(gain).connect(ctx.destination)
    const start = Math.max(at, ctx.currentTime)
    // It goes on with a fade in that is under way, or a new track would jump to its full volume
    // while the one before it is still heard.
    const rising = this.rising(start, short)
    const { from, fade } = rising ?? { from: start, fade: short }
    gain.gain.setValueAtTime(0, start)
    if (rising) {
      // As fast as the voice before it goes.
      const joined = start + short
      gain.gain.linearRampToValueAtTime(LEVEL * Math.min(1, (joined - from) / fade), joined)
    }
    gain.gain.linearRampToValueAtTime(LEVEL, from + fade)
    // Rounding can leave a hair below zero, which is refused.
    src.start(start, Math.max(0, off - origin + (start - at)))
    const voice = { src, gain, at, off, loop, from, fade }
    this.voices.add(voice)
    src.addEventListener("ended", () => this.voices.delete(voice))
    return voice
  }

  private trim(audio: AudioBuffer, from: number, loop: Span): [AudioBuffer, origin: number] {
    const rate = audio.sampleRate
    const first = Math.floor(from * rate)
    const start = Math.round(loop[0] * rate)
    const end = Math.round(loop[1] * rate)
    const channels = Array.from({ length: audio.numberOfChannels }, (_, i) =>
      cutLoop(audio.getChannelData(i), first, [start, end], rate),
    )
    const buffer = new AudioBuffer({
      length: end - first + 2,
      numberOfChannels: channels.length,
      sampleRate: rate,
    })
    channels.forEach((samples, i) => buffer.copyToChannel(samples, i))
    return [buffer, first / rate]
  }

  private end(v: Voice | undefined, at: number, fade = CLICK) {
    if (!v) return
    const g = v.gain.gain
    const from = Math.max(at, this.now)
    // It is silent by then already.
    if (v.ending && v.ending.at + v.ending.fade <= from) return
    const level = levelOf(v, from)
    const before = v.ending && v.ending.at < from ? v.ending : undefined
    v.ending = { at: from, fade, level }
    // This also cancels a fade that is under way, so that one is led to where it was by then.
    const fading = from > v.from && (from <= v.from + v.fade || before !== undefined)
    g.cancelScheduledValues(from)
    if (fading) g.linearRampToValueAtTime(level, from)
    else g.setValueAtTime(level, from)
    g.linearRampToValueAtTime(0, from + fade)
    v.src.stop(from + fade + 0.02)
  }

  /** Ends what is heard at a moment, and drops what was going to take over from then on. */
  private cut(at: number, fade?: number) {
    for (const v of this.line.filter((later) => later.at >= at - HAIR)) {
      v.src.stop()
      this.voices.delete(v)
    }
    this.line = this.line.filter((v) => v.at < at - HAIR)
    this.end(this.line.at(-1), at, fade)
    // What the ears have heard the last of. With Bluetooth, that is later than now.
    const heard = this.heard(this.now - this.delay)
    if (heard) this.line = this.line.slice(this.line.indexOf(heard))
  }

  /** Lets a voice take over when it starts. */
  private follow(v: Voice | undefined, fade?: number) {
    if (!v) return
    this.cut(v.at, fade)
    this.line.push(v)
  }

  private heard(at: number) {
    return this.line.findLast((v) => v.at <= at) ?? this.line[0]
  }

  private where(v: Voice, at: number) {
    const p = v.off + Math.max(0, at - v.at)
    if (!v.loop) return p
    const [from, to] = v.loop
    return p >= to ? from + ((p - to) % (to - from)) : p
  }

  /** What is playing on the way to the first rest loop, if it is not there yet. */
  before(at = this.now) {
    // Until the next bar line, it can still be another part that is heard.
    if (this.mode !== "rest" || this.heard(at) !== this.line.at(-1)) return undefined
    const sec = this.pos(at)
    if (sec >= this.span(this.drop.rest)[0]) return undefined
    return sec < barAt(this.track, this.track.intro?.[1] ?? 0) ? "Intro" : "Verse"
  }

  /** Position in the track, in seconds, as heard now. */
  pos(at = this.now) {
    const v = this.heard(at)
    return v ? this.where(v, at) : this.span(this.drop.rest)[0]
  }

  /** Plays the rest loop, or from somewhere before it and on into it. */
  private rest(at: number, fade: number, from?: number) {
    clearTimeout(this.timer)
    const loop = this.span(this.drop.rest)
    this.resting = this.voice(at, from ?? loop[0], loop, fade)
    this.follow(this.resting, fade)
    this.mode = "rest"
    this.changed()
  }

  play(track: Track, audio: AudioBuffer) {
    this.unlock()
    this.interrupted = false
    const at = this.now + 0.06
    const start = entry(track, track.intro, track.drops[0].rest)
    this.cut(at, start.fade)
    this.line = []
    // A slow blend needs something to blend with, once any short one is over. Or it starts silent.
    const left = [...this.voices].reduce((sum, v) => sum + levelOf(v, at + 2 * SHORT), 0)
    const fresh = left < LEVEL / 2
    // Then the last of the others makes room for it.
    if (fresh) for (const v of this.voices) this.end(v, at, SHORT)
    this.track = track
    this.chosen = 0
    this.audio = audio
    this.rest(at, fresh ? SHORT : start.fade, start.at)
  }

  plan(target: number) {
    // What the set starts from may itself still wait for a bar line.
    const from = Math.max(this.now, this.line.at(-1)?.at ?? 0)
    const wait = from - this.now
    const looping = this.mode !== "free"
    const plan = planLeadIn(this.track, this.drop, this.pos(from), target - wait, looping)
    return {
      ...plan,
      join: wait + plan.join,
      drop: wait + plan.drop,
      back: plan.back === undefined ? undefined : wait + plan.back,
    }
  }

  lead(target: number) {
    const last = this.line.at(-1)
    if (!last || (this.mode !== "rest" && this.mode !== "free")) return
    const plan = this.plan(target)
    if (this.mode === "free" && this.pos() + (plan.back ?? plan.join) > this.track.duration) {
      // The track would be over before the set takes over, so it goes back to the rest loop first.
      this.back()
      this.lead(target)
      return
    }
    this.dropFrom = this.now
    this.joinAt = this.now + plan.join
    this.dropAt = this.now + plan.drop
    if (plan.back !== undefined) {
      const at = this.now + plan.back
      const loop = this.span(this.drop.rest)
      this.follow(this.voice(at, loop[0], loop))
    }
    const from = barAt(this.track, this.drop.build[0] + plan.skip)
    this.follow(this.voice(this.joinAt, from, this.span(this.drop.section)))
    this.mode = "lead"
    this.listen()
    clearTimeout(this.timer)
    // The screen calls `arrive` on the exact frame. This is for when it is off.
    this.timer = window.setTimeout(
      () => this.arrive(),
      (this.dropAt - this.now + this.delay) * 1000,
    )
    this.changed()
  }

  /** Measures the drop section on the way to it, once the screen has settled into the countdown. */
  private listen() {
    const { audio } = this
    const [from, to] = this.span(this.drop.section)
    this.spectrum = undefined
    clearTimeout(this.measuring)
    this.measuring = window.setTimeout(() => {
      if (!audio) return
      const channels = Array.from({ length: audio.numberOfChannels }, (_, i) =>
        audio.getChannelData(i),
      )
      this.spectrum = measure(channels, audio.sampleRate, from, to)
    }, 1500)
  }

  /** The drop has been heard. */
  arrive() {
    if (this.mode !== "lead") return
    clearTimeout(this.timer)
    this.mode = "drop"
    this.changed()
  }

  private nextBar() {
    const from = Math.max(this.now, this.line[0]?.at ?? 0)
    const at = this.pos(from)
    const wait = untilBar(this.track, at)
    // The last bar can be cut short, and there is nothing to wait for then.
    return from + (this.mode === "free" && at + wait > this.track.duration ? 0.02 : wait)
  }

  cancel() {
    if (this.mode !== "lead") return
    if (this.line.length === 0 || this.now >= this.joinAt - SHORT) {
      this.rest(this.nextBar(), SHORT)
      return
    }
    const { resting: coming } = this
    if (coming && coming.at > this.now && this.line.includes(coming)) {
      // It was on its way to the rest loop when the set was started, and still is.
      this.rest(coming.at, SHORT, coming.off)
      return
    }
    // The build-up has not started, so carry on from here as if nothing happened.
    const off = this.pos()
    const at = this.now + 0.02
    const loop = this.span(this.drop.rest)
    const resting = off < loop[1]
    clearTimeout(this.timer)
    this.follow(this.voice(at, off + 0.02, resting ? loop : [0, this.track.duration]))
    this.mode = resting ? "rest" : "free"
    this.changed()
  }

  /** Rests for the drop after this one. After the last, it starts again from the first. */
  startRest() {
    if (this.mode !== "drop") return
    // Before the drop changes, because the next bar line is counted in the one playing.
    const at = this.nextBar()
    this.chosen = (this.chosen + 1) % this.track.drops.length
    this.rest(at, SHORT)
  }

  /** Aims for one of the track's drops, and rests in its rest loop. */
  choose(drop: number) {
    if (!(drop in this.track.drops) || this.mode === "lead" || this.mode === "drop") return
    const [from, to] = this.drop.rest
    this.chosen = drop
    const same = this.drop.rest[0] === from && this.drop.rest[1] === to
    if (this.mode === "paused" || (same && this.mode === "rest")) this.changed()
    else this.back()
  }

  /** The drop meant by a place in the track: the one it rests for, or else the next to come. */
  private meant(sec: number) {
    const { drops } = this.track
    const rests = (d: Drop) => sec >= this.span(d.rest)[0] && sec < this.span(d.rest)[1]
    if (rests(this.drop)) return this.chosen
    const resting = drops.findIndex(rests)
    if (resting >= 0) return resting
    const ahead = drops.findIndex((d) => this.span(d.section)[0] > sec)
    return ahead >= 0 ? ahead : drops.length - 1
  }

  back() {
    this.rest(this.nextBar(), SHORT)
  }

  seek(sec: number) {
    if (this.mode !== "rest" && this.mode !== "free") return
    const at = this.now + 0.02
    this.chosen = this.meant(sec)
    const loop = this.span(this.drop.rest)
    const resting = sec >= loop[0] && sec < loop[1]
    this.follow(this.voice(at, sec, resting ? loop : [0, this.track.duration]))
    // The playhead goes where it was put at once, also when the ears are behind.
    this.line = this.line.slice(-1)
    this.mode = resting ? "rest" : "free"
    this.changed()
  }

  pause() {
    this.interrupted = false
    clearTimeout(this.timer)
    for (const voice of this.voices) this.end(voice, this.now, 0.08)
    this.line = []
    this.mode = "paused"
    this.changed()
  }

  resume() {
    this.interrupted = false
    this.rest(this.now + 0.06, SHORT)
  }
}
