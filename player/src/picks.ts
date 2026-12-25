// Which track plays next: what is being downloaded, and what waits for the lead-in or set to end.
import type { Track } from "./schema"

export type Next<Audio> = { track: Track; audio?: Audio }

export type Needs<Audio> = {
  /** Fetches a track, dropping any older download. */
  download: (track: Track) => Promise<Audio>
  /** Drops any download. */
  drop: () => void
  /** Whether a track can play without a wait. */
  ready: (track: Track) => boolean
  /** Whether a lead-in or set is going on, which nothing may interrupt. */
  lifting: () => boolean
  /** A track is about to take the screen, to be downloaded there. */
  coming: (track: Track) => void
  /** Waits for the screen to have shown a download that began at `began`. */
  shown: (track: Track, began: number) => Promise<void>
  play: (track: Track, audio: Audio) => void
}

export class Picks<Audio> {
  /** What plays after the lead-in or set. */
  next: Next<Audio> | undefined
  /** A track that is about to play. It has the screen already, while the current one plays on. */
  pending: Track | undefined
  loading: Track | undefined
  failed: Track | undefined
  /** Counts the picks, since the same track can be picked again before its download is done. */
  private latest = 0
  private running: { track: Track; audio: Promise<Audio> } | undefined

  constructor(
    private needs: Needs<Audio>,
    private changed: () => void,
  ) {}

  /** Downloads a track, or goes on with the download of it that is running. */
  private async fetch(track: Track): Promise<{ replaced: boolean; audio?: Audio }> {
    const pick = ++this.latest
    const run =
      this.running?.track === track ? this.running : { track, audio: this.needs.download(track) }
    this.running = run
    this.failed = undefined
    this.loading = track
    this.changed()
    let audio: Audio | undefined
    try {
      audio = await run.audio
    } catch {
      if (pick === this.latest) this.failed = track
    }
    if (this.running === run) this.running = undefined
    if (pick !== this.latest) return { replaced: true }
    this.loading = undefined
    this.changed()
    return { replaced: false, audio }
  }

  /** Plays a track as soon as it is here. */
  async start(track: Track) {
    const ready = this.needs.ready(track)
    if (!this.needs.lifting()) {
      // A set can also end with a pause, and then this replaces what was picked in it.
      this.next = undefined
      if (!ready) {
        this.needs.coming(track)
        this.pending = track
      }
    }
    const began = performance.now()
    const { audio } = await this.fetch(track)
    if (!audio) return
    if (!ready) {
      const pick = this.latest
      await this.needs.shown(track, began)
      if (pick !== this.latest) return
    }
    // A set may have started during the download. Never interrupt it.
    if (this.needs.lifting()) this.next = { track, audio }
    else this.needs.play(track, audio)
    this.pending = undefined
    this.changed()
  }

  /** Picks a track during a lead-in or set, or takes it back if it was picked already. */
  async queue(track: Track) {
    if (this.next?.track === track) {
      this.unqueue()
      return
    }
    this.next = { track }
    this.pending = undefined
    const { replaced, audio } = await this.fetch(track)
    // By now it may have been taken back.
    if (replaced || this.next?.track !== track) return
    this.next = audio && { track, audio }
    this.changed()
  }

  /** Stays on the current track after all. */
  unqueue() {
    this.next = undefined
    this.changed()
  }

  /** Leaves the lead-in or set, or a pause in one, for the next track if one was picked. */
  leave(stay: () => void) {
    const { next } = this
    this.next = undefined
    this.changed()
    if (next?.audio) this.needs.play(next.track, next.audio)
    else {
      stay()
      if (next) void this.start(next.track)
    }
  }

  /** Gives the screen back to the current track, but lets a download go on. */
  dismiss() {
    this.pending = undefined
    this.changed()
  }

  /** Lets go of the track that was about to play. */
  forget() {
    this.latest++
    this.running = undefined
    this.pending = this.loading = this.failed = undefined
    this.needs.drop()
    this.changed()
  }
}
