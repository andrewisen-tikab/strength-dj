// What every button does, given what is playing and what is on its way. The screen only shows it.
import { Engine } from "./engine"
import { type Needs, Picks } from "./picks"
import type { Track } from "./schema"

/** What the main button does now. */
export type Action = "play" | "startSet" | "cancel" | "startRest" | "resume" | "tryAgain" | "giveUp"

type Outside = Omit<Needs<AudioBuffer>, "lifting" | "play">

export class Session {
  readonly engine: Engine
  readonly picks: Picks<AudioBuffer>

  constructor(first: Track, outside: Outside, changed: () => void) {
    this.engine = new Engine(first, changed, () => this.resume())
    this.picks = new Picks<AudioBuffer>(
      {
        ...outside,
        lifting: () => this.live,
        play: (track, audio) => this.engine.play(track, audio),
      },
      changed,
    )
  }

  /** Whether a lead-in or set is going on. */
  get live() {
    return this.engine.mode === "lead" || this.engine.mode === "drop"
  }

  get playing() {
    return this.engine.sounding
  }

  /** Whether nothing has played yet. */
  get idle() {
    return !this.playing && this.engine.mode !== "paused"
  }

  /** The track that has the screen before it plays. */
  get waiting() {
    return this.live ? undefined : this.picks.pending
  }

  /** Whether that track is on its way, and has not failed. */
  get opening() {
    return this.waiting !== undefined && this.picks.failed !== this.waiting
  }

  get action(): Action {
    if (this.waiting) return this.opening ? "giveUp" : "tryAgain"
    if (this.idle) return "play"
    const { mode } = this.engine
    if (mode === "lead") return "cancel"
    if (mode === "drop") return "startRest"
    return mode === "paused" ? "resume" : "startSet"
  }

  /** The main button. A set gets a lead-in of at least `least` seconds. */
  act(least: number) {
    const { engine, picks, waiting } = this
    switch (this.action) {
      case "tryAgain":
        if (waiting) this.start(waiting)
        break
      case "giveUp":
        this.forget()
        break
      case "play":
        this.start(engine.track)
        break
      case "cancel":
        picks.leave(() => engine.cancel())
        break
      case "startRest":
        picks.leave(() => engine.startRest())
        break
      case "resume":
        this.resume()
        break
      case "startSet":
        engine.lead(least)
    }
  }

  /** The round play button. */
  toggle() {
    const { waiting } = this
    // It plays what is on the screen, also when that has failed before.
    if (waiting && !this.playing) this.start(waiting)
    else if (this.idle) this.start(this.engine.track)
    else if (this.engine.mode === "paused") this.resume()
    else this.engine.pause()
  }

  /** A track is tapped in the list or swiped to. Says whether the player opens for it. */
  pick(track: Track): boolean {
    const { engine, picks } = this
    if (this.live) {
      if (track === engine.track) picks.unqueue()
      else void picks.queue(track)
      return false
    }
    if (track === picks.pending && this.opening) return true
    if (track === engine.track && this.playing) this.forget()
    else this.start(track)
    return true
  }

  private start(track: Track) {
    this.engine.unlock()
    void this.picks.start(track)
  }

  /** Lets go of the track that was about to play. */
  forget() {
    if (this.picks.pending) this.picks.forget()
  }

  /** A pause ends a set, so a track that was picked in it plays now. */
  private resume() {
    this.picks.leave(() => this.engine.resume())
  }
}
