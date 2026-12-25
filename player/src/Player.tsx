import type { JSX } from "@solidjs/web"
import { debounce, throttle } from "@tanstack/pacer"
import { useQueryClient } from "@tanstack/solid-query"
import { createMemo, createSignal, flush, For, onSettled, Show, untrack } from "solid-js"

import { Button } from "~/components/ui/button"
import {
  Drawer,
  DrawerContent,
  DrawerDescription,
  DrawerFooter,
  DrawerHeader,
  DrawerTitle,
} from "~/components/ui/drawer"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "~/components/ui/dropdown-menu"
import { InputGroup, InputGroupAddon, InputGroupInput } from "~/components/ui/input-group"
import { Item, ItemContent, ItemDescription, ItemMedia, ItemTitle } from "~/components/ui/item"
import { Slider } from "~/components/ui/slider"
import { Spinner } from "~/components/ui/spinner"
import { cn } from "~/lib/utils"

import { against, BANDS, levelsAt } from "./bands"
import { Engine, type Mode } from "./engine"
import { dealer, type Flare, FLARES, LETTERS, power, suited, SWAPS, WORD } from "./flares"
import {
  ChevronDown,
  ChevronLeft,
  Library as LibraryIcon,
  Minus,
  Pause,
  Play,
  Plus,
  Search as SearchIcon,
  Sort,
  Timer,
  Undo2,
  X,
} from "./icons"
import { barAt, beats, FLARE_BARS, flareAt, lasts, tempoText } from "./lead-in"
import mark from "./logo/mark.png"
import { arrive, calm, face, iris, reorder, turn, watchExits } from "./motion"
import { allAudio, audioQuery, downloaded } from "./queries"
import { LEAD_IN, LeadInTarget, type Library, type Playlist, SortOrder, type Track } from "./schema"
import { load, save } from "./storage"
import { onSwipe, type Swipe } from "./swipe"
import { outdated } from "./update"
import { Ahead, Outline, Waveform } from "./wave"

const clock = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`
const ORDER: Record<SortOrder, string> = {
  added: "Date added",
  title: "Title",
  artist: "Artist",
  bpm: "BPM",
}
/** Saves once the slider has settled, not on every step of a drag. */
const saveTarget = debounce((seconds: number) => save("target", seconds), { wait: 250 })
const TABS = [
  ["library", "Library", LibraryIcon],
  ["search", "Search", SearchIcon],
  ["lead", "Lead-in", Timer],
] as const
type Tab = (typeof TABS)[number][0]

/** The tempo at a track's first drop, which is the one to sort by if it varies. */
const liftBpm = (t: Track) =>
  (t.grid.findLast((tempo) => tempo.bar <= t.drops[0].section[0]) ?? t.grid[0]).bpm

const Title = (p: { children: JSX.Element; side?: JSX.Element }) => (
  <div class="flex h-15 items-center justify-between px-4 pt-4">
    <h1 class="text-[26px] leading-8 font-extrabold tracking-[-0.02em]">{p.children}</h1>
    {p.side}
  </div>
)

/** Whether every word is in the title or artist, in any order. */
const matches = (t: Track, query: string) => {
  const text = `${t.title} ${t.artist}`.toLowerCase()
  return query
    .toLowerCase()
    .split(/\s+/)
    .every((word) => text.includes(word))
}

/** As 38:05, or 2:16:20 from an hour up. */
const total = (list: Track[]) => {
  const s = list.reduce((sum, t) => sum + t.duration, 0),
    h = Math.floor(s / 3600)
  return h ? `${h}:${clock(s % 3600).padStart(5, "0")}` : clock(s)
}

const Field = (p: {
  label: string
  placeholder: string
  value: string
  set: (v: string) => void
  class?: string
}) => (
  <InputGroup
    class={cn("mx-4 h-11 w-auto rounded-md border-0 bg-secondary dark:bg-secondary", p.class)}
  >
    <InputGroupAddon>
      <SearchIcon class="size-5" />
    </InputGroupAddon>
    <InputGroupInput
      type="search"
      aria-label={p.label}
      placeholder={p.placeholder}
      class="text-base md:text-base"
      value={p.value}
      onValueChange={(v: string) => p.set(v)}
    />
    <Show when={p.value}>
      <InputGroupAddon align="inline-end" class="pop" data-out="pop">
        <button
          type="button"
          aria-label="Clear search"
          class="-mr-2 grid size-11 place-items-center rounded-full text-sub outline-none hover:text-white focus-visible:outline-2 focus-visible:-outline-offset-4 focus-visible:outline-white"
          onClick={() => p.set("")}
        >
          <X class="size-5" />
        </button>
      </InputGroupAddon>
    </Show>
  </InputGroup>
)

const Nothing = (p: { query: string; children: JSX.Element }) => (
  <div class="swap px-4 pt-6">
    <p class="text-[17px] font-bold">Nothing matches “{p.query.trim()}”</p>
    <p class="mt-1 text-[15px] text-sub">{p.children}</p>
  </div>
)

const NOWHERE: Swipe = { move: () => {}, end: () => {} }
/** How the drop lands. After it, any flare goes, either way around. */
const LANDING: { kind: Flare; way: 1 | -1 } = { kind: "hoist", way: 1 }
const deal = dealer(FLARES)
/** Where the copies of the word go, in steps from it. */
const COPIES: { [flare in Flare]?: number[] } = { echo: [-2, -1, 1, 2], tunnel: [1, 2, 3] }
/** The rings that run out from the word, in beats from the bar line. */
const RINGS: { [flare in Flare]?: { late: number }[] } = {
  hoist: [{ late: 0 }, { late: 0.25 }, { late: 0.5 }],
  rings: [{ late: 0 }, { late: 1 }, { late: 2 }, { late: 3 }],
}
const Ring = (p: { late: string }) => (
  <span
    class="shock absolute top-[45%] left-1/2 -mt-[50cqmax] -ml-[50cqmax] size-[100cqmax] rounded-full border-current"
    style={{ "--late": p.late }}
    aria-hidden="true"
  />
)
/** The word of a set. Its four letters hop in turn, one on each beat of the bar. */
const Lift = (p: { flare: Flare; way: number }) => (
  <div
    class="absolute inset-x-0 top-[24%] bottom-[34%] grid place-items-center"
    style={{ "--way": p.way }}
    aria-hidden="true"
  >
    <span class={cn("block", WORD.includes(p.flare) && `flare-${p.flare}`)}>
      <span class="numeral lift pulse relative block">
        <For each={COPIES[p.flare] ?? []}>
          {(step) => (
            <span
              class={cn("copy absolute inset-0", `flare-${p.flare}`)}
              style={{ "--step": step, "--far": Math.abs(step) }}
            >
              Lift
            </span>
          )}
        </For>
        <For each={["L", "i", "f", "t"]}>
          {(letter, i) => (
            <span
              class={cn("letter", LETTERS.includes(p.flare) && `flare-${p.flare}`)}
              style={{
                "--nth": i(),
                "--odd": i() % 2 ? 1 : -1,
                "--hit": `var(--beat-${i() + 1})`,
              }}
            >
              {letter}
            </span>
          )}
        </For>
      </span>
    </span>
  </div>
)

/** Four bars, one for each beat of the bar, that jump as it is heard. */
const Levels = (p: { class: string; bar: string }) => (
  <span class={cn("flex items-end", p.class)} aria-hidden="true">
    <For each={[1, 2, 3, 4]}>
      {(beat) => (
        <span
          class={cn("level h-full rounded-[1px] bg-played", p.bar)}
          style={{ "--hit": `var(--beat-${beat})` }}
        />
      )}
    </For>
  </span>
)

const amount = (n: number) => `${n} ${n === 1 ? "track" : "tracks"}`

/** The covers of the first four tracks, or of one if there are fewer. */
const Cover = (p: { list: Track[]; class: string; id: string }) => (
  <span
    data-cover={p.id}
    class={cn(
      "relative z-10 grid shrink-0 overflow-hidden rounded-[5px]",
      p.list.length >= 4 && "grid-cols-2",
      p.class,
    )}
    aria-hidden="true"
  >
    <For each={p.list.slice(0, p.list.length >= 4 ? 4 : 1)}>
      {(t) => <img src={t.thumb} alt="" class="size-full object-cover" />}
    </For>
  </span>
)

export function Player(props: { tracks: Library["tracks"]; playlists: Library["playlists"] }) {
  // The library is read once per visit, so these never change.
  const tracks = untrack(() => props.tracks)
  const playlists = untrack(() => props.playlists)
  const byId = new Map(tracks.map((t) => [t.id, t]))
  const tracksOf = (p: Playlist) => p.tracks.flatMap((id) => byId.get(id) ?? [])
  const client = useQueryClient()
  const [mode, setMode] = createSignal<Mode>("rest")
  const [track, setTrack] = createSignal<Track>(tracks[0])
  /** Which of the track's drops the next set leads to, or the current one is on. */
  const [chosen, setChosen] = createSignal(0)
  const [next, setNext] = createSignal<{ track: Track; audio?: AudioBuffer } | undefined>(undefined)
  const [open, setOpen] = createSignal(false)
  /** Whether the mini player has had the player shrink into it. */
  const [caught, setCaught] = createSignal(false)
  const [tab, setTab] = createSignal<Tab>("library")
  const [sheet, setSheet] = createSignal(false)
  const [target, setTargetValue] = createSignal(load("target", LeadInTarget, LEAD_IN.fallback))
  const [query, setQuery] = createSignal("")
  const [order, setOrder] = createSignal<SortOrder>("added")
  /** The playlist that is open in the library. */
  const [playlist, setPlaylist] = createSignal<Playlist | undefined>(undefined)
  /** What is searched for in the open playlist. */
  const [within, setWithin] = createSignal("")
  /** A track that is about to play. It has the screen already, while the current one plays on. */
  const [pending, setPending] = createSignal<Track | undefined>(undefined)
  const [percent, setPercent] = createSignal(0)
  const [loading, setLoading] = createSignal<Track | undefined>(undefined)
  const [failed, setFailed] = createSignal<Track | undefined>(undefined)
  const [count, setCount] = createSignal(0)
  const [flare, setFlare] = createSignal(LANDING)
  const [time, setTime] = createSignal("0:30")
  const [est, setEst] = createSignal(30)
  /** What plays on the way to the rest loop, in a track that has just started. */
  const [before, setBefore] = createSignal<"Intro" | "Verse" | undefined>(undefined)
  const [playing, setPlaying] = createSignal(false)
  const [span, setSpan] = createSignal<readonly [number, number]>([0, 1])
  const wideQuery = matchMedia("(min-width: 56rem) and (min-height: 32rem)"),
    shortQuery = matchMedia("(orientation: landscape) and (max-height: 32rem)")
  const [wide, setWide] = createSignal(wideQuery.matches)
  const [short, setShort] = createSignal(shortQuery.matches)
  /** Which side the current track came from: 1 is the right, -1 the left, 0 neither. */
  const [side, setSide] = createSignal(0)
  /** The track that a swipe is pulling in, and the side it comes from. */
  const [peek, setPeek] = createSignal<{ track: Track; by: 1 | -1 } | undefined>(undefined)
  let root!: HTMLDivElement
  let rows!: HTMLDivElement
  let scroller!: HTMLDivElement
  let results!: HTMLDivElement
  let bar!: HTMLDivElement
  let main!: HTMLElement
  /** How far down the library was when a playlist was opened. */
  let left = 0
  /** The time to the drop, rounded like the button says it. The countdown never opens on more. */
  let promised = Infinity
  /** How much of the pending track the screen shows as loaded, 0 to 1. */
  let filled = 0
  /** The last flare that has come in the drop section, or none if it isn't playing. */
  let come: number | undefined
  let move: ((s: number) => void) | undefined
  const live = () => mode() === "lead" || mode() === "drop"
  const waiting = () => (live() ? undefined : pending())
  /** The track that has the screen. */
  const shown = createMemo(() => waiting() ?? track())
  /** Says which side a track comes from, just before it takes the screen. */
  const aim = (t: Track) => {
    const from = untrack(shown)
    if (t === from) return
    // The player that grows out over the library is enough movement by itself.
    const beside = wideQuery.matches || untrack(open)
    const listed = beside ? Math.sign(tracks.indexOf(t) - tracks.indexOf(from)) : 0
    const swiped = untrack(peek)
    const by = swiped?.track === t ? swiped.by : listed
    face(by)
    setSide(by)
  }
  const engine = new Engine(tracks[0], () => {
    if (engine.mode === "lead") {
      setSpan([engine.dropFrom, engine.dropAt])
      promised = Math.round(engine.dropAt - engine.now + engine.delay)
    }
    if (engine.mode === "drop")
      setSpan([engine.dropAt, engine.dropAt + lasts(engine.track, engine.drop.section)])
    aim(engine.track)
    setMode(engine.mode)
    setTrack(engine.track)
    setChosen(engine.chosen)
    setPlaying(engine.mode !== "paused")
  })
  if (import.meta.env.DEV) Object.assign(window, { engine })

  /** Whether the page can be opened anew: never while something plays or downloads. */
  const free = () => !document.hidden && !playing() && !loading() && !pending()
  const renew = async () => {
    if (free() && (await outdated({ version: 2, tracks, playlists })) && free()) location.reload()
  }
  const seen = () => void renew()
  onSettled(() => {
    let id = 0
    const unwatch = watchExits(root)
    const sized = () => {
      setWide(wideQuery.matches)
      setShort(shortQuery.matches)
    }
    document.addEventListener("visibilitychange", seen)
    wideQuery.addEventListener("change", sized)
    shortQuery.addEventListener("change", sized)
    // Four times a second is plenty for a number people read.
    const estimate = throttle(() => setEst(Math.round(engine.plan(target()).drop + engine.delay)), {
      wait: 250,
    })
    const tick = () => {
      // What is heard now, not what is being played, so that the screen matches the music.
      const now = engine.now - engine.delay
      if (engine.mode === "lead" && now >= engine.dropAt) engine.arrive()
      const at = engine.pos(now),
        t = engine.track,
        { rest, section } = engine.drop,
        sounding = playing()
      move?.(at)
      setTime(clock(at))
      setBefore(engine.before(at))
      const front =
        engine.mode === "lead"
          ? Math.max(0, now - engine.dropFrom) / (engine.dropAt - engine.dropFrom)
          : engine.mode === "drop"
            ? (Math.max(0, now - engine.dropAt) / lasts(t, section)) % 1
            : 0
      const coming = waiting()
      if (coming) {
        filled += ((downloaded.get(coming.id) ?? 0) - filled) * 0.14
        root.style.setProperty("--load", filled.toFixed(4))
        setPercent(Math.round(filled * 100))
      }
      const ring = coming
        ? filled
        : engine.mode === "lead" || engine.mode === "drop"
          ? front
          : engine.mode === "rest"
            ? (at - barAt(t, rest[0])) / lasts(t, rest)
            : engine.mode === "free"
              ? at / t.duration
              : 0
      root.style.setProperty("--front", front.toFixed(4))
      root.style.setProperty("--ring", Math.min(1, Math.max(0, ring)).toFixed(3))
      if (engine.mode === "lead") root.style.setProperty("--wash", front.toFixed(4))
      if (engine.mode === "drop") root.style.setProperty("--wash", "1")
      if (engine.mode !== "drop") {
        come = undefined
        setFlare(LANDING)
      } else if (!calm()) {
        const { nth, bar: first } = flareAt(t, section, at)
        if (nth !== come) {
          // As long as the beats are here, and as far in as the music already is.
          const start = barAt(t, first)
          root.style.setProperty("--beat-time", `${(lasts(t, [first, first + 1]) / 4).toFixed(4)}s`)
          root.style.setProperty("--missed", `${Math.max(0, at - start).toFixed(3)}s`)
          // What the music has more of in these bars picks the flare, and how big it is.
          const ends = barAt(t, Math.min(section[1], first + FLARE_BARS))
          const more = engine.spectrum && against(engine.spectrum, start, ends)
          root.style.setProperty("--power", more ? power(more).toFixed(2) : "1")
          if (come !== undefined)
            setFlare((last) => ({
              kind: deal(last.kind, more && suited(more)),
              way: Math.random() < 0.5 ? 1 : -1,
            }))
          come = nth
        }
      }
      const hits = sounding && !calm() ? beats(t, at) : [0, 0, 0, 0]
      root.style.setProperty("--beat", (Math.max(...hits) ** 3).toFixed(2))
      // In a set, the word also moves with what is heard in each band.
      const levels =
        engine.mode === "drop" && sounding && engine.spectrum && !calm()
          ? levelsAt(engine.spectrum, at)
          : { low: 0, mid: 0, high: 0 }
      for (const band of BANDS) root.style.setProperty(`--${band}`, levels[band].toFixed(2))
      hits.forEach((hit, i) => root.style.setProperty(`--beat-${i + 1}`, hit.toFixed(2)))
      if (engine.mode === "lead")
        setCount(Math.min(promised, Math.max(1, Math.ceil(engine.dropAt - now))))
      else if (engine.mode === "rest" || engine.mode === "free") estimate()
      id = requestAnimationFrame(tick)
    }
    untrack(tick)
    return () => {
      unwatch()
      document.removeEventListener("visibilitychange", seen)
      wideQuery.removeEventListener("change", sized)
      shortQuery.removeEventListener("change", sized)
      cancelAnimationFrame(id)
    }
  })

  const setTarget = (v: number) => {
    const x = Math.min(LEAD_IN.max, Math.max(LEAD_IN.min, v))
    setTargetValue(x)
    saveTarget(x)
  }
  const idle = () => !playing() && mode() !== "paused"
  /** The track on the screen is on its way. */
  const opening = () => waiting() !== undefined && failed() !== waiting()
  let wanted: Track | undefined
  /** Downloads a track, dropping any download that a newer pick has replaced. */
  const fetchAudio = async (t: Track) => {
    wanted = t
    setFailed(undefined)
    setLoading(t)
    await client.cancelQueries(allAudio)
    try {
      const audio = await client.query(audioQuery(t))
      return wanted === t ? audio : undefined
    } catch {
      if (wanted === t) setFailed(t)
      return undefined
    } finally {
      if (wanted === t) setLoading(undefined)
    }
  }
  /** Lets go of the track that was about to play. */
  const forget = () => {
    if (!pending()) return
    wanted = undefined
    void client.cancelQueries(allAudio)
    aim(track())
    setPending(undefined)
    setLoading(undefined)
    setFailed(undefined)
  }
  const close = () => {
    setCaught(true)
    setOpen(false)
  }
  const shut = () => {
    if (!opening()) setPending(undefined)
    close()
  }
  /** Moves the player between the mini player, at 1, and the whole screen, at 0. */
  const pull = (from: 0 | 1): Swipe => {
    // From the top of the screen to the top of the mini player.
    const way = main.clientHeight - 126
    root.dataset.drag = "sheet"
    return {
      move: (by) =>
        root.style.setProperty("--pull", Math.min(1, Math.max(0, from + by / way)).toFixed(4)),
      end: (reach) => {
        // Going back takes less than opening halfway.
        const far = Math.abs(reach) > way * 0.2 && Math.sign(reach) === (from ? -1 : 1)
        if (far && from) setOpen(true)
        else if (far) shut()
        flush()
        // It glides on from where the finger left it.
        delete root.dataset.drag
      },
    }
  }
  /** Pulls the cover aside for the track next to this one in the list. */
  const browse = (sign: number): Swipe | undefined => {
    if (live() || idle()) return undefined
    const by = sign < 0 ? 1 : -1
    const list = sorted().includes(shown()) ? sorted() : tracks
    const t = list[list.indexOf(shown()) + by]
    const width = main.clientWidth
    setPeek(t && { track: t, by })
    root.dataset.drag = "cover"
    return {
      move: (x) => {
        // Nothing more that way, so it hardly gives.
        const at = t ? Math.min(width, Math.max(0, x * -by)) * -by : x * 0.2
        root.style.setProperty("--aside", `${at}px`)
      },
      end: (reach) => {
        // A set may have started under the finger.
        if (t && !live() && reach * -by > width * 0.35) void start(t, false)
        flush()
        delete root.dataset.drag
        root.style.setProperty("--aside", "0px")
      },
    }
  }
  /** Swiping right goes back out of a playlist. */
  const back = (): Swipe => {
    root.dataset.drag = "page"
    return {
      move: (x) => {
        scroller.style.translate = `${Math.max(0, x) * 0.3}px`
      },
      end: (reach) => {
        delete root.dataset.drag
        const from = scroller.style.translate
        scroller.style.translate = ""
        if (reach > 90) openPlaylist(undefined)
        else if (!calm())
          scroller.animate([{ translate: from }, { translate: "0px" }], {
            duration: 300,
            easing: "ease-out",
          })
      },
    }
  }
  const start = async (t: Track, show: boolean) => {
    engine.unlock()
    // The engine knows at once that a set is over. The signals say so a moment later.
    const lifting = () => engine.mode === "lead" || engine.mode === "drop"
    const ready = client.getQueryData(audioQuery(t).queryKey) !== undefined
    if (!ready && !lifting()) {
      filled = 0
      aim(t)
      setPending(t)
    }
    if (show) setOpen(true)
    const began = performance.now()
    const audio = await fetchAudio(t)
    if (!audio) return
    if (!ready) {
      // Time for the bars to fill, and for the eye to have seen them.
      downloaded.set(t.id, 1)
      await new Promise((done) => setTimeout(done, Math.max(300, began + 600 - performance.now())))
      if (wanted !== t) return
    }
    // A set may have started during the download. Never interrupt it.
    if (lifting()) setNext({ track: t, audio })
    else engine.play(t, audio)
    setPending(undefined)
  }
  const queue = async (t: Track) => {
    setNext({ track: t })
    const audio = await fetchAudio(t)
    // By now it may have been swapped, taken back, or started.
    if (next()?.track !== t) return
    setNext(audio && { track: t, audio })
  }
  /** Leaves the lead-in or set, for the next track if one was picked. */
  const leave = (stay: () => void) => {
    const n = next()
    setNext(undefined)
    if (n?.audio) engine.play(n.track, n.audio)
    else {
      stay()
      if (n) void start(n.track, false)
    }
  }
  const pick = (t: Track) => {
    if (live()) {
      if (t === track() || t === next()?.track) setNext(undefined)
      else void queue(t)
      return
    }
    if (t === pending() && opening()) {
      setOpen(true)
      return
    }
    if (t === track() && playing()) {
      forget()
      setOpen(true)
      return
    }
    void start(t, true)
  }
  const toggle = () => {
    if (idle()) void start(track(), false)
    else if (mode() === "paused") engine.resume()
    else engine.pause()
  }
  const action = createMemo(() => {
    const coming = waiting()
    if (coming)
      return failed() === coming
        ? {
            label: "Try again",
            variant: "default" as const,
            run: () => void start(coming, false),
          }
        : {
            label: "Cancel",
            variant: "secondary" as const,
            run: () => {
              forget()
              if (!wide()) close()
            },
          }
    if (idle())
      return { label: "Play", variant: "default" as const, run: () => void start(track(), false) }
    switch (mode()) {
      case "lead":
        return {
          label: "Cancel",
          variant: "secondary" as const,
          run: () => leave(() => engine.cancel()),
        }
      case "drop":
        return {
          label: "Start rest",
          variant: "default" as const,
          run: () => leave(() => engine.startRest()),
        }
      case "paused":
        return { label: "Resume", variant: "default" as const, run: () => engine.resume() }
      case "rest":
      case "free":
        return { label: "Start set", variant: "default" as const, run: () => engine.lead(target()) }
    }
  })
  const state = () =>
    waiting()
      ? opening()
        ? "Loading"
        : "Couldn’t load"
      : idle()
        ? "Ready"
        : {
            rest: before() ?? "Rest loop",
            free: "Playing from here",
            lead: "Lead-in",
            drop: "Set",
            paused: "Paused",
          }[mode()]
  const status = createMemo(() => {
    const n = next(),
      drops = track().drops.length
    if (n) return `Next: ${n.track.title}`
    return live() && drops > 1 ? `${state()}, drop ${chosen() + 1} of ${drops}` : state()
  })
  const sorted = createMemo(() => {
    const o = order(),
      p = playlist(),
      list = p ? tracksOf(p) : tracks
    return o === "added"
      ? list
      : list.toSorted((a, b) => (o === "bpm" ? liftBpm(a) - liftBpm(b) : a[o].localeCompare(b[o])))
  })
  const listed = createMemo(() => {
    const q = within().trim()
    return q ? sorted().filter((t) => matches(t, q)) : sorted()
  })
  const orderName = (o: SortOrder) => (o === "added" && playlist() ? "Playlist order" : ORDER[o])
  const cover = (id: string) => scroller.querySelector<HTMLElement>(`[data-cover="${id}"]`)
  /** Goes into a playlist, which grows out of its cover, or back out. */
  const openPlaylist = (p: Playlist | undefined) => {
    const id = String((p ?? playlist())?.id)
    if (p) left = scroller.scrollTop
    const change = () => {
      setWithin("")
      setPlaylist(p)
      flush()
      scroller.scrollTop = p ? 0 : left
    }
    iris(scroller, change, () => cover(id), p !== undefined)
    if (p) arrive(rows, 0, 40)
  }
  /** Goes to another tab. Its page comes from the side the tab is on. */
  const go = (id: Tab) => {
    if (id === tab()) return
    const place = (t: Tab) => TABS.findIndex(([other]) => other === t)
    const by = Math.sign(place(id) - place(tab())) * 40
    const change = () => {
      setTab(id)
      flush()
    }
    turn(scroller, change, -by, 0)
    arrive(scroller, by, 0)
  }
  const sort = (o: SortOrder) =>
    reorder(rows, () => {
      setOrder(o)
      flush()
    })
  const searchWithin = (q: string) =>
    reorder(rows, () => {
      setWithin(q)
      flush()
    }, [bar])
  const search = (q: string) => {
    const change = () => {
      setQuery(q)
      flush()
    }
    // Between the artists and the matches it is another page, and otherwise the same list.
    if (!q.trim() === !query().trim()) reorder(results, change)
    else {
      turn(results, change, 0, 0)
      arrive(results, 0, 20)
    }
  }
  const found = createMemo(() => {
    const q = query().trim()
    return tracks.filter((t) => matches(t, q))
  })
  const artists = [...Map.groupBy(tracks, (t) => t.artist)].toSorted(([a], [b]) =>
    a.localeCompare(b),
  )

  /** White play circle; the orange ring is how much of the loop has played. */
  const PlayCircle = (p: { class: string; onOrange?: boolean }) => (
    <button
      type="button"
      aria-label={playing() ? "Pause" : "Play"}
      disabled={opening()}
      onClick={toggle}
      class={cn(
        "relative grid shrink-0 place-items-center rounded-full outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white",
        p.class,
      )}
    >
      <svg
        class="absolute inset-0 size-full -rotate-90"
        viewBox="0 0 48 48"
        fill="none"
        stroke-width="4"
        aria-hidden="true"
      >
        <circle
          cx="24"
          cy="24"
          r="22"
          class={cn(
            "transition-colors duration-300",
            p.onOrange ? "stroke-black/25" : "stroke-white/20",
          )}
        />
        <circle
          cx="24"
          cy="24"
          r="22"
          pathLength="100"
          class={cn(
            "ring transition-colors duration-300",
            p.onOrange ? "stroke-black" : "stroke-played",
          )}
        />
      </svg>
      <span class="grid size-[80%] place-items-center rounded-full bg-white text-black hover:bg-neutral-200">
        <span
          class="flip grid size-full place-items-center"
          data-on={playing() || opening() ? undefined : ""}
        >
          <Play class="ml-[6%] size-1/2" />
        </span>
        <span class="flip grid size-full place-items-center" data-on={playing() ? "" : undefined}>
          <Pause class="size-1/2" />
        </span>
        <span class="flip grid size-full place-items-center" data-on={opening() ? "" : undefined}>
          <Show when={opening()}>
            <Spinner class="size-1/2" />
          </Show>
        </span>
      </span>
    </button>
  )
  const Tracks = (p: { list: Track[]; none: JSX.Element }) => (
    <For each={p.list} fallback={p.none}>
      {(t) => {
        const on = () => t === track() && !idle()
        return (
          <Item
            as="button"
            type="button"
            class={cn(
              "w-full flex-nowrap gap-3 rounded-none border-0 px-4 py-2 text-left hover:bg-white/5 focus-visible:ring-inset active:bg-white/10",
              on() && wide() && "bg-white/8",
            )}
            aria-current={on() ? "true" : undefined}
            onClick={() => pick(t)}
          >
            <ItemMedia variant="image" class="relative size-16 rounded-[5px]">
              <img src={t.thumb} alt="" width="64" height="64" />
              <Show when={on() || loading() === t}>
                <span
                  data-out="fade"
                  class="absolute inset-0 grid animate-appear place-items-center bg-black/60"
                >
                  <Show
                    when={loading() !== t}
                    fallback={
                      <span class="pop" data-out="pop">
                        <Spinner class="size-6" />
                      </span>
                    }
                  >
                    <Levels class="pop h-5 gap-[3px]" bar="w-[3px]" />
                  </Show>
                </span>
              </Show>
            </ItemMedia>
            <ItemContent class="min-w-0 gap-0">
              <ItemTitle class="block w-full truncate text-[15px] leading-[21px] font-bold">
                {t.title}
              </ItemTitle>
              <ItemDescription class="truncate text-[15px] leading-[21px] text-sub">
                {t.artist}
              </ItemDescription>
              <span class="relative flex items-center gap-1.5 text-[13px] leading-[21px] text-sub tabular-nums">
                <Show
                  when={t === next()?.track}
                  fallback={
                    <Show
                      when={t === failed()}
                      fallback={
                        <span class="swap flex gap-1.5" data-out="swap">
                          {clock(t.duration)}
                          <span aria-hidden="true">·</span>
                          {tempoText(t)}
                        </span>
                      }
                    >
                      <span class="swap font-bold text-white" data-out="swap">
                        Couldn’t load. Tap to try again
                      </span>
                    </Show>
                  }
                >
                  <span class="swap font-bold text-white" data-out="swap">
                    Plays after this set
                  </span>
                </Show>
              </span>
            </ItemContent>
          </Item>
        )
      }}
    </For>
  )
  const LeadIn = () => (
    <div class="px-4">
      <div class="flex items-center justify-between py-6">
        <Button
          variant="secondary"
          size="icon-touch"
          class="size-14"
          aria-label="Five seconds less"
          disabled={target() <= LEAD_IN.min}
          onClick={() => setTarget(target() - LEAD_IN.step)}
        >
          <Minus />
        </Button>
        <p class="flex items-baseline gap-1.5">
          <span class="text-[88px] leading-none font-extrabold tracking-[-0.04em] tabular-nums">
            <For each={[target()]}>{(n) => <span class="tick inline-block">{n}</span>}</For>
          </span>
          <span class="text-lg font-bold text-sub">s</span>
        </p>
        <Button
          variant="secondary"
          size="icon-touch"
          class="size-14"
          aria-label="Five seconds more"
          disabled={target() >= LEAD_IN.max}
          onClick={() => setTarget(target() + LEAD_IN.step)}
        >
          <Plus />
        </Button>
      </div>
      <Slider
        class="py-4"
        thumbLabels={["Shortest lead-in in seconds"]}
        min={LEAD_IN.min}
        max={LEAD_IN.max}
        step={LEAD_IN.step}
        value={[target()]}
        onValueChange={([v]: number[]) => {
          if (v !== undefined) setTarget(v)
        }}
      />
      <div class="flex justify-between text-[13px] text-sub tabular-nums">
        <span>{LEAD_IN.min} s</span>
        <span>{LEAD_IN.max} s</span>
      </div>
    </div>
  )
  const SortMenu = () => (
    <DropdownMenu>
      <DropdownMenuTrigger
        class="relative -mr-2 flex h-11 items-center gap-1.5 rounded-full px-2 text-[15px] text-sub outline-none hover:text-white focus-visible:outline-2 focus-visible:outline-white [&_svg]:size-4"
        aria-label={`Sort by ${orderName(order())}`}
      >
        <For each={[orderName(order())]}>
          {(name) => (
            <span class="swap" data-out="swap">
              {name}
            </span>
          )}
        </For>
        <Sort />
      </DropdownMenuTrigger>
      <DropdownMenuContent class="dark min-w-44">
        <For each={SortOrder.options}>
          {(o) => (
            <DropdownMenuItem
              class={cn("h-10 text-[15px] text-sub", o === order() && "font-bold text-white")}
              onClick={() => sort(o)}
            >
              {orderName(o)}
            </DropdownMenuItem>
          )}
        </For>
      </DropdownMenuContent>
    </DropdownMenu>
  )
  const Browse = () => (
    <section
      aria-label="Browse"
      class="relative flex h-full min-h-0 flex-col overflow-x-clip pt-[env(safe-area-inset-top)]"
    >
      <Show when={wide()}>
        <nav class="flex items-center gap-6 border-b px-4 pt-3" aria-label="Sections">
          <img src={mark} alt="Strength DJ" class="mr-1 h-6" />
          <For each={TABS}>
            {([id, name]) => (
              <button
                type="button"
                aria-current={tab() === id ? "page" : undefined}
                class={cn(
                  "relative -mb-px h-11 text-[15px] font-bold outline-none after:absolute after:inset-x-0 after:bottom-0 after:h-0.5 after:bg-played after:transition-transform after:duration-300 after:ease-out focus-visible:outline-2 focus-visible:outline-white",
                  tab() === id ? "after:scale-x-100" : "text-sub after:scale-x-0 hover:text-white",
                )}
                onClick={() => go(id)}
              >
                {name}
              </button>
            )}
          </For>
        </nav>
      </Show>
      <div
        ref={(element) => {
          scroller = element
          onSwipe(element, (axis, sign) =>
            axis === "x" && sign > 0 && tab() === "library" && playlist() ? back() : undefined,
          )
        }}
        class={cn(
          "relative isolate min-h-0 flex-1 touch-pan-y overflow-y-auto overscroll-contain bg-background",
          wide() ? "pb-4" : "pb-24",
        )}
      >
        <Show when={tab() === "library"}>
          <Show
            when={playlist()}
            fallback={
              <>
                <Title side={<Show when={!playlists.length}>{<SortMenu />}</Show>}>
                  <span class="flex items-center gap-3">
                    <Show when={!wide()}>
                      <img src={mark} alt="" class="h-6" />
                    </Show>
                    Library
                  </span>
                </Title>
                <Show when={playlists.length}>
                  <h2 class="px-4 pt-4 pb-1 text-[17px] font-bold">Playlists</h2>
                  <For each={playlists}>
                    {(p) => (
                      <button
                        type="button"
                        class="flex w-full items-center gap-3 px-4 py-2 text-left outline-none hover:bg-white/5 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white active:bg-white/10"
                        onClick={() => openPlaylist(p)}
                      >
                        <Cover id={String(p.id)} list={tracksOf(p)} class="size-16" />
                        <span class="min-w-0">
                          <span class="block truncate text-[15px] leading-[21px] font-bold">
                            {p.name}
                          </span>
                          <span class="block text-[13px] leading-[21px] text-sub">
                            {amount(p.tracks.length)}
                          </span>
                        </span>
                      </button>
                    )}
                  </For>
                  <div class="flex items-center justify-between px-4 pt-3">
                    <h2 class="text-[17px] font-bold">All tracks</h2>
                    <SortMenu />
                  </div>
                </Show>
              </>
            }
          >
            {(p) => (
              <div class="relative">
                <div class="animate-appear px-4 pt-3">
                  <button
                    type="button"
                    aria-label="Back to library"
                    style={{ "--lean": "-5px 0" }}
                    class="lean grid size-11 place-items-center rounded-full bg-secondary pr-0.5 outline-none hover:bg-white/20 focus-visible:outline-2 focus-visible:outline-white"
                    onClick={() => openPlaylist(undefined)}
                  >
                    <ChevronLeft class="size-6" />
                  </button>
                </div>
                <Field
                  label={`Search in ${p().name}`}
                  placeholder="Search"
                  value={within()}
                  set={searchWithin}
                  class="mt-3 rounded-full"
                />
                {/* While searching, the matches move up to where the keyboard leaves room. */}
                <Show when={!within().trim()}>
                  <div
                    data-out="fade"
                    class="flex animate-appear flex-col items-center bg-linear-to-b from-transparent via-white/20 to-transparent px-4 pt-8 pb-6 text-center"
                  >
                    <div class="relative -translate-x-6">
                      <span class="record absolute inset-y-1 left-[45%] aspect-square">
                        <span
                          class="spin block size-full rounded-full bg-[conic-gradient(transparent,rgb(255_255_255/.22)_8%,transparent_17%_50%,rgb(255_255_255/.22)_58%,transparent_67%),radial-gradient(circle,#121212_0_3%,#f50_3.5%_16%,#1b1b1b_16.5%_24%,#2a2a2a_24.5%,#161616_36%,#2a2a2a_36.5%,#161616_50%,#2a2a2a_50.5%,#161616_62%,#222_62.5%)]"
                          data-on={playing() && p().tracks.includes(track().id) ? "" : undefined}
                          aria-hidden="true"
                        />
                      </span>
                      <Cover id="open" list={tracksOf(p())} class="size-44 rounded-none" />
                    </div>
                    <h1 class="mt-6 line-clamp-2 animate-appear text-[26px] leading-8 font-extrabold tracking-[-0.02em]">
                      {p().name}
                    </h1>
                    <p class="mt-1 text-[15px] text-white/80 tabular-nums">
                      {amount(p().tracks.length)} · {total(tracksOf(p()))}
                    </p>
                  </div>
                </Show>
                <div ref={bar} class="flex justify-end px-4 pt-2">
                  <SortMenu />
                </div>
              </div>
            )}
          </Show>
          <div ref={rows} class="relative pt-2">
            <Tracks
              list={listed()}
              none={
                <Nothing query={within()}>
                  Only this playlist is searched. The Search tab has every track.
                </Nothing>
              }
            />
          </div>
        </Show>
        <Show when={tab() === "search"}>
          <Title>Search</Title>
          <Field
            label="Search tracks"
            placeholder="Title or artist"
            value={query()}
            set={search}
            class="my-3"
          />
          <div class="relative">
            <div ref={results} class="relative">
              <Show
                when={query().trim()}
                fallback={
                  <>
                    <h2 class="px-4 pt-3 pb-1 text-[17px] font-bold">Artists</h2>
                    <For each={artists}>
                      {([a, own]) => (
                        <button
                          type="button"
                          class="flex w-full items-center gap-3 px-4 py-2 text-left outline-none hover:bg-white/5 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white"
                          onClick={() => search(a)}
                        >
                          <img
                            src={own.at(-1)?.thumb}
                            alt=""
                            class="size-14 rounded-full object-cover"
                          />
                          <span class="min-w-0">
                            <span class="block truncate text-[15px] leading-[21px] font-bold">
                              {a}
                            </span>
                            <span class="block text-[13px] leading-[21px] text-sub">
                              {amount(own.length)}
                            </span>
                          </span>
                        </button>
                      )}
                    </For>
                  </>
                }
              >
                <Tracks
                  list={found()}
                  none={
                    <Nothing query={query()}>
                      Check the spelling, or search for part of the title.
                    </Nothing>
                  }
                />
              </Show>
            </div>
          </div>
        </Show>
        <Show when={tab() === "lead"}>
          <Title>Lead-in</Title>
          <p class="px-4 pt-2 text-[15px] leading-[22px] text-sub">
            You get at least this long from Start set to the drop. It can be a few seconds more,
            because the music only changes on a 4-bar line.
          </p>
          <LeadIn />
          <Show when={!idle() && !live()}>
            <div data-out="fade" class="swap mx-4 mt-8 flex items-center gap-3 border-t pt-4">
              <img src={track().thumb} alt="" class="size-12 rounded-[5px]" />
              <p class="text-[15px] leading-[21px] text-sub">
                <span class="font-bold text-white">{track().title}</span>
                <br />
                Start set now and the drop lands in {est()} s
              </p>
            </div>
          </Show>
        </Show>
      </div>
    </section>
  )

  /** One face of the gym clock. Drawn twice: as is, and in black on orange up to the front. */
  const Face = (p: { ink: string; soft: string; enter?: boolean }) => (
    <>
      <div class="absolute inset-x-0 top-[24%] bottom-[34%] grid place-items-center">
        <Show when={mode() === "lead"} fallback={null}>
          <For each={[count()]}>
            {(n) => (
              <span
                // The last ones come down harder and harder, each knocking the one before away.
                class={cn("numeral", n <= 3 ? "slam" : "tick")}
                data-out={n <= 4 ? "knock" : undefined}
                style={{
                  "--from": n <= 3 ? 2.5 - n * 0.35 : 1.04,
                  "--tilt": `${n % 2 ? -7 : 7}deg`,
                }}
              >
                {n}
              </span>
            )}
          </For>
        </Show>
      </div>
      <div class="absolute inset-x-0 bottom-0 h-[30%]">
        <Ahead
          engine={engine}
          from={span()[0]}
          to={span()[1]}
          ink={p.ink}
          soft={p.soft}
          enter={p.enter ?? false}
        />
      </div>
    </>
  )
  const kind = () => flare().kind
  const way = () => flare().way
  const Clock = () => (
    <div class={cn("clock absolute inset-0", mode() === "drop" ? "text-black" : "text-white")}>
      <Show
        when={mode() === "lead"}
        fallback={<Face ink="rgba(0,0,0,.35)" soft="rgba(0,0,0,.18)" />}
      >
        <Face ink="#fff" soft="rgba(255,255,255,.45)" enter />
      </Show>
      <div class="front absolute inset-0 text-black" aria-hidden="true">
        <Face ink="#000" soft="rgba(0,0,0,.5)" enter />
      </div>
      <Show when={mode() === "drop"}>
        <Lift flare={kind()} way={way()} />
        {/* The same in orange on black, which opens up over it for a bar. */}
        <div
          class={cn(
            "inverse absolute inset-0 bg-[#121212] text-played",
            SWAPS.includes(kind()) && `flare-${kind()}`,
          )}
          style={{ "--way": way(), "--at": way() > 0 ? "45%" : "100%" }}
          aria-hidden="true"
        >
          <Face ink="rgba(255,85,0,.4)" soft="rgba(255,85,0,.2)" />
          <div class="front absolute inset-0">
            <Face ink="#f50" soft="rgba(255,85,0,.5)" />
          </div>
          <Lift flare={kind()} way={way()} />
        </div>
      </Show>
      <Show when={mode() === "drop"}>
        <For each={RINGS[kind()] ?? []}>
          {({ late }) => (
            <Ring late={`calc(${late} * var(--beat-time, .5s) - var(--missed, 0s))`} />
          )}
        </For>
      </Show>
      <For each={mode() === "lead" && count() <= 3 ? [count()] : []}>
        {() => <Ring late="0s" />}
      </For>
      <span class="sr-only" role="timer">
        {mode() === "lead" ? `${count()} seconds to the drop` : "Set"}
      </span>
    </div>
  )
  const Card = () => (
    <section
      aria-label="Now playing"
      class={cn(
        "slider relative min-h-0 flex-1 overflow-hidden rounded-[20px] bg-card",
        short() && "rounded-l-none",
        mode() === "lead" && "brace",
        mode() === "drop" && kind() === "hoist" && "kick",
      )}
    >
      <For each={peek()?.track === shown() ? [] : [peek()]}>
        {(beside) => (
          <Show when={beside}>
            {(it) => (
              <img
                src={it().track.cover}
                alt=""
                class="slides absolute inset-0 size-full object-cover"
                style={{
                  transform: `translateX(${it().by * 100}%)`,
                  background: `center / cover url("${it().track.thumb}")`,
                }}
              />
            )}
          </Show>
        )}
      </For>
      <For each={[shown()]}>
        {(t) => (
          <img
            src={t.cover}
            alt=""
            data-out="cover"
            class={cn(
              "slides absolute inset-0 size-full object-cover",
              untrack(side) ? "push-in" : "cover-in",
            )}
            // The small one is here already, and stands in until this one is.
            style={{ "--way": untrack(side), background: `center / cover url("${t.thumb}")` }}
          />
        )}
      </For>
      <div class="absolute inset-x-0 bottom-0 h-56 bg-[linear-gradient(to_top,rgb(0_0_0/.82),rgb(0_0_0/.7)_45%,rgb(0_0_0/.5)_66%,rgb(0_0_0/.2)_84%,transparent)]" />
      {/* Always there, so that a set can fade in and out over the cover. */}
      <div
        class={cn(
          "absolute inset-0 bg-[#121212] transition-opacity ease-out",
          live()
            ? "dim opacity-90 duration-0"
            : cn("soft duration-400", waiting() ? "opacity-75" : "opacity-0"),
        )}
      />
      <div class="wash absolute inset-0 bg-played" data-off={live() ? undefined : ""} />
      <Show when={mode() === "lead"}>
        <span
          class="burst absolute -bottom-[60vmax] left-1/2 -ml-[60vmax] size-[120vmax] rounded-full bg-played"
          aria-hidden="true"
        />
      </Show>
      <Show when={live()}>
        <div class="absolute inset-0" data-out="fall">
          <Clock />
        </div>
      </Show>
      <div class="absolute top-4 right-4 left-[max(1rem,env(safe-area-inset-left))] flex items-start justify-between gap-6 wide:top-6 wide:right-6 wide:left-6">
        <div class="relative min-w-0 pl-[.5em] text-[17px] wide:text-2xl">
          <For each={[shown()]}>
            {(t) => (
              <div class="title-in" data-out="title" style={{ "--way": untrack(side) }}>
                <h1 class="line-clamp-3 font-bold">
                  <span class="label text-white">{t.title}</span>
                </h1>
                <p class="font-bold">
                  <span class="label text-[#b8b8b8]">{t.artist}</span>
                </p>
              </div>
            )}
          </For>
          <For each={[status()]}>
            {(text) => (
              <p class="swap mt-1 text-[15px]" data-out="swap">
                <span class="label text-[#b8b8b8]">
                  <Levels class="mr-2 inline-flex h-3 gap-[2px] align-[-1px]" bar="w-[2.5px]" />
                  {text}
                  {text === "Loading" ? ` ${percent()}%` : ""}
                </span>
              </p>
            )}
          </For>
        </div>
        <Show when={!wide()}>
          <div class="relative flex shrink-0 flex-col items-center gap-3">
            <Button
              variant="onArt"
              size="icon-touch"
              class="lean"
              style={{ "--lean": "0 5px" }}
              aria-label="Show library"
              onClick={shut}
            >
              <ChevronDown class="size-6" />
            </Button>
            <Show when={!live() && !waiting()}>
              <Button
                variant="onArt"
                size="icon-touch"
                data-out="pop"
                class="pop flex-col gap-0 text-[11px] leading-3 font-bold tabular-nums"
                aria-label={`Lead-in, at least ${target()} seconds`}
                onClick={() => setSheet(true)}
              >
                <Timer class="size-[18px]" />≥ {target()} s
              </Button>
            </Show>
          </div>
        </Show>
      </div>
      <For each={waiting() ? [waiting()] : []}>
        {(t) => (
          <div
            data-out="sink"
            class="absolute inset-x-0 top-[38%] h-[30%]"
            role="progressbar"
            aria-label={`Loading ${t?.title}`}
            aria-valuenow={percent()}
          >
            <Show when={t}>
              {(song) => (
                <div class="rise absolute inset-0 origin-[50%_64%]">
                  <Outline track={song()} ink="rgba(255,255,255,.4)" soft="rgba(255,255,255,.2)" />
                  <div class="loaded absolute inset-0">
                    <Outline track={song()} ink="#f50" soft="rgba(255,170,128,.8)" />
                  </div>
                </div>
              )}
            </Show>
          </div>
        )}
      </For>
      <Show when={!live() && !waiting()}>
        <div data-out="sink" class={cn("absolute inset-x-0", short() ? "bottom-3" : "bottom-7")}>
          <div class="relative h-[134px]">
            <For each={[track()]}>
              {(t) => (
                <div data-out="sink" class="w-full">
                  <Waveform
                    engine={engine}
                    track={t}
                    chosen={t === track() ? chosen() : 0}
                    seekable={playing()}
                    ref={(f) => {
                      move = f
                    }}
                  />
                </div>
              )}
            </For>
          </div>
          <span class="pointer-events-none absolute top-[94px] left-1/2 flex h-[22px] -translate-x-1/2 -translate-y-1/2 items-center gap-2 bg-black px-2 text-[13px] font-bold tabular-nums">
            {time()}
            <span class="h-3 w-px bg-white/30" />
            <For each={[clock(track().duration)]}>
              {(length) => (
                <span class="swap text-[#a0a0a0]" data-out="swap">
                  {length}
                </span>
              )}
            </For>
          </span>
        </div>
        <div
          class={cn(
            "absolute flex gap-2",
            short()
              ? "bottom-[160px] left-4"
              : "inset-x-4 bottom-[180px] flex-col-reverse items-center wide:inset-x-6 wide:flex-row",
          )}
        >
          {/* In this order, neither moves when the other comes or goes. */}
          <For each={playing() && !waiting() && track().drops.length > 1 ? [track()] : []}>
            {(t) => (
              <div
                role="group"
                aria-label="Drop for the next set"
                data-out="pop"
                class="pop relative grid auto-cols-fr grid-flow-col rounded-full bg-black"
              >
                <span
                  class="absolute inset-y-0 left-0 rounded-full bg-played transition-transform duration-400 ease-spring"
                  style={{
                    width: `${100 / t.drops.length}%`,
                    transform: `translateX(${chosen() * 100}%)`,
                  }}
                  aria-hidden="true"
                />
                <For each={t.drops}>
                  {(_, i) => (
                    <button
                      type="button"
                      aria-pressed={i() === chosen() ? "true" : "false"}
                      class={cn(
                        "relative h-11 rounded-full px-4 text-[15px] font-bold outline-none focus-visible:outline-2 focus-visible:outline-white",
                        i() === chosen() ? "text-black" : "text-sub hover:text-white",
                      )}
                      onClick={() => engine.choose(i())}
                    >
                      Drop {i() + 1}
                    </button>
                  )}
                </For>
              </div>
            )}
          </For>
          <Show when={mode() === "free" && playing()}>
            <Button
              variant="onArt"
              size="touch"
              class="pop"
              data-out="pop"
              onClick={() => engine.back()}
            >
              <Undo2 />
              Back to rest loop
            </Button>
          </Show>
        </div>
      </Show>
    </section>
  )
  const Controls = () => (
    <div
      class={cn(
        "relative flex shrink-0 items-center gap-3",
        short()
          ? "w-[calc(13rem+env(safe-area-inset-right))] flex-col justify-center pr-[max(1rem,env(safe-area-inset-right))] pl-4"
          : "px-4 pt-4 pb-[max(1.25rem,env(safe-area-inset-bottom))] wide:px-1 wide:pt-3 wide:pb-0",
      )}
    >
      {/* Always there, so that the big button makes room for it instead of jumping. */}
      <div
        class={cn(
          "grid shrink-0 place-items-center transition-all duration-400 ease-spring",
          playing() && !waiting()
            ? "size-16"
            : cn("scale-50 opacity-0", short() ? "-mb-3 h-0 w-16" : "-mr-3 h-16 w-0"),
        )}
        inert={!playing() || waiting() !== undefined}
      >
        <PlayCircle class="size-16" />
      </div>
      <Button
        variant={action().variant}
        size="action"
        class={cn(
          "relative overflow-hidden [--press:.97]",
          short() ? "w-full flex-none" : "flex-1 wide:w-[min(20rem,45%)] wide:flex-none",
        )}
        onClick={() => action().run()}
      >
        <For each={[action().label]}>
          {(label) => (
            <span data-out="swap" class="swap flex items-center gap-[inherit]">
              {label}
              <Show when={!wide() && !short() && playing() && !live() && !waiting()}>
                <span class="font-medium text-neutral-600 tabular-nums">drop in {est()} s</span>
              </Show>
            </span>
          )}
        </For>
      </Button>
      <Show when={short() && playing() && !live() && !waiting()}>
        <p class="swap text-[15px] text-sub tabular-nums" data-out="fade">
          Drop in <span class="font-bold text-white">{est()} s</span>
        </p>
      </Show>
      <For each={wide() && playing() && !waiting() ? [live()] : []}>
        {(set) => (
          <p class="swap ml-2 text-[15px] text-sub tabular-nums" data-out="swap">
            {set ? (
              "Pick the next track any time"
            ) : (
              <>
                The drop lands <span class="font-bold text-white">{est()} s</span> after Start set
              </>
            )}
          </p>
        )}
      </For>
    </div>
  )
  const Mini = () => (
    <div
      ref={(element) =>
        onSwipe(element, (axis, sign) => (axis === "y" && sign < 0 ? pull(1) : undefined))
      }
      class={cn(
        "absolute inset-x-2 bottom-[calc(100%+0.375rem)] flex h-16 touch-none items-center gap-3 overflow-hidden rounded-full pr-2.5 pl-2.5 shadow-[0_8px_24px_rgb(0_0_0/.5)] ring-1 ring-white/15 transition-[background-color] duration-300 ease-out ring-inset",
        live() ? "bg-played text-black" : "bg-[#262626]",
        !open() && caught() && "caught",
      )}
    >
      <span
        class={cn("tinted absolute inset-0", live() ? "opacity-0" : "opacity-35")}
        style={{ "--tint": shown().color }}
      />
      <PlayCircle class="size-11" onOrange={live()} />
      <button
        type="button"
        class="relative min-w-0 flex-1 self-stretch rounded-lg text-left outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-current"
        aria-label={`Open ${shown().title}`}
        onClick={() => setOpen(true)}
      >
        {/* Taken by what they say and not by the words, or they would jump at every second. */}
        <For each={[mode() === "lead" ? "count" : shown().title]}>
          {(says) => (
            <span
              data-out="swap"
              class="swap block truncate text-[15px] leading-5 font-bold tabular-nums"
            >
              {says === "count" ? `Drop in ${count()} s` : says}
            </span>
          )}
        </For>
        <For
          each={[
            live()
              ? next()
                ? `Next: ${next()?.track.title}`
                : track().title
              : waiting()
                ? opening()
                  ? "Loading"
                  : "Couldn’t load"
                : track().artist,
          ]}
        >
          {(says) => (
            <span
              data-out="swap"
              class={cn(
                "swap block truncate text-[15px] leading-5",
                live() ? "text-black" : "text-[#c4c4c4]",
              )}
            >
              {says}
            </span>
          )}
        </For>
      </button>
      <Show when={!idle() || waiting()}>
        <Button
          variant={live() ? "onOrange" : "default"}
          size="touch"
          class="pop relative overflow-hidden"
          data-out="pop"
          onClick={() => action().run()}
        >
          <For each={[action().label]}>
            {(label) => (
              <span class="swap" data-out="swap">
                {label}
              </span>
            )}
          </For>
        </Button>
      </Show>
    </div>
  )

  return (
    <div
      ref={root}
      class={cn(
        "dark relative h-full animate-appear overflow-hidden bg-background text-foreground select-none",
        wide() && "grid grid-cols-[minmax(360px,420px)_1fr]",
      )}
    >
      <div
        class={cn(
          "behind flex h-full min-h-0 flex-col transition-[scale] duration-400 ease-out",
          !wide() && open() && "scale-94",
        )}
        inert={!wide() && open()}
      >
        <div class="min-h-0 flex-1">
          <Browse />
        </div>
        <Show when={!wide()}>
          <div class="relative shrink-0 bg-background pb-[env(safe-area-inset-bottom)]">
            <Mini />
            <nav class="relative grid h-14 grid-cols-3" aria-label="Sections">
              <span
                class="absolute top-0 left-0 flex w-1/3 justify-center transition-transform duration-400 ease-spring"
                style={{
                  transform: `translateX(${TABS.findIndex(([id]) => id === tab()) * 100}%)`,
                }}
                aria-hidden="true"
              >
                <span class="h-[3px] w-8 rounded-full bg-played" />
              </span>
              <For each={TABS}>
                {([id, name, Icon]) => (
                  <button
                    type="button"
                    aria-current={tab() === id ? "page" : undefined}
                    class={cn(
                      "flex flex-col items-center justify-center gap-0.5 rounded-lg text-xs outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-current [&_svg]:size-6",
                      tab() === id ? "font-bold text-white" : "text-sub",
                    )}
                    onClick={() => go(id)}
                  >
                    <span class={tab() === id ? "hop" : ""}>
                      <Icon />
                    </span>
                    {name}
                  </button>
                )}
              </For>
            </nav>
          </div>
        </Show>
      </div>
      <main
        ref={(element) => {
          main = element
          onSwipe(element, (axis, sign, from) => {
            if (wide()) return undefined
            // Up leads nowhere, but is no tap on the waveform either.
            if (axis === "y") return sign > 0 ? pull(0) : NOWHERE
            // Sideways is for seeking on the waveform.
            return from.closest('[role="slider"]') ? undefined : browse(sign)
          })
        }}
        class={cn(
          "flex h-full min-h-0 bg-background",
          short() ? "flex-row" : "flex-col",
          wide()
            ? "p-3"
            : cn(
                "sheet absolute inset-0 z-10 touch-none",
                !short() && "pt-[env(safe-area-inset-top)]",
              ),
        )}
        data-closed={wide() || open() ? undefined : ""}
        inert={!wide() && !open()}
      >
        <Card />
        <Controls />
        <Show when={!wide()}>
          <div class="skin pointer-events-none absolute inset-0 z-20 bg-played" />
        </Show>
      </main>
      <Drawer open={sheet()} onOpenChange={(o: boolean) => setSheet(o)}>
        <DrawerContent class="dark mx-auto max-w-lg text-foreground">
          <DrawerHeader>
            <DrawerTitle class="text-lg font-bold">Lead-in</DrawerTitle>
            <DrawerDescription class="text-[15px]">
              You get at least this long from Start set to the drop. It can be a few seconds more,
              because the music only changes on a 4-bar line.
            </DrawerDescription>
          </DrawerHeader>
          <LeadIn />
          <DrawerFooter>
            <Button size="action" onClick={() => setSheet(false)}>
              Done
            </Button>
          </DrawerFooter>
        </DrawerContent>
      </Drawer>
    </div>
  )
}
