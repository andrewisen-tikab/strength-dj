import { afterAll } from "bun:test"

import type { Track } from "../src/schema"

/** Enough of Web Audio to run the engine without sound, on a clock the tests move. */
export const clock = { now: 0 }

type Step = { at: number; to: number; ramp: boolean }
class Param {
  steps: Step[] = []
  setValueAtTime(to: number, at: number) {
    this.steps.push({ at, to, ramp: false })
  }
  linearRampToValueAtTime(to: number, at: number) {
    this.steps.push({ at, to, ramp: true })
  }
  cancelScheduledValues(from: number) {
    this.steps = this.steps.filter((s) => s.at < from)
  }
  value(at: number) {
    let last: Step = { at: 0, to: 0, ramp: false }
    for (const step of this.steps) {
      if (step.at > at)
        return step.ramp
          ? last.to + ((step.to - last.to) * (at - last.at)) / (step.at - last.at)
          : last.to
      last = step
    }
    return last.to
  }
}

export class Source {
  static all: Source[] = []
  gain = new Param()
  from = Infinity
  until = Infinity
  connect(node: { gain: Param }) {
    this.gain = node.gain
    Source.all.push(this)
    return node
  }
  loop = false
  private offset = 0
  start(at: number, offset = 0) {
    this.from = at
    this.offset = offset
  }
  stop(at = clock.now) {
    this.until = at
  }
  addEventListener() {}
  /** Which audio it plays. Parts cut out of a track keep its sample rate, so tests can tell by that. */
  buffer: { sampleRate: number; length: number } | undefined
  /** Without a loop, it falls silent where its audio ends. */
  private over(at: number) {
    const { sampleRate = 1, length = 0 } = this.buffer ?? {}
    return !this.loop && this.offset + at - this.from >= length / sampleRate
  }
  volume(at: number) {
    return at >= this.from && at < this.until && !this.over(at) ? this.gain.value(at) : 0
  }
}

class FakeBuffer {
  readonly sampleRate: number
  readonly length: number
  readonly numberOfChannels = 1
  constructor(o: { sampleRate: number; length: number }) {
    this.sampleRate = o.sampleRate
    this.length = o.length
  }
  getChannelData() {
    return new Float32Array(this.length)
  }
  copyToChannel() {}
}

export class FakeContext {
  destination = {}
  state = "running"
  /** Whether a phone call has the sound. Until it ends, asking for it does nothing. */
  static calling = false
  static resumed = 0
  static current: FakeContext | undefined
  private heard = () => undefined as void
  constructor() {
    FakeContext.current = this
  }
  static turn(state: string) {
    FakeContext.calling = state !== "running"
    FakeContext.current?.change(state)
  }
  private change(state: string) {
    this.state = state
    this.heard()
  }
  get currentTime() {
    return clock.now
  }
  createBufferSource() {
    return new Source()
  }
  createGain() {
    return { gain: new Param(), connect: () => undefined }
  }
  addEventListener(_: string, heard: () => void) {
    this.heard = heard
  }
  resume() {
    FakeContext.resumed++
    if (!FakeContext.calling && this.state !== "running")
      queueMicrotask(() => {
        this.change("running")
      })
    return Promise.resolve()
  }
}

/** Opens the app again on the phone. */
export let reopen = () => undefined as void
const globals = {
  AudioContext: FakeContext,
  AudioBuffer: FakeBuffer,
  document: {
    hidden: false,
    addEventListener: (_: string, heard: () => void) => {
      reopen = heard
    },
  },
  window: globalThis,
}
/** Stands in for the browser during the tests of one file. */
export function fakeAudio() {
  const real = Object.fromEntries(Object.keys(globals).map((k) => [k, Reflect.get(globalThis, k)]))
  Object.assign(globalThis, globals)
  afterAll(() => {
    Object.assign(globalThis, real)
  })
}

// 120 BPM, so a bar lasts two seconds.
export const track = (id: number): Track => ({
  id,
  title: `Track ${id}`,
  artist: "Nobody",
  genre: "edm",
  grid: [{ bar: 0, at: 0, bpm: 120 }],
  duration: 160,
  intro: [0, 8],
  drops: [{ rest: [8, 16], build: [16, 20], section: [20, 28] }],
  cover: "",
  thumb: "",
  color: "#000000",
  peaks: [],
  audio: { kind: "file", src: "" },
})

/** One with two drops. */
export const twoDrops: Track = {
  ...track(1),
  duration: 300,
  drops: [
    { rest: [8, 16], build: [16, 20], section: [20, 28] },
    { rest: [40, 48], build: [48, 52], section: [52, 60] },
  ],
}
