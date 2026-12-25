# Strength DJ

**Status:** Both apps work and are in use: the Player in `player/` on an iPhone, and the Preparation App in `prep/` on a Mac\
**Last updated:** 2026-12-25

This is a hobby project for one person, called the user below. Everything here follows from what they need.

Terms in bold are defined in [GLOSSARY.md](GLOSSARY.md).

## 1. Product idea

A personal music system for heavy strength training. Music is prepared on a
Mac, in an application inspired by Rekordbox, and played during training from a
simple web app on an iPhone.

**Prepare music on desktop. Play it from the web. Make the music arrive at the
right moment for the lift.**

Prefer predictable, manually editable musical behavior over opaque automation.

## 2. How it works in the gym

1. The user picks any **Track**. It starts in its **Rest Loop**, which repeats
   for as long as the rest lasts.
2. The user presses **Start Set**. The **Lead-in** begins, with a countdown to
   the **Drop**.
3. The **Drop** arrives when the **Build-up** ends, and the **Drop Section**
   repeats for as long as the set lasts.
4. The user presses **Start Rest**, and the **Track** moves on to the **Rest
   Loop** of its next **Drop**. After the last one, it starts again from the first.

There are no planned workout sessions: the user chooses tracks freely, as in
Spotify or SoundCloud.

## 3. Lead-in

The **Lead-in** is the **Rest Loop**, for as many **Phrases** as needed, followed by
the original **Build-up**. It is never shorter than the user has asked for.

- The shortest **Lead-in** is one global setting in the **Player**, counted from
  **Start Set** to the **Drop**. It defaults to 30 seconds and is remembered on the phone.
- Joins happen only on **Phrase** boundaries (4 bars), so the **Lead-in** is up to
  about one **Phrase** longer than that. At 128 BPM a **Phrase** lasts 7.5 seconds.
- A **Build-up** that is longer than needed is entered partway, on a **Phrase**
  boundary, and never so late that the **Lead-in** gets too short.
- A **Track** that has played on past its **Rest Loop** goes back to it at the next
  **Phrase** boundary when there is time to fill.
- The countdown shows the time to the **Drop**.

## 4. Preparation App

A macOS application built with Rust and GPUI
([ADR 0001](docs/adr/0001-rust-and-gpui-for-the-preparation-app.md)).

The user experience follows Rekordbox: round cue and play buttons on the left, an overview and a
detailed waveform with grid tools in the middle, the marked parts on the right,
and the track collection with waveform previews below. The waveform shows bass in blue, mids in
orange and highs in white.

- **Import:** adds the user's own MP3 files and leaves the originals in place.
- **Beatgrid:** detects the BPM, first beat and **Tempo Changes** as suggestions. The user can nudge
  the first beat, type a BPM, or double or halve it. Mash-ups can have any number
  of **Tempo Changes**, each at the start of a bar.
- **Playlists:** as in Rekordbox. The user names them, drags **Tracks** in and puts them in order.
  They are exported to the **Player**.
- **Genre:** each **Track** is EDM, Pop, Rock or HipHop. Import takes it from the name of the folder
  the file is in, then from the file's tag, and otherwise uses EDM. It decides how the app looks for the parts:

  | Genre | Beatgrid | **Drop** |
  | --- | --- | --- |
  | EDM | Steady, with **Tempo Changes** for mash-ups | Where the bass comes back |
  | Pop | One tempo for the whole song | Each chorus |
  | HipHop | One tempo, never above 130 BPM | Each chorus, with a short **Build-up** |
  | Rock | Follows the band, with many small **Tempo Changes** | Each chorus |

  A chorus is found as music that comes back, is among the loudest in the song, and starts with a change.
  This is a first draft for Pop, Rock and HipHop, made with eleven songs and still to be judged by ear.
- **Marking:** the user marks one or more **Drops**, each with a **Rest Loop**,
  **Build-up** and **Drop Section**, on a large waveform. The app suggests every **Drop** it finds, according
  to the **Genre**, and exports a track once the user has checked them. When the app gets better at finding
  them, it adds the ones it missed to **Tracks** that are still unchecked. Markers snap to bars, and loops are
  whole **Phrases**.
- **Intro and outro:** the app finds where the first **Verse** starts and where the **Outro**
  does, once for each **Track**. The user can move them.
- **Playback:** plays and seeks freely in any **Track**, and previews loops and
  the full **Lead-in**.
- **Two players:** loads two tracks side by side to hear how the **Player** will
  switch from one **Track** to the other. Each player has its own keys, and a crossfader
  between them sets how much is heard of each. **Beat Sync** makes one follow the tempo and
  beat of the other. Nothing is saved for the pair.
- **Search:** forgives typos, missing accents and words in another order, as in the **Player**.
- **Export:** produces one folder containing the **Player**, the track data and
  copies of the MP3 files. Tracks without a complete **Drop** are left out.
  The user uploads the folder with an FTP program.
- `bun run deploy` in `player/` uploads the tracks in `player/music` to the user's
  domain instead, sending only what changed.

## 5. Player

A static SolidJS + Vite app in `player/`, used in Safari on an iPhone. It has no
server-side code.

- Bun is the package manager, formatter, linter, type checker and test runner.
- Zod schemas define all outside data: the library file, saved settings and
  anything added later. It is `unknown` until a schema has parsed it.
- TanStack Query loads the library and the audio. TanStack Pacer spaces out saving
  and the drop estimate.

### Controls

One main button offers a single action at a time:

| State                        | Main button     | Effect                                     |
| ---------------------------- | --------------- | ------------------------------------------ |
| **Rest Loop** playing        | **Start Set**   | Begins the **Lead-in**                     |
| **Lead-in** playing          | **Cancel**      | Returns to the **Rest Loop** at the next bar line |
| **Drop Section** playing     | **Start Rest**  | Moves to the next **Drop**'s **Rest Loop** at the next bar line |

- A **Track** with several **Drops** shows which one the next set leads to. The user
  can pick another, or tap the waveform just before it.

- Returning to the **Rest Loop** uses a short crossfade.
- Picking another **Track** while resting crossfades to it over the last bars of its
  **Intro**, at least 4 seconds, without tempo matching. The **Verse** starts as the
  old **Track** is gone, and plays on into the **Rest Loop**. **Start Set** already works
  on the way there. Without an **Intro** before the **Rest Loop**, the **Track** starts in
  the **Rest Loop**.
- A **Track** picked during a **Lead-in** or set is marked as next, and starts
  when the user presses **Start Rest** or **Cancel**.
- A pause button is available. After a pause or an interruption such as a phone
  call, playback resumes in the current track's **Rest Loop**. A pause ends a set, so a **Track**
  that was picked during it plays instead.

### Screen

The user experience follows SoundCloud, without its social features: a searchable
track list with artwork, title, artist, BPM and length, the user's **Playlists** above it, a floating mini-player,
and a now-playing view with large artwork and a waveform that follows the song and shows the
marked parts. Search forgives typos, and each **Playlist** has its own. During a **Lead-in** or set,
the whole screen changes color so the state and countdown can be read from a distance.

The now-playing view opens and closes with a swipe up or down, and a swipe sideways picks the next
or previous **Track**. A swipe to the right leaves a **Playlist**. Sideways swipes are off during a
**Lead-in** or set.

Pages, buttons and state changes are animated, playfully but briefly. During the lift the screen moves with the
beat and the music's bass, mids and highs, with a different flare on every second bar. A phone
that asks for less motion gets less.

Tapping the waveform jumps to that point, and the **Track** plays on from there.
Pressing **Start Set** afterwards begins the **Lead-in** at the next **Phrase**
boundary, as usual. A **Back to rest loop** button returns to the **Rest Loop**
without starting a set. Seeking is off during a **Lead-in** or set, so a stray tap
cannot disturb a lift.

### On the home screen

The **Player** can be added to the phone's home screen, where it opens without the
browser around it. It has no reload button there, so it looks for a newer version
or other tracks each time it is opened, and changes to them only when nothing is
playing. It still needs a connection to open.

### Playback

- Each **Track** downloads fully when picked, so losing signal does not interrupt
  it. Picking a new one needs a connection.
- Playback must continue in the background and with the phone locked. Safari
  supports this when the page declares its audio session as playback.

## 6. Not yet

- Password protection. Until it is added, anyone with the URL can download the
  MP3 files.
- An offline library.
- Uploading from the **Preparation App**.
- Controls on the lock screen or headphones. Whether an iPhone allows them is
  worth testing early.
- Tempo matching and EQ-aware transitions in the **Player**. Only the **Preparation App** has **Beat Sync**.

## 7. Non-goals

- Workout logging or training history.
- Planned workout sessions.
- Transitions prepared for specific pairs of tracks.
- User accounts, multiple users or a backend service.
- Streaming services or copy-protected music.
- Platforms other than the user's Mac and iPhone.
- A general-purpose DJ performance application.

## 8. Implementation notes

- The export format is version 2 of `library.json`, defined in `player/src/schema.ts`.
  The beatgrid is a list of tempos, and parts are counted in bars from its first
  beat. It may still change.
- The **Preparation App** decodes with macOS's own `afconvert`, plays with `cpal`,
  and detects the **Beatgrid** and the parts with its own code in `prep/src/analyse.rs`,
  `follow.rs`, `parts.rs` and `chorus.rs`.
- Both apps work out the **Lead-in** and search themselves, and are tested against the same
  cases in `shared/lead-in.json` and `shared/search.json`.
- How everything is tested is in [docs/agents/testing.md](docs/agents/testing.md).
- Keeping marker positions aligned between the Mac and Safari, since MP3 decoders
  can add different amounts of silence at the start of a file. In a test, the Mac's
  decoder and a Chromium browser were 13 ms apart. Safari is still to be measured.
