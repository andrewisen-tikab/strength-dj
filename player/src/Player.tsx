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

import { Engine, type Mode } from "./engine"
import {
  Bars,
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
import { barAt, beats, lasts, tempoText } from "./lead-in"
import mark from "./logo/mark.svg"
import { arrive, calm, fly, reorder } from "./motion"
import { allAudio, audioQuery } from "./queries"
import { LEAD_IN, LeadInTarget, type Library, type Playlist, SortOrder, type Track } from "./schema"
import { load, save } from "./storage"
import { outdated } from "./update"
import { Ahead, Waveform } from "./wave"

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
      <InputGroupAddon align="inline-end">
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
  <div class="px-4 pt-6">
    <p class="text-[17px] font-bold">Nothing matches “{p.query.trim()}”</p>
    <p class="mt-1 text-[15px] text-sub">{p.children}</p>
  </div>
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
  const [tab, setTab] = createSignal<Tab>("library")
  const [sheet, setSheet] = createSignal(false)
  const [target, setTargetValue] = createSignal(load("target", LeadInTarget, LEAD_IN.fallback))
  const [query, setQuery] = createSignal("")
  const [order, setOrder] = createSignal<SortOrder>("added")
  /** The playlist that is open in the library. */
  const [playlist, setPlaylist] = createSignal<Playlist | undefined>(undefined)
  /** What is searched for in the open playlist. */
  const [within, setWithin] = createSignal("")
  const [loading, setLoading] = createSignal<Track | undefined>(undefined)
  const [failed, setFailed] = createSignal<Track | undefined>(undefined)
  const [count, setCount] = createSignal(0)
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
  /** Once a set has started, the waveform grows back in when it returns. */
  const [returning, setReturning] = createSignal(false)
  let root!: HTMLDivElement
  let rows!: HTMLDivElement
  let scroller!: HTMLDivElement
  /** How far down the library was when a playlist was opened. */
  let left = 0
  /** The time to the drop, rounded like the button says it. The countdown never opens on more. */
  let promised = Infinity
  let move: ((s: number) => void) | undefined
  const engine = new Engine(tracks[0], () => {
    if (engine.mode === "lead") {
      setSpan([engine.dropFrom, engine.dropAt])
      setReturning(true)
      promised = Math.round(engine.dropAt - engine.now + engine.delay)
    }
    if (engine.mode === "drop")
      setSpan([engine.dropAt, engine.dropAt + lasts(engine.track, engine.drop.section)])
    setMode(engine.mode)
    setTrack(engine.track)
    setChosen(engine.chosen)
    setPlaying(engine.mode !== "paused")
  })
  if (import.meta.env.DEV) Object.assign(window, { engine })

  /** Whether the page can be opened anew: never while something plays or downloads. */
  const free = () => !document.hidden && !playing() && !loading()
  const renew = async () => {
    if (free() && (await outdated({ version: 2, tracks, playlists })) && free()) location.reload()
  }
  const seen = () => void renew()
  onSettled(() => {
    let id = 0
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
      const ring =
        engine.mode === "lead" || engine.mode === "drop"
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
      const hits = sounding && !calm() ? beats(t, at) : [0, 0, 0, 0]
      root.style.setProperty("--beat", (Math.max(...hits) ** 3).toFixed(2))
      hits.forEach((hit, i) => root.style.setProperty(`--beat-${i + 1}`, hit.toFixed(2)))
      if (engine.mode === "lead")
        setCount(Math.min(promised, Math.max(1, Math.ceil(engine.dropAt - now))))
      else if (engine.mode === "rest" || engine.mode === "free") estimate()
      id = requestAnimationFrame(tick)
    }
    untrack(tick)
    return () => {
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
  const live = () => mode() === "lead" || mode() === "drop"
  const idle = () => !playing() && mode() !== "paused"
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
  const start = async (t: Track, show: boolean) => {
    engine.unlock()
    const audio = await fetchAudio(t)
    if (!audio) return
    // A set may have started during the download. Never interrupt it.
    if (live()) {
      setNext({ track: t, audio })
      return
    }
    engine.play(t, audio)
    if (show) setOpen(true)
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
    if (t === track() && playing()) {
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
    idle()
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
  /** Goes into a playlist or back out. Its cover travels between the two pages. */
  const openPlaylist = (p: Playlist | undefined) => {
    const id = String((p ?? playlist())?.id)
    const from = cover(p ? id : "open")?.getBoundingClientRect()
    if (p) left = scroller.scrollTop
    setWithin("")
    setPlaylist(p)
    flush()
    scroller.scrollTop = p ? 0 : left
    const to = cover(p ? "open" : id)
    if (from && to) fly(to, from)
    arrive(rows, 0, p ? 28 : -12)
  }
  /** Goes to another tab. Its page comes from the side the tab is on. */
  const go = (id: Tab) => {
    if (id === tab()) return
    const place = (t: Tab) => TABS.findIndex(([other]) => other === t)
    const side = Math.sign(place(id) - place(tab()))
    setTab(id)
    flush()
    arrive(scroller, side * 28, 0)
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
      disabled={idle() && loading() !== undefined}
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
        <circle cx="24" cy="24" r="22" class={p.onOrange ? "stroke-black/25" : "stroke-white/20"} />
        <circle
          cx="24"
          cy="24"
          r="22"
          pathLength="100"
          class={cn("ring", p.onOrange ? "stroke-black" : "stroke-played")}
        />
      </svg>
      <span class="grid size-[80%] place-items-center rounded-full bg-white text-black hover:bg-neutral-200">
        <Show when={!(idle() && loading())} fallback={<Spinner class="size-1/2" />}>
          <span class="flip grid size-full place-items-center" data-on={playing() ? undefined : ""}>
            <Play class="ml-[6%] size-1/2" />
          </span>
          <span class="flip grid size-full place-items-center" data-on={playing() ? "" : undefined}>
            <Pause class="size-1/2" />
          </span>
        </Show>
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
                <span class="absolute inset-0 grid animate-appear place-items-center bg-black/60">
                  <Show when={loading() !== t} fallback={<Spinner class="size-6" />}>
                    <span class="flex h-5 items-end gap-[3px]" aria-hidden="true">
                      <For each={[1, 2, 3, 4]}>
                        {(beat) => (
                          <span
                            class="level h-5 w-[3px] bg-white"
                            style={{ "--hit": `var(--beat-${beat})` }}
                          />
                        )}
                      </For>
                    </span>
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
              <span class="flex items-center gap-1.5 text-[13px] leading-[21px] text-sub tabular-nums">
                <Show
                  when={t === next()?.track}
                  fallback={
                    <Show
                      when={t === failed()}
                      fallback={
                        <>
                          {clock(t.duration)}
                          <span aria-hidden="true">·</span>
                          {tempoText(t)}
                        </>
                      }
                    >
                      <span class="font-bold text-white">Couldn’t load. Tap to try again</span>
                    </Show>
                  }
                >
                  <span class="swap font-bold text-white">Plays after this set</span>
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
        thumbLabels={["Longest build-up in seconds"]}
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
        class="-mr-2 flex h-11 items-center gap-1.5 rounded-full px-2 text-[15px] text-sub outline-none hover:text-white focus-visible:outline-2 focus-visible:outline-white [&_svg]:size-4"
        aria-label={`Sort by ${orderName(order())}`}
      >
        {orderName(order())}
        <Sort />
      </DropdownMenuTrigger>
      <DropdownMenuContent class="dark min-w-44">
        <For each={SortOrder.options}>
          {(o) => (
            <DropdownMenuItem
              class={cn("h-10 text-[15px] text-sub", o === order() && "font-bold text-white")}
              onClick={() =>
                reorder(rows, () => {
                  setOrder(o)
                  flush()
                })
              }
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
      class="flex h-full min-h-0 flex-col overflow-x-clip pt-[env(safe-area-inset-top)]"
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
                  "tint relative -mb-px h-11 text-[15px] font-bold outline-none after:absolute after:inset-x-0 after:bottom-0 after:h-0.5 after:bg-white after:transition-transform after:duration-300 after:ease-out focus-visible:outline-2 focus-visible:outline-white",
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
        ref={scroller}
        class={cn("min-h-0 flex-1 overflow-y-auto overscroll-contain", wide() ? "pb-4" : "pb-24")}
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
              <div>
                <div class="animate-appear px-4 pt-3">
                  <button
                    type="button"
                    aria-label="Back to library"
                    class="grid size-11 place-items-center rounded-full bg-secondary pr-0.5 outline-none hover:bg-white/20 focus-visible:outline-2 focus-visible:outline-white"
                    onClick={() => openPlaylist(undefined)}
                  >
                    <ChevronLeft class="size-6" />
                  </button>
                </div>
                <Field
                  label={`Search in ${p().name}`}
                  placeholder="Search"
                  value={within()}
                  set={setWithin}
                  class="mt-3 rounded-full"
                />
                {/* While searching, the matches move up to where the keyboard leaves room. */}
                <Show when={!within().trim()}>
                  <div class="flex flex-col items-center bg-linear-to-b from-transparent via-white/20 to-transparent px-4 pt-8 pb-6 text-center">
                    <div class="relative -translate-x-6">
                      <span
                        class="record absolute inset-y-1 left-[45%] aspect-square rounded-full bg-[radial-gradient(circle,white_0_16%,#1b1b1b_16.5%_24%,#2a2a2a_24.5%,#161616_36%,#2a2a2a_36.5%,#161616_50%,#2a2a2a_50.5%,#161616_62%,#222_62.5%)]"
                        aria-hidden="true"
                      />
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
                <div class="flex justify-end px-4 pt-2">
                  <SortMenu />
                </div>
              </div>
            )}
          </Show>
          <div ref={rows} class="pt-2">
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
            set={setQuery}
            class="my-3"
          />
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
                      onClick={() => setQuery(a)}
                    >
                      <img
                        src={own.at(-1)?.thumb}
                        alt=""
                        class="size-14 rounded-full object-cover"
                      />
                      <span class="min-w-0">
                        <span class="block truncate text-[15px] leading-[21px] font-bold">{a}</span>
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
        </Show>
        <Show when={tab() === "lead"}>
          <Title>Lead-in</Title>
          <p class="px-4 pt-2 text-[15px] leading-[22px] text-sub">
            The build-up starts on the next 4-bar line. If it is longer than this, it starts partway
            through.
          </p>
          <LeadIn />
          <Show when={!idle() && !live()}>
            <div class="mx-4 mt-8 flex items-center gap-3 border-t pt-4">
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
              <span class="numeral tick" style={{ "--from": n <= 3 ? 1.18 : 1.04 }}>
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
        <div class="absolute inset-x-0 top-[24%] bottom-[34%] grid place-items-center">
          <span class="land">
            <span class="numeral lift pulse block">Lift</span>
          </span>
        </div>
      </Show>
      <span class="sr-only" role="timer">
        {mode() === "lead" ? `${count()} seconds to the drop` : "Set"}
      </span>
    </div>
  )
  const Card = () => (
    <section
      aria-label="Now playing"
      class={cn(
        "relative min-h-0 flex-1 overflow-hidden rounded-[20px] bg-card",
        short() && "rounded-l-none",
        mode() === "lead" && "brace",
        mode() === "drop" && "kick",
      )}
    >
      <For each={[track()]}>
        {(t) => (
          <img src={t.cover} alt="" class="cover-in absolute inset-0 size-full object-cover" />
        )}
      </For>
      <div class="absolute inset-x-0 bottom-0 h-56 bg-[linear-gradient(to_top,rgb(0_0_0/.82),rgb(0_0_0/.7)_45%,rgb(0_0_0/.5)_66%,rgb(0_0_0/.2)_84%,transparent)]" />
      {/* Always there, so that a set can fade in and out over the cover. */}
      <div
        class={cn(
          "absolute inset-0 bg-[#121212] transition-opacity ease-out",
          live() ? "dim opacity-90 duration-0" : "soft opacity-0 duration-400",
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
        <Clock />
      </Show>
      <div class="absolute top-4 right-4 left-[max(1rem,env(safe-area-inset-left))] flex items-start justify-between gap-6 wide:top-6 wide:right-6 wide:left-6">
        <div class="min-w-0 pl-[.5em] text-[17px] wide:text-2xl">
          <For each={[track()]}>
            {(t) => (
              <div class="swap">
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
              <p class="swap mt-1 text-[15px]">
                <span class="label text-[#b8b8b8]">
                  <Bars class="mr-2 inline size-4 align-[-2px]" />
                  {text}
                </span>
              </p>
            )}
          </For>
        </div>
        <Show when={!wide()}>
          <div class="flex shrink-0 flex-col items-center gap-3">
            <Button
              variant="onArt"
              size="icon-touch"
              aria-label="Show library"
              onClick={() => setOpen(false)}
            >
              <ChevronDown class="size-6" />
            </Button>
            <Show when={!live()}>
              <Button
                variant="onArt"
                size="icon-touch"
                class="pop flex-col gap-0 text-[11px] leading-3 font-bold tabular-nums"
                aria-label={`Longest build-up, ${target()} seconds`}
                onClick={() => setSheet(true)}
              >
                <Timer class="size-[18px]" />≤ {target()} s
              </Button>
            </Show>
          </div>
        </Show>
      </div>
      <Show when={!live()}>
        <div class={cn("absolute inset-x-0", short() ? "bottom-3" : "bottom-7")}>
          <Waveform
            engine={engine}
            track={track()}
            chosen={chosen()}
            seekable={playing()}
            enter={returning()}
            ref={(f) => {
              move = f
            }}
          />
          <span class="pointer-events-none absolute top-[94px] left-1/2 flex h-[22px] -translate-x-1/2 -translate-y-1/2 items-center gap-2 bg-black px-2 text-[13px] font-bold tabular-nums">
            {time()}
            <span class="h-3 w-px bg-white/30" />
            <span class="text-[#a0a0a0]">{clock(track().duration)}</span>
          </span>
        </div>
        <div
          class={cn(
            "absolute flex flex-wrap gap-2",
            short()
              ? "bottom-[160px] left-4"
              : "inset-x-4 bottom-[180px] justify-center wide:inset-x-6 wide:justify-start",
          )}
        >
          <Show when={mode() === "free" && playing()}>
            <Button variant="onArt" size="touch" class="pop" onClick={() => engine.back()}>
              <Undo2 />
              Back to rest loop
            </Button>
          </Show>
          <Show when={playing() && track().drops.length > 1}>
            <div
              role="group"
              aria-label="Drop for the next set"
              class="pop relative grid auto-cols-fr grid-flow-col rounded-full bg-black"
            >
              <span
                class="absolute inset-y-0 left-0 rounded-full bg-white transition-transform duration-400 ease-spring"
                style={{
                  width: `${100 / track().drops.length}%`,
                  transform: `translateX(${chosen() * 100}%)`,
                }}
                aria-hidden="true"
              />
              <For each={track().drops}>
                {(_, i) => (
                  <button
                    type="button"
                    aria-pressed={i() === chosen() ? "true" : "false"}
                    class={cn(
                      "tint relative h-11 rounded-full px-4 text-[15px] font-bold outline-none focus-visible:outline-2 focus-visible:outline-white",
                      i() === chosen() ? "text-black" : "text-sub hover:text-white",
                    )}
                    onClick={() => engine.choose(i())}
                  >
                    Drop {i() + 1}
                  </button>
                )}
              </For>
            </div>
          </Show>
        </div>
      </Show>
    </section>
  )
  const Controls = () => (
    <div
      class={cn(
        "flex shrink-0 items-center gap-3",
        short()
          ? "w-[calc(13rem+env(safe-area-inset-right))] flex-col justify-center pr-[max(1rem,env(safe-area-inset-right))] pl-4"
          : "px-4 pt-4 pb-[max(1.25rem,env(safe-area-inset-bottom))] wide:px-1 wide:pt-3 wide:pb-0",
      )}
    >
      {/* Always there, so that the big button makes room for it instead of jumping. */}
      <div
        class={cn(
          "grid shrink-0 place-items-center transition-all duration-400 ease-spring",
          playing()
            ? "size-16"
            : cn("scale-50 opacity-0", short() ? "-mb-3 h-0 w-16" : "-mr-3 h-16 w-0"),
        )}
        inert={!playing()}
      >
        <PlayCircle class="size-16" />
      </div>
      <Button
        variant={action().variant}
        size="action"
        class={cn(
          "overflow-hidden [--press:.97]",
          short() ? "w-full flex-none" : "flex-1 wide:w-[min(20rem,45%)] wide:flex-none",
        )}
        disabled={idle() && loading() !== undefined}
        onClick={() => action().run()}
      >
        <Show when={!(idle() && loading())} fallback={<Spinner class="size-6" />}>
          <For each={[action().label]}>
            {(label) => (
              <span class="swap flex items-center gap-[inherit]">
                {label}
                <Show when={!wide() && !short() && playing() && !live()}>
                  <span class="font-medium text-neutral-600 tabular-nums">drop in {est()} s</span>
                </Show>
              </span>
            )}
          </For>
        </Show>
      </Button>
      <Show when={short() && playing() && !live()}>
        <p class="text-[15px] text-sub tabular-nums">
          Drop in <span class="font-bold text-white">{est()} s</span>
        </p>
      </Show>
      <Show when={wide() && playing()}>
        <p class="ml-2 text-[15px] text-sub tabular-nums">
          {live() ? (
            "Pick the next track any time"
          ) : (
            <>
              The drop lands <span class="font-bold text-white">{est()} s</span> after Start set
            </>
          )}
        </p>
      </Show>
    </div>
  )
  const Mini = () => (
    <div
      class={cn(
        "absolute inset-x-2 bottom-[calc(100%+0.375rem)] flex h-16 items-center gap-3 overflow-hidden rounded-full pr-2.5 pl-2.5 shadow-[0_8px_24px_rgb(0_0_0/.5)] ring-1 ring-white/15 transition-[background-color] duration-300 ease-out ring-inset",
        live() ? "bg-played text-black" : "bg-[#262626]",
      )}
    >
      <Show when={!live()}>
        <span
          class="absolute inset-0 opacity-35"
          style={{ background: `linear-gradient(90deg, ${track().color}, transparent 60%)` }}
        />
      </Show>
      <PlayCircle class="size-11" onOrange={live()} />
      <button
        type="button"
        class="relative min-w-0 flex-1 self-stretch rounded-lg text-left outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-current"
        aria-label={`Open ${track().title}`}
        onClick={() => setOpen(true)}
      >
        <span class="block truncate text-[15px] leading-5 font-bold tabular-nums">
          {mode() === "lead" ? `Drop in ${count()} s` : track().title}
        </span>
        <span
          class={cn(
            "block truncate text-[15px] leading-5",
            live() ? "text-black" : "text-[#c4c4c4]",
          )}
        >
          {live() ? (next() ? `Next: ${next()?.track.title}` : track().title) : track().artist}
        </span>
      </button>
      <Show when={!idle()}>
        <Button
          variant={live() ? "onOrange" : "default"}
          size="touch"
          class="pop relative"
          onClick={() => action().run()}
        >
          <For each={[action().label]}>{(label) => <span class="swap">{label}</span>}</For>
        </Button>
      </Show>
    </div>
  )

  return (
    <div
      ref={root}
      class={cn(
        "dark relative h-full overflow-hidden bg-background text-foreground select-none",
        wide() && "grid grid-cols-[minmax(360px,420px)_1fr]",
      )}
    >
      <div
        class={cn(
          "flex h-full min-h-0 flex-col transition-[scale] duration-400 ease-out",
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
            <nav class="grid h-14 grid-cols-3" aria-label="Sections">
              <For each={TABS}>
                {([id, name, Icon]) => (
                  <button
                    type="button"
                    aria-current={tab() === id ? "page" : undefined}
                    class={cn(
                      "tint flex flex-col items-center justify-center gap-0.5 rounded-lg text-xs outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-current [&_svg]:size-6",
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
        class={cn(
          "flex h-full min-h-0 bg-background",
          short() ? "flex-row" : "flex-col",
          wide()
            ? "p-3"
            : cn(
                "absolute inset-0 z-10 transition-transform ease-out",
                // Leaving is quicker than arriving.
                open() ? "duration-400" : "duration-250",
                !short() && "pt-[env(safe-area-inset-top)]",
                !open() && "translate-y-full",
              ),
        )}
        inert={!wide() && !open()}
      >
        <Card />
        <Controls />
      </main>
      <Drawer open={sheet()} onOpenChange={(o: boolean) => setSheet(o)}>
        <DrawerContent class="dark mx-auto max-w-lg text-foreground">
          <DrawerHeader>
            <DrawerTitle class="text-lg font-bold">Lead-in</DrawerTitle>
            <DrawerDescription class="text-[15px]">
              The build-up starts on the next 4-bar line. If it is longer than this, it starts
              partway through.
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
