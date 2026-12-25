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
  static resumed = 0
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
    FakeContext.resumed++
    return Promise.resolve()
  }
}

/** Opens the app again on the phone. */
let reopen = () => undefined as void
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

test("opening the app after a call brings the sound back, also for a track that came during it", () => {
  const { engine, play } = setUp()
  play(1)
  FakeContext.turn("interrupted")
  play(2)
  let asked = FakeContext.resumed
  reopen()
  expect(FakeContext.resumed).toBe(asked + 1)
  // The user's own pause stays one.
  engine.pause()
  asked = FakeContext.resumed
  reopen()
  expect(FakeContext.resumed).toBe(asked)
})

const twoDrops: Track = {
  ...track(1),
  duration: 300,
  drops: [
    { rest: [8, 16], build: [16, 20], section: [20, 28] },
    { rest: [40, 48], build: [48, 52], section: [52, 60] },
  ],
}
function setUpTwo() {
  const all = setUp()
  all.engine.play(twoDrops, new AudioBuffer({ length: 30_000, sampleRate: 100 }))
  return all
}
/** Bars from the start of the rest loop to where the build-up takes over. */
const joinsAt = (engine: Engine) => engine.pos(engine.joinAt - 1e-6) / 2 - engine.drop.rest[0]

test("a set started right after choosing a drop joins on a phrase line", () => {
  const { engine } = setUpTwo()
  now = 20.7
  engine.choose(1)
  now = 21
  engine.lead(10)
  const phrases = joinsAt(engine) / 4
  expect(phrases).toBeCloseTo(Math.round(phrases), 3)
  expect(engine.dropAt - now).toBeGreaterThanOrEqual(10)
})

test("the position is what is heard until the next bar", () => {
  const { engine } = setUpTwo()
  now = 20.7
  const was = engine.pos()
  engine.choose(1)
  now += 0.5
  expect(engine.pos()).toBeCloseTo(was + 0.5)
  expect(engine.before()).toBeUndefined()
  now += 2
  expect(engine.pos()).toBeWithin(80, 82)
})

test("a seek shows its new place at once, even when the ears are behind", () => {
  const { engine } = setUpTwo()
  now = 21
  engine.seek(50)
  expect(engine.pos(now - 0.2)).toBe(50)
  expect(engine.pos(now + 1.02)).toBeCloseTo(51)
})

test("cancelling a set before the chosen drop is heard still goes to its rest loop", () => {
  const { engine, loudness } = setUpTwo()
  now = 20.7
  engine.choose(1)
  now = 20.9
  engine.lead(30)
  now = 21.1
  engine.cancel()
  expect(engine.mode).toBe("rest")
  expect(engine.pos(now + 2)).toBeWithin(80, 82)
  for (const later of [0.1, 0.5, 1, 1.5, 3, 30]) expect(loudness(now + later)).toBeCloseTo(0.85)
})

test("whatever is pressed, one sound plays and every set joins on a phrase line", () => {
  for (let seed = 1; seed <= 400; seed++) {
    let last = seed
    const random = () => (last = (last * 1_664_525 + 1_013_904_223) % 2 ** 32) / 2 ** 32
    const { engine } = setUpTwo()
    now = 10 + random() * 30
    const pressed: string[] = []
    const heard = (at: number) => Source.all.filter((s) => s.volume(at) > 0.2).length
    for (let i = 0; i < 6; i++) {
      const pick = random()
      let press = "lead"
      if (engine.mode === "paused") press = "resume"
      else if (engine.mode === "drop") press = "startRest"
      else if (engine.mode === "lead") press = pick < 0.5 ? "cancel" : "arrive"
      else if (pick < 0.3) press = "choose"
      else if (pick < 0.45) press = "seek"
      else if (pick < 0.55) press = "back"
      else if (pick < 0.62) press = "pause"
      if (press === "arrive") now = engine.dropAt + 0.01
      pressed.push(`${press} at ${now.toFixed(2)}`)
      const about = `seed ${seed}: ${pressed.join(", ")}`
      if (press === "resume") engine.resume()
      else if (press === "startRest") engine.startRest()
      else if (press === "cancel") engine.cancel()
      else if (press === "arrive") engine.arrive()
      else if (press === "choose") engine.choose(random() < 0.5 ? 0 : 1)
      else if (press === "seek") engine.seek(random() * 118)
      else if (press === "back") engine.back()
      else if (press === "pause") engine.pause()
      else {
        const least = 10 + Math.floor(random() * 8) * 5
        engine.lead(least)
        const off = joinsAt(engine) / 4
        expect(Math.abs(off - Math.round(off)), about).toBeLessThan(0.01)
        expect(engine.dropAt - now, about).toBeGreaterThan(least - 0.01)
      }
      // Two may blend for a moment, but not for longer.
      for (const later of [0.15, 0.4, 1, 1.7]) {
        const both = [heard(now + later), heard(now + later + 0.08)]
        expect(Math.min(...both), about).toBeLessThanOrEqual(1)
        if (engine.mode !== "paused") expect(Math.max(...both), about).toBeGreaterThan(0)
      }
      now += random() < 0.5 ? random() * 2 : random() * 15
    }
  }
})
