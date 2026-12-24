# Music Preparation & Workout Player

**Status:** Concept / early product definition\
**Last updated:** 2026-12-14

## 1. Product idea

A personal music system for preparing music ahead of heavy
strength-training sets.

The experience is inspired by DJ software such as Rekordbox: prepare and
analyze tracks in a desktop application, then use a separate, simple web
application to play the prepared music during training.

The goal is not to build a general DJ application or a workout tracker.
The focus is precise, predictable music playback that supports rest
periods, build-ups and heavy lifts.

## 2. Applications and responsibilities

### A. Desktop app --- Music preparation

A Rekordbox-like application used before training. It prepares the music
library but is **not** used to play music during the workout.

Planned capabilities:

-   Import and manage local audio tracks.
-   Analyze BPM and estimate tempo.
-   Detect or create a beatgrid.
-   Generate waveform data for visual editing.
-   Analyze and label song structure, such as:
    -   Intro
    -   Verse
    -   Build-up
    -   Pre-drop
    -   Drop
    -   Breakdown
    -   Outro
-   Allow manual correction of automatically detected structure.
-   Add cue points and define named sections.
-   Mark sections as loopable.
-   Define reusable segments and rules for transitions.
-   Prepare track-to-track transitions and Auto-Mix behavior.
-   Configure a repeatable Lift Sequence for a track or session.
-   Export a prepared music library for the web player.

The interface should feel like a focused DJ library/track preparation
tool, with a large waveform and clear timeline markers---not a full
digital audio workstation.

### B. Web app --- Workout player

A deliberately simple React + Vite application.

-   Built locally and deployed as static files to the user's own FTP/web
    server.
-   Reads the exported music library and audio files from that server.
-   Plays the music during training.
-   Provides simple workout controls, especially:
    -   **Start Rest:** begin the rest-period music behavior, such as
        looping a selected verse or section.
    -   **Start Set:** trigger the prepared Lift Sequence and transition
        into the drop.
-   Supports looping during rest and, where configured, during the set.
-   Does not need to become a complex dashboard.

The web app is the playback application. The desktop app is only for
preparation.

### C. Hosting and data

Keep infrastructure intentionally simple.

-   No backend is currently required.
-   No account system is required.
-   No training log is part of the current idea.
-   The desktop app exports static assets and metadata.
-   The exported library is uploaded alongside the Vite app to the
    user's web server.

Possible export structure:

``` text
music-library/
├── library.json
├── tracks/
│   ├── track-001.mp3
│   └── track-002.mp3
├── waveforms/
│   ├── track-001.json
│   └── track-002.json
└── sessions/
    └── squat-heavy.json
```

This is illustrative, not a finalized format.

## 3. Music analysis and editing

The desktop app should analyze tracks and provide editable results.

Important concepts:

-   BPM / tempo
-   Beatgrid and beat positions
-   Bars and phrases
-   Waveform overview
-   Song sections
-   Cue points
-   Loop start and end points

Prefer beat- or bar-based positions for musical markers and loop
definitions where practical, while retaining accurate time positions for
playback and seeking.

Automatic structure detection should be treated as a suggestion. The
user must be able to correct section boundaries manually.

## 4. Auto-Mix and transitions

The system should support transitions between tracks, including
intro/outro mixing.

Potential capabilities:

-   Crossfade between two tracks.
-   Start the next track during the previous track's outro.
-   Use the next track's intro as the mix-in region.
-   Beatmatch tracks where appropriate.
-   Align transitions to musical phrases, such as 8, 16 or 32 bars.
-   Configure transition duration and behavior.
-   Optionally use EQ-aware transitions.
-   Prepare and review transitions in the desktop app so playback is
    predictable.

Potential levels of Auto-Mix:

1.  **Basic:** conventional crossfade.
2.  **Beat Sync:** tempo matching and beat-aligned transition.
3.  **Phrase Mix:** use intro/outro and song structure to make
    transitions at musically sensible phrase boundaries.

These are proposed capabilities, not final implementation requirements.

## 5. Lift Sequence --- consistent lead-in to a heavy set

A key feature is making the lead-in to a lift consistent even when the
original track structures differ.

Example: the user wants the drop to arrive about 30 seconds after
pressing **Start Set**.

The original track might have a short pre-drop/build-up. The system can
extend the lead-in by reusing suitable material from the intro or verse,
or by looping a selected segment, before continuing into the original
build-up and drop.

Conceptual sequence:

1.  Reused intro/verse material or a selected loop to extend the
    lead-in.
2.  Original build-up / pre-drop.
3.  Drop begins at the intended lift moment.
4.  Drop can loop during the set if configured.

Possible extension strategies:

-   **Extend:** reuse a suitable earlier section.
-   **Loop:** repeat a selected musical phrase.
-   **Skip:** omit parts of the arrangement when a shorter lead-in is
    needed.
-   **Hybrid:** combine reusable sections and loops with the original
    build-up.

The desktop app should define which sections are safe to reuse, which
can loop, and how transitions between them should work. Avoid arbitrary
jumps that sound musically awkward.

The web player should execute the prepared sequence when the user
presses Start Set. The target lead-in duration should be configurable
(for example, around 30 seconds).

## 6. Technical direction under consideration

The current preferred direction is to use Rust for the music engine and
GPUI for the desktop UI, while keeping the web player in React.

### Desktop

-   Rust
-   GPUI for the native desktop interface
-   Rust music engine kept independent of GPUI

### Shared music engine

Potential modules/crates:

-   `music-analysis`
-   `beat-grid`
-   `audio-segments`
-   `mix-engine`
-   `library-format`

Responsibilities may include decoding, analysis, beat/phrase
calculations, segment definitions, transition planning and export.

### Web player

-   React + Vite
-   Web Audio API for playback, scheduling, looping and crossfades
-   Potential Rust-to-WASM reuse for suitable shared logic

The web app does not need to use GPUI. Keep the engine independent of
both UI layers so either interface can change without rewriting core
music logic.

Potential Rust ecosystem projects to evaluate (not yet selected):

-   Symphonia --- audio decoding
-   CPAL --- native audio I/O
-   Rodio --- playback abstraction
-   Rubato --- resampling
-   librosa-rs --- music analysis functionality

Library suitability, maintenance status, licensing and browser/WASM
compatibility should be verified before committing to them.

## 7. Explicit non-goals

The following are outside the current scope unless deliberately added
later:

-   Workout logging or training history.
-   User accounts or multi-user support.
-   A backend service.
-   A general-purpose DJ performance application.
-   Playing music from the desktop preparation app during workouts.
-   Unnecessary workout dashboards or complex session management.

## 8. Open questions

These decisions remain open:

-   Which audio formats should be supported for import and web playback?
-   Should the desktop app copy audio into its managed library or
    reference source files until export?
-   Which analysis features should be automatic, and which require
    manual editing?
-   How should tempo changes and key preservation be handled?
-   Which transition types should be available in the first version?
-   How should the Lift Sequence choose reusable intro/verse material?
-   Should Lift Sequences be configured per track, per workout session,
    or both?
-   What exact metadata and asset format should the desktop app export?
-   Which Rust audio libraries are sufficiently mature for the required
    playback and analysis behavior?

## 9. Product principle

Keep the system focused:

**Prepare music on desktop. Play it from the web. Make the music arrive
at the right moment for the lift.**

Prefer predictable, manually editable musical behavior over opaque
automation.
