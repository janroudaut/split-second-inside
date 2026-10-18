# Chapter 7 — Powerplays, Nemesis and rewind

**The question.** When a rival is wrecked by a powerplay, the game shows the moment again from several angles, in slow motion, and then
hands the car back to the player. Chapter 5 (docs/13) found the machine that makes time go backwards: eleven subsystems recording into a
360-frame ring. It left one hole: **who decides that a takedown is replayed, where does the "rewind marker" come from, and how long is the
player kept out of the driver's seat?** The answer turns out to be mostly *data*: the marker is not placed by game code at the moment of the
hit, it is authored in the powerplay timeline, hours of designer work before the game ships.

**Marks.** **[obs]** = measured by [`specs/checks/check_takedown_cameras.py`](../../specs/checks/check_takedown_cameras.py)
(52 assertions, about 3 s); **[inf]** = inferred from decompiler output or names, not locked by a check; **[?]** = unknown. Pseudo-code is
decompiler output (Ghidra), not original source. Function names are the ones Ghidra invents (`FUN_…`) except where RTTI gives a class.

---

## 1. The answers in one table

| Question | Answer | Mark |
|---|---|---|
| What is a `RewindTimeMarker`? | one value (**3**) of an enum `CameraHelperType` carried by a **timeline entry** (`cCameraHelperEntry`), not a runtime object created on impact | [obs] |
| Who places it? | the **level designers**, in the powerplay timeline XML; at run time the entry's update (`0x587770`) pushes a record into a 16-slot queue when its start time is reached and removes it at its end time | [obs] |
| Which marker types does the code use? | **only type 4**, `CamSelectionAndRWTMarker` ("camera selection and rewind-time marker"); types 0-3 are parsed but never queried, and the 82 shipped entries are all type 4 (81) or have an empty type (1) | [obs] |
| Who consumes the marker? | the **player camera mode** polls `0xab2c60` through its slot 4 (`0xab3c40`); on success it returns mode id **5**, the takedown camera mode (`cTakeDownCameraMode`) | [obs] for the chain, [inf] that id 5 *is* that class |
| Who starts the rewind? | the takedown mode, once per shot: `0xa9b4b0` computes a frame count and calls the rewind manager's playback request `0x7bde10` | [obs] |
| How far back? | `N = last - offset x 62.5 - reference` frames, skipped if `N <= 10`, clamped to **360** (takedown shots) or **180** (event-sequence shots) | [obs] constants, [inf] meaning of the terms |
| What is "slow motion" in a takedown? | a **half-speed playback flag** (rewind manager field `+0x10c`) driven by the shot's slow-motion window, not a time scale | [obs] for the flag's source, [inf] for the name |
| Who hands control back? | two tweak floats: **0.5 s** generic and **2.0 s** "when returning from takedown" (range 0-10), selected when the player's camera mode id is 5 | [obs] |
| Is any middleware involved? | no: timeline, queue, camera modes and rewind manager are all in-house code | [inf] (no import or RTTI of a middleware in these paths) |

---

## 2. Powerplays are data: the timeline files

A powerplay (a crane dropping a girder, a collapsing chimney…) is not scripted in code. Each one is a **timeline** XML file in the
`*powerplays` archives, a flat list of `TimeLine_Effect` entries, each with a type, a transform and a `Timer_Start`/`Timer_End` window.

**[obs]** The corpus has **587** timeline files (powerplays and vehicle timelines of the seven powerplay archives) holding
**15,231** entries. The `Effect_Type` histogram: 0 (particles) 6,823, 7 (moving assets, boxes) 2,084, 5 1,941, 8 (audio) 1,452, 4 (nested
timelines) 1,235, 1 646, 9 (area of effect) 298, 3 258, 15 154, 14 118, 13 (danger zone) 103, **12 (camera helper) 82**, 11 37.
Names are only certain for the types whose `Effect_Name` is explicit in the data (8, 9, 12, 13).

**[obs]** In the executable these are 26 classes in the `SplitSecondTimeline` namespace; the entry classes derive from
`cTimelineEntry@Timeline`. The vtable of an entry class has 21 slots; for `cCameraHelperEntry` (vtable `0xbd4d24`) slot 2 is the per-tick update
(`0x587770`), slot 5 the reset (`0x587930`) and slot 16 the (de)serialiser (`0x587b30`). The neighbouring classes (`cAudioEntry` slot 2
`0x58b940`, `cActionZoneEntry` `0x586d20`, …) fill the same slots **[obs]**, which is how the slot meaning is read **[inf]**.

> **Dig: the markers are 2009-2010 work.** The id stamp in `Effect_EventIDString` of the 82 camera helpers is a Unix time (the prefix before the
> dot, **[inf]** that it is the creation time): they span **2009-09-16 to 2010-04-09**, the executable being linked on 2010-05-05 *[obs,
> `check_dating.py`]*. The takedown replay was therefore still being authored a month before the build. *[ctx?]* Typical for a game whose
> signature feature was tuned by hand, one powerplay at a time. Proof: `check_takedown_cameras.py`.

---

## 3. The marker: a camera helper in a timeline

### 3.1 What the data says

```xml
<TimeLine_Effect CameraHelperType="CamSelectionAndRWTMarker" IsBox="true" UseAsSequenceName="false"
                 AnimationName="" AnimationBone="" CameraName="PP14 GirderDrop_1_DetCam1"
                 Effect_Name="CameraHelper" Effect_Type="12" Effect_EventIDString="1268759832.1045883425" …>
  <Transform> … Row3 X="-0.71" Y="25.53" Z="38.78" </Transform>
  <Size X="100" Y="100" Z="100"/>
  <Effect_Timer Timer_Start="0.0" Timer_End="4.0" Effect_Stretch="1.0"/>
</TimeLine_Effect>
```
*(`out/powerplantpowerplays/powerplays/timelines/pp14_girderdrop_t.xml`, excerpt)*

**[obs]** Over the whole corpus: 82 camera helpers in 57 files; 81 have `CameraHelperType="CamSelectionAndRWTMarker"`; **one** (in
`pg_telescopiccrane_s_t.xml`) has an empty type and an empty `CameraName`, an authoring leftover that the parser maps to nothing. The window
(`Timer_End - Timer_Start`) runs from **2.22 s to 10.08 s, median 4.0 s**. 49 are boxes (`IsBox`), 33 points.
**13** set `UseAsSequenceName="true"`; for **12 of them** `CameraName` equals (case-insensitively) the name of a scenario in the
`TakeDownSequences` data (84 scenarios, [`cameras.md`](cameras.md)); none of the 69 others does **[obs]**. So `CameraName` is *either* the name
of a camera in the level (69 helpers) *or*, when the flag is set, the name of the **takedown sequence to play** (12 matches, 1 miss:
`PP12_road_explode_2_P`, **[?]** probably a sequence defined in another level's file).

### 3.2 What the code says

`0x587b30` serialises the entry: `CameraHelperType`, `IsBox`, `Transform`, `AnimationName`, `AnimationBone`, `CameraName`, `UseAsSequenceName`.
It computes a **CRC-32** of `CameraName` (table `0xbc53d8`, no final xor, the same hash as the sequence lookup `0xa7f600`) and keeps it at `+0x3e0` **[obs]**.
`0x5872a0` turns the type string into the enum stored at `+0xbc`:

| Value | String | Used by the shipped data | Queried by code |
|---|---|---|---|
| 0 | `FocusOnPoint` | no | no |
| 1 | `DontFocusOnPoint` | no | no |
| 2 | `CameraSelection` | no | no |
| 3 | **`RewindTimeMarker`** | no | no (no query site passes 3) |
| 4 | `CamSelectionAndRWTMarker` | **yes (81 of 82)** | **yes, the only value** |

**[obs]** All six call sites of the type queries (`0x7c10f0` and `0x7c1020` in `0xa99f40`; `0x7c1120` and `0x7c1160` in `0xab2c60` and `0xab2a20`) push the literal 4. The string
`RewindTimeMarker` that the earlier analysis (docs/13 §7) took for "a class that is placed on the event" is therefore only *one value of an enum* and,
in this build, a **dead value**: a designer can write it, nothing reads it. The marker that works is the combined one. **[inf]** The name
says what it does: it both *selects a camera* (the helper's name, found by CRC at `0xaa8500`) and *marks a time*.

### 3.3 The update: idle, active, finished

`0x587770` is a three-state machine on `+0x1c` **[obs on the code, inf on the names]**:

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Active : timeline time >= Timer_Start (+4)<br/>0x7c0da0 pushes a record into the queue
    Active --> Active : each tick, a moving helper refreshes its position<br/>0x7c0f90
    Active --> Finished : time >= Timer_End (+8)<br/>0x7c0f30 removes the record
    Finished --> Idle : reset slot 0x587930 clears the whole queue (0x7c0a80)
```

**[obs]** `0x7c0da0` is called from exactly one place, `0x587909`, in the idle-to-active transition. It receives the helper's id (`+0x20`), the
`IsBox` byte (`+0x28`), the transform (`+0x7c`), the half-extents (`+0x6c`), the **type (`+0xbc`)**, the name CRC (`+0x3e0`), the start time,
a string (`+0x3e4`), the `UseAsSequenceName` byte (`+0x4ec`) and an owner id (`+0x24`). The timeline therefore drives the whole mechanism:
the marker is "active" exactly while the powerplay's own clock is inside the helper's window.

---

## 4. The queue of active markers

`0x4ad500` allocates one global object (pointer at `0xd710d8`) of **0x18fc** bytes (an allocation of 0x1900 with a 4-byte header) **[obs]**.
It is a fixed pool, not a growing list:

```
 +0x0000  record[0]   0x178 bytes
 +0x0178  record[1]
   …         16 records in all (vector constructor 0x7c12a0: count 0x10, size 0x178)
 +0x1780  count (u32)                      producer drops new events when count == 16 (0x7c0da0)
 +0x1784  "current marker" scratch record  (0x178 bytes, ends exactly at 0x18fc)
            +0x17e0 = record+0x5c   CRC-32 of CameraName
            +0x17e4 = record+0x60   start time (float)
            +0x17e8 = record+0x64   frame counter when the marker went active (0x7bdce0)
            +0x17ec = record+0x68   sequence name (256-byte string)
            +0x18f4 = record+0x170  UseAsSequenceName
            +0x18f8 = record+0x174  owner id
```

| Record offset | Field | Source |
|---|---|---|
| `+0x00` | id | helper `+0x20` |
| `+0x04…+0x3c` | 4x3 floats: transform (3 rows + translation), stride 0x10 | helper `+0x7c` |
| `+0x44…+0x4c` | half-extents | helper `+0x6c` |
| `+0x54` | `IsBox` | helper `+0x28` |
| `+0x58` | **marker type** | helper `+0xbc` |
| `+0x5c` | CRC-32 of `CameraName` | helper `+0x3e0` |
| `+0x60` | start time (also the "most recent" key) | helper `+4` |
| `+0x64` | **recording frame counter at creation** | `0x7bdce0` |
| `+0x68` | string | helper `+0x3e4` |
| `+0x170` | `UseAsSequenceName` | helper `+0x4ec` |
| `+0x174` | owner id | helper `+0x24` |

**[obs]** Only ten functions reference the pool's global: constructor `0x4ad500`, destructor `0x4ae4f0`, producer `0x587770`, reset
`0x587930`, and the consumers `0xa99f40`, `0xa9f520`, `0xa9b4b0`, `0xaa8500`, `0xab2a20`, `0xab2c60`. The query helpers are `0x7c10f0` (count of
a type), `0x7c1020` (most recent record of a type), `0x7c1120` (count of a type *and* owner id) and **`0x7c1160`, which picks the most recent
record of a type and owner and copies it into the scratch record at `+0x1784`** (its last instruction pair is `add ecx, 0x1784 ; call 0x7c0bf0`,
the record assignment). The "consumption" does not delete the event; it *latches* it, and the takedown code afterwards reads the latched
fields (`+0x17e8`, `+0x17ec`, `+0x18f4`).

The pool is also read for other purposes **[inf]**: `0xa99f40` (count of type 4, then pick the camera object whose name CRC is at `+0x5c` and
select it) and `0xa9f520` (a loop over all records computing, for each, a projected screen size and counting those visible) belong to the
camera director's own selection logic. They explain why the marker type is called "camera selection": **[inf]** while a type-4 helper is
active the director can pin the named camera, even outside a takedown.

---

## 5. From marker to takedown camera

```mermaid
flowchart TB
    XML["Powerplay timeline XML<br/>CameraHelper, type 4, window 2-10 s"] --> CH["cCameraHelperEntry::update 0x587770<br/>idle to active at Timer_Start"]
    CH --> Q["Marker pool 0xd710d8<br/>16 records, 0x7c0da0"]
    PCM["cPlayerCameraMode slot 4 = 0xab3c40<br/>(mode selector, every frame)"] --> AV["0xab2c60 takedown available?"]
    Q --> AV
    AV -->|"0x7c1120(4, owner id) > 0<br/>0x7c1160 latches the record<br/>look up the sequence by name<br/>first shot valid? 0xa9b330"| OK["returns mode id 5"]
    OK --> TD["cTakeDownCameraMode<br/>enter slot 1 = 0xab2a20"]
    TD --> UP["update slot 3 = 0xab2840<br/>shot by shot, up to 10"]
    UP --> SH["0xa9b4b0 starts a shot"]
    SH --> RW["rewind playback request<br/>0x7bde10(N frames)"]
    RW --> RT["RewindTime manager<br/>kinematic playback of 11 subsystems"]
    UP --> EX["exit slot 2 = 0xab2800<br/>half-speed flag := 0"]
```

### 5.1 Is a takedown available? `0xab2c60`

Called only by the mode selector `0xab3c40` (slot 4 of `cPlayerCameraMode`) **[obs]**. Steps, from the decompiled code:

1. `0x7c1120(4, *(ctx+0xf0))`: is there an active type-4 marker for this owner id? If not: the debug string
   `No active rewind time marker at this point.` and return 0.
2. Otherwise `Found active rewind time marker.`, then `0x7c1160(4, id)` latches the record.
3. Choose the **sequence name** from the latched `UseAsSequenceName` byte (`0xd710d8+0x18f4`) **[obs]** on the structure of the code: when it is
   set, only the marker's own string (`+0x17ec`) is tried (log line `Trying to find custom named takedown sequence: '%s'`); when clear, the
   context name at `ctx+0xa8` is tried first and then a second name at `ctx+0x60` (`Trying to find takedown sequence: '%s'`, two sites). The
   meaning of the two context names is **[?]**.
4. `0xa98820` stores the name and two numbers (`ctx+0xf4`, `ctx+0xf8`) in the director; `0xa7f600` looks the sequence up: a
   CRC-32 of the name in a sorted array of 8-byte `(crc, pointer)` pairs (`this+0x3d4` count, `this+0x3d8` data). **[inf]** When the number
   `ctx+0xf4` is greater than one the lookup first tries the format `%s%d` (string `0xc160e8`) and then the bare name: a **variant per count**
   (for instance per number of wrecked cars).
5. `0xa9b330(impactFrame, 0xb)` on the first shot picks its primary or secondary camera (random draw against the "chance of using secondary camera", 0 in all shipped data, `cameras.md`) and checks that a camera of that style exists. Messages: `Found sequence doesn't have valid first shot.` /
   `Found sequence have a valid shot.`

`0xab3c40` then returns **5** when the test succeeded and the "trigger" flag `0xd9a5ec` is up, or after a loop over the candidate cars
(`0xab1700`, **[?]** the exact criterion) **[obs]** for the two `mov eax, 5` sites. Two debug buttons feed it **[obs]**:
`CameraDirector/TakedownCameraMode/Force TakeDown Camera` (flag `0xd9a5d4`, ORed into "available") and
`.../Trigger TakeDown Camera` (flag `0xd9a5ec`).

### 5.2 Entering the mode, `0xab2a20`

Latches the event frame (`ctx+0x194`) in the mode (`+0x20`), repeats the marker consumption and sequence lookup, then computes the **time
budget** of the takedown: `min(3.0 s, (350 - (now - markerFrame)) x dt)` into mode `+0x2c` **[obs]** on the structure (`0x15e` = 350 frames,
`3.0` the float literal), **[inf]** for the reading: a marker that is older than about 5.8 s (350 of the 360 recorded frames) leaves no room
to rewind, and a fresh one is capped at 3 s of replay.

### 5.3 The shot loop, `0xab2840`

The update walks the shots of the sequence (index in mode `+0x1c`),
and calls `0xa9b4b0(frame, 0xb)` to start the next one when the previous finished (`0xa9b710` reports the end). The loop bound of **10**
shots is the takedown mode's own array (`this+0x14` + `0x110` + 4 x index); the director's scenarios hold more (`cameras.md`: up to 20 per
scenario, 333 active shots) **[?]** how the two limits relate. At each tick it advances
the sequence clock by `dt` (`0xa98820` with `time + dt`). The slots also write output flag bytes (`+0x57c`, `+0x57e`, `+0x588`, `+0x589` of their second argument); `0x4c2130` reads the
neighbouring bytes (`+0x580`, `+0x588`, `+0x589`, `+0x58a`) and forwards them to `0x799110` as numbered events **[inf]**, so the mode
reports "takedown started / over / …" to the outer game through that block. The events' meaning is **[?]**.

The shot grammar itself (cut, slow-motion and rewind criteria, 108 scenarios, 1,310 shots) is measured in [`cameras.md`](cameras.md); the
serialisation of one shot is `0xa9b7e0`, with the strings `Rewind_Time_Criteria` (`1a; Use Rewind Time`, `1b; Rewind Time From Current Time`,
`2a; Time Offset From Major Event (Impact)`, `3a; Use Most Recent Rewind Time Marker`), `Slow_Motion_Criteria` and `Cut_Criteria`.

---

## 6. How far does time go back?

`0xa9b4b0` (start of one shot) is the only place where the number of frames is computed for a takedown. With the shot's three rewind
booleans **[inf]** mapped from their use: *use rewind* (`+0x20`), *from current time* (`+0x21`), *use most recent marker* (`+0x28`), and the
signed offset in seconds (`+0x24`):

```mermaid
flowchart TB
    A{"use rewind? +0x20"} -->|no| Z["no rewind: shot plays live"]
    A -->|yes| B{"use most recent marker? +0x28"}
    B -->|yes| N1["N = last - markerFrame<br/>(0x7bdd20 minus 0xd710d8+0x17e8,<br/>N = 0 if the marker frame is -1)"]
    B -->|no| C{"from current time? +0x21"}
    C -->|no| N2["N = last - offset x 62.5 - impactFrame"]
    C -->|yes| N3["N = last - offset x 62.5 - now (0x7bdce0)"]
    N1 --> K
    N2 --> K
    N3 --> K
    K{"N"} -->|"< 0 or <= 10"| Z
    K -->|"> 360"| M["N := 360"]
    K -->|"11..360"| P["0x7bde10(N): playback request"]
    M --> P
```

**[obs]** Constants: the seconds-to-frames factor is the float at `0xc5c124`, **62.499996 = float(1 / 0.016)**; the clamp is `0x168 = 360`
frames (the size of the history ring, docs/13); the dead zone is `N <= 10`. The event-sequence mode (race intro/finish/outro,
`0xab2140`) uses the same factor but clamps at `0xb4 = 180` frames, with the same dead zone.

**Quirk worth reproducing.** The factor is 62.5 frames per second of offset whereas the fixed simulation step is **1/60** s (`0xba0d20`,
chapter 3) **[obs]**: a designer's offset of 2.0 s asks for 125 frames, which is 2.083 s of recorded game time **[inf]**, about 4 % more. The
sequence clock is rewound by `N x dt` (`0xa98820`), not by the offset, so only the *reference point* of the replay shifts, never the
clock. The origin of 0.016 (a 16 ms frame budget in the tooling?) is **[?]**.

After `0x7bde10` the shot sets the loop flag (`0x7bd7e0(1)`, rewind manager `+0x104`) and resets the half-speed flag (`0x7bd7f0(0)`).

### 6.1 Slow motion is half-speed playback

`0x7bd7f0(flag)` writes rewind manager field `+0x10c`. **[obs]** Its callers are the race-start function `0x4c2130`, the shot start
`0xa9b4b0`, the per-frame shot update `0xa9b710` (which passes the result of the shot's slow-motion test `0xa9b130`, and writes the same
boolean into byte `+0x2c` of its output block), the event-sequence shot `0xab2140`, and both mode exits (`0xab2800`,
`0xab38a0`, which pass 0). The debug function `0x7bdf30` fills the same field from the tweak `RewindTime/HalfSpeedPlayback` (`0xd82674`)
**[obs]**. **[inf]** So the "slow motion" of a takedown is the **replay running at half speed**: the world is restored from the ring at
every second step. The shot's `Slow Motion From Major Event (Impact)` / `Time To Slow Motion Start/End` windows toggle it.

---

## 7. Handing the car back

When the takedown mode is active the player must not keep driving a car that is being teleported by the replay. The function `0x4bd0d0`
(called from `0x4b06f0`) walks the players and, for each one, may switch its controller (through `0x8c3ab0`, **[inf]** AI or human) and arms a timer
at player block `+0x114`:

- if the player's camera mode id (the first dword of the 0x590-byte per-player camera input block) is **5**, the timer takes the value of the tweak
  **`game_setup/ai_to_human_control_timer_when_returning_from_takedown`** (`0xd11b2c`);
- otherwise it takes **`game_setup/ai_to_human_control_timer`** (`0xd11b24`) **[obs]**.

**[obs]** Both are `NumericTweakNode<float>` registered by `0x487ae0` with the range **[0, 10]**; the initial values stored in the file's `.data` are
**0.5 s** and **2.0 s**. **[inf]** The names say it: the car is driven by the AI during the replay and the human regains it after the delay;
the longer one after a takedown gives the player time to see the replay end. The consumer of `+0x114` is **[?]**.

Three more switches decide whether the system runs at all **[obs]**:

| Switch | Where | Default | Effect |
|---|---|---|---|
| `RaceSetup/Cameras/Rewind time enabled` | tweak bool `0xd36da8`, getter `0x7919c0` (only caller `0x4c2130`) | on | gates the rewind requested by `0x4c2130` (a race-level function, taken only with one local player) **[inf]** |
| `RaceSetup/Cameras/Takedown Cameras Enabled` | tweak bool `0xd36db0`, getter `0x7919d0` (only caller `0x4c02d0`) | on | copied into an object byte (`+0x11`) |
| `RewindTime/ManualToggleEnabled`, `RewindTime/DebugPlaybackMode`, `RewindTime/HalfSpeedPlayback`, `RewindTime/NumFramesToPlayback` | debug function `0x7bdf30` (actions `0x32`, `0x33`) | off | manual rewind, development only (docs/13) |

---

## 8. The other user of rewind: event sequences

`cGameEventSequenceCameraMode` (vtable `0xc5ed6c`: constructor-side slot 0 `0xab2120`, enter `0xab1e20`, update `0xab2640` which delegates
to `0xab2140`) plays the race intro, start, finish and outro sequences (`CameraDirector/Debug/GameEventSequences/Intro|Start|Finish|Outro`).
**[obs]** It holds up to 20 shot records of 0x130 bytes (`Powerplay_Sequence1_Shot%d`, loops bounded by `0x13`/`0x14`). For each shot with a
negative rewind offset (float at record `+0x2c8`) it requests a playback of the equivalent frames: this is how an **outro replays the moment of
the finish** from a sequence camera. A name compared with the string `outro_p` has its own handling at the top of the function (it forces output flags `+0x580` = 1 and
`+0x584` = 2 on its second argument). **[?]** What `outro_p` designates and the meaning of the record fields `+0x1a4…+0x2cc`.

---

## 9. Nemesis

**[obs]** The `SplitSecondNemesis` namespace has **55** RTTI classes, the largest powerplay-adjacent family (docs/15 lists the components:
car and air engines, aggression, missile targeting, car explosion, keyframed physics, helicopter and demolition AI). Its history is part of
the rewind: `cNemesisRewindTimeManager` is one of the eleven subsystems (docs/13), recorded and restored in the same loop. The strings show a
tuning surface under `GameLogic/Nemesis/…` and scripted scenarios in the `nem_` levels. **[?]** Everything else: this review did not decompile
Nemesis behaviour. What matters for rewind is only that a replayed helicopter or truck must be restorable like a car (position, orientation,
velocity), so its animation-driven body (`cNemesisKeyframedPhysicsComponent`) is replayed **kinematically**, consistent with docs/13 §4.

---

## 10. What is linked but unused, what is home-made, what the port must reproduce

**Dead or unreachable.**
- `CameraHelperType` values 0-3 (parsed, never queried; absent from the data) **[obs]**; `RewindTimeMarker` in particular.
- The one empty-type, empty-name helper in `pg_telescopiccrane_s_t.xml` **[obs]**.
- The `CameraDirector/PowerplaySequenceDirector/Debug Takedown Sequences` tweaks and the two debug buttons of §5.1 are tooling paths **[inf]**.

**Home-made over middleware.** All of the above (timeline format, entries, marker pool, camera modes, rewind manager, tweak variables) is
game code; the only third-party elements nearby are Havok (bodies teleported by the replay) and Scaleform (the HUD overlays
`PlayTakeDownInOverlay` / `PlayTakeDownOutOverlay`, string refs in `0x806970`) **[obs]** on the strings.

**What the port must reproduce exactly.**
1. The marker is an **active-window object** of a powerplay timeline, driven by the timeline clock, with a pool of **16**; a full pool drops
   new events silently.
2. Only type 4 counts. The consumer takes the **most recent** active marker of the right owner and latches it; "most recent" is the greatest
   start time, ties resolved by the lower slot index.
3. Rewind frames use the **62.5 factor** (not 60), the dead zone `N <= 10`, the clamps 360 and 180, and the order of the three reference
   modes of `0xa9b4b0`.
4. The sequence clock is rewound by `N x dt`, with `dt` the fixed step.
5. Slow motion is **half-speed replay**, set from the shot's slow-motion window and cleared when the mode exits.
6. Sequence lookup is by CRC-32 of the name, with the `%s%d` variant first when the count exceeds one.
7. Hand-back delays **0.5 s / 2.0 s**, chosen by camera mode id 5, tweakable in [0, 10].
8. The time budget `min(3.0 s, (350 - age) x dt)` of a takedown, with the marker's age taken from the frame counter stamped at creation.

---

## Port update (2026-10-18): powerplays, rewind and cameras as code

- **Powerplays are played** (`ss-powerplay`, `docs/46`, check `check_powerplays.py`). A powerplay is data only: a definition (`.powerplays`) naming timelines, timelines (XML) naming entries, and a Havok packfile (`.hkpps`) holding the animations, the keyframed bodies, the trigger boxes and the areas of effect. The animation is Havok `hkaSplineSkeletalAnimation`: 2,721 clips in 19 packfiles (2,534 with data), block layout and six rotation kinds decoded, every block closes; the model is skinned on the GPU from a bone-matrix texture (3 texels per bone). The timeline clock is an integer tick of 1/60 s (`0xa1fc00`, constant `0xc4af94`) and an entry fires when `start <= t < end`; an entry with `End < Start` never fires. An animation entry (`cAnimationEntry` `0x589270`) only starts the clip, which then runs by itself at rate `1 / Effect_Stretch` (the window equals the clip duration times the stretch for 206 of the 221 type-5 entries of downtown) **[obs]**. Scripted events are `EventEntry` `0x583cc0` and its executor `0x584160` read from decompiler output and not locked by a check, hence **[inf]** here (`[obs-dec]` in `docs/46`). The rules that pick which trigger starts which powerplay are only partly traced **[?]**; offscreen frames show a collapsing building.
- **Rewind on the player's car** (`docs/41`). The sandbox wires the player's rewind button (Y or R) to the machinery of §6 and §7: `rewind_frames(last, -3.0, Now, 180)` gives `-3 x 62.499996 = -187`, clamped to 180 frames (360 is reserved for takedowns), the order is count, restore, physics, record, and the hand-back timers of §7 are 0.5 s, or 2.0 s when the camera mode id is 5. A test restores the car state bit for bit on each of the 180 replayed ticks **[obs]**; that the original stores the body position and that the AI drives during the hand-back are **[inf]**.
- **The takedown director exists as code** (`ss-camera`, `docs/27` §10): mode 5 when an active type-4 marker is found and the trigger flag is up, the sequence chosen by the CRC-32 of its name (seed all ones, standard table `0xbc53d8`), first with the `%s%d` variant when the count is above one **[obs]** structure; the variant per number of wrecked cars is **[inf]**.
- **The race start is a sequence, not a grid camera.** The sequence `PowerplaySequenceDirector/startline_p` lasts 5.0 s: a logo flash, letterbox bars of 12.75 % of the height each, a long-lens side shot, a wide wheel or bumper shot, a wide low rear three-quarter, then a blend into the chase view; the last shot has no camera of its own, so the blend back to the player's camera is a data shot at the end of the sequence, not at the GO (`docs/27` §9; the screenshots come from the reference tooling, `docs/38`) **[run]** for the picture, **[obs]** for the data.
- **Powerplay and Nemesis in the chase camera** (`docs/27c`): contact, Nemesis proximity and powerplay audio shakes, bump springs and the camera collision box cast `0xa87b90` are ported and replayed against the original `cChaseCamera::Update` (`0xa89240`) on 39 scenarios and two parameter sets (17,880 frames): every state word in the scenario's range is bit-identical on every frame, and the pose stays within 5.6e-5 relative **[obs]**.
- **Not done:** the consumers of the trigger enter and leave queues (chapter 5, item 3), the effect types 1, 3, 5, 11, 14 and 15 of the timeline files, and Nemesis behaviour.

## 11. What is not known yet

- **[?]** The criterion used by the loop in `0xab3c40` (`0xab1700`, `0x6ace90`) after the marker test, and what returns modes 8 and 9.
- **[?]** Which camera mode ids map to which class (id 5 as `cTakeDownCameraMode` is inferred from the hand-back code and from `0xab3c40`; the mode table
  was not read).
- **[?]** The consumer of the hand-back timer (`+0x114`) and the exact meaning of the controller switch `0x8c3ab0`.
- **[?]** `ctx+0xf0` (the owner id queried), `ctx+0xf4` (count used for the `%s%d` variant) and `ctx+0x194` (the impact frame): the structure that
  `0xab2c60` and `0xab2a20` receive was not typed; the writers (the powerplay hit code) are not located.
- **[?]** Who calls the timeline entries' update slot (the powerplay runner), and what stops the pool being cleared by a reset at the wrong time.
- **[?]** The origin of 0.016 in the 62.5 factor and whether the offsets in the shipped sequences were authored against 60 or 62.5.
- **[?]** The remaining shot fields of `cGameEventSequenceCameraMode` (§8) and the `outro_p` special case.
- **[?]** Nemesis behaviour (§9); `RaceSetup` start rewind (`0x4c2130`, what the 'N' frames are for at race start).
- **[?]** The effect types 1, 3, 5, 11, 14 and 15 of the timeline files.

## 12. Checks that lock this chapter's numbers

[`specs/checks/check_takedown_cameras.py`](../../specs/checks/check_takedown_cameras.py): the vtables (takedown mode, event-sequence mode,
player mode slot 4, camera helper entry); the call graph (`0x7bde10` four callers, `0xa9b4b0`, `0xab2140`, `0x7c1120`/`0x7c1160`,
`0xab2c60`, `0x7c0da0`); the enum order in `0x5872a0`; the literal 4 at the query sites; the single producer site; the queue (16 x 0x178,
count, scratch record, 0x1900 allocation, ten users, creation-frame stamp, three readers of `+0x17e8`); 62.499996 and 1/60; the clamps 360
and 180 and the dead zone; the two tweak floats (range, defaults, mode 5 selection); the mode selector and the two debug buttons; the two
bool tweaks; the half-speed flag; and the data (82 helpers, types, windows, sequence-name matches, 587 files, 15,231 entries, dates). The
**[inf]** readings (names of the three rewind booleans, sequence variants, nothing about Nemesis) have no check.

## 13. Mistakes made on the way

- docs/13 §7 drew "the race events place a `RewindTimeMarker` on the event" from the string alone. The marker is authored data (§3), and
  `RewindTimeMarker` itself is a dead enum value. Corrected in docs/13 §7-§8.
- A first reading of the pool concluded that the fields at `+0x17e0…+0x18f4` were "never written" because no instruction stores to those
  displacements. They are written as a whole by the record assignment `0x7c0bf0` into the scratch record at `+0x1784` (`+0x1784+0x64 = 0x17e8`).
  Lesson: an absence of stores to a displacement proves nothing when the object is filled by a bulk copy.
