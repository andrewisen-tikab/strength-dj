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

**Playlist**:
A named selection of **Tracks** in an order the user chooses. A **Track** can be in any number of them.
_Avoid_: Folder, crate

**Genre**:
Which of EDM, Pop, Rock and HipHop a **Track** belongs to. It decides how the **Beatgrid** and the parts are suggested, and nothing else.
_Avoid_: Style, category

### Preparing a track

**Beatgrid**:
The beats and bars of a **Track**, given by the position of its first beat, its tempo, and any **Tempo Changes**. It is detected as a suggestion that the user can adjust.

**Tempo Change**:
The start of a bar from which a **Track** runs at another tempo, as in a mash-up of songs. A **Track** can have any number of them.
_Avoid_: Dynamic BPM, variable BPM

**Phrase**:
Four consecutive bars of a **Track**, the unit in which the **Lead-in** is assembled.

**Rest Loop**:
The part of a **Track** that repeats while the user rests.
_Avoid_: Verse, intro

**Intro**:
The part of a **Track** before its first **Verse**, made for mixing. A **Track** may have none.

**Verse**:
Where the song itself begins, from the end of the **Intro** until the first **Rest Loop**.

**Outro**:
The part of a **Track** after its last **Drop**, from where the music thins out.

**Build-up**:
The original part of a **Track** that leads directly into its **Drop**.
_Avoid_: Pre-drop

**Drop**:
A moment in a **Track** that is meant to coincide with the lift, where a **Drop Section** begins. A **Track** has one or more, each with its own **Build-up** and **Drop Section**, and a **Rest Loop** that it may share. In EDM it is where the bass comes back. In Pop, Rock and HipHop it is the start of a chorus.

**Drop Section**:
The part of a **Track** that starts at the **Drop** and repeats until **Start Rest**.
_Avoid_: Chorus

**Beat Sync**:
One of two **Tracks** following the tempo and beat of the other, which is the Master. Only the Preparation App has it.
_Avoid_: Tempo matching, quantize

### Training

**Start Rest**:
The user's signal that a lift is over, which returns the current **Track** to the **Rest Loop** of its next **Drop**. After the last **Drop**, the first is next.
_Avoid_: Stop, pause

**Start Set**:
The user's signal that a lift is coming, which begins the **Lead-in** of the current **Track**.
_Avoid_: Play, go

**Lead-in**:
The music between **Start Set** and the **Drop**: the **Rest Loop** for as many **Phrases** as it takes to last long enough, then the **Build-up**.
_Avoid_: Countdown, intro, Lift Sequence

**Cancel**:
The user's signal that the lift is not happening yet, which abandons the **Lead-in** and returns to the **Rest Loop**.
_Avoid_: Stop, abort
