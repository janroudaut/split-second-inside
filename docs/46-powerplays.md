# 46 — Powerplays: the scripted destruction

A powerplay is a collapsing building, an exploding tanker, a crane dropping a girder. This chapter documents how the executable plays one and what
the `ss-powerplay` crate reproduces. Tasks P16 and Y1 (section 5); companion of `docs/review/07` (rewind marker and takedown cameras, which this chapter does not repeat).

**Marks.** **[obs]** is locked by `specs/checks/check_powerplays.py` (executable bytes, archives, the Rust figures); **[obs-dec]** is read from the
Ghidra decompiler output (addresses given) and not locked by a check; **[inf]** is inferred; **[?]** is unknown.

## 1. Summary

| Question | Answer | Mark |
|---|---|---|
| What is a powerplay? | data only: a definition (`.powerplays`) naming timelines, timelines (XML) naming entries, and a Havok packfile (`.hkpps`) holding the animations, the keyframed bodies, the trigger boxes and the areas of effect | [obs] |
| What plays the animation? | Havok `hkaSplineSkeletalAnimation` clips (2,721 clips in 19 packfiles, 2,534 with data); the model is skinned on the GPU by a vertex-texture matrix palette | [obs] |
| Who starts it? | the player's car overlaps a trigger phantom (enter, 20 slots, 0.5 s grace), the candidate passes the level, cost, switch, lap and victim tests, and the level 1 or level 2/3 button requests it; automatic triggers need no button; the start is one frame later | [obs] chain (section 5), [inf] unnamed flags |
| What does it cost? | 33 / 66 / 100 percent of the bar for level 1 / 2 / 3 in the race setups (35 / 70 / 100 in the exe image); level 0 is free | [obs] |
| Who is the target? | the cars whose predicted path along the AI track crosses a danger zone (type 13 entry) of the trigger's timelines: the estimator `0x448fe0` is transcribed and bit for bit equal to the exe (section 5.10); the sandbox runs it when it holds the AI track | [obs] data and estimator, [inf] its inputs (section 5.10) |
| Other starters | self firing by route distance (check `0x432a40`), game events, the AI (`0x4360f0`, `0x522e20`) | [obs-dec] read, not reproduced (sections 5.6 and 5.11) |
| How does a timeline run? | one clock per timeline, integer ticks of 1/60 s; every entry tests `start <= t < end` | [obs] clock unit and vtables, [obs-dec] update bodies |
| Does the animation follow the clock? | no: the entry only starts the clip when the window opens; the clip then runs by itself at rate `1 / Effect_Stretch` (window = clip duration x stretch for 206 of 221 type-5 entries of downtown) | [obs-dec] code, [obs] data |
| Rewind | a ring of events with the old and new values of the four state words of each powerplay; the timeline clocks are rewound by the timeline rewind manager | [obs-dec] |

## 2. Data flow

```mermaid
flowchart LR
  TR["level.triggers<br/>spheres, 7 flags"] -->|"idCRC"| PD["level.powerplays<br/>definition: world matrix,<br/>timelines, events"]
  PH["hkpps trigger phantoms<br/>(boxes, eventName = trigger id)"] -->|"car overlap"| TR
  PD -->|"timeline xml + matrix"| TL["timeline<br/>entries by Effect_Type"]
  TL -->|"type 5 name"| AS["hkpps animated system<br/>skeleton + spline clip"]
  TL -->|"type 4"| TL
  TL -->|"type 9 event id"| AOE["hkpps area of effect<br/>box + impulses"]
  AS --> BD["keyframed rigid bodies"]
  AS --> SK["skinned model<br/>(matrix texture)"]
```

## 3. The animations: Havok spline clips

### 3.1 Where they are

**[obs]** The `.hkpps` file of each subtrack (19 files; `LevelFile::PowerplayBodies`) holds `HavokAnimatedSystemExportUserData` records: `fileName` (authoring path),
`eventName` (`Powerplays/Animations/<level>/<powerplay>/<model>_animation`), an `hkaAnimationContainer` (one `hkaSkeleton`, its `hkaSplineSkeletalAnimation` clips and
`hkaAnimationBinding`), `boneIndices`. The timeline entry of type 5 names the same path without `_animation` (`Powerplays\Animations\Downtown\PP09_Crn_girder_drp\PP09_Crn_girder_drpT_A`):
84 of 130 type-5 entries of downtown A find an animated system, the others are static models (decals, `pre/` and `post/` models, glass). 2,742 systems and 2,570 keyframed bodies in all.
Skeleton names are `root_<model>`, bones `joint_<node>`; a model suffix `_A` is animated, `_I` inert (collision proxy).

### 3.2 The data blob (decoded, `ss-powerplay/src/spline.rs`)

**[obs]** The blob holds `numBlocks` blocks at `blockOffsets`; `floatBlockOffsets` is the size of the transform part of a block (8 bytes of padding follow).
Every block of the 2,534 clips with data is consumed to its last byte by the decoder (a wrong layout would not close).

```text
 block
  masks         4 bytes per track (maskAndQuantizationSize)
     byte 0     bits 0-1 position scalar (0 = 8 bit, 1 = 16 bit)   bits 2-5 rotation kind   bits 6-7 scale scalar
     byte 1     position: bits 0-2 axis x,y,z static, bits 4-6 axis spline
     byte 2     rotation: low nibble static, high nibble spline
     byte 3     scale: as position
  tracks        position, rotation, scale in track order
     vector     [spline: u16 n-1, u8 degree, n+degree+1 knot bytes (frame numbers in the block), pad to 4]
                per axis: static -> f32, spline -> f32 min, f32 max;  then n x (spline axes) quantised control points;  pad to 4
     rotation   [spline: u16 n-1, u8 degree, knots, pad to the alignment of the kind] static -> 1 packed quaternion, spline -> n of them; pad to 4
  kinds         0 polar 32 (4 bytes)  1 three-component 40 (5)  2 three-component 48 (6)  3 three-component 24 (3)  4 straight 16 (8)  5 float x4 (16)
```

* A component with no flag is the identity. Spline degree 1 (position) or 3 (rotation), clamped knots. The sampler finds the block `floor(t / blockDuration)`, then the
  position in frames `(t - block x blockDuration) / frameDuration`, and evaluates the B-spline (Cox-de Boor), component by component; rotations are blended with the sign of the first control point and renormalised.
* **[obs]** Frame rates are 30 and 24 per second (`frameDuration` 1/30 or 1/24; a two-frame clip, a pose held for its whole length, has a frame as long as the clip); duration = (frames - 1) x frameDuration and blocks = ceil((frames - 1) / (frames per block - 1)) hold for all 1,334 spline objects.
* Packed rotations: kind 1 has three 12-bit components (offset 2047, scale sqrt2/4094), 2 bits for the omitted component and a sign; kind 2 three 16-bit words each with 15 bits of component and one spare bit (the spares carry the 2-bit index and the sign); kind 0 is a 10-bit radius `1 - (1 - r)^2` = norm of the vector part, an 18-bit direction in the positive octant (ring = integer square root) and four sign bits. Kind 3 and 4 are never met in the data **[?]** (written from the same family, unverified).
* Checks of the decode on the data: the 1,334 header relations and unit quaternions at mid-clip for every clip are locked **[obs]**; frame 0 of the 4,538 tracks of one file equals the skeleton reference pose in scale for all and in rotation for 4,120 (the others start moving at once) **[inf]**, measured outside the check.
* 187 clips of the 2,721 have an empty blob (the animation is not stored **[?]**); the 39 `hkaDeltaCompressedSkeletalAnimation` objects of 6 files are not read.

### 3.3 Skinning

**[obs-dec]** Bones map to model nodes by name (`0x846180` strips `joint_`, `0x8453c0` compares with the node name after the last `|bbox_`); the skinning is `cVertTexSkinning` (RTTI `0xd41d68`):
`0x846ca0` creates `vertexTextureSkinning_matrixTexture`, the matrix upload is `0x847530` (not decoded).

**[obs]** The vertex shader of an animated model (`_a.model`, pass `opaque`, disassembled with `tools/shaders/d3d9dis.py`) reads: `v1.x` = bone index (carried in the first component of the texture-coordinate element of the vertex),
three `texldl` rows of a float texture at `u = index x c40.x + c40.y (+ c40.z, + 2 c40.z)` with `c40 = (3/W, 0.5/W, 1/W, .)` (`W` = texels of the matrix texture: three per bone), and `dp4(row, (position, 1))` for each of x, y, z: a 3x4 affine matrix per bone, applied to the stored position.
The remaining `vertexTextureSkinning_packedData` words (c44..c46) feed fade terms of the pixel stage **[?]**; the sandbox sets them to "fully shown".

**[inf]** The matrix is the bone's model-space pose with no inverse bind: the vertices are stored in the space of their bone. Evidence: the shader has no inverse-bind constant, and posing the vertices of `pa01_collapsing_top01_a` with the model-space pose gives one coherent
structure at every sampled time while the other reading (pose x inverse bind) scatters the pieces at frame 0. The index-to-bone map is the identity; `boneIndices` of the system is **[?]** (identity wins 37 models against 23 for the `boneIndices` permutation on the assembled shape, 65 ties: not decisive).
The two extra streams of the variant B models (`docs/17` 5.5: bone indices and weights as float16) are not read by these shaders.

## 4. Timelines

### 4.1 Loading (`0x57e270`)

**[obs-dec]** Root `TimeLine` attributes `TimeLine_Total_Time`, `TimeLine_Number_Effects`, `TimeLine_Looping`; per `TimeLine_Effect` the name, type, event id, `Effect_Transform` and a factory by `Effect_Type`:

| Type | Factory | Class (vtable) |
|---|---|---|
| 0, 1, 3, 14, 15 | `0x57d4a0`, `0x57d6d0`, `0x57d7f0`, `0x57d5c0`, `0x57d910` | particle entries: 0 standard `cParticleEntry`, 1 light, 3 geometry, 14 flare, 15 screen (corrected by P5h, docs/48 section 2: the constructors `0x589580`, `0x58a430`, `0x58ac80`, `0x58a0e0`, `0x58b4b0` store those vtables) |
| 4 | `0x57d1f0` | `cTimelinesEntry` `0xbd4f0c`: nested timeline loaded through the manager |
| 5 | `0x57d350` | `cAnimationEntry` `0xbd4f7c`: `enableModelOffset`, `ModelOffset`, creates the pose instance (`0x7a8e50`) |
| 7 | `0x57e0b0` | `cMovingAssetEntry` `0xbd4e9c`, or an `EventEntry` when the element has an `<Event>` child (`0x583cc0`) |
| 8 | `0x58b770` | `cAudioEntry` |
| 9, 12, 13 | `0x57c9e0`, `0x57cad0`, `0x57cbd0` | `cAreaOfEffectEntry` `0xbd4b8c`, `cCameraHelperEntry`, `cDangerZoneEntry` |
| 2 | none | skipped |

`Timer_Start`, `Timer_End`, `Effect_Stretch` are stored at entry offsets +4, +8, +0xc with no clamping or swapping.

### 4.2 The clock

**[obs]** The tick is 1/60 s (constant `0xc4af94`). **[obs-dec]** The timeline object (`0xa20060`; update `0xa1fc00`) keeps its time in integer ticks, a total time, a looping byte and a state
(0 idle, 1 running, 2 paused, 3 finished); each tick it calls every entry's update (slot 2) with `(dt, t)` in seconds in file order; at the end a looping timeline restarts at 0, a non-looping one finishes every entry (slot 10).

### 4.3 Entry semantics

* **[obs-dec]** `cAnimationEntry::update` (`0x589270`): idle and `start <= t < end` -> start the clip (`0x7a7560`: play flag, offset 0) and mark active; active and `end <= t` -> clear the flag. The clip then runs by itself at rate `1 / Effect_Stretch` (`0x589240` -> `0x7a7710`). **[obs]** Window = duration x stretch for 206 of 221 type-5 entries with a clip (downtown); the others hold the last pose or loop (the `loop` attribute reaches `0x813bb0` **[?]**).
* **[obs-dec]** `cMovingAssetEntry::update` (`0x588740`): visibility byte on while `start <= t < end`.
* **[obs-dec]** An entry with `Timer_End < Timer_Start` is never active under the window test (153 of the 2,167 entries reached from downtown A). Scripted `<Event>` entries are built as `EventEntry` (290 entries in downtown A); **[inf]** they fire once when the clock passes `Timer_Start` and their `Timer_End` means nothing (most have `End < Start`: with a window test none of them would ever fire). The event executor is `0x584160` (switch on the event type, names set by `0x583a80`): `SwitchAIRouteOn/Off`, `PauseTimeline`, `ResetTimeline`, `ShowAnimation`, `HideAnimation`, `EnableTrigger`, `DisableTrigger`, `SetAnimationClip`, `HidePreTimelineModels`, `ShowPostTimelineModels`, `HideStandardTimelineModels`, `ShowStandardTimelineModels`, `SwitchToDamageModel`, `SetPowerLevel`, `ResetTimelineTo`, `ResetTimelineOwner`.
* **[obs-dec]** Pre and post models: the pose instance has a "reset" request (`0x7a7610(handle, 0)`: show the PRE model) and a "finish" request (`handle, 1`: show the POST model). The `Show*/Hide*TimelineModels` events list model entries by `Effect_EventIDString` (`Model0`, `Model1`...). **[inf]** The crate shows a pre model until a Hide event names it, a post model once a Show event names it (and keeps it after the timeline ends), an animated model unless hidden.
* Nested timelines (type 4) run as their own timeline from the entry's start at rate `1 / Effect_Stretch` and loop when their `TimeLine_Looping` is set (`scr_spark_t` and `scr_dust_t`, 0.25 s long, fill windows of up to 235 s) **[inf]**.
* Matrix: **[obs-dec]** timeline `transform` x powerplay `worldmtx` in the row-vector convention (`0x5478c0`); the entry's own `Effect_Transform` is applied first **[inf]**. `ModelOffset` is not applied **[?]** (`0x814200` is the draw-distance setter, not a model offset: the first reading of this function was wrong).

## 5. Triggers and activation (task Y1)

A powerplay starts when a request reaches `0x543300`. Everything before it is a per-frame chain, read in the exe and locked by `specs/checks/check_powerplay_decision.py` ([obs]); the meaning given to unnamed flags is [inf] where marked. Earlier sections of this chapter that said the trigger boxes produce events through `0x544430` and that the test point is 0.75 m ahead of the car were wrong (section 5.7).

```mermaid
flowchart TD
  F["0x4b2670 each frame<br/>0x4cc080 fills the cars (position +0x175c)"] --> M["0x544980"]
  M --> V["0x543d70<br/>phantom overlap lists -> enter / leave"]
  V --> S["per-player slots (20)<br/>0x545af0 enter, 0x545ba0 leave,<br/>0x5458e0 drops a leaver after 0.5 s"]
  S --> C["0x543990 -> 0x545c00<br/>candidates of the player block"]
  C --> D["cTriggeredPowerPlay slot 4 = 0x436d60<br/>0x435280 eligibility + button<br/>0x436cb0 automatic"]
  D --> R["0x435060 -> 0x79c290<br/>request (trigger, player, delay -1.0)"]
  R --> A["next frame: 0x543fd0 -> 0x543300<br/>owner, timelines started (0x543240)"]
```

### 5.1 The frame

**[obs]** `0x4b2670` fills the input with `0x4cc080` (one 0x4c-byte record per car with its position, count at `+0x100c`), then calls `0x544980`, which runs in this order: `0x543c00`, `0x544430` (hit boxes, section 5.7), `0x543fd0` (apply the requests of the previous frame), `0x543420` (a smoothed value of the manager at `+0x5b34`, not traced), `0x543d70` (enter and leave), `0x542710` per powerplay (clock of the powerplay at `+0x58`, reset when its `+0x1bc` flag is set), `0x5458e0` per player (slot timers), `0x543990` (the output), `0x542ba0` per powerplay. `0x543990` writes eight player blocks of 0x10268 bytes: the candidates (0xc84-byte records, count word `+0xfa50`, written by `0x79c570`), the enter and leave bits, the running powerplays and the requests. **[inf]** A request made by the game logic during frame N therefore starts the timeline in frame N+1 (delay -1.0 means no delay): the order of the callees is asserted, where the game logic runs relative to `0x544980` was not traced.

### 5.2 Candidates

**[obs]** A trigger is a Havok phantom of the `.hkpps` (`HavokTriggerPhantomExportUserData`, section 1). `0x79d0f0` and `0x79d150` read the entering and leaving collidable lists of each phantom and set the bit of every collidable whose type byte is `0x12` at its index (below 8) in the masks `+0xa8` (enter) and `+0xac` (leave); `0x543d70` turns the bits into `0x545af0` (enter) and `0x545ba0` (leave). The slot list of a player holds 20 slots of {powerplay, trigger, handle, timer, leaving}: an enter on a trigger already in a slot changes nothing (even a leaving slot), a 21st is refused; a leave sets the timer to 0.5 s (`0xbcb7f8`) and `0x5458e0` removes the slot when it reaches zero. **[inf]** A collidable of type `0x12` is a car; the overlap is the Havok broad-phase overlap (axis-aligned boxes), the crate tests the car position against the oriented box.

**[obs]** `0x545c00` makes a candidate of every slot whose trigger is enabled (`+0x3f`), whose powerplay is allowed (`+0x1ec`, the `Enabled` key of the race setup) and whose timelines are available: `0x543160` accepts a trigger without timeline or with a timeline whose state is 0 (idle) or 2 (paused), so a running or finished timeline blocks the trigger until it is reset. The candidate holds the trigger flag byte (values: autoTrigger 1, enableForOwningPlayer 2, enableForOpponents 4, dontSetOwner 8, notActiveOnLastLap 0x10), the PowerLevel (`pp+0x1c6`, the `PowerLevel` of the definition) and, **[inf]**, the danger zones of the trigger's timelines (`0x543040`, stride 0x60, count `+0xc74`). The position it also stores comes from `0x7b2a20` / `0x7b2aa0`, which scan a table of 0x44-byte records for the one whose first dword equals the powerplay id (`pp+0x120`) and return a matrix taken from it (**[inf]** a moving asset of the pose manager); the 0.75 m (`0xba1058`) is added along that matrix's second row. These functions take no car.

### 5.3 The decision (the human player)

**[obs]** `cTriggeredPowerPlay` (vtable `0xba795c`; slot 2 `0x436b40` copies the per-powerplay `Enabled` byte, slot 4 `0x436d60` is the frame update) resets its output (`0x434ad0`), then, when the input byte `+0xc` is set and `+0xd` clear, runs `0x435280` and `0x436cb0(1)`; when both are clear it runs `0x4360f0` and `0x436cb0(0)` **[?]** (`0x4360f0` was not read). **[inf]** `+0xc` is "a human drives" and `+0xd` "disabled".

`0x435280` runs the steps below (the tweaks `Enabled`, `Do Wrong Way Check`, `Powerplay Always Triggerable`, `Count Self Firing Powerplays` of `0x436580` default to 1, 1, 0, 0 **[obs]**). The call sets, the loads and the compares are asserted by the check; that the loop is the one described is read in the decompiler output.

| Step | Test | Mark |
|---|---|---|
| 0 | before the loop, for the player: the player state (`0x431a20`: states 1, 2 and 3 answer yes and stop everything), the wrong-way value of the player below 1.0 when `Do Wrong Way Check`, and four restriction bytes of another player state (`+4`, `+8`, `+0x10`, `+0x11`): with `+4` set, `+8` clear stops the loop, `+0x10` clear drops the level 1 candidates, `+0x11` clear the level 2 and 3 ones | [obs] structure, [inf] meaning (a scripted restriction, a state that is not driving) |
| 1 | the level switch `0x7913b0`: level 0 always on, levels 1 to 3 read the bytes `0xd36c00`, `0xd36c08`, `0xd36c10` (`RaceSetup/Powerplays/Level N powerplays enabled`, 1 in the image) | [obs] |
| 2 | the cost `0x791380` (0 for level 0) not above the player's bar: `RaceSetup/Powerbar/Power required to activate level N (percentage)`, variables `0xd36be8`, `0xd36bf0`, `0xd36bf8`, range 0..100, **35, 70, 100 in the image and 33, 66, 100 in the 16 race-setup files (up to 60 KB) that set them** | [obs] |
| 3 | `0x7913e0` (system `0xd36af0` and environmental `0xd36af8`), or `0x791400` (system and route changers `0xd36b00`) when byte `+8` of the candidate has the value 4 | [obs]; that the value 4 is the route changing flag: [inf] |
| 4 | a trigger with flag value 0x10 (`notActiveOnLastLap`) needs `lap < laps - 1` | [obs] |
| 5 | in game mode 6 or 7, or when a count of the game is above 1 (`+0x9c`, [inf]: more than one human), the four powerplays `PP13_Footbridge_Building_L`, `_R`, `PP13_Footbridge_LTrain_Exit_L`, `_R` are skipped | [obs] |
| 6 | an ordinary candidate needs at least one victim (section 5.5) unless `Powerplay Always Triggerable`; a route changer does not | [inf] |

**[inf]** A candidate that passes joins the level 1 list (PowerLevel 1) or the level 2/3 list (PowerLevel 2 or 3); level 0 joins none. The two lists are what the HUD shows as available. The firing pass: when the state of the component is 4 **[?]**, the level 2/3 button is pressed and the list is not empty, the first candidate not yet requested this frame is requested; then, if the level 1 button is pressed and nothing was requested, the first of the level 1 list is. At most one request per frame; the largest cost among the fired levels is added to the player's block (`+0x1914`) for the power module to take off the bar. **[inf]** The two buttons are the bytes `0xf` (level 1) and `0x10` (level 2/3) of the input.

`0x436cb0` is the automatic pass over the player's candidates (no eligibility, no cost): a candidate whose trigger is not an auto trigger (flag value 1) needs the table flag `0x436c40`, the per-powerplay `Auto Triggered` key of the race setup (0 of the 902 keys of the race setup files up to 60 KB are on); an unowned powerplay (owner `< 0`) fires, a powerplay owned by the player needs `enableForOwningPlayer` (flag value 2), any other owner needs `enableForOpponents` (value 4); the call is `0x435060`. The tests are asserted by the check; reading the owner as `pp+0x5c` set by `0x541c60` is [inf].

### 5.4 The request and the start

**[obs]** `0x435060` asks `0x79c370` whether the trigger is already in the buffer, else `0x79c290(player, handle, -1.0, 0)`: records of seven dwords at `+0x380` of the input (count word `+0x380`: handle, player at `+8`, delay at `+0x10`, flag byte at `+0x14`). `0x543fd0` reads them next frame (a positive delay is reduced by the frame time and floored at 0) and calls `0x543300(player, trigger, delay)`: unless the trigger flag value 8 (`dontSetOwner`) is set the player becomes the owner (`0x541c60`), every timeline the trigger names is started by `0x543240` (timeline state 1, clock advanced by the delay `0xa1fa10`, owner stored in the timeline, fire count `pp+0x1c0` incremented, `pp+0x58` cleared); for a trigger of type 1 (`FireBestChild`) one child is chosen by `0x5432b0` and the trigger is disabled when at most one child was available. Downtown A has no FireBestChild trigger; its 41 triggers name one (34), two (5) or three (2) timelines, and the five triggers of `PA01_Collapsing_Building` name one section of the collapse each. A trigger that names no timeline starts nothing (the loop of `0x543300` runs over the trigger's own list), while the request and its cost are still made [inf].

### 5.5 Who is the target

**[inf]** The victims of a candidate are the cars whose position is estimated to be inside one of its danger zones (type 13 timeline entries: a box of `HalfExtents` placed by the entry transform, with the entry's time window). **[obs]** The shipped `gameplayparameters.params` sets `Use the new dynamic trigger system implementation = true`, `Extra extent to add on the danger zones = 0.0` and `Allow trigger even if own player could be a victim = true`; the exe's own default of the switch (`0x79d850`, `+0x59`) is off, and with it off `0x434c30` tests the car against a box built from the matrix and the extent that `0x5419d0` copies from the definition (**[inf]** `victimMtx` and `victimExtent`: the loader holds the two names and starts them at the identity and (1, 1, 1), and no shipped definition sets them), with the half extents scaled by 0.5 and margins of 40 m above and 0.1 m below on the third axis. With it on, `0x448fe0` walks the zones of the candidate, asks `0x49be40` for the position of the car along its route after a time derived from its speed, and tests the swept path with `0x448a10` / `0x4485f0`; it keeps the zone of greatest weight. Its four tweaks start at 0.3 (max curve angle for lowest speed), 0.1 (min curve angle to start decreasing speed), 70 (min speed for max curve angle) and 120 (max speed for min curve angle); only the last two are read (section 5.10). The estimator is transcribed in section 5.10.

### 5.6 Other starters, the AI, the bar

* **Self firing [obs-dec].** `cSelfFiringPowerPlay` (vtable `0xba77cc`) fires a powerplay when the car's predicted route distance reaches that of one of its zones, the window being shifted by the per-powerplay `Trigger Offset (in meters)` (mostly 0, some -30 to -50); 237 of the 902 `Self Firing` keys of the race setup files up to 60 KB are true. Read in section 5.11, not reproduced.
* **Game events [?].** `cGameEventPowerPlay` (`0x4418e0`): the keys `Powerplay to play on race intro / start / lap complete / end`. Not reproduced.
* **AI [obs-dec].** `cPowerplayContext@SSAI` (`0x522e20`) and `cTriggerPowerplayAction` (`0xbc48c4`): `Maximum powerbar the player may have to trigger Powerplay` (100 wherever it is set), `Maximum distance to the player to trigger Powerplay`, per-skill race-percentage windows and per-lap chances, `AI powerbar gain multiplier` at the start and the end of the race (`resident/gamelogic/difficultymodifiers/*.params`). The candidate evaluation `0x4360f0` and the action are read in section 5.11, not reproduced.
* **The bar [obs, names and data].** It fills from drifting (`Power per second (min/max)`, `Drifting Power Per Meter`), jumping, drafting, near misses, overtaking, wrecks (`Power for timeline hit` 15, `Power for post-timeline hit` 5 in the files that set them) and powerplays; each source has a `Power enabled` switch under `RaceSetup/Scoring`. The crate has no bar: the sandbox feeds 100.

### 5.7 What was wrong before (corrected)

**[obs]** `0x544430` does not read trigger boxes. For every car it asks `0x585030` which hit box holds the car position (`0x42b0f0` for an oriented box, `0x4637c0` for a sphere, among the volumes of the list `0xd75384`, filled by `0x5857a0`, which is slot 1 of `cPowerplayHitBoxEntry`, vtable `0xbd4af4`), and records an event for the owner of that powerplay (`0x79c450`): a car caught by a running powerplay, which scoring and the replay cameras use. No timeline of the data holds a type 16 (hit box) entry. The trigger boxes are the phantoms of section 5.2.

### 5.8 The crate

`ss-powerplay::decision` implements sections 5.2 to 5.5 with stand-ins named in section 8: `Presence` (20 slots, 0.5 s grace), `eligible` (steps 1 to 5), `Switches` (switches and costs), `zones` and `Zone` (danger zone boxes), `Decider::step` (candidates, offers, the two firing loops, the automatic pass, the requests and the cost; a request is held and its timeline starts at the beginning of the next step), with the race-setup keys `Enabled` and `Auto Triggered` as `disabled` and `auto_triggered`. `ss-powerplay::trigger` keeps the phantom boxes and the `EnableTrigger` / `DisableTrigger` events (parameter `Trigger` = CRC of the trigger id, `0xFFFFFFFF` the trigger that started the timeline). Without the AI track the estimator is replaced by the current position of every other car in a zone ([inf] stand-in, section 5.10 for the real one); the footbridge test, the lap test and the level switches are the exe's.

### 5.9 The level's own building (task A3)

**[obs]** The building is not in the level mesh. A render of downtown A with the powerplay layer and no running timeline (a temporary probe, not kept: the pre models raised 40 m) shows a bare paved square where the building stands and the raised blocks floating above it: the sector models carry nothing there. What stands before the sequence is the set of **pre** models of `<level>_powerplayInfo.dat`, drawn from the powerplay archives at the site of the definition. Of the 12 `pa01` records of downtown, 10 hold the rotation and translation of the definition's `worldmtx` (check) and 2 (subtrack C: `pa01_c_b_c_mpr`, `pa01_c_b_anim_c_1_mpo`) sit at (-572.7, -3.2, 155.6), so the placement is the definition's.

**[obs]** Names. The authored name `pa01_collapsing_building_1_mpr.cat` is found as `powerplays/animations/downtown/pre/pa01_collapsing_building_1_mpr<k>.model`, `k` the light rig index of the race (downtown has six rigs, digits 0 to 5, each digit a copy baked for one rig, like the sector models of docs/37 section 7); 35 records have no digit (`pa01_c_b_anim_3_mpo`). Over the six levels 258 of the 340 records resolve this way (35 plain, 223 with the digit), and 82 resolve by neither (airport, docks: `pg*` vehicles and similar). The type-5 `Pre` and `Post` entries of the `PA01_c_b_anim_<n>_T` timelines name the same models and resolve by the same rule, which had left 13 of 37 model names unresolved in section 8; five remain (`PA01_Collapsing_C1_I` to `C5_I`) **[?]**.

**[inf]** Hiding. The timelines carry the script events `HidePreTimelineModels` and `ShowPostTimelineModels` (section 4), which the runner already applies to the entry's own pre or post piece; the info records add the pre sections of the sections that did not start. Subtrack A lists three pre sections (`_1`, `_2`, `_4`; `_5` and `anim_3` are subtrack B). The sandbox (`Layer::load`) draws every pre record of the site whose subtrack bit is set and replaces it for good as soon as a timeline entry draws the same model (`swapped`): with the car-driven start only the section `PA01_collapsing_building_1_T` is replaced and the sections 2 and 4 stay. That the exe swaps per section at the start of the timeline, not at the end of the sequence, is the reading of the `Hide` event times (the pre piece is hidden at its first tick) **[inf]**; the exe code of the swap (`0x7a7ec0` keeps the ids of the pre models at `+0xc88`, `0x7a7610(handle, 1)` switches to the post model) was not read again.

Frames `scratchpad/A3/` (960x540, llvmpipe, `--pp-cam 150,80,30`, looked at): `pre2/` (no start in view) three blocks of the pre sections on the square, in shadow at the midday rig; `pre_sunset/` (`SS_RIG=sunset_02`) the same blocks lit; `drive2/` (`SS_PP_DRIVE=30`) section 1 replaced at tick 41 and its chunks flying at the left, the animated building in place. The earlier statement that the standing building was "the level's own geometry" was wrong: it was the animated unbroken and damaged sections of the timeline. Not observed in the original: whether the player sees the three blocks (not the animated building) before the trigger **[?]**.

### 5.10 The estimator (task A3)

`0x448fe0(pos, link, speed, a4, margin, candidate, debug, out1, out2)` (cdecl, nine arguments) returns the index of the zone of greatest weight whose swept path the car meets, or -1 (and writes nothing). **[obs]** The arguments as the three call sites of `0x435280` and the one of `0x4360f0` pass them: the position vector of the car's component (`+4`), the track link object of the driver (`+0x38` of its race state), the length of the velocity at `+0x14`, the float at `+0x78` of the component, a margin (0.0 for the driver's own car), the candidate block of section 5.2, the debug switch `Powerplays/Show estimated positions for new triggering system` (byte `0xd6ac80`, unused by the function) and two optional outputs (the weight clamped to 1.0 when above one half, and the weight). **[inf]** The meaning of `+0x78` is not identified: it is the second speed of the route advance (a speed the car accelerates to at `0xd10c3c` = 10 m/s^2), the sandbox feeds the current speed, which makes the prediction a constant-speed one. The margin of the other cars is a float of the parameter object `0xd6acd8` (offset `+0x5c`); the shipped `Extra extent to add on the danger zones` is 0.0 **[inf]** that it is that float.

The steps, **[obs]** (every one bit for bit against the interpreter):

| Step | What | Function |
|---|---|---|
| 1 | lateral coordinate of the car on its link (0 to 1 across the track), clamped to [0, 1] | `0xa1bd40` (`Lane::lateral`) |
| 2 | per zone (stride 0x60 from `+0x74`): skipped when its centre is more than 1000 m away (1e6 m^2), start time minus 0.5 s when the candidate has more than one zone | |
| 3 | position and link of the car after `start` seconds, then after `end - start` more seconds, at the same lateral coordinate | `0x49be40` twice |
| 4 | both points raised by 0.5 m; a box zone (byte `+0x58`, set to 1 by the candidate initialiser `0x545c30` and left alone by the type 13 entries) takes the absolute half extents, grown along their own direction by the margin when it is not 0 (`0x430d70`), and the segment from the first to the second point is swept against it; a sphere zone (the area-of-effect entries: radius `+0x5c` plus the margin) is swept against the same segment | `0x448a10`, `0x4485f0` |
| 5 | weight = (end - start) x the fraction where the path leaves the volume; the best weight above -1 wins, a tie keeps the first | |

`0x49be40(pos, link, lateral, time, v, v_target, c1, c2, c3, c4, out_pos, out_link)` moves a point along the route: the point sits at the lateral fraction of the end node of the link (between its `-0.5` and `+0.5` edge points), the car accelerates from `v` to `v_target` at 10 m/s^2, so the time to cross the link is known in closed form (three cases: target reached inside the link, link ended while accelerating, or `v_target <= v` where the link takes `length / v_target` and the distance is `time x v`); when time remains the next link is taken (the only one, else the first whose section weight, extra word 0, is above 0.001, else the last), the speed is capped by the curve angle between the two links (`acos` of the clamped dot product of the unit directions between node positions) when the angle reaches `c1`, with a linear map between `c1..c2` and `c3..c4`, and the point jumps to the start node of the next link at the same lateral fraction; the answer is the point along the straight line from the current point to the end node point, by the distance covered. A route that ends answers the end node position. **[obs]** `0x448fe0` passes the tweaks `0xd0dd4c` (70) and `0xd0dd54` (120) as `c1..c4` (70, 120, 70, 120), so the cap never applies for an angle in radians; the other two tweaks of the family (0.3 and 0.1, `0xd0dd3c` and `0xd0dd44`) are registered and read by no instruction. `0x448a10` sweeps a segment against an oriented box (three face pairs; the answer holds the entry fraction, -1 when the start is inside, and the exit fraction, which stays untouched when no face qualifies); `0x4485f0` against a sphere (closest point of the line by `0x577440`, entry and exit fractions, 9e30 for a degenerate segment).

**[obs]** The loops of `0x435280` that call it (section 5.3 step 6 with the new dynamic trigger system on): the driver's own car first (the candidate is dropped when it would be a victim and `Allow trigger even if own player could be a victim` is off; it is on in the shipped parameters), then every other driver whose race state has a link (`+0x38`), whose byte `+0x7d` is clear, and, unless `Allow rear-firing` (`0xd6ac77`, 0 in the image) is on, whose float `+0x24` is not below the driver's own (**[inf]** the distance covered in the race); a third loop runs over 0x570-byte records of the player manager (count at `+0x8558`, position at `+0x530`) which the sandbox has no counterpart for **[?]**.

**The crate.** `ss-powerplay::estimate` holds `normalize`, `closest`, `sweep_sphere`, `sweep_box`, `advance` and `estimate`; `decision::danger_zones` builds the zone records from the type 13 entries (the `Transform` rows and `HalfExtents` of the entry placed by the chain of the definition and of the nested timelines, the window of the entry plus the start times of the nested entries). `Decider::lane` (set by `Layer::attach_lane` from the AI track of the sim) switches the victims from the first stand-in (cars inside a zone) to the estimator: the link of a car is `Lane::locate_point` (`0xa1a860` as the obstacle code calls it) rather than the driver's own navigator position, the speed is the length of the body velocity, the second speed the current speed, the margin `Decider::extra_extent`, the rear rule `Decider::rear_firing` with the distance covered of the race, `Layer::racers` lists the player and the AI cars of a sim. **[?]** The area-of-effect zones (type 9: `0x7da590` class lookup, radius and shape) and the shift of every window by the start of a type 7 anchor entry (`0x541912`) of the zone builder `0x5416d0` are not reproduced; the AI driver's own use (`0x4360f0`) is section 5.11.

**Verification.** `specs/checks/check_powerplay_estimate.py`: the call sets, constants and tweak reads above, `tools/ai/golden_estimate.py` (2,030 rows over the AI tracks of docks A, downtown A, graveyard A, powerplant B and nem_training A, covering every instruction of the six functions except 42 of `0x49be40` (an attained negative time, a curve-angle clamp, the end of the loop without time) and 14 of `0x448a10` (`t > 1` after a sign change, a negative denominator): 60 normalisations, 120 closest points, 300 sphere sweeps (78 hits), 700 box sweeps (133 hits), 400 route advances (172 crossing a link, closed sections included), 450 estimates (108 with a victim)), the Rust port equal to every row bit for bit (`ss-sandbox/tests/estimate.rs`), and `ss-sandbox/tests/powerplay_victims.rs` (downtown A: a car on the route in the path of a zone makes three triggers offered, no car or a car 2 km off the track does not).

### 5.11 The other starters, read (task A3)

Everything here is **[obs-dec]** (read in the disassembly) unless marked; the call sets, the tweak names and defaults and the constants are locked by `check_powerplay_estimate.py` ([obs]). None of it is transcribed: the sandbox does not self-fire and has no AI starter.

**Self firing.** The registrar `0x432cd0` makes nine tweaks: `Enabled` (`0xd6ab34`, 0 after the registration), `Min % Of Power To Self Trigger` (`0xd6ab38`, 0), `Max % Of Power To Self Trigger` (`0xd0402c`, 100), `Always Self Trigger Routechangers` (`0xd6ab36`, 0), `Use Hardcore Powerplays` (`0xd6ab37`), `Countdown Mechanic` / `Enable when no time left` (`0xd6ab3c`, 0), `Target Danger Zone Time` (`0xd04030`, 0.35) and `Render debug boxes` (`0xd6ab35`). Two tables are read by the starter: `0xd6ab70` / `0xd6ab74` (count, array of 8-byte records: an id and a flag byte) and `0xd6ab84` / `0xd6ab88` (sorted pairs of a key and a float); **[inf]** they are the per-powerplay `Self Firing` and `Trigger Offset (in meters)` keys of the race setup (writers `0x433f20` and `0x434550` not read).

* Setup. `0x433910` calls `0x432fa0(id)` for every record of the first table whose flag byte is set. `0x432fa0` finds the powerplay whose name hash is `id` (`0x531610`), collects the zones of its timelines with the builder of section 5.2 (`0x543040`, areas of effect included) and makes, per zone, a record of five dwords (`0x14` bytes): the window start and end of the zone, a pointer to a box object built from the zone (`0x5791b0`), the route distance of that box (`0xa1a860` finds the link under it, `0x447a10` gives the distance, 0 when no link) minus 100 (`0xbc3c84`) and the distance. The records go to an entry of `0x2c0` bytes (list at `+0x10`, state word at `+0x2b0`, count at `+0x40` of the starter, entries from `+0x50`).
* Frame. Slot 4 of the starter (`0x433ea0`) runs `0x433950` when `Enabled` is set and the game mode is 6 (with `Enable when no time left` on, `Enabled` is recomputed each frame as "the remaining time `+0xc` of a race component is not above 0"). For each entry in state 0 and when the player's power percentage lies in [Min, Max], `0x433950` looks the powerplay's offset up in the second table (`0x53c5e0`), tests the player's route distance (`+0x30` of its race state) against the offset-shifted interval of each record, and calls `0x432a40(pos, link, speed, a4, record, offset)`; a non-zero answer lists the victims (`0x4329c0`), requests the trigger with `0x79c290(player, trigger, -1.0, 1)` and moves the entry to state 2 (answer 2) or 1; state 2 is followed by `0x5424c0` until the timeline has finished (state 1).
* The check `0x432a40`. The car's link is replaced by the link of its section that contains it when the quad test (`0xa1be20`) fails (`0xa1d2d0`). The time `t = start x 0.65 + end x 0.35` (`Target Danger Zone Time`) is advanced with `0x49be40` from the car's lateral coordinate, giving a point and a link; its route distance (`0x447a10`, -3.4e38 when the route is lost) must reach the record's distance plus the offset, else the answer is 0; then the car is advanced again to the window start and the segment between the two points is swept against the zone's box (`0x578450`, the sibling of `0x448a10` that answers the entry fraction or 9e30 for a miss): answer 2 for a hit, 1 for a miss.
* Not transcribed **[?]**: the table of route distances behind `0x447a10` (global `0xd6c260`, read by `0x447a10` and `0x448160`, no writer in the image), the zone builder's area-of-effect branch (`0x7da590`) and anchor shift, `0x578450`, `0xa1d2d0`, the tweak overlay that sets the two tables, and the entry state machine of `0x433950` (states 0, 1, 2 and the countdown). Their pieces that the estimator already holds (`0x49be40`, the lateral coordinate, the quad test of `ss-ai`) are the same code.

**The AI driver's candidates, `0x4360f0`.** Slot 4 of `cTriggeredPowerPlay` runs it when the driver is not human (bytes `+0xc` and `+0xd` of the input clear), before the automatic pass `0x436cb0(0)`. It stops when byte `+8` of the driver's race state is set or once a request was made (`+0x38 = 2`). For each candidate of the driver's block (section 5.2): when the candidate's handle is the one the AI context asks for (`+0x10` of the context state) and the level switch `0x7913b0` allows it, it requests it at once (`0x435060`); otherwise the acceptance test `0x434f10` runs and, for the accepted candidates that are not flagged `dontSetOwner`-like (bit 3 of the flags), the victims are collected into a record of the manager (`0x294` bytes from `+0x450`, up to 0x14-byte victim entries) with the same loop as the human's (`0x448fe0` per other driver, margin 0.0, the rear-firing and `+0x7d` rules) and the candidate is dropped when a human victim has a value below 5.0 (`0xbc17a8`) at `+8` of its race state **[inf]**. It does not decide the firing: the AI action does.

**The AI action.** `cTriggerPowerplayAction` (vtable `0xbc48c4`, slots 0 `0x52c970`, 3 `0x52ce20`, 6 `0x52cc10`) is a scored action of `cPowerplayContext`: `0x52cc10` returns a score (a float, `0xc6020c` when nothing applies, `0xc60210` when its delay `+0x10` has not run out), after `0x52cbc0` collected the candidates (records of 0xfc bytes) and `0x52c330` updated the timer; `0x52ce20` evaluates them (`0x52c390`, `0x52c4d0`, `0x52c590`) and, when one passes, stores its id and a reduced power in the context. The per-skill windows, chances and the power cap of the difficulty block (`0x522e20`) feed it; it draws random numbers, so it cannot be reproduced bit for bit without the generator **[?]**.

**The bar.** `cPowerBar@GameLogicNew` (RTTI `0xd08bac`) is fed by scoring components with the tweaks listed in section 5.6 (`RaceSetup/Scoring/<source>/Power enabled`, per second min and max for drifting, jumping and drafting, `Drifting Power Per Meter` with its increase multiplier and power, `Speed/Power per second`, `Wreck/Power for timeline hit` and `post-timeline hit`, `Powerbar/Wreck penalty`, `Powerbar/Power gained on auto-respot`, the level costs) and by the AI gain multipliers; the HUD part is `PowerBarLevel` and the `POWERBAR_*` sounds. The scoring components (drift, jump, draft, near miss, overtake, speed, wreck) are not in the crates; the sandbox feeds 100 **[?]**.

## 6. Effect on the physics world

* **[obs]** The animated bodies are `hkpRigidBody` of motion type keyframed (2,570), named `<skeleton>|<node>` or `<node>`; the `hkpPhysicsSystem` of a system is named like its `eventName`; the body of bone `joint_X` is the body named `X` (`animationDataIndex` and `powerplayIndex` are -1 in the file and fixed up at run time). **[?]** The exe's link from bone to body was not traced (`cHavokPoseUserDataControl` vtable `0xc27aa4`, `hkaDefaultAnimationControl`), and the frame of the stored body transform is not the skeleton frame (for one debris system body position = 2 x bone position + constant).
* `ss_powerplay::bodies` adds the bodies of an animated system to the `ss-physics` world as keyframed bodies and drives them by velocity towards `delta pose x initial transform` in world axes (the motion of the bone since the first pose, moved by the placement matrix) **[inf]**; downtown B girder drop links 46 bodies.
* **[obs]** Areas of effect: a type-9 entry's `Effect_EventIDString` equals the third component of the `eventName` of an area record of the `.hkpps` (41 of 41, 46 of 46, 27 of 27 for downtown A, B, C); the record holds a box, `centerImpulse`, `boundaryImpulse`, `delay`, `duration`, `looped`. The exe's tweaks (`Animations/AreaOfEffect/*`: crash impulse limit, impulse position on the car, extra impulse from inward velocity) are not applied; the crate pushes the dynamic bodies inside the box once, after `delay`, radially with an impulse linear between the two values **[inf]**.
* Debris (`Animations/Debris/*`, `Physics/Animations/Animation Debris Linear/angular Speed Limit` tweaks), danger zones (type 13) and collision timelines are not reproduced **[?]**.

## 7. Rewind

**[obs-dec]** `cPowerplayRewindTimeManager` (vtable `0xc199f4`, 0x1434 bytes) keeps a ring of 0x2c-byte events (frame, powerplay id, old and new values of the state words `pp+0x58`, `+0x5c`, `+0x60`, `+0x1c0`). Recording (`0x7ca200`) compares the words with a cached copy each frame; restoring backwards (`0x7ca4d0`) writes the old words, forward replay (`0x7ca580`) the new ones. The timeline clocks and animations are rewound apart by `cTimelineRewindTimeManager` (seek slots 8 and 11 of the entries: clip restarted at `t - start`). The crate's `Runner` is a pure function of the tick count, so a rewind is a re-evaluation at an earlier tick; it is not wired to `ss-rewind` **[?]**.

## 8. The crate and the sandbox

`ss-powerplay` (pure Rust, `forbid(unsafe_code)`, wasm32, no I/O): `spline` (decode and sample), `anim` (animated systems and bodies of an `.hkpps`), `pose` (bone matrices), `library` (a subtrack's triggers, definitions, every reachable timeline), `runner` (timelines and events, fixed 1/60 s step), `trigger` (phantom boxes, enable events), `decision` (section 5), `bodies`, `effects` (`Powerplays::step` = decision, runner, bodies, areas, once per tick).

Sandbox (`ss-sandbox/src/powerplay.rs`, off by default, the replay files are unchanged without it): `ss-native --level downtown --powerplay <name part>` loads the models of the first matching definition (`ss-scene`: one scene per model, the matrix texture rewritten each tick through `Scene::write_deform_points`, no frustum cull because the node boxes are bind-space), runs the system on the physics world of the sim every fixed tick with the player's car as the trigger vehicle, and the key **P** starts the powerplay at once (window mode). Offscreen: `--png N --every K --pp-at <tick> --pp-cam yaw,distance,height` looks at the site.

Frames (downtown A, `PA01_Collapsing_Building`, 960x540, llvmpipe, `--pp-at 30 --pp-cam 150,80,30`): at tick 100 the brick building stands untouched (the animated unbroken and damaged sections of the timeline; the pre models of the level were not drawn at the time, section 5.9). From tick 200 on, about thirty pale chunks with the brick texture, some large as a wall section, fly around and above the building, a few black ones (models whose textures are missing or whose post models are not found: 13 of 37 names unresolved then, 5 now, section 5.9); at tick 300 and 400 the chunks have fallen on the roof and the street and lie scattered, a few still airborne at the right edge. The fall of the debris reads as a collapse; the building itself never changes, and no smoke, fire or light appears (particles, lights and audio entries are only counted; since P5h the standard particle entries are drawn as soft billboards behind `SS_FX`, docs/48 section 7: the same frame shows dust puffs around the flying chunks).

**Car-driven start (Y1).** `SS_PP_DRIVE=<tick>` (offscreen) replaces the debug start: a scripted car sits 500 m away, then from that tick in the first trigger volume that names the powerplay, so the start goes through the whole chain of section 5; `SS_PP_LOG=1` prints each start (`tick 31: trigger 1236163209.10 starts ..\Powerplays\Powerplays\PA01_Collapsing_Building_P (1 timelines named)`: the car enters at tick 30, the request is made then and the timeline starts one step later). Stand-ins of the sandbox (`Layer::player_vehicle`, `Layer::load`): the bar is 100, both buttons are held, and `always_triggerable` is on because the slice has no rival car to be a victim. Frames `scratchpad/Y1/drive/` (960x540, llvmpipe, `SS_PP_DRIVE=30 --pp-cam 150,80,30`, looked at): at tick 200 and 300 only the cluster of chunks at the left of the building is in the air (one section, the timeline `PA01_collapsing_building_1_T`), where `scratchpad/Y1/forced/` (the debug start, all five timelines) has chunks over the whole building and the street; the building stands in both (animated sections); since A3 the pre sections that did not start stay drawn (section 5.9).

**Victims in a race (A3).** With `--ai` the window loop of `ss-native` calls `Layer::attach_lane` (the sim's AI track) and `Layer::racers` (the player and the AI cars with their speed and distance covered) before `Layer::tick`: the decision then runs the estimator of section 5.10, and `always_triggerable` is turned off (a candidate needs a victim). Without `--ai` nothing changes.

## 9. Verification

`specs/checks/check_powerplays.py`: the vtable slots and the tick constant in the exe, the downtown A figures recomputed from the XML (140 definitions, 41 triggers, 100 reachable timelines), the header relations of the 1,334 spline objects, and the Rust figures: 2,742 systems, 2,570 bodies, 2,721 clips of which 2,534 decode (every block closes) and 187 are empty, 45,597 tracks; for three powerplays of downtown A (collapsing building, pier, Times Square) the entries started per type over 20 s, the animated models (14, 6, 3), the bones that move (198, 137, 36), the last tick with a visible piece (878, 899, 337) and the final translation of a reference bone; and determinism: the same digest of every piece, matrix and bone at 30, 60, 144, 240 Hz and uncapped (the runner only advances on fixed ticks under `DisplayLoop`).

`specs/checks/check_powerplay_decision.py` (Y1): the call order of `0x544980` and its input, the player block constants, the overlap masks and the slot rules, the candidate conditions, `cTriggeredPowerPlay` slots and tweak defaults, the call sets of `0x435280`, the cost and switch loads and the image values, the request record and the start path, the victim box and estimator constants, the shipped `gameplayparameters.params`, the hit box volumes, the downtown A data (PowerLevel 1 and 3 only, 41 triggers none automatic, danger zone entries), the race setups up to 60 KB (33 / 66 / 100, no `Auto Triggered`, 237 of 902 `Self Firing`), and the Rust tests of the decision tick by tick (`trigger_fires_girder`, `leaving_candidate_lasts_half_a_second`, `overlay_switches_and_automatic_firing`, four unit tests), the wasm32 build and `forbid(unsafe_code)`.

`specs/checks/check_powerplay_info.py` (A3): the placed pre and post models of `<level>_powerplayInfo.dat` (section 5.9). `specs/checks/check_powerplay_estimate.py` (A3): the estimator `0x448fe0` and its callees against the executable and the interpreter (section 5.10).

## 10. Not done

* Self firing (the route-distance table, the zone builder's area-of-effect branch and anchor shift, `0x578450`, the state machine of `0x433950`), the game-event starters (`0x4418e0`), the AI action and its random draws, the scoring components that fill the power bar (section 5.11); the area-of-effect zones and the type 7 anchor shift of the estimator's zones, the identity of the float at `+0x78` of a driver's component and the 0x570-byte records of the third victim loop (section 5.10); body-to-bone link and the frame of the stored body transforms; matrix upload `0x847530` and the role of `boneIndices` (section 3.3); event entry update; `loop`; `ModelOffset`; delta-compressed animations; the 187 empty clips.
* Hiding the level's own copy: done in the sandbox as the swap of the pre models (section 5.9); the exe's swap code and the original's picture before the trigger were not read or observed [?]; the five `PA01_Collapsing_C<n>_I` models and the 82 non-resolving records of the info files.
* Lights, geometry, flare and screen entries (counted, docs/48), camera helpers (type 12, `docs/review/07`), the attributes of the area of effect entries (`area_of_effect_type` is one of the classes of `areaofeffects/effectparams.params`: camera shake, handling slip, fire, props, crash; none is applied).
* The window mode (key P) and the car-driven start were not run on a display; frames are offscreen only.

## Mistakes made on the way

| What | Cause | Fix |
|---|---|---|
| Decoder failed on every rotation of kind 2 (non-unit quaternions) | read the 48-bit form as one 15-bit field stream | three 16-bit words, spare bits carry shift and sign |
| Polar 32 rotations scattered the pieces | read the 10-bit field as the magnitude of `w` | it is the norm of the vector part: the zero word is the identity |
| The header check failed on 317 animations | assumed 30 frames per second | `frameDuration` is 1/30 or 1/24 |
| Skinned pieces drawn but invisible | node boxes are bind-space, the posed vertices left them (frustum culling) | no cull for these scenes |
| First skinning reading (pose x inverse bind) and a "coherence near other pieces" test | overlapping pieces near the origin made the raw vertices look coherent | judged on the assembled shape instead; the shader shows no inverse bind |
| Scripted events never fired | applied the window test to `EventEntry` | events fire once at `Timer_Start` |
| Trigger boxes believed to produce car events through `0x544430`, and a test point 0.75 m ahead of the car (`0x545c00`) | read the decompiler's argument names (`0x585030(pos)`, `0x7b2a20(pp+0x120)`) as car and trigger queries | `0x544430` tests hit boxes and `0x7b2a20` finds a moving asset by powerplay id; the trigger overlap is the phantom lists of `0x79d0f0` / `0x79d150` (section 5.7) |
| The trigger rule "power >= PowerLevel" in bars and a button held for non-automatic triggers | names read, code not | costs 33 / 66 / 100 percent (35 / 70 / 100 in the image), two buttons, automatic triggers need the `Auto Triggered` key or flag bit 1 (section 5.3) |
| A trigger that names no timeline started all the timelines of the powerplay | the debug start does, and the trigger path reused it | the loop of `0x543300` runs over the trigger's own list: none starts nothing |
| The standing building attributed to the level's own geometry (frames of P16 and Y1) | the pre models were not drawn and the animated unbroken sections look like a building | the sector meshes hold nothing at the site; the pre models are the building (section 5.9) |
| The six numbered copies of a pre or post model drawn together (first try of section 5.9) | read the digit as a part number | the digit is the light rig index: one copy per rig, the race's rig only |
| The box sweep `0x448a10` read as testing the other faces "already passed" | misread the loop counter of the face test | the loop skips only its own face and tests the other two (found while reading, locked by the 700 golden rows) |
