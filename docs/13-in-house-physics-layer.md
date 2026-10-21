# 13 — The rewind system (`RewindTime`): a six-second ring that replays kinematically, not physically

**The question.** The in-house layer around Havok ([12](12-havok.md)) is small and defines the feel of the game. Its first piece to be dissected is the time-rewind family (`RewindTime::`, `Physics::c*RewindTimeManager`). How does a game with a physics engine go back in time, **does the port need a deterministic simulation to do it**, and what triggers it? The constraint is the usual one: no source, no symbols, so the design is read from the RTTI, the constructors and the engine's own message strings.

> Provenance: written by Claude under human direction. Tags: **[obs]** measured (a check or a decompiled function is named), **[inf]** inferred, **[?]** unknown, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). The review chapter that retells this note is [chapter 7](review/07-powerplays-and-rewind.md); Havok's side is [12](12-havok.md).

First piece of the in-house physics layer to be dissected. It turns out to be far more than a physics detail:
it is a **cross-cutting system** that records and replays the state of the whole simulation.

**The finding in one paragraph.** One interface of three methods is implemented by eleven subsystems, all built by a single function (`0x4ab900`). The vehicle manager keeps 360 frames (6 s at 60 Hz) of position, flags and orientation for up to 32 vehicles in a ring, plus 800 records of detached parts. Playback sets position, orientation and a finite-difference velocity: **[inf]** it does not replay the physics. The trigger is the takedown camera code, not a physics event.

**[ctx]** The rewind of a racing game of this period was a gameplay feature (takedown replays, a "rewind time" option) built on top of a console-first engine whose memory budget was fixed at design time. **[obs]** The rings here are fixed-size: 360 frames of 0x400 bytes and 800 records of 0x4c bytes, which is 368,640 and 60,800 bytes (arithmetic from the table in §3).

## 1. One interface of three methods, eleven subsystems

**[obs]** A base class `RewindTime::cRewindTimeSubsystem` (vtable `0xc18860`, constructor `0x7bd9c0`) defines
the interface: a destructor and **three pure virtual methods**. Eleven classes implement it.

```mermaid
classDiagram
    class cRewindTimeSubsystem {
        <<interface>>
        ResetForRecording()
        ResumeRecording()
        ResetForPlayingBack(time)
    }
    class Physics {
        cVehicleRewindTimeManager
        cSICORewindTimeManager
        cCOCORewindTimeManager
        cCOCTLRewindTimeManager
        cNonCriticalObjectRewindTimeManager
    }
    class Gameplay {
        cPlayerInputRewindTimeManager
        cPowerplayRewindTimeManager
        cNemesisRewindTimeManager
        cTimelineRewindTimeManager
    }
    class Presentation {
        cAudioRewindTimeManager
        cRewindTime MovingAssets
    }
    cRewindTimeSubsystem <|-- Physics
    cRewindTimeSubsystem <|-- Gameplay
    cRewindTimeSubsystem <|-- Presentation
```

The names of the three methods are not guesses: the audio subsystem implements them by emitting messages whose text is in the exe **[obs]**:

| Slot | Name (engine string) | Observed effect |
|---|---|---|
| 1 | `RewindTimeResetForRecording` | clears the history (counters to 0), then calls slot 2 |
| 2 | `RewindTimeResumeRecording` | recording mode: "recording" flag to 1, "playing back" flag to 0; sentinel values `0xdeadbeef` |
| 3 | `RewindTimeResetForPlayingBack(time)` | playback mode: "recording" to 0, "playing back" to 1; offset = recording end time minus requested time |

The same pattern appears, with fields at other offsets, in `cVehicleRewindTimeManager` (decompiled first),
`cPlayerInputRewindTimeManager` and `cAudioRewindTimeManager` **[obs]**.

```mermaid
stateDiagram-v2
    [*] --> Recording : constructor → slot 1 then slot 2
    Recording --> Recording : slot 1 ResetForRecording<br/>history cleared
    Recording --> Playback : slot 3 ResetForPlayingBack(t)<br/>offset = end time − t
    Playback --> Recording : slot 2 ResumeRecording<br/>sentinels 0xdeadbeef
```

## 2. A single function, `0x4ab900`, builds all of them

**[obs]** It creates the twelve objects of the system in one go and stores their pointers in a "game world" object
(offsets in hexadecimal). The object at `+0x1a8` (0x138 bytes, no virtual table) is presumably the central
rewind state **[inf]**; the others are the eleven subsystems.

| Offset | Constructor | Class | Size | Condition |
|---|---|---|---|---|
| +0x1a8 | `0x7bd840` | central rewind state [inf] | 0x138 | always |
| +0x1ac | `0x7ccbf0` | `Physics::cVehicleRewindTimeManager` | 0x44 | always |
| +0x1b0 | `0x7cc760` | `Physics::cSICORewindTimeManager` | 0x28 | always |
| +0x1b4 | `0x7cbe70` | `Physics::cCOCORewindTimeManager` | 0x28 | always |
| +0x1b8 | `0x7cb5b0` | `Physics::cCOCTLRewindTimeManager` | 0x20 | always |
| +0x1bc | `0x7ca6c0` | `Physics::cNonCriticalObjectRewindTimeManager` | 0x18 | always |
| +0x1c0 | `0x7c9ef0` | `SplitSecondPowerplays::cPowerplayRewindTimeManager` | 0x1434 | always |
| +0x1c4 | `0x554e30` | `SplitSecondTimeline::cTimelineRewindTimeManager` | 0x1024 | always |
| +0x1cc | `0x7c9be0` | `PlayerInput::cPlayerInputRewindTimeManager` | 0x20 | always |
| +0x1d0 | `0x7c9ad0` | `SplitSecondMovingAssets::cRewindTime` | 8 | always |
| +0x1d4 | `0x4bae90` | `InGame::Audio::cAudioRewindTimeManager` | 4 | always |
| +0x208 | `0x7c9780` | `SplitSecondNemesis::cNemesisRewindTimeManager` | 0x50 | only if the level has Nemesis [inf] |

All call the base constructor `0x7bd9c0`. **Particles** are also rewound, through generic `cRewindGameControllerHelper`
helpers instantiated for the Geometry, Light and Timeline families **[obs]**.

```mermaid
flowchart TB
    W["Game world object<br/>function 0x4ab900 [obs]"] --> C["+0x1a8 central state [inf]"]
    W --> P["Physics<br/>Vehicle, SICO, COCO,<br/>COCTL, NonCritical [obs]"]
    W --> G["Gameplay<br/>Powerplay, Timeline,<br/>PlayerInput, Nemesis [obs]"]
    W --> A["Presentation<br/>Audio, MovingAssets [obs]"]
    PART["Particles<br/>cRewindGameControllerHelper [obs]"] -.-> G
    B["cRewindTimeSubsystem<br/>constructor 0x7bd9c0 [obs]"] -.->|"called by each subsystem"| P
    B -.-> G
    B -.-> A
```

## 3. The history is two fixed rings in the vehicle manager: 360 frames and 800 events

**[obs]** `cVehicleRewindTimeManager` (0x44 bytes) owns two circular rings (start, element count and
capacity are fields of the object). *Correction*: an earlier reading of the constructor was inverted ("1,024 frames of
360 bytes"); `_eh_vector_constructor_iterator_(ptr, size, count)` takes the **size before the count**.

| Ring | Fields (base / capacity / start / count) | Content | Capacity |
|---|---|---|---|
| **Frames** | `+0x14` / `+0x18` / `+0x1c` / `+0x20` | one frame = **0x400 bytes** | **360 frames** = **6 s at 60 Hz** |
| **Events** | `+0x34` / `+0x38` / `+0x3c` / `+0x40` | one record = **0x4c (76) bytes** | 800 records |

The constants `59.999996` and `60.0` (`0x42700000`) in the playback code confirm the **60 Hz** step **[obs]**.

### A frame (0x400 bytes) = 32 vehicle slots **[obs]**

```mermaid
flowchart TB
    subgraph IMG["One frame: 0x400 bytes"]
        subgraph POS["0x000 to 0x1ff: 32 slots of 16 bytes"]
            P1["x, y, z: 3 floats (position)"]
            P2["flags: one 32-bit word"]
        end
        subgraph ORI["0x200 to 0x3ff: 32 slots of 16 bytes"]
            O1["quaternion x, y, z, w: 4 floats"]
        end
    end
    POS --- ORI
```

The `flags` of a vehicle **[obs on the fields, inf on the meaning]**: low byte = a vehicle state
(`+0x67c` of the vehicle object), second byte = the result of another function (`0x8c8440`), bit 16 = vehicle whose
type is 3 (probably a human-controlled vehicle). The state value `0x1d` (29) receives special handling at
playback. The **rotation is stored as a quaternion**: recording converts the vehicle's 3×3
matrix (`0x177c`…) with function `0x579a40`.

### An event (0x4c bytes) **[obs]**
For each vehicle, the manager walks a linked list of attached objects (next pointer at `+0x90`) and copies
those whose byte at `+0x8d` is non-zero: 4 vectors of 3 floats (16-byte aligned), the vehicle index, the
**current time**, and the flag. **[inf]** These are the vehicle's detached parts (cf. `cHavokBreakOffPartsListener`).
At playback (`0x7ccb20`), records whose time equals the current time recreate the matching object
(`0x8bbfc0`) with these 4 vectors and set it to the "active" state (1).

## 4. Playback is kinematic: three non-virtual functions of the vehicle manager

| Function | Role | What it does **[obs]** |
|---|---|---|
| `0x7cd060` | **record a frame** | advances the ring (overwrites the oldest when full); for each vehicle: position, flags, matrix → quaternion; then logs the attached parts into the event ring |
| `0x7ccdc0` | **one playback step** | reads the current frame; for each vehicle restores position and orientation (one function for "human" vehicles, another for the others); at the first playback frame, derives the **velocity**: `(next frame position − position) × 60`; zeroes accumulators; advances the playback cursor |
| `0x7ccb20` | **replay the events** | recreates the detached parts whose time matches |

```mermaid
flowchart LR
    REC["Record a frame<br/>0x7cd060"] -->|"position, flags, quaternion<br/>x 32 vehicles"| R1["Frame ring<br/>360 x 0x400"]
    REC -->|"detached parts<br/>4 vectors + time"| R2["Event ring<br/>800 x 0x4c"]
    R1 --> PB["Playback step<br/>0x7ccdc0"]
    PB -->|"restores position<br/>and orientation"| VEH["Vehicles"]
    PB -->|"velocity = position delta x 60 Hz"| VEH
    R2 --> EV["Replay the events<br/>0x7ccb20"]
    EV -->|"recreates the parts"| VEH
```

**[inf]** Playback is therefore **kinematic**: it teleports bodies to their recorded position and gives them the
velocity of a finite difference, instead of replaying the physics. This is essential for the port: a rewind does not
require a deterministic physics engine, only the ability to set the position, orientation and velocity of a body.

## 5. The state is restored before the physics step, recorded after

**[obs]** Function `0x4b2670` (about 1,100 lines of pseudo-code: the game update) executes the following order
at every fixed timestep. The mode (`0` recording, `1` playback) is read by `0x7bd7c0`.

```mermaid
flowchart TB
    S["Start of a simulation step<br/>0x4b2670 [obs]"] --> M{"mode = playback?<br/>0x7bd7c0"}
    M -->|"yes"| PB["Restore the state:<br/>vehicles 0x7ccdc0<br/>then 0x7cca00, 0x7cc170, 0x7ca8b0<br/>and Nemesis 0x7c9760 if present [obs on the order, inf on the classes]"]
    M -->|"no"| STEP
    PB --> STEP["Advance the world:<br/>physics, game, cameras…"]
    STEP --> M2{"mode = recording?"}
    M2 -->|"yes"| RC["Record the state:<br/>vehicles 0x7cd060<br/>then 0x7cc810, 0x7cc490, a call on the +0x1bc object<br/>and Nemesis 0x7c9770 if present"]
    M2 -->|"no"| E["End of step"]
    RC --> E
```

The matching of addresses to classes (`0x7cca00` = `SICO` playback, `0x7cc170` = `COCO`, `0x7ca8b0` =
`COCTL`) comes from the **proximity of constructors and destructors** **[inf]**. The same "restore, simulate,
record" order therefore holds for all the physics: the simulation state is restored **before** the physics step, never
after.

## 6. A central state machine (object `+0x1a8`, 0x138 bytes) switches recording and playback

**[obs]** It holds the table of the **64 registered subsystems** (64 pointers at the start of the object) and orchestrates
mode changes. Established fields:

| Offset | Role |
|---|---|
| `+0x00` to `+0xff` | table of 64 subsystem pointers |
| `+0x100` | **mode**: 0 recording, 1 playback |
| `+0x104` | loop flag (at the end of playback: replay or return to recording) |
| `+0x108`, `+0x10c` | parameter copied at segment change; set by `0x7bd7f0` |
| `+0x110` | **requested mode change** (byte) |
| `+0x114` | requested mode (0 or 1) |
| `+0x118` | start segment chosen for playback |
| `+0x11c`, `+0x120`, `+0x124`, `+0x128` | **segment** table: base, capacity, start, count (12-byte records) |
| `+0x12c` | current segment |
| `+0x130` | frame counter (incremented at each recorded step by `0x7bd820`) |
| `+0x134` | pending request (byte) |

```mermaid
stateDiagram-v2
    [*] --> Recording
    Recording --> Recording : each step<br/>0x7bd820 counts the frame
    Recording --> PlaybackRequest : 0x7bde10(duration)<br/>chooses the start segment
    PlaybackRequest --> Playback : 0x7bdea0 applies the change<br/>subsystems → ResetForPlayingBack
    Playback --> Playback : next segment<br/>0x7bdbc0
    Playback --> Recording : last segment reached<br/>ResumeRecording on the 64
    Recording --> Recording : 0x7bd930 restart<br/>ResetForRecording on the 64
```

**[obs]** `0x7bdea0` is the update of this machine (called by the dispatcher) and **returns the time to
use for the step**: the current time when recording, another time or `1` when playing back. `0x7bde10(duration)`
requests a playback: it walks back up the segment table until the requested duration is covered.

## 7. The trigger is the takedown cameras, not the physics

**[obs]** The engine strings (settings table and race options) indicate the actual use: **rewind
feeds the replay camera sequences of takedowns**, that is, the replay of a powerplay action seen from
several angles.

| String in the exe | What it indicates |
|---|---|
| `RaceSetup/Cameras/Rewind time enabled`, `RaceSetup/Cameras/Takedown Cameras Enabled` | race options that enable rewind and takedown cameras |
| `POWERPLAY: rewind time`, `POWERPLAY: camera takedowns` | powerplay settings |
| `RewindTimeMarker` | a **time marker** class placed on an event |
| `Rewind_Time_Criteria` with `Use Rewind Time`, `Rewind Time From Current Time`, `Use Most Recent Rewind Time Marker`, `Time Offset From Major Event (Impact)` | camera criteria: how far to rewind, from which marker, with what offset relative to the impact |
| `Slow_Motion_Criteria`: `Slow Motion From Major Event (Impact)`, `Time To Slow Motion Start/End` | slow motion set relative to the impact |
| `Cut_Criteria`: `Cut After Specified Time`, `Cut When Car Is Stationary`, `Cut Based On Distance To Car` | shot cut criteria |
| `CameraDirector/CameraConditions/Use Slow Mo On Takedown`, `Use Pause On Takedown` | slow motion or pause during a takedown |
| `Powerplay_Sequence1_Shot%d`, `Trying to find takedown sequence: '%s'`, `No active rewind time marker at this point.` | named shot sequences, search for an active marker |
| `game_setup/ai_to_human_control_timer_when_returning_from_takedown` | delay before the player regains control on return from the takedown |
| `RewindTime/ManualToggleEnabled`, `RewindTime/DebugPlaybackMode` | **manual development control** |

Neighbouring RTTI classes **[obs]**: `Cameras::cTakeDownCameraMode`, `Cameras::cGameEventSequenceCameraMode`,
`CameraDirector` / `PowerplaySequenceDirector` (settings), `CameraDebugTools::cTakedownTriggerManager`.

**Link with the decompiled code [obs/inf]**: function `0x7bdf30` (which reads input actions `0x32` and `0x33`)
is active only if a global flag is raised: it is the **manual debug control**
(`RewindTime/ManualToggleEnabled`), not the game's trigger. The game's trigger goes through the sequence camera code:
`0x7bde10` (playback request) is called by `0xab2140` (`outro_p` sequences), `0xa9b4b0`,
`0x4c2130` and by the function that looks up the takedown sequence (`0xab2c60`, "active rewind time marker" messages).
These functions are called indirectly: they cannot be linked to their caller through the call graph.

```mermaid
sequenceDiagram
    participant PP as Powerplay
    participant TT as Race events
    participant RT as RewindTime system
    participant CD as Camera director
    participant JR as Player
    Note over RT: permanent recording, 360 frames = 6 s
    PP->>TT: takedown, impact on a rival
    TT->>RT: places a RewindTimeMarker on the event
    TT->>CD: requests a takedown sequence
    CD->>CD: looks for a sequence and an active marker
    CD->>RT: 0x7bde10 duration from the criteria
    RT->>RT: kinematic playback of the 11 subsystems
    CD->>CD: successive shots, slow motion or pause depending on the impact
    CD->>RT: end of sequence, back to recording
    RT->>JR: control returned after a delay
```

**[inf]** The flow above was reconstructed from names and strings. **Correction (T11, chapter 7 of the review)**: nothing places a
`RewindTimeMarker` at the moment of the hit. The marker is a `cCameraHelperEntry` of the powerplay timeline (enum value 3 of `CameraHelperType`,
unused; the shipped data uses value 4, `CamSelectionAndRWTMarker`) that pushes a record into a 16-slot pool while its authored time window is
active; the player camera mode polls the pool (`0xab3c40` -> `0xab2c60`) and the takedown mode starts the rewind (`0xa9b4b0` -> `0x7bde10`).
See `docs/review/07-powerplays-and-rewind.md`. **[inf]** The
6-second history limit bounds the duration of a takedown replay.

## 8. What remains to be done (T1) and what is not known yet
- **[done]** Trigger identified (§7): takedown cameras; actions `0x32`/`0x33` are the debug control.
- **[done, T11]** Who places the markers: the powerplay timeline data (`docs/review/07-powerplays-and-rewind.md`). **[?]** the rest of the camera director.
- **[?]** The content of the rings of the 10 other subsystems (only the vehicles have been decompiled in detail).
- **[?]** The fields of the vehicle object read at recording (`+0x175c` position, `+0x177c` rotation, `+0x67c`
  state, `+0x186c` mode): to be linked to a class once it is identified.
- **[?]** The position/velocity setter functions called at playback (`0x8bf030`, `0x8bd600`, `0x8bba80`,
  `0x8bc700`, `0x8bc730`, `0x8bd0a0`): these are the entry points into the physics (Havok), hence the junction with T5.

## 9. Mistakes corrected (see [`mistakes.md`](mistakes.md), no. 24 and 25)
- no. 24: two methods had their meaning swapped (`ResumeRecording` / `ResetForPlayingBack`), corrected by the engine strings.
- no. 25: history ring wrongly sized ("1,024 × 360" instead of **360 × 1,024**).

## Method (reproducible)
`tools/q.py refs <vtable>` → `callers <ctor>` → `batch_decompile` in batches of 2 to 10 small functions; for a
large function (the dispatcher is 38 KB of pseudo-code), save the result in `analysis/pseudo/` and read
only the useful lines with `grep -n` (here: the calls to the manager's functions).

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| What is the rewind system? | one interface of three methods (`ResetForRecording`, `ResumeRecording`, `ResetForPlayingBack`), eleven subsystems, built by `0x4ab900` | [obs] |
| How much history is kept? | 360 frames of 0x400 bytes (6 s at 60 Hz) and 800 events of 0x4c bytes, vehicle manager | [obs] |
| Does playback replay the physics? | no: positions and orientations are set, velocity is a finite difference x 60 | [inf] |
| Does the port need a deterministic engine for rewind? | no: it needs to set position, orientation and velocity of a body | [inf] |
| When is the state restored? | before the physics step; recorded after it | [obs] on the order, [inf] on the classes |
| What triggers a rewind? | the takedown camera code (`0xa9b4b0` -> `0x7bde10`); the input actions `0x32`/`0x33` are a debug control | [obs] / [inf] (T11) |

**What is not known yet.** The ring contents of the ten other subsystems (only the vehicles were decompiled in detail), the class behind the vehicle-object fields read at recording, and the entry points of the position and velocity setters into Havok (§8).
