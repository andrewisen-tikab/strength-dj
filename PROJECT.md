# Strength DJ

**Status:** Player in progress in `player/`, with invented tracks. Preparation App not started in this repository\
**Last updated:** 2026-12-24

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
3. The **Drop** arrives about 30 seconds later, and the **Drop Section** repeats
   for as long as the set lasts.
4. The user presses **Start Rest**, and the **Track** returns to its **Rest
   Loop**.

There are no planned workout sessions: the user chooses tracks freely, as in
Spotify or SoundCloud.

## 3. Lead-in

The **Lead-in** is the **Rest Loop** repeated as needed, followed by the
original **Build-up**.

- Joins happen only on **Phrase** boundaries (4 bars). A clean join matters more
  than hitting the target duration exactly.
- The **Drop** lands as close to the target as those boundaries allow. At 128 BPM
  a **Phrase** lasts 7.5 seconds, so a 30-second target gives a **Drop** roughly
  26 to 34 seconds after **Start Set**.
- If the **Build-up** is longer than the target, playback enters it partway, on a
  **Phrase** boundary.
- The countdown shows the time to the actual **Drop**, not the target.
- The target is one global setting in the **Player**. It defaults to 30 seconds
  and is remembered on the phone.

## 4. Preparation App

A macOS application built with Rust and GPUI
([ADR 0001](docs/adr/0001-rust-and-gpui-for-the-preparation-app.md)).

The user experience follows Rekordbox: transport on the left, an overview and a
detailed waveform with grid tools in the middle, the marked parts on the right,
and the track collection with waveform previews below. See the
[proposed UI](https://claude.ai/artifact/XkENCphnEhWngj7ueEmGkn) (private link).

- **Import:** adds the user's own MP3 files and leaves the originals in place.
- **Beatgrid:** detects the BPM and first beat as suggestions. The user can nudge
  the first beat, type a BPM, or double or halve it. Tracks are assumed to have a
  steady tempo.
- **Marking:** the user marks the **Rest Loop**, **Build-up** and **Drop
  Section** by hand on a large waveform. Markers snap to bars, and loops are
  whole **Phrases**.
- **Playback:** plays and seeks freely in any **Track**, and previews loops and
  the full **Lead-in**.
- **Two players:** loads two tracks side by side to hear how the **Player** will
  switch from one **Rest Loop** to the other. Nothing is saved for the pair.
- **Export:** produces one folder containing the **Player**, the track data and
  copies of the MP3 files. Tracks without all three parts marked are left out.
  The user uploads the folder with an FTP program.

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
| **Drop Section** playing     | **Start Rest**  | Returns to the **Rest Loop** at the next bar line |

- Returning to the **Rest Loop** uses a short crossfade.
- Picking another **Track** while resting crossfades to its **Rest Loop** over
  about 4 seconds, without tempo matching.
- A **Track** picked during a **Lead-in** or set is marked as next, and starts
  when the user presses **Start Rest** or **Cancel**.
- A pause button is available. After a pause or an interruption such as a phone
  call, playback resumes in the current track's **Rest Loop**.

### Screen

The user experience follows SoundCloud, without its social features: a searchable
track list with artwork, title, artist, BPM and length, a floating mini-player,
and a now-playing view with large artwork and a scrolling waveform that shows the
marked parts. During a **Lead-in** or set, the whole screen changes color so the
state and countdown can be read from a distance.

Tapping the waveform jumps to that point, and the **Track** plays on from there.
Pressing **Start Set** afterwards begins the **Lead-in** at the next **Phrase**
boundary, as usual. A **Back to rest loop** button returns to the **Rest Loop**
without starting a set. Seeking is off during a **Lead-in** or set, so a stray tap
cannot disturb a lift.

### Playback

- Each **Track** downloads fully when picked, so losing signal does not interrupt
  it. Picking a new one needs a connection.
- Playback must continue in the background and with the phone locked. Safari
  supports this when the page declares its audio session as playback. It must be
  verified on the user's iPhone in the first build step.

## 6. Build order

1. **Rough Player:** one hand-marked **Track**, tested on the iPhone. It must
   show that loops join seamlessly, that audio continues when locked, and that
   the **Lead-in** feels right under a bar.
2. **Preparation App:** import, **Beatgrid**, marking, preview and export.
3. **Full Player:** track list, search, waveform and the remaining controls.

## 7. Not in version one

- Password protection. Until it is added, anyone with the URL can download the
  MP3 files.
- An offline library.
- Uploading from the **Preparation App**.
- Controls on the lock screen or headphones. Whether an iPhone allows them is
  worth testing early.
- Tempo matching and EQ-aware transitions.
- Automatic detection of a track's parts.

## 8. Non-goals

- Workout logging or training history.
- Planned workout sessions.
- Transitions prepared for specific pairs of tracks.
- User accounts, multiple users or a backend service.
- Streaming services or copy-protected music.
- Platforms other than the user's Mac and iPhone.
- A general-purpose DJ performance application.

## 9. Left to implementation

- The export format. `player/src/schema.ts` defines what the **Preparation App**
  writes as `library.json`: the time of the first beat, and parts counted in bars
  from it. It may still change.
- Rust libraries for decoding, playback and BPM detection. Check maintenance,
  licensing and MP3 support before choosing.
- Keeping marker positions aligned between the Mac and Safari, since MP3 decoders
  can add different amounts of silence at the start of a file. In a test, the Mac's
  decoder and a Chromium browser were 13 ms apart. Safari is still to be measured.
