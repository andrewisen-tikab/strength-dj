# Strength DJ

Music for heavy lifting, where the drop lands at the lift.

You rest to a loop. You press **Start set**, the build-up begins, and a countdown shows when the drop
arrives. The drop plays for as long as the set lasts. Press **Start rest**, and the song moves on to rest
for its next drop.

> [!NOTE]
> This is a hobby project, made for me and tailored to my own needs: my Mac, my iPhone, my music and how
> I train. It is public because someone may find it interesting. It is not a product. Features are chosen
> by what I want in the gym, things may change or break at any time, and I don't promise support or to
> take in changes.

## The two apps

**The Player** in [`player/`](player/) is a web app for the phone. It has a track list, playlists, search
and one big button. It is made with Solid, Tailwind and Bun, and needs no server besides one for files.

<p align="center">
  <img src="docs/images/player-video.webp" width="300" alt="Video of the Player: a song is picked and rests, Start set begins a countdown, the screen turns orange for the lift, and Start rest goes back to a loop">
</p>

The middle of the 30-second countdown is cut out of the video.

![The Player: the track list, a song in its rest loop, the countdown and the lift](docs/images/player.png)

**The Preparation App** in [`prep/`](prep/) is a Mac app inspired by rekordbox. It finds the beat and suggests
where each song's rest loop, build-up and drop are. You check them by ear, and export a folder
for the phone. It is made with Rust and GPUI.

![Video of the Preparation App: a song's parts, two players in beat sync, a switch between them, and a search with a typo](docs/images/mac-video.webp)

**Check the parts.** Every drop has a rest loop, build-up and drop section on the waveform.

![The Preparation App with the parts of a song marked on its waveform](docs/images/mac-parts.png)

**Hear two songs together.** Beat Sync keeps them in time, and Switch fades from one to the other as the phone does.

![The Preparation App with two players in beat sync](docs/images/mac-two-players.png)

The songs, artists and covers shown here are made up. The videos have no sound.

## Try it

The Player comes with ten invented songs, so it works right away. It needs [Bun](https://bun.sh) 1.5 or later:

```bash
cd player
bun install
bun run dev
```

The Mac app needs macOS, Bun and [Rust](https://rustup.rs) 1.100 or later:

```bash
prep/scripts/bundle.sh
open "prep/build/Strength DJ.app"
```

No music is included, so bring your own files. If you put the Player on the web with songs in it, anyone with the
address can download them: it has no password.

## Read more

- [The Player](player/README.md): commands, adding tracks, and running it on a phone or a domain.
- [The Preparation App](prep/README.md): how to prepare a track, and every key.
- [PROJECT.md](PROJECT.md): what the two apps do and why.
- [GLOSSARY.md](GLOSSARY.md): what words such as *drop section* and *lead-in* mean here.
- [Testing](docs/agents/testing.md): every check, written for the coding agents that help build this.

Most of the code is written by Claude Code, from my directions.

Strength DJ has nothing to do with rekordbox, SoundCloud or the companies behind them.
