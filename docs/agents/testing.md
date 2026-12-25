# Testing

How to check a change in this repo. Run what the table says before calling a change done, and say plainly what was
not checked.

## What to run

| You changed | Run | Takes about |
| --- | --- | --- |
| Anything in `player/` | `bun run verify` and `bun run build` in `player/` | 5 s |
| What the Player shows, plays or reacts to | also `bun run e2e` in `player/` | 75 s |
| Anything in `prep/` | `cargo fmt --check`, `cargo clippy --all-targets --features driver -- -D warnings` and `cargo test` in `prep/` | 1 min once built |
| The Mac app's window, playback, import or export | also `cargo test --features driver --test app --test random` in `prep/` | 1 min once built |
| The lead-in or search, in either app | the unit tests of **both** apps, see [shared cases](#shared-cases) | |
| `player/src/schema.ts` or `prep/src/export.rs` | both unit tests and both end-to-end tests, since one writes what the other reads | |
| `.github/workflows/` | its commands, in a fresh clone | |

The first Rust build takes several minutes. Rust must be 1.100 or later: older ones fail while building GPUI, not
in this repo's code. The checks of the two apps don't depend on each other, so run them at the same time.

CI (`.github/workflows/ci.yml`) runs the unit tests, linters and builds. It does **not** run the end-to-end
tests, so those are yours to run.

## Player

### Unit tests: `bun test`

In `player/test/`. They cover the logic without a browser: the lead-in, search, the schema, swipes, which track plays next
(`picks.test.ts`), and what the audio engine plays and how loud (`engine.test.ts`, with a stand-in for Web Audio on a clock
that the test moves). Add cases here first. A rule that can be tested here should not be tested in the browser.

**The random test, `session.test.ts`,** matters most. What every button does is in `src/session.ts`, without a screen. The
test uses it 3,000 times as an impatient person with a bad connection and a phone that rings, and after every press checks
what can never be wrong: one track is heard, it is the one on the screen, nothing interrupts a set, nothing waits for a
download that isn't running, and in the end the last track that was asked for plays.

- Most bugs here were two things happening at once. So when you add a button or a rule, **add it to this test**, not only a
  case of its own.
- A failure tells the whole story and its seed: `SEED=57107 SEEDS=1 bun test test/session.test.ts` repeats it.
- After changing `engine.ts`, `picks.ts` or `session.ts`, also run more: `SEEDS=50000 bun test test/session.test.ts`.
- To see that a new check works, break the code on purpose in a copy, and see the test fail. More than one test here turned
  out never to reach the case it was for.
- A stand-in that is kinder than the real thing hides bugs. `fake-audio.ts` ends where a song ends, as a phone does.

**"Ready" on the Mac has to mean that the Player takes it,** or one track stops the whole library. `ready_after_edits` in
`prep/src/track.rs` edits tracks at random, and a test in `export.rs` has the Player's own schema read the ones that are ready.
It needs Bun, so it only runs with `cargo test --features driver --bins -- --include-ignored`, as CI does. A new kind of edit
belongs in `ready_after_edits`.

`queries.test.ts` runs the real download code: what stays in memory, and what plays without signal. `clean-up.test.ts` stops a
deploy at every step, against a server in memory, and checks that the next one puts everything right.

### End-to-end: `bun run e2e`

`player/e2e/player.e2e.ts` starts its own dev server and a hidden, muted Chrome the size of a phone, and uses real
touches. It searches with a typo, changes the lead-in and reloads, plays, starts and cancels a set, checks that the drop
lands when promised, starts the rest, pauses, swipes, and picks another track during a lead-in and before a pause. It fails on any error thrown on the page.

`player/e2e/random.e2e.ts` presses whatever is on the screen for 25 seconds, while songs come late or not at all and the
sound is interrupted. The page has to say what is really going on, and throw no errors. It takes another seed every time.
`SEED` repeats one, and `SECONDS` makes it longer. Vite can refuse a second dev server of the same project, so don't
run these tests in parallel.

- It needs Google Chrome or Chromium. Set `CHROME` if it is somewhere unusual.
- It always uses the ten invented tracks from `public/`, through `STRENGTH_DJ_DEMO=1`, even when `music/` has real ones.
- `PICTURES=/some/folder bun run e2e` saves a picture after every step. Look at them after a visual change.
- The steps build on each other. After a failure the rest are reported as not tried, so fix the first one.
- It does not touch a dev server that is already running.

To add a step, use `step(...)` and the methods of `Phone` in `e2e/browser.ts`: `tap("Start set")` finds a button by its
label or text and waits until it is still, `swipe`, `type`, `text()`, and `sees("an expression")` waits for
something to be true. In development the page has `engine` and `session` on `window`, which is how the tests read what is going on.

Traps:

- Pages and buttons animate. Wait for the result with `sees` or `until`, not with a fixed sleep.
- Text on its way out is still on the page for a moment. Wait for it to go before checking that it is gone.
- `bun test` picks up only `*.test.ts`, so end-to-end files must be named `*.e2e.ts`.

## Mac app

### Unit tests: `cargo test`

Beside the code in `prep/src/`. One test makes random edits to beatgrids and checks that each can be loaded again. The analysis is tested on music made up in the tests, so no song files are needed.

### End-to-end: `cargo test --features driver --test app`

`prep/tests/app.rs` makes up two songs with two drops each, imports them with `--add`, and checks the tempos and drops
found. Then it opens the real app and searches, plays, cues, syncs two players, checks one track's parts and
exports it. Last it reads the exported `library.json`.

`cargo test --features driver --test random` presses keys and buttons and drags at random for 25 seconds. It checks what is
saved, that undoing everything gives back what there was and redoing brings it back, that a player moves when it says so, and
that the work opens again. `SEED` and `SECONDS` work here too. What both tests share is in `prep/tests/common/`.

- They need a Mac that is logged in, since it opens a window. It does not take the pointer or the keyboard.
- It needs a built Player to export: run `bun run build` in `player/` once.
- `PICTURES=/some/folder` saves a picture of the window at each step. The folder must exist.

### Driving the app by hand

To try something once, send commands to the app and look at the pictures:

```bash
cd prep
mkdir -p /tmp/dj
printf 'wait 2000\nkey cmd-4\nwait 300\nscreenshot /tmp/dj/two.png\nquit\n' |
  STRENGTH_DJ_HOME=/tmp/dj/home STRENGTH_DJ_SILENT=1 GPUI_KIT_DRIVER=stdin GPUI_KIT_DRIVER_SIZE=1480x940 \
  cargo run --features driver
```

**Always set `STRENGTH_DJ_HOME`**, or the app opens the user's own collection. Add songs to that folder first with
`STRENGTH_DJ_HOME=/tmp/dj/home cargo run -- --add <files>`.

One command per line, and one line of JSON back, `{"ok":true,…}` or `{"ok":false,"error":"…"}`:

| Command | Does |
| --- | --- |
| `find id:sync-1` | Lists what matches, with label, value, bounds and whether it is visible |
| `click label:"Play"`, `click 200 300`, `click label:"Iron Hours" count=2` | Clicks |
| `drag 100 200 300 200`, `scroll 1330 300 0 -600` | Drags, or scrolls at a point by x and y |
| `key cmd-4`, `type iron` | Presses keys, or types into the field with the focus |
| `wait 500` | Lets the app run for that many milliseconds |
| `screenshot /path/x.png` | Saves a picture of the window |
| `quit` | Closes the app |

A target is `id:`, `label:` or `role:`, and can have `nth=1` to pick another match, counted from zero.

Traps:

- An element is only found if it has an `.id(…)` and ends with `.test_support()`. Components such as `Button` have that already.
- An element outside the visible part of a scrolling panel can be found but not clicked. Scroll to it first.
- Work is saved 0.4 s after a change. Wait a little before reading `collection.json` or quitting.
- System windows, such as the file chooser, can't be driven. Set what they would choose in `collection.json` before starting.
- The driver is only in debug builds with `--features driver`, never in the bundled app.

### The analysis

To see what a change does to real songs, compare before and after with `strength-dj --grid <files>` and
`strength-dj --parts <files>`. `--parts` shows the suggested parts next to those in the collection. A rule that fixes one song
often breaks another, so run every song there is, not just the one that was wrong.

## Shared cases

Two things are written once in TypeScript and once in Rust, and must give the same answers:

| What | Player | Mac app | Cases |
| --- | --- | --- | --- |
| Lead-in | `player/src/lead-in.ts` | `prep/src/grid.rs` | `shared/lead-in.json` |
| Search | `player/src/search.ts` | `prep/src/search.rs` | `shared/search.json` |

Change the cases first, see both suites fail, then change both apps.

## A fresh clone

`player/music/`, `resources/music/` and `.env` exist only on the user's computer. Before changing CI, or when something
might depend on them, clone the repo to a scratch folder and run the commands of the workflow there.

## What tests can't tell

Say so when a change touches one of these, and ask the user to try it:

- **How it sounds.** The tests are silent. They check when the drop comes, not whether a transition, a beat sync or a suggested
  drop feels right.
- **Safari on the iPhone.** The tests use Chrome. Playing with the phone locked, interruptions such as calls, Bluetooth delay, the home
  screen app and how smooth the animations are can only be checked on the phone.

## Manners

- Stay silent: `--mute-audio` in Chrome, `STRENGTH_DJ_SILENT=1` in the Mac app.
- Leave the user's own things alone: their open Mac app, their dev server, their collection, `player/music/` and `.env`.
- Never commit songs, covers of real songs, `.env` or the address of the live site. Pictures for the docs show the invented tracks.
- Stop every program you started.
