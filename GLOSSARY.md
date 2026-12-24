# Strength DJ

Prepares music in advance so that it arrives at the right moment for a heavy lift.

## Language

**Preparation App**:
The desktop application where **Tracks** are prepared before training.
_Avoid_: Editor, DJ app

**Player**:
The web application that plays prepared **Tracks** during training.
_Avoid_: Workout app, web app

**Track**:
A single song from the user's own music files, chosen by the user during training.
_Avoid_: Song, audio file

### Preparing a track

**Beatgrid**:
The beats and bars of a **Track**, given by its tempo and the position of its first beat. It is detected as a suggestion that the user can adjust.

**Phrase**:
Four consecutive bars of a **Track**, the unit in which the **Lead-in** is assembled.

**Rest Loop**:
The part of a **Track** that repeats while the user rests, and that fills out the **Lead-in** when the **Build-up** is too short.
_Avoid_: Verse, intro

**Build-up**:
The original part of a **Track** that leads directly into its **Drop**.
_Avoid_: Pre-drop

**Drop**:
The moment in a **Track** that is meant to coincide with the lift, where the **Drop Section** begins.

**Drop Section**:
The part of a **Track** that starts at the **Drop** and repeats until **Start Rest**.
_Avoid_: Chorus

### Training

**Start Rest**:
The user's signal that a lift is over, which returns the current **Track** to its **Rest Loop**.
_Avoid_: Stop, pause

**Start Set**:
The user's signal that a lift is coming, which begins the **Lead-in** of the current **Track**.
_Avoid_: Play, go

**Lead-in**:
The music between **Start Set** and the **Drop**: the **Rest Loop** repeated as needed, then the **Build-up**. It aims for a target duration, but always joins on a **Phrase** boundary even if that shifts the **Drop**.
_Avoid_: Countdown, intro, Lift Sequence

**Cancel**:
The user's signal that the lift is not happening yet, which abandons the **Lead-in** and returns to the **Rest Loop**.
_Avoid_: Stop, abort
