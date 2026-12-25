# Player

The web app that plays prepared tracks during training. Needs Bun 1.5 or later.

```bash
bun install
bun run dev
```

| Command                       | What it does                                    |
| ----------------------------- | ----------------------------------------------- |
| `bun run verify`              | Format check, lint, type check and tests        |
| `bun run e2e`                 | Try the whole app in a hidden Chrome            |
| `bun fmt`                     | Format every file                               |
| `bun lint --fix`              | Fix lint problems                               |
| `bun run build`               | Type check and build the static site to `dist/` |
| `bun scripts/demo-library.ts` | Rewrite the invented tracks in `public/`        |

## Your own tracks

On a Mac, add an MP3 with the times of its parts:

```bash
bun run add-track ~/Music/song.mp3 --bpm 128 --rest 0:30 --build 1:15 --drop 1:30.2
```

Only the drop needs care. It is moved onto the nearest hit, and the other parts snap to bars counted
from it. Run the command again to change a track, or without arguments to see every option.

For more drops, repeat `--build` and `--drop` in order. Repeat `--rest` too, or the drops share the
last one. If the tempo changes, as in many mash-ups, give the first beat of each new tempo:

```bash
bun run add-track mashup.mp3 --bpm 128 --tempo 1:49.3=93 --tempo 3:35.2=128 --rest 0:15 --build 0:30 --drop 0:45.1
```

`--genre pop` sets the genre, which is `edm` otherwise. If the file has no artwork, add a picture with `--cover art.jpg`.

Tracks go in `music/`, which git ignores. Once it has any, the Player shows those instead of the
invented ones.

## On your iPhone

```bash
bun run phone
```

Open the `en0` address it prints in Safari, on the same Wi-Fi. Anyone on that network can open it
while it runs.

## On your own domain

Copy `.env.example` in the root of the repository to `.env`, and fill in the site's address and the FTP account.

```bash
bun run deploy
```

It builds the Player and sends what changed since the last time, over an encrypted connection. The site has
no password, so anyone with the address can play and download the tracks.

## Format

`public/library.json` lists the invented tracks, and `music/library.json` yours. The format is defined in `src/schema.ts`.
Playlists come from the Mac app. `add-track` keeps the ones that are there.
