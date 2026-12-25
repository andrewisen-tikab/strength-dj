import { afterAll, expect, test } from "bun:test"

import { Engine } from "../src/engine"
import type { Track } from "../src/schema"

/** Enough of Web Audio to run the engine without sound, on a clock the tests move. */
let now = 0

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

class Source {
  static all: Source[] = []
  gain = new Param()
  from = Infinity
  until = Infinity
  connect(node: { gain: Param }) {
    this.gain = node.gain
    Source.all.push(this)
    return node
  }
  start(at: number) {
    this.from = at
  }
  stop(at = now) {
    this.until = at
  }
  addEventListener() {}
  volume(at: number) {
    return at >= this.from && at < this.until ? this.gain.value(at) : 0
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

class FakeContext {
  destination = {}
  state = "running"
  static turn: (state: string) => void = () => undefined
  get currentTime() {
    return now
  }
  createBufferSource() {
    return new Source()
  }
  createGain() {
    return { gain: new Param(), connect: () => undefined }
  }
  addEventListener(_: string, heard: () => void) {
    FakeContext.turn = (state) => {
      this.state = state
      heard()
    }
  }
  resume() {
    return Promise.resolve()
  }
}

const globals = {
  AudioContext: FakeContext,
  AudioBuffer: FakeBuffer,
  document: { hidden: false, addEventListener: () => undefined },
  window: globalThis,
}
const before = Object.fromEntries(Object.keys(globals).map((k) => [k, Reflect.get(globalThis, k)]))
Object.assign(globalThis, globals)
afterAll(() => {
  Object.assign(globalThis, before)
})

// 120 BPM, so a bar lasts two seconds.
const track = (id: number): Track => ({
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

function setUp() {
  now = 0
  Source.all = []
  const engine = new Engine(track(0), () => undefined)
  const play = (id: number) =>
    engine.play(track(id), new AudioBuffer({ length: 16_000, sampleRate: 100 }))
  const loudness = (at: number) => Source.all.reduce((sum, s) => sum + s.volume(at), 0)
  return { engine, play, loudness }
}

/** The largest sudden rise in volume between two moments. */
function jump(loudness: (at: number) => number, from: number, to: number) {
  let most = 0
  for (let t = from; t < to; t += 0.001) most = Math.max(most, loudness(t + 0.001) - loudness(t))
  return most
}

test("a track that has started is heard", () => {
  const { play, loudness } = setUp()
  play(1)
  expect(loudness(1)).toBeCloseTo(0.85)
})

test("pausing between two tracks silences both", () => {
  const { engine, play, loudness } = setUp()
  play(1)
  now = 20
  play(2)
  now = 21
  expect(Source.all.filter((s) => s.volume(now) > 0)).toHaveLength(2)
  engine.pause()
  for (const later of [0.15, 0.5, 1, 3, 10]) expect(loudness(now + later)).toBe(0)
})

test("pausing while a track fades in never makes it louder", () => {
  const { engine, play, loudness } = setUp()
  play(1)
  now = 20
  play(2)
  now = 20.5
  const was = loudness(now)
  engine.pause()
  expect(loudness(now + 0.001)).toBeLessThanOrEqual(was + 0.001)
  expect(jump(loudness, now, now + 0.2)).toBeLessThan(0.001)
})

test("picking a third track while two are fading does not make either louder", () => {
  const { play, loudness } = setUp()
  play(1)
  now = 20
  play(2)
  now = 20.5
  const was = loudness(now)
  play(3)
  expect(loudness(now + 0.1)).toBeLessThanOrEqual(was + 0.05)
})

test("pausing during a lead-in silences the build-up that was coming", () => {
  const { engine, play, loudness } = setUp()
  play(1)
  now = 20
  engine.lead(30)
  expect(engine.mode).toBe("lead")
  now = engine.joinAt - 0.02
  engine.pause()
  for (const later of [0.15, 1, 5]) expect(loudness(now + later)).toBe(0)
})

test("cancelling a lead-in keeps the rest loop at the same volume", () => {
  const { engine, play, loudness } = setUp()
  play(1)
  now = 20
  engine.lead(30)
  now = 22
  engine.cancel()
  expect(engine.mode).toBe("rest")
  for (const later of [0.1, 1, 10, 60]) expect(loudness(now + later)).toBeCloseTo(0.85)
})

test("a new track goes on fading in when a drop is chosen before the next bar", () => {
  const { engine, play, loudness } = setUp()
  play(1)
  now = 20
  play(2)
  now = 20.5
  const was = loudness(now)
  engine.back()
  for (const later of [0.05, 0.2, 0.5, 1]) expect(loudness(now + later)).toBeGreaterThan(was * 0.9)
  expect(jump(loudness, now, now + 3)).toBeLessThan(0.05)
})

test("a new track goes on fading in when a set is started", () => {
  const { engine, play } = setUp()
  play(1)
  now = 20
  play(2)
  const newest = Source.all.at(-1)
  now = 20.5
  engine.lead(10)
  const was = newest?.volume(now) ?? 0
  expect(engine.joinAt).toBeLessThan(25)
  for (const later of [0.1, 0.5, 1]) expect(newest?.volume(now + later) ?? 0).toBeGreaterThan(was)
})

test("a fade that ends exactly where the next begins is kept", () => {
  const { engine, play } = setUp()
  play(1)
  now = 20
  play(2)
  const newest = Source.all.at(-1)
  // The fade takes as long as the end of the intro, four seconds.
  now = 20.06
  engine.lead(4)
  expect(newest?.volume(now + 2) ?? 0).toBeGreaterThan(0.2)
})

test("goes on by itself after a phone call, in the way it was told to", () => {
  now = 0
  let wentOn = 0
  const engine = new Engine(
    track(0),
    () => undefined,
    () => wentOn++,
  )
  engine.play(track(1), new AudioBuffer({ length: 16_000, sampleRate: 100 }))
  FakeContext.turn("interrupted")
  expect(engine.mode).toBe("paused")
  FakeContext.turn("running")
  expect(wentOn).toBe(1)
  // Only once, and not after a pause by the user.
  FakeContext.turn("running")
  engine.pause()
  FakeContext.turn("running")
  expect(wentOn).toBe(1)
})
