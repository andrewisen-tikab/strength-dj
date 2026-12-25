import { expect, test } from "bun:test"

import { Engine } from "../src/engine"
import { clock, fakeAudio, FakeContext, reopen, Source, track, twoDrops } from "./fake-audio"

fakeAudio()

const loudness = (at: number) => Source.all.reduce((sum, s) => sum + s.volume(at), 0)

function setUp() {
  clock.now = 0
  Source.all = []
  const engine = new Engine(track(0), () => undefined)
  const play = (id: number) =>
    engine.play(track(id), new AudioBuffer({ length: 16_000, sampleRate: 100 }))
  return { engine, play }
}

/** The largest sudden rise in volume between two moments. */
function jump(from: number, to: number) {
  let most = 0
  for (let t = from; t < to; t += 0.001) most = Math.max(most, loudness(t + 0.001) - loudness(t))
  return most
}

test("a track that has started is heard", () => {
  const { play } = setUp()
  play(1)
  expect(loudness(1)).toBeCloseTo(0.85)
})

test("pausing between two tracks silences both", () => {
  const { engine, play } = setUp()
  play(1)
  clock.now = 20
  play(2)
  clock.now = 21
  expect(Source.all.filter((s) => s.volume(clock.now) > 0)).toHaveLength(2)
  engine.pause()
  for (const later of [0.15, 0.5, 1, 3, 10]) expect(loudness(clock.now + later)).toBe(0)
})

test("pausing while a track fades in never makes it louder", () => {
  const { engine, play } = setUp()
  play(1)
  clock.now = 20
  play(2)
  clock.now = 20.5
  const was = loudness(clock.now)
  engine.pause()
  expect(loudness(clock.now + 0.001)).toBeLessThanOrEqual(was + 0.001)
  expect(jump(clock.now, clock.now + 0.2)).toBeLessThan(0.001)
})

test("picking a third track while two are fading does not make either louder", () => {
  const { play } = setUp()
  play(1)
  clock.now = 20
  play(2)
  clock.now = 20.5
  const was = loudness(clock.now)
  play(3)
  expect(loudness(clock.now + 0.1)).toBeLessThanOrEqual(was + 0.05)
})

test("pausing during a lead-in silences the build-up that was coming", () => {
  const { engine, play } = setUp()
  play(1)
  clock.now = 20
  engine.lead(30)
  expect(engine.mode).toBe("lead")
  clock.now = engine.joinAt - 0.02
  engine.pause()
  for (const later of [0.15, 1, 5]) expect(loudness(clock.now + later)).toBe(0)
})

test("cancelling a lead-in keeps the rest loop at the same volume", () => {
  const { engine, play } = setUp()
  play(1)
  clock.now = 20
  engine.lead(30)
  clock.now = 22
  engine.cancel()
  expect(engine.mode).toBe("rest")
  for (const later of [0.1, 1, 10, 60]) expect(loudness(clock.now + later)).toBeCloseTo(0.85)
})

test("a new track goes on fading in when a set is started and cancelled", () => {
  const { engine, play } = setUp()
  play(1)
  clock.now = 20
  play(2)
  clock.now = 21
  engine.lead(30)
  clock.now = 21.5
  engine.cancel()
  expect(jump(clock.now, clock.now + 6)).toBeLessThan(0.05)
  // Together they stay as loud as one, or the new one would have jumped to its full volume.
  for (const later of [0.1, 1, 3, 6]) {
    expect(loudness(clock.now + later)).toBeGreaterThan(0.75)
    expect(loudness(clock.now + later)).toBeLessThan(0.95)
  }
  expect(loudness(clock.now + 6)).toBeCloseTo(0.85)
})

test("a new track goes on fading in when a drop is chosen before the next bar", () => {
  const { engine, play } = setUp()
  play(1)
  clock.now = 20
  play(2)
  clock.now = 20.5
  const was = loudness(clock.now)
  engine.back()
  for (const later of [0.05, 0.2, 0.5, 1])
    expect(loudness(clock.now + later)).toBeGreaterThan(was * 0.9)
  expect(jump(clock.now, clock.now + 3)).toBeLessThan(0.05)
})

test("a new track goes on fading in when a set is started", () => {
  const { engine, play } = setUp()
  play(1)
  clock.now = 20
  play(2)
  const newest = Source.all.at(-1)
  clock.now = 20.5
  engine.lead(10)
  const was = newest?.volume(clock.now) ?? 0
  expect(engine.joinAt).toBeLessThan(25)
  for (const later of [0.1, 0.5, 1])
    expect(newest?.volume(clock.now + later) ?? 0).toBeGreaterThan(was)
})

test("a fade that ends exactly where the next begins is kept", () => {
  const { engine, play } = setUp()
  play(1)
  clock.now = 20
  play(2)
  const newest = Source.all.at(-1)
  // The fade takes as long as the end of the intro, four seconds.
  clock.now = 20.06
  engine.lead(4)
  expect(newest?.volume(clock.now + 2) ?? 0).toBeGreaterThan(0.2)
})

test("goes on by itself after a phone call, in the way it was told to", () => {
  clock.now = 0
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

function setUpTwo() {
  const all = setUp()
  all.engine.play(twoDrops, new AudioBuffer({ length: 30_000, sampleRate: 100 }))
  return all
}
/** Bars from the start of the rest loop to where the build-up takes over. */
const joinsAt = (engine: Engine) => engine.pos(engine.joinAt - 1e-6) / 2 - engine.drop.rest[0]

test("a set started right after choosing a drop joins on a phrase line", () => {
  const { engine } = setUpTwo()
  clock.now = 20.7
  engine.choose(1)
  clock.now = 21
  engine.lead(10)
  const phrases = joinsAt(engine) / 4
  expect(phrases).toBeCloseTo(Math.round(phrases), 3)
  expect(engine.dropAt - clock.now).toBeGreaterThanOrEqual(10)
})

test("the position is what is heard until the next bar", () => {
  const { engine } = setUpTwo()
  clock.now = 20.7
  const was = engine.pos()
  engine.choose(1)
  clock.now += 0.5
  expect(engine.pos()).toBeCloseTo(was + 0.5)
  expect(engine.before()).toBeUndefined()
  clock.now += 2
  expect(engine.pos()).toBeWithin(80, 82)
})

test("a seek shows its new place at once, even when the ears are behind", () => {
  const { engine } = setUpTwo()
  clock.now = 21
  engine.seek(50)
  expect(engine.pos(clock.now - 0.2)).toBe(50)
  expect(engine.pos(clock.now + 1.02)).toBeCloseTo(51)
})

test("cancelling a set before the chosen drop is heard still goes to its rest loop", () => {
  const { engine } = setUpTwo()
  clock.now = 20.7
  engine.choose(1)
  clock.now = 20.9
  engine.lead(30)
  clock.now = 21.1
  engine.cancel()
  expect(engine.mode).toBe("rest")
  expect(engine.pos(clock.now + 2)).toBeWithin(80, 82)
  for (const later of [0.1, 0.5, 1, 1.5, 3, 30])
    expect(loudness(clock.now + later)).toBeCloseTo(0.85)
})

const heard = (at: number) => Source.all.filter((s) => s.volume(at) > 0.2).length
test("whatever is pressed, one sound plays and every set joins on a phrase line", () => {
  for (let seed = 1; seed <= 400; seed++) {
    let last = seed
    const random = () => (last = (last * 1_664_525 + 1_013_904_223) % 2 ** 32) / 2 ** 32
    const { engine } = setUpTwo()
    clock.now = 10 + random() * 30
    const pressed: string[] = []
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
      if (press === "arrive") clock.now = engine.dropAt + 0.01
      pressed.push(`${press} at ${clock.now.toFixed(2)}`)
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
        expect(engine.dropAt - clock.now, about).toBeGreaterThan(least - 0.01)
      }
      // Two may blend for a moment, but not for longer.
      for (const later of [0.15, 0.4, 1, 1.7]) {
        const both = [heard(clock.now + later), heard(clock.now + later + 0.08)]
        expect(Math.min(...both), about).toBeLessThanOrEqual(1)
        if (engine.mode !== "paused") expect(Math.max(...both), about).toBeGreaterThan(0)
      }
      clock.now += random() < 0.5 ? random() * 2 : random() * 15
    }
  }
})
