# 46 — Powerplays: the scripted destruction

A powerplay is a collapsing building, an exploding tanker, a crane dropping a girder. This chapter documents how the executable plays one and what
the `ss-powerplay` crate reproduces. Task P16; companion of `docs/review/07` (rewind marker and takedown cameras, which this chapter does not repeat).

**Marks.** **[obs]** is locked by `specs/checks/check_powerplays.py` (executable bytes, archives, the Rust figures); **[obs-dec]** is read from the
Ghidra decompiler output (addresses given) and not locked by a check; **[inf]** is inferred; **[?]** is unknown.

## 1. Summary

| Question | Answer | Mark |
|---|---|---|
| What is a powerplay? | data only: a definition (`.powerplays`) naming timelines, timelines (XML) naming entries, and a Havok packfile (`.hkpps`) holding the animations, the keyframed bodies, the trigger boxes and the areas of effect | [obs] |
| What plays the animation? | Havok `hkaSplineSkeletalAnimation` clips (2,721 clips in 19 packfiles, 2,534 with data); the model is skinned on the GPU by a vertex-texture matrix palette | [obs] |
| Who starts it? | a trigger box overlapped by a car (Havok phantom, events enter and leave), then rules driven by tweak values; or a self-firing / event / AI path | [obs-dec] for the overlap, [?] for the rules |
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

## 5. Triggers and activation

* **[obs-dec]** `.triggers` (`0x4cc600`): per trigger `idCRC`, `triggerType` (`FireBestChild` = 1, `VictimSelector` = 2, else 0), `enabled`, and a flag byte given to `0x543cd0`: autoTrigger 1, enableForOwningPlayer 2, enableForOpponents 4, dontSetOwner 8, notActiveOnLastLap 0x10. The trigger names a powerplay (looked up by CRC in the manager) and its timelines.
* **[obs-dec]** The run-time test is physical: the trigger boxes of the `.hkpps` (`HavokTriggerPhantomExportUserData`, `eventName` = trigger id; 41 boxes for the 41 triggers of downtown A, each within two radii of the XML sphere) produce enter and leave events with a car (`0x544430` -> `0x79c450(trigger, vehicle, 1|2)`). `0x545c00` builds the candidate: the trigger must be enabled, the position is the car position, moved 0.75 m forward when the car moves (constant `0xba1058`).
* **[?]** The rest was not traced: the comparison of the flags, the energy cost and the call that starts the timeline. The exe's names show the inputs: tweaks `Maximum distance to the player to trigger Powerplay` (`0x51b240`), `Maximum powerbar the player may have to trigger Powerplay`, `Powerplay Button Active`, `EnableL1Powerplays` / `EnableL2Powerplays` (`0x427150`), `PowerLevel` L1/L2 of the definition, `Can Trigger Powerplays on Drones` (`0x42d680`), the game-logic classes `cSelfFiringPowerPlay`, `cTriggeredPowerPlay`, `cGameEventPowerPlay` (`0x4334a0`, `0x436580`, `0x4418e0`), and for the AI `AICanTrigger`, `cPowerplayContext@SSAI` with race-percentage windows and per-lap chances (`0x522e20`).
* **[inf]** `ss-powerplay::trigger` implements: the box test on the point 0.75 m ahead, `enabled`, `notActiveOnLastLap`, ownership (a trigger with neither ownership flag accepts anyone; otherwise the player needs `enableForOwningPlayer`, others `enableForOpponents`: 17 of the 30 enabled triggers of downtown B have neither flag, 13 have both), auto triggers fire without the button, a non-auto trigger needs the button and `power >= PowerLevel`, a non-repeatable definition fires once. These are readings of names, not of the code.
* `EnableTrigger` / `DisableTrigger` events toggle `enabled` (parameter `Trigger` = CRC of the trigger id, `0xFFFFFFFF` the trigger that started the timeline).

## 6. Effect on the physics world

* **[obs]** The animated bodies are `hkpRigidBody` of motion type keyframed (2,570), named `<skeleton>|<node>` or `<node>`; the `hkpPhysicsSystem` of a system is named like its `eventName`; the body of bone `joint_X` is the body named `X` (`animationDataIndex` and `powerplayIndex` are -1 in the file and fixed up at run time). **[?]** The exe's link from bone to body was not traced (`cHavokPoseUserDataControl` vtable `0xc27aa4`, `hkaDefaultAnimationControl`), and the frame of the stored body transform is not the skeleton frame (for one debris system body position = 2 x bone position + constant).
* `ss_powerplay::bodies` adds the bodies of an animated system to the `ss-physics` world as keyframed bodies and drives them by velocity towards `delta pose x initial transform` in world axes (the motion of the bone since the first pose, moved by the placement matrix) **[inf]**; downtown B girder drop links 46 bodies.
* **[obs]** Areas of effect: a type-9 entry's `Effect_EventIDString` equals the third component of the `eventName` of an area record of the `.hkpps` (41 of 41, 46 of 46, 27 of 27 for downtown A, B, C); the record holds a box, `centerImpulse`, `boundaryImpulse`, `delay`, `duration`, `looped`. The exe's tweaks (`Animations/AreaOfEffect/*`: crash impulse limit, impulse position on the car, extra impulse from inward velocity) are not applied; the crate pushes the dynamic bodies inside the box once, after `delay`, radially with an impulse linear between the two values **[inf]**.
* Debris (`Animations/Debris/*`, `Physics/Animations/Animation Debris Linear/angular Speed Limit` tweaks), danger zones (type 13) and collision timelines are not reproduced **[?]**.

## 7. Rewind

**[obs-dec]** `cPowerplayRewindTimeManager` (vtable `0xc199f4`, 0x1434 bytes) keeps a ring of 0x2c-byte events (frame, powerplay id, old and new values of the state words `pp+0x58`, `+0x5c`, `+0x60`, `+0x1c0`). Recording (`0x7ca200`) compares the words with a cached copy each frame; restoring backwards (`0x7ca4d0`) writes the old words, forward replay (`0x7ca580`) the new ones. The timeline clocks and animations are rewound apart by `cTimelineRewindTimeManager` (seek slots 8 and 11 of the entries: clip restarted at `t - start`). The crate's `Runner` is a pure function of the tick count, so a rewind is a re-evaluation at an earlier tick; it is not wired to `ss-rewind` **[?]**.

## 8. The crate and the sandbox

`ss-powerplay` (pure Rust, `forbid(unsafe_code)`, wasm32, no I/O): `spline` (decode and sample), `anim` (animated systems and bodies of an `.hkpps`), `pose` (bone matrices), `library` (a subtrack's triggers, definitions, every reachable timeline), `runner` (timelines and events, fixed 1/60 s step), `trigger`, `bodies`, `effects` (`Powerplays::step` = triggers, runner, bodies, areas, once per tick).

Sandbox (`ss-sandbox/src/powerplay.rs`, off by default, the replay files are unchanged without it): `ss-native --level downtown --powerplay <name part>` loads the models of the first matching definition (`ss-scene`: one scene per model, the matrix texture rewritten each tick through `Scene::write_deform_points`, no frustum cull because the node boxes are bind-space), runs the system on the physics world of the sim every fixed tick with the player's car as the trigger vehicle, and the key **P** starts the powerplay at once (window mode). Offscreen: `--png N --every K --pp-at <tick> --pp-cam yaw,distance,height` looks at the site.

Frames (downtown A, `PA01_Collapsing_Building`, 960x540, llvmpipe, `--pp-at 30 --pp-cam 150,80,30`): at tick 100 the brick building stands untouched (the level's own static geometry, which the crate cannot hide: its `pre` model is the level mesh, whose archive name is not resolved). From tick 200 on, about thirty pale chunks with the brick texture, some large as a wall section, fly around and above the building, a few black ones (models whose textures are missing or whose post models are not found: 13 of 37 names unresolved); at tick 300 and 400 the chunks have fallen on the roof and the street and lie scattered, a few still airborne at the right edge. The fall of the debris reads as a collapse; the building itself never changes, and no smoke, fire or light appears (particles, lights and audio entries are only counted; since P5h the standard particle entries are drawn as soft billboards behind `SS_FX`, docs/48 section 7: the same frame shows dust puffs around the flying chunks).

## 9. Verification

`specs/checks/check_powerplays.py`: the vtable slots and the tick constant in the exe, the downtown A figures recomputed from the XML (140 definitions, 41 triggers, 100 reachable timelines), the header relations of the 1,334 spline objects, and the Rust figures: 2,742 systems, 2,570 bodies, 2,721 clips of which 2,534 decode (every block closes) and 187 are empty, 45,597 tracks; for three powerplays of downtown A (collapsing building, pier, Times Square) the entries started per type over 20 s, the animated models (14, 6, 3), the bones that move (198, 137, 36), the last tick with a visible piece (878, 899, 337) and the final translation of a reference bone; and determinism: the same digest of every piece, matrix and bone at 30, 60, 144, 240 Hz and uncapped (the runner only advances on fixed ticks under `DisplayLoop`).

## 10. Not done

* Trigger decision logic of the exe, AI use, energy cost (section 5); body-to-bone link and the frame of the stored body transforms; matrix upload `0x847530` and the role of `boneIndices` (section 3.3); event entry update; `loop`; `ModelOffset`; delta-compressed animations; the 187 empty clips.
* Hiding the level's own copy of a collapsing building; particles, lights, audio, camera helpers (type 12, `docs/review/07`), danger zones.
* The window mode (key P) builds but was not run on a display; frames are offscreen only.

## Mistakes made on the way

| What | Cause | Fix |
|---|---|---|
| Decoder failed on every rotation of kind 2 (non-unit quaternions) | read the 48-bit form as one 15-bit field stream | three 16-bit words, spare bits carry shift and sign |
| Polar 32 rotations scattered the pieces | read the 10-bit field as the magnitude of `w` | it is the norm of the vector part: the zero word is the identity |
| The header check failed on 317 animations | assumed 30 frames per second | `frameDuration` is 1/30 or 1/24 |
| Skinned pieces drawn but invisible | node boxes are bind-space, the posed vertices left them (frustum culling) | no cull for these scenes |
| First skinning reading (pose x inverse bind) and a "coherence near other pieces" test | overlapping pieces near the origin made the raw vertices look coherent | judged on the assembled shape instead; the shader shows no inverse bind |
| Scripted events never fired | applied the window test to `EventEntry` | events fire once at `Timer_Start` |
