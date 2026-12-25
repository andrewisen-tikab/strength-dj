# Strength DJ for Mac

The Preparation App: import songs, check their beatgrid, mark the drops, and export a folder for the phone.

## Start it

Build the app once, then open it like any other. It needs macOS, Rust 1.100 or later, and Bun 1.5 or later.

```sh
prep/scripts/bundle.sh
open "prep/build/Strength DJ.app"
```

While developing, run `cargo run` in `prep/`.

## Prepare a track

1. **Import** songs, or drop files or folders on the list. The files stay where they are.
   Each gets the genre its folder is named after, or the one in its tag, or else EDM.
   If you move the files to another folder nearby, the app finds them the next time it starts.
2. **Grid:** turn on the metronome and listen. Move the grid until the tall lines sit on the kicks.
   For a mash-up, put the playhead where the tempo changes and press **Tempo change here**.
3. **Parts:** the app suggests drops where the bass comes back in EDM, and at each chorus in Pop, Rock and HipHop. Listen to each one's lead-in, then press
   **They're right**. A track with unchecked suggestions is not exported.
   To mark parts yourself, play to where a part starts and press `1` for the rest loop, `2` for the build-up or `3` for the drop.
   The **intro** (before the first verse) and **outro** (after the last drop) are found too. The phone fades a song in over
   the end of its intro. Press `4` where the verse starts, or `5` where the outro does, to correct them.
   Drag the edges to adjust. **+** adds another drop. Right-click a track to have its parts suggested again.
4. **Lead-in:** hear what the phone will play after Start set.
5. **Export**, then upload the folder.

## Playlists and genres

Press **+** beside Playlists, type a name and press Enter. Then drag tracks onto it, or right-click a track and pick
**Add to playlist**. Inside a playlist, drag tracks up or down to change their order. Files you import while a
playlist is open join it. Right-click a playlist to rename or delete it, or to set the genre of all its tracks.

Right-click a track to change its genre. Its parts are then found again in the new way, unless you have already
said that they're right.

## Keys

| Key | Does |
| --- | --- |
| Space | Play or pause |
| ← → | Back or on one bar, with Shift four bars |
| 1 2 3 | Mark the rest loop, build-up or drop at the playhead |
| 4 5 | Mark where the first verse or the outro starts |
| [ ] | Previous or next drop |
| , . | Move the grid 5 ms |
| L, M | Loops, metronome |
| S | Play from Start set |
| Home | Back to the rest loop |
| Enter | Load the selected track |
| Delete | Take the selected track out of the playlist, or out of the collection |
| ⌘N | New playlist |
| ⌘Z, ⇧⌘Z | Undo, redo |
| ⌘1 to ⌘4 | Grid, Parts, Lead-in, Two players |
| ⌘O, ⌘E, ⌘F | Import, export, search |

With two players, the keys work on player A, and **Shift with the same key works on player B**: Space, ← →,
[ ], S, Home and Enter. Drag a track from the list onto the player you want it on. Files from the Finder work too.
The crossfader on the left sets how much you hear of each. Both are at full volume in the middle, and a click on **A** or **B**
goes all the way to that player. A double-click puts it back in the middle.

**Beat Sync** makes a player follow the tempo and beat of the other, which becomes the **Master**. Press it again to go back to
the track's own tempo. The pitch stays the same.

**CUE** goes back to the rest loop. Search forgives typos, so `iorn hous` finds *Iron Hours*.

Drag or scroll sideways on the large waveform to move through the song, and scroll up or down to zoom.

## Test it

```sh
cargo test
cargo test --features driver --test app --test random
```

The first runs the unit tests. The second makes up two songs and takes them from import to export in the real app, in a folder of its own
and without sound. It needs a built Player: run `bun run build` in `player/` once. More is in
[docs/agents/testing.md](../docs/agents/testing.md).

## Where things are kept

The collection is in `~/Library/Application Support/Strength DJ`. It holds the marks, covers and waveforms, never the music.

`strength-dj --add <files>` adds songs without opening the window, and takes a Player's `library.json` with its parts.
`strength-dj --grid <files>` prints the suggested beatgrids, and `--parts` compares the suggested
parts with the ones in the collection. `STRENGTH_DJ_HOME` uses another folder, and
`STRENGTH_DJ_SILENT=1` plays without sound.
