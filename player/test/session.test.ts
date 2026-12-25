import { expect, test } from "bun:test"

import type { Track } from "../src/schema"
import { Session } from "../src/session"
import { clock, fakeAudio, FakeContext, reopen, Source, track, twoDrops } from "./fake-audio"

fakeAudio()

const tracks = [0, 1, 2, 3].map((id): Track =>
  // Real songs don't end on a bar line.
  id % 2
    ? { ...twoDrops, id, title: `Track ${id}`, duration: 301.3 }
    : { ...track(id), duration: 160.9 },
)
/** Each track has its own sample rate, which tells whose sound is heard. */
const rateOf = (t: Track) => 100 + t.id
const audioOf = (t: Track) =>
  new AudioBuffer({ length: t.duration * rateOf(t), sampleRate: rateOf(t) })

/** Lets everything that waits for a promise go on. */
const settle = async () => {
  for (let i = 0; i < 25; i++) await Promise.resolve()
}

const loud = (at: number) => Source.all.filter((s) => s.volume(at) > 0.2)

const total = (at: number) => Source.all.reduce((sum, s) => sum + s.volume(at), 0)

type Waiting = { at: number; run: () => void; name: string }

/**
 * Uses the Player for a while as an impatient person would, with a bad connection and a phone that
 * rings, and keeps checking what can never be wrong.
 */
async function useIt(seed: number, presses: number) {
  let last = seed
  const random = () => (last = (last * 1_664_525 + 1_013_904_223) % 2 ** 32) / 2 ** 32
  const some = <T>(list: readonly T[]): T | undefined => list[Math.floor(random() * list.length)]
  clock.now = 0
  Source.all = []
  FakeContext.calling = false
  FakeContext.current = undefined

  /** The time of day, which goes on when the audio's clock stops. */
  let time = 0
  let coming: Waiting[] = []
  const log: string[] = []
  const note = (what: string) => log.push(`${time.toFixed(2)} ${what}`)
  const about = () => `seed ${seed}:\n${log.join("\n")}`

  const here = new Set<Track>()
  /** Whose last download went wrong. */
  const broken = new Set<Track>()
  let running: { track: Track; fail: () => void } | undefined
  const drop = () => {
    coming = coming.filter((w) => w.name !== "download")
    const { fail } = running ?? {}
    running = undefined
    fail?.()
  }
  /** What the person means to hear, once everything has arrived and the set is over. */
  let wanted = tracks[0]
  let paused = false
  let lifted: Track | undefined
  let started = -Infinity

  const session: Session = new Session(
    tracks[0] ?? track(0),
    {
      download: (t) => {
        // The one that is running already is good enough.
        expect(running?.track.title, about()).not.toBe(t.title)
        drop()
        broken.delete(t)
        if (here.has(t)) return Promise.resolve(audioOf(t))
        return new Promise((done, fail) => {
          running = { track: t, fail: () => fail(new Error("Cancelled")) }
          const fails = random() < 0.2
          const at = time + (random() < 0.5 ? random() : random() * 25)
          const run = () => {
            running = undefined
            note(`${t.title} ${fails ? "fails" : "is here"}`)
            if (fails) {
              broken.add(t)
              if (session.waiting !== t && wanted === t) wanted = session.engine.track
              fail(new Error("No signal"))
              return
            }
            here.add(t)
            done(audioOf(t))
          }
          coming.push({ at, run, name: "download" })
        })
      },
      drop,
      ready: (t) => here.has(t),
      coming: () => undefined,
      shown: () =>
        new Promise((done) => {
          coming.push({ at: time + 0.3, run: done, name: "shown" })
        }),
    },
    () => undefined,
  )
  const { engine, picks } = session
  let was = engine.track

  const check = () => {
    const say = about()
    if (engine.track !== was) {
      was = engine.track
      started = clock.now
    }
    const busy = new Set(coming.map((w) => w.name))
    if (session.opening) expect(busy.has("download") || busy.has("shown"), say).toBe(true)
    if (picks.loading) expect(busy.has("download"), say).toBe(true)
    if (picks.failed) expect(broken.has(picks.failed), say).toBe(true)
    // Nothing interrupts a set.
    if (session.live) {
      lifted ??= engine.track
      expect(engine.track.title, say).toBe(lifted.title)
    } else lifted = undefined
    if (paused) expect(engine.mode, say).toBe("paused")
    const [soon, later] = [loud(clock.now + 0.2), loud(clock.now + 0.3)]
    if (engine.mode === "paused") expect(later, say).toHaveLength(0)
    else if (session.playing) {
      // Also long after now, since what comes is planned ahead.
      for (const ahead of [0.2, 0.7, 1.5, 3, 6, 12, 25])
        expect(total(clock.now + ahead), say).toBeGreaterThan(0.2)
      // Two tracks blend, and are never both loud.
      for (const ahead of [0.2, 0.7, 1.5, 3])
        expect(total(clock.now + ahead), say).toBeLessThan(0.95)
      // Tracks blend for a few seconds. After that, one is heard, and it is the one on the screen.
      if (clock.now > started + 6) {
        expect(Math.min(soon.length, later.length), say).toBe(1)
        expect(later.at(-1)?.buffer?.sampleRate, say).toBe(rateOf(engine.track))
      }
    }
  }

  /** Lets time pass, with everything that happens in it. */
  const pass = async (seconds: number) => {
    const until = time + seconds
    for (;;) {
      const sounding = FakeContext.current?.state === "running"
      const landing =
        sounding && engine.mode === "lead" ? time + engine.dropAt - clock.now : Infinity
      const first = coming.toSorted((a, b) => a.at - b.at)[0]
      const at = Math.min(until, landing, first?.at ?? Infinity)
      if (sounding) clock.now += Math.max(0, at - time)
      time = Math.max(time, at)
      if (first && first.at <= at) {
        coming = coming.filter((w) => w !== first)
        first.run()
      } else if (landing <= at) {
        clock.now = Math.max(clock.now, engine.dropAt)
        engine.arrive()
      } else break
      await settle()
      check()
    }
  }

  let tapped = tracks[0]
  const press = () => {
    const chance = random()
    if (chance < 0.35) {
      // Often the same one again.
      const t = (random() < 0.4 ? tapped : some(tracks)) ?? track(0)
      tapped = t
      note(`taps ${t.title}`)
      if (session.live) wanted = picks.next?.track === t ? engine.track : t
      else if (t === engine.track && session.playing) wanted = t
      else if (!(session.opening && t === picks.pending)) {
        paused = false
        wanted = t
      }
      session.pick(t)
    } else if (chance < 0.7) {
      const { action } = session
      note(action)
      if (action === "giveUp") {
        wanted = engine.track
        // Also when it was picked during a pause.
        paused = engine.mode === "paused"
      } else if (action !== "cancel" && action !== "startRest" && action !== "startSet") {
        if (action === "tryAgain") wanted = picks.pending
        paused = false
      }
      const least = 10 + Math.floor(random() * 8) * 5
      session.act(least)
      if (action === "startSet") {
        const off = (engine.pos(engine.joinAt - 1e-6) / 2 - engine.drop.rest[0]) / 4
        expect(Math.abs(off - Math.round(off)), about()).toBeLessThan(0.01)
        expect(engine.dropAt - clock.now, about()).toBeGreaterThan(least - 0.01)
        // Until then it goes on, or back to the rest loop, but never on to the start of the track.
        const rest = engine.drop.rest[0] * 2
        for (let at = clock.now, before = 0; at < engine.joinAt; at += 0.1) {
          const now = engine.pos(at)
          if (now < before) expect(now, about()).toBeGreaterThanOrEqual(rest - 0.01)
          before = now
        }
      }
    } else if (chance < 0.78) {
      if (session.opening) return
      note("the round button")
      paused = session.playing
      if (!paused) wanted = session.waiting ?? wanted
      session.toggle()
    } else if (chance < 0.9 && session.playing && !session.waiting) {
      const n = Math.floor(random() * engine.track.drops.length)
      note(`drop ${n + 1}`)
      engine.choose(n)
    } else if (chance < 0.95 && session.playing && !session.waiting && !session.live) {
      const sec = random() * engine.track.duration
      note(`seeks to ${sec.toFixed(1)}`)
      engine.seek(sec)
    } else if (picks.pending && !session.opening && !session.live) {
      note("shuts the player")
      wanted = engine.track
      picks.dismiss()
    } else if (engine.mode === "free" && !session.waiting) {
      note("back to the rest loop")
      engine.back()
    }
  }
  const call = async () => {
    const context = FakeContext.current
    if (!context) return
    const { playing } = session
    note("the phone rings")
    FakeContext.turn("interrupted")
    await settle()
    check()
    await pass(random() * 40)
    FakeContext.calling = false
    note("the call is over")
    if (random() < 0.5) void context.resume()
    await settle()
    reopen()
    await settle()
    // Whatever came during it, there is sound again unless the person had paused.
    if (playing) expect(session.playing, about()).toBe(true)
    if (session.playing) expect(context.state, about()).toBe("running")
    check()
  }

  for (let i = 0; i < presses; i++) {
    if (random() < 0.06) await call()
    else press()
    await settle()
    check()
    // Songs are let go of after a while.
    if (random() < 0.05) here.clear()
    await pass(random() < 0.65 ? random() * 1.2 : random() * 20)
  }

  // In the end everything has arrived, and the person hears what they asked for last.
  await pass(60)
  for (let i = 0; i < 3 && (session.live || engine.mode === "paused"); i++) {
    note(session.action)
    paused = false
    session.act(30)
    await settle()
    await pass(30)
  }
  if (session.idle) return
  // Unless it failed, and then the screen offers to try again.
  expect((session.waiting ?? engine.track).title, about()).toBe(wanted?.title ?? "")
  expect(session.opening, about()).toBe(false)
  if (engine.mode !== "paused") expect(session.playing, about()).toBe(true)
  expect(picks.next, about()).toBeUndefined()
  expect(picks.loading, about()).toBeUndefined()
}

const seeds = Number(process.env["SEEDS"] ?? 3000)
const first = Number(process.env["SEED"] ?? 1)
test("whatever is pressed, downloaded or called, the right track is heard", async () => {
  for (let seed = first; seed < first + seeds; seed++) await useIt(seed, 25)
}, 120_000)
