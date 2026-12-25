import { expect, test } from "bun:test"

import { Picks } from "../src/picks"
import type { Track } from "../src/schema"

const track = (id: number, title: string): Track => ({
  id,
  title,
  artist: "Nobody",
  genre: "edm",
  grid: [{ bar: 0, at: 0, bpm: 120 }],
  duration: 160,
  drops: [{ rest: [8, 16], build: [16, 20], section: [20, 28] }],
  cover: "",
  thumb: "",
  color: "#000000",
  peaks: [],
  audio: { kind: "file", src: "" },
})
const chalk = track(1, "Chalk")
const grip = track(2, "Grip")

const settle = () => Bun.sleep(1)

/** Picks with downloads that the test finishes, and that a newer one cancels, as in the Player. */
function setUp(lifting: boolean) {
  const world = { lifting, ready: new Set<Track>(), played: [] as string[], downloads: 0 }
  let running: { track: Track; done: (audio: string) => void; fail: (e: Error) => void } | undefined
  const drop = () => {
    running?.fail(new Error("Cancelled"))
    running = undefined
  }
  const picks = new Picks<string>(
    {
      download: (t) => {
        drop()
        if (world.ready.has(t)) return Promise.resolve(t.title)
        world.downloads++
        return new Promise((done, fail) => {
          running = { track: t, done, fail }
        })
      },
      drop,
      ready: (t) => world.ready.has(t),
      lifting: () => world.lifting,
      coming: () => undefined,
      shown: () => Promise.resolve(),
      play: (_, audio) => world.played.push(audio),
    },
    () => undefined,
  )
  const arrives = async () => {
    if (!running) throw new Error("Nothing is being downloaded")
    world.ready.add(running.track)
    running.done(running.track.title)
    running = undefined
    await settle()
  }
  const fails = async () => {
    drop()
    await settle()
  }
  const stops = () => {
    picks.leave(() => {
      world.lifting = false
    })
    return settle()
  }
  return { picks, world, arrives, fails, stops }
}

test("a track picked while resting plays once it is here", async () => {
  const { picks, world, arrives } = setUp(false)
  void picks.start(chalk)
  expect(picks.pending).toBe(chalk)
  expect(picks.loading).toBe(chalk)
  await arrives()
  expect(world.played).toEqual(["Chalk"])
  expect(picks.pending).toBeUndefined()
  expect(picks.loading).toBeUndefined()
})

test("a newer pick replaces the one that is loading", async () => {
  const { picks, world, arrives } = setUp(false)
  void picks.start(chalk)
  void picks.start(grip)
  await arrives()
  expect(world.played).toEqual(["Grip"])
  expect(picks.failed).toBeUndefined()
})

test("a track picked during a set waits for it to end", async () => {
  const { picks, world, arrives, stops } = setUp(true)
  void picks.queue(chalk)
  await arrives()
  expect(world.played).toEqual([])
  expect(picks.next).toEqual({ track: chalk, audio: "Chalk" })
  await stops()
  expect(world.played).toEqual(["Chalk"])
  expect(picks.next).toBeUndefined()
})

test("a set that ends during the download goes on with it, and nothing has failed", async () => {
  const { picks, world, arrives, stops } = setUp(true)
  void picks.queue(chalk)
  await stops()
  expect(picks.failed).toBeUndefined()
  expect(picks.loading).toBe(chalk)
  expect(picks.pending).toBe(chalk)
  expect(world.downloads).toBe(1)
  await arrives()
  expect(world.played).toEqual(["Chalk"])
  expect(picks.failed).toBeUndefined()
  expect(picks.pending).toBeUndefined()
})

test("a track that is taken back and picked again is still next", async () => {
  const { picks, world, arrives, stops } = setUp(true)
  void picks.queue(chalk)
  void picks.queue(chalk)
  expect(picks.next).toBeUndefined()
  void picks.queue(chalk)
  await settle()
  expect(picks.next?.track).toBe(chalk)
  await arrives()
  expect(picks.next).toEqual({ track: chalk, audio: "Chalk" })
  await stops()
  expect(world.played).toEqual(["Chalk"])
})

test("a track that is taken back does not play", async () => {
  const { picks, world, arrives, stops } = setUp(true)
  void picks.queue(chalk)
  picks.unqueue()
  await arrives()
  await stops()
  expect(world.played).toEqual([])
})

test("another pick during a set replaces the first", async () => {
  const { picks, world, arrives, stops } = setUp(true)
  void picks.queue(chalk)
  void picks.queue(grip)
  await arrives()
  await stops()
  expect(world.played).toEqual(["Grip"])
})

test("a set that starts during a download is not interrupted", async () => {
  const { picks, world, arrives, stops } = setUp(false)
  void picks.start(chalk)
  world.lifting = true
  await arrives()
  expect(world.played).toEqual([])
  await stops()
  expect(world.played).toEqual(["Chalk"])
})

test("a real failure is shown, and trying again can work", async () => {
  const { picks, world, arrives, fails } = setUp(false)
  void picks.start(chalk)
  await fails()
  expect(picks.failed).toBe(chalk)
  expect(picks.loading).toBeUndefined()
  void picks.start(chalk)
  expect(picks.failed).toBeUndefined()
  await arrives()
  expect(world.played).toEqual(["Chalk"])
  expect(world.downloads).toBe(2)
})

test("a failure during a set leaves nothing next", async () => {
  const { picks, fails } = setUp(true)
  void picks.queue(chalk)
  await fails()
  expect(picks.failed).toBe(chalk)
  expect(picks.next).toBeUndefined()
})

test("letting go of a track stops it from playing, and is no failure", async () => {
  const { picks, world } = setUp(false)
  void picks.start(chalk)
  picks.forget()
  await settle()
  expect(world.played).toEqual([])
  expect(picks.failed).toBeUndefined()
  expect(picks.pending).toBeUndefined()
  expect(picks.loading).toBeUndefined()
})

test("a pause ends the set, so resuming goes on to the track that was next", async () => {
  const { picks, world, arrives } = setUp(true)
  void picks.queue(chalk)
  await arrives()
  world.lifting = false // Paused.
  picks.leave(() => world.played.push("resumed"))
  await settle()
  expect(world.played).toEqual(["Chalk"])
  expect(picks.next).toBeUndefined()
})

test("another track picked while paused replaces the one that was next", async () => {
  const { picks, world, arrives, stops } = setUp(true)
  void picks.queue(chalk)
  await arrives()
  world.lifting = false // Paused.
  void picks.start(grip)
  await arrives()
  expect(world.played).toEqual(["Grip"])
  world.lifting = true
  await stops()
  expect(world.played).toEqual(["Grip"])
})
