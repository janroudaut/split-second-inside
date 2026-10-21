# 27b — The bonnet and bumper cameras (`ss_camera::bonnet`, `ss_camera::bumper`): the shipped files carry settings the code never reads

**The question.** The player's car has three in-race cameras, but only two of them can be reached with the button, and the data files of the other two come from several generations of a tweak tool. **What do `cBonnetCamera` and `cBumperCamera` actually compute, which of the settings in their files reach the code, and can the port reproduce them bit for bit?** The method is the one of the chase camera: read the registry from the registrar, port the update and reset from the disassembly, and replay the Rust code against the ORIGINAL code run on an interpreter. The answer: state words are bit exact in every frame of 29 runs, and a large share of the bonnet's settings are dead data.

**[ctx?]** Racing games of this period commonly offered a chase, a bumper and a bonnet view. **[obs]** Here the cycle button reaches only chase and bumper (section 2); the bonnet is a camera the game can show but the player's button never reaches.

> Provenance: written by Claude under human direction. Tags below. The chase camera is [27](27-camera-crate.md) section 8; the event-driven part of all three is [27c](27c-chase-camera-events.md).

The player's car has three in-race cameras. The chase camera is chapter [27](27-camera-crate.md) section 8; this chapter ports the other
two, `cBonnetCamera` and `cBumperCamera`, with the same method: the registry of their data class is read from the registrar in the
executable, the update and reset are ported from the disassembly, and the Rust code is replayed against the ORIGINAL code run on the
interpreter `tools/vehicle/emu.py`. Everything is read from the file on disk (static disassembly) and from the interpreter; no process of
the game is involved.

Marks: **[obs]** measured by [`specs/checks/check_bonnet_bumper.py`](../specs/checks/check_bonnet_bumper.py) or by the Rust golden test,
**[inf]** deduced from code that the checks do not execute, **[?]** unread.

## 1. Summary: two cameras, 167 and 119 settings, bit-exact state words

| | bonnet | bumper |
|---|---|---|
| camera class (RTTI vtable) | `cBonnetCamera` `0xc5b3dc` | `cBumperCamera` `0xc5b1dc` |
| constructor / reset (slot 3) / update (slot 5) | `0xa919a0` / `0xa92490` / `0xa92520` | `0xa8cdd0` / `0xa8d4c0` / `0xa8d9a0` |
| base reset (called by the reset) | `0xa91c40` | `0xa8d0b0` |
| data class (vtable) / constructor / registrar (slot 5) | `cBonnetCameraData` `0xc5b3a8` / `0xa90d40` / `0xa8e220` | `cBumperCameraData` `0xc5b1ac` / `0xa8c860` / `0xa8aac0` |
| settings (registry) | 167 (146 float, 9 curve, 7 int, 5 bool) | 119 (109 float, 6 int, 2 curve, 2 bool) |
| data files (resident.ark) | `vehicles/cameras/bonnetcameras/<name>.params`, 3 files | `vehicles/cameras/bumpercameras/<name>.params`, 6 files |
| settings the port reads | 50 | 14 |
| what the reset runs | 30 base updates of 1/3 s | 1 base update of 1/60 s |
| worst camera deviation from the original | 1.3e-5 (absolute) | 9.6e-6 (absolute) |
| state words | bit exact in every frame of 15 runs | bit exact in every frame of 14 runs |

Files: `ss/ss-camera/src/{bonnet,bumper}.rs` (maths), `{bonnet,bumper}_params.rs` (generated), `cam_common.rs` (helpers shared by the
two), `camera_set.rs` (list and cycle rule); registry and defaults `analysis/{bonnet,bumper}-camera-{registry,defaults}.tsv`; tools
`tools/cameras/bb_{registry,defaults,oracle,golden,ssa,idle}.py`, `gen_bb.py`; golden vectors `specs/data/bb-golden-*`.

## 2. The cycle button reaches chase and bumper, never the bonnet

**[obs]** `0xa97c20` builds the player's list `[chase, bumper, bonnet]` at `cameraManager+0x5a0 / +0x5a4 / +0x5a8` with the names
`<ChaseCamFile>0`, `<BumperCamFile>0`, `<BonnetCamFile>0` (fallbacks `MuscleChase0`, `DefaultBumper0`, `DefaultBonnet0`). The files are
named per car by `ChaseCamFile` / `BumperCamFile` / `BonnetCamFile` of `vehicledatabase.xml`.

```mermaid
stateDiagram-v2
    [*] --> Chase: cycled index 0
    Chase --> Bumper: rising edge of input byte +0x35, 0xa99d70
    Bumper --> Chase: rising edge of input byte +0x35, 0xa99d70
    Chase --> Bonnet: Default Player Cam = 2, 0xa99c30
    Bumper --> Bonnet: Default Player Cam = 2, 0xa99c30
    Bonnet --> Bonnet: the button does nothing
```

- **[obs]** The button handler in the director update `0xa99d70` tests the input byte `+0x35` of the player input and the latch
  `+0x635` of the manager; when the current camera is the one at `+0x5a0` and the cycled index `[mgr+0x59c]` is 0 it switches to
  `+0x5a4` and sets the index to 1, and the other way round (index 1 back to 0), setting the latch each time. The bonnet is never in the
  cycle.
- **[inf]** With the bonnet current neither comparison of the handler matches, so the button does nothing. `camera_set::cycle`
  implements chase <-> bumper and leaves the bonnet unchanged.
- **[obs]** The selector `0xa99c30` (the camera in use while the director mode `[this]` is 0) reads the static `[0xd9a2b8]`: 0 = the
  cycled camera `[mgr+0x5a0+[mgr+0x59c]*4]`, 1 = the camera found by the name `"Bumper Cam"` (string `0xc5bad4`), 2 = by `"Bonnet Cam"`
  (`0xc5bae0`); any other value, or a failed lookup, keeps the cycled camera. `camera_set::select` implements it.
- **[obs]** The origin of `[0xd9a2b8]`: the static initializer `0xb8fd90` registers it with the tweak-variable registrar `0x487a20` as
  the integer `CameraDirector/Default Player Cam`, range 0..2, default 0 (the only two references to the address in the code are this registration and the read of
  `0xa99c30`; the handle the registrar returns is stored at `[0xd9a2bc]` and never read). It is a developer tweak variable like the other
  `CameraDirector/*` ones; what writes it, if anything, is unknown **[?]**: the tweak registry can, no shipped data or code was found that
  does (a separate boolean `CameraDirector/Update Default Player Cam`, `0xd9a5dc`, registered by `0xb91750` and read at `0xab3bf9`, is unexplored).
  The bonnet is a camera the game can show but the player's button never reaches.

## 3. Data: nine files, and a large share of their entries is dead

### 3.1 The files and the registry

**[obs]** `vehicledatabase.xml` names 3 bonnet files (`DefaultBonnet` for almost every car, `Musclecar_07Bonnet`, `Supercar_07Bonnet`) and 6
bumper files (`DefaultBumper`, `MusclecarBumper`, `SupercarHighBumper`, `SupercarLowBumper`, `TruckHighBumper`, `TruckLowBumper`). Like the
chase files they are unnamed entries of `resident.ark` (hash `h*31+c` of the lowercase path: `defaultbonnet` `5935e29d`,
`musclecar_07bonnet` `cf07854f`, `supercar_07bonnet` `23cb8fd1`, `defaultbumper` `4d5b883d`, `musclecarbumper` `f219ddbb`, `supercarhighbumper`
`8c913269`, `supercarlowbumper` `b26cdc03`, `truckhighbumper` `088c4cbd`, `trucklowbumper` `f03b272f`). The sandbox car Musclecar_12 uses
`DefaultBonnet` and `MusclecarBumper`.

**[obs]** The registry is built from the registrars (`tools/cameras/bb_registry.py`, check `--check`): the extraction of the chase registry
(a setting is a name pushed to a comparator followed by a scalar / curve registrar on `[this+offset]`) extended with the integer registrar
`0x422130` and with the group path as the code builds it: `0x56e830` pushes a group name (the first push is the root, the object's own
name), `0x52f4a0` and the scope destructor `0x422090` pop. The two shared sub-registrars `0xaaf800` (`VerticalFov`) and `0xaaf3e0`
(`Shake/SpeedShake`) are followed with the `this` offset passed (bonnet `+0x5c` / `+0x214`, bumper `+0x60` / `+0xbc`). Layout of the data
objects (offsets from `this`; `curve` = 0x4c bytes in the main registrar, 0x48 in the sub-registrars):

```
cBumperCameraData (0x2b0)                      cBonnetCameraData (0x584)
0x04c BasicPosition      5 floats              0x04c BasicPosition      4 floats (Distance, Distance when looking back, Height, Min height)
0x060 VerticalFov        curve + 5             0x05c VerticalFov        curve + 5
0x0bc Shake/SpeedShake   curve + 8             0x0b8 FocalPoint (2) + ChangeWithSpeed (2)
0x124 Collision/Bump     Enabled, 4 x 3 spring 0x0cc LookYaw            2 curves + 2     0x16c Roll  2 curves + 3
      strengths, 4 x 3 velocity multipliers,  0x210 Pitch              1 float          0x214 Shake/SpeedShake curve + 8
      4 criticalities, 4 x 3 max velocities   0x27c YawChangeRate      3 curves + bool  0x364 FreeLook/InAirCourseFollow/CourseFollow
0x1c8 Shake/Collisions_*  4 x 11               0x378 VerticalPositionChangeFractions (5)
0x278 Shake/PowerplayAudio 14                  0x38c Collision/Bump (as the bumper)  0x430 Shake/Collisions_* 4 x 11
                                               0x4e0 Shake/PowerplayAudio 14         0x518 Nemesis Proximity 17 + Collisions 3 + CameraRoll 1
```

The constructors store the default of every setting, then call the registrar with 1 (tweak-variable registration, guarded by the byte
`[0xd9a1a0]`). `bb_defaults.py` runs the original constructors on the interpreter with the registrar hooked off and records the non-zero words
(`analysis/*-camera-defaults.tsv`); `gen_bb.py` writes them as the `Default` of the generated structs. The bonnet data object has five more
constructor words at `0x570..0x580` (0.1, 0.1, 0.3, 0.95, 0.04) that no registrar names and the reset / update do not read **[?]**.

### 3.2 Dead data: what a file carries is not what the code reads

**[obs]** The files come from several generations of the tweak tool. The registrar reads a setting only at the exact group path it pushes;
an entry of another path is dead data and the setting keeps its constructor default (`BonnetParams::from_text_counted` returns how many entries
reached a setting):

| file | entries | reach a setting | dead entries |
|---|---|---|---|
| `DefaultBonnet` | 186 | 82 | `Collisions_*` (44) and `PowerplayAudio` (14) at the top level instead of `Shake/*`, `Landings` (12), `SpeedDependence` (14), `HighSpeedShake` (11), `Collision/Bump` velocities (3), the stale `VerticalFov` (`FovAtLowSpeed`..., 6) |
| `Musclecar_07Bonnet` | 194 | 99 | the same minus `Collision/Bump` and the stale `VerticalFov` (it carries a live `SpeedToFOVCurve`) |
| `Supercar_07Bonnet` | 205 | 94 | the same as `DefaultBonnet` minus `Collision/Bump`, plus `BasicPosition/HSplitScreen` and `VerticalFov/HSplitScreen` (10) |
| `DefaultBumper` | 131 | 119 | `Shake/Landings` (12) |
| the 5 other bumper files | 119 | 119 | none |

Consequences **[obs]**: for the bonnet the whole `Shake/*` tree (collision, powerplay, speed shake: 67 settings, plus `ExtraHighSpeedFOV`, that no file carries) always runs
on constructor defaults; `DefaultBonnet` and `Supercar_07Bonnet` have no live field-of-view curve (the constructor's applies; only `Musclecar_07Bonnet` carries a live
`SpeedToFOVCurve`), and the two `_07` files set `Pitch/Copy pitch from car factor` to 1.0 where `DefaultBonnet` has 0.0. The bumper files are all current
(`DefaultBumper` carries a `Shake/Landings` group the registrar never reads).

**[obs]** `DefaultBonnet` stores the three live `InAirCourseFollow` settings (floats) as the integer `-2147483648`. Read as floats
(`-2.1e9`) the course blend in the air never switches on: `landing` is true while airborne, `blend += rate * dt` is hugely negative, the
clamp brings it back to 0 (`st[0x198] == 0`), and the camera follows the ground heading in the jump scenario like the original (golden test).
How the original loader turns the text `-2147483648` into the float is **[inf]** (a common float parse, 0xcf000000); reading it as the raw
bits 0x80000000 would give `-0.0` and a different jump, and the golden vectors would tell.

## 4. The bonnet resets with 30 warm-up updates, the bumper with one (the oracle's decision)

**[obs]** The reset of the **bonnet** (`0xa92490`) calls the base reset `0xa91c40`, clears the two spring vectors (`+0x144..0x14c`,
`+0x154..0x15c`) and runs `0xa52430(this, 1/3 s)` thirty times (`edi = 0x1e`, `dt = [0xba67fc]`). The reset of the **bumper** (`0xa8d4c0`) calls
the base reset `0xa8d0b0`, clears the same vectors and calls `0xa52430` **once**, with `dt = [0xba0d20]` = 1/60 s. (The brief for this
work said both run a 30-iteration loop: only the bonnet does, see section 9.)

**[obs]** `0xa52430(dt)` is the base-camera update: it calls the camera's own update (vtable slot 5) with `dt`, stores `dt` in the output
camera (`+0x5c`, flag `+0x58` cleared), then calls every enabled behavior of the camera (list count `[this+0xc]`, array `[this+0x10]`).
**[inf]** The oracle builds the camera with an empty behavior list, so the base update is "slot 5 plus the time stamp"; the real game may
attach behaviors to the player's cameras (the director adds the takedown / rewind ones) that are not part of these classes. The Rust
`reset` mirrors the stamp (`cam.time_scale_set = false`, `cam.time_scale = dt`); the per-frame `update` is slot 5 alone, as the oracle's
golden vectors call it.

The oracle runs the real constructors (`bb_oracle.py`): the data constructor (registrar hooked), the camera constructor with the base
constructor `0xa52890 (name, out camera, subject)` replaced by its stores (out at `+4`, subject at `+0xac..+0xc0`), the real
reset and the real update, on a `cVehicleSubject` (vtable `0xc5a15c`, the real getters). Hooked: the assert `0x7d8120`, the CRT `acos` /
`asin` / `memcpy`, and the bumper's camera-collision sweep `0xa8d540` (a Havok query, section 8).

## 5. The bumper camera is a mount, a look-around and a speed shake (`bumper.rs`)

Pipeline of `update` (`0xa8d9a0`):

```mermaid
flowchart TD
    A[mount: position and orientation of the subject] --> B[turn by -Additional Pitch about the camera x axis<br/>0x5768a0, 0x449710]
    B --> C[pos += Distance x forward, then Height x up]
    C --> D{rear view flag 0x18c?}
    D -->|yes| E[right and forward negated]
    D --> F{stick length > 0.65?}
    E --> F
    F -->|yes| G[look around: left / right / back by the stick axes]
    F --> H[field of view: speed curve, rate x dt<br/>0xaabdd0]
    G --> H
    H --> I[x 0.8 when the split-screen flag 0x179 is set]
    I --> J[collision / powerplay shakes, bump springs - idle]
    J --> K[speed shake 0xaaceb0: phase 0x254, three octave noises, rotation about a pivot]
    K --> L[pos += 0.5 x springs; three small rotations]
    L --> M[camera-collision sweep 0xa8d540 - not ported]
```

- **[obs]** `mount` (the head of `0xa8d9a0`, and of the base reset `0xa8d0b0`): `pos = subject.pos`, `basis = subject.rot`, then
  `basis = Rx(-AdditionalPitch deg) * basis` (matrix product of `0x449710`, rotation `0x5768a0`), then `pos += basis.forward * Distance`,
  `pos += basis.up * Height`. The offsets are along the pitched axes. `Distance when looking back` (`+0x50`) and `Min height above ground`
  (`+0x58`) are not read by reset or update.
- **[obs]** The three flags of the object are set by the director between frames: `+0x179` horizontal split screen (the distance and the
  field of view are scaled by the tweak variables `BumperCameras/HorizontalSplitScreen/Distance Scale` `[0xd5aa20]` = 1.0 and `FOV Scale`
  `[0xd5aa18]` = 0.8), `+0x18c` rear view (right and forward negated), `+0x17c / +0x180` the look-around stick, active above the tweak
  variable `BumperCameras/InputThresholdForLookAround` `[0xd5aa10]` = 0.65 (|x| > |y|, x < 0: rear view; |y| > |x|: forward <- right (y < 0)
  or -right (y >= 0), right <- -forward / forward). These four constants are tweak variables registered by `0xb8f770..0xb8f820`;
  `[0xd5aa28]` = `BumperCameras/AOE Shake Scale` 0.5 weights the spring offsets.
- **[obs]** Field of view `0xaabdd0(dt, snap = 0, subject, curve, out, free look = 0)`: `target = min(90, SpeedToFOVCurve(speed_mph)) * deg2rad`,
  `k = min(1, VerticalFovChangeFractionRate * dt)`, `fov += (target - fov) * k` and the 4:3 value toward `0.75 * target`.
- **[obs]** Speed shake `0xaaceb0`: shared with the chase camera and ported in `cam_common::speed_shake`. The amplitude
  `curve(speed) * (0.7 * f_f8 + 0.3) + f_fc * HighSpeedAmplitude (+ InAirAmplitude * min(1, air time))` is capped by `MaxTotalAmplitude`; the
  phase `st[0x254]` advances by `dt * 60 * Frequency * direction * 0.01` and flips direction outside 0..100; three octave noises at phases
  `p`, `p + 20`, `p + 40` give the angles; the camera turns by them about a pivot `ShakeOriginDistance` ahead. The original builds
  the rotation conjugated by an explicit 3x3 inverse; the port composes it directly (same value up to rounding, section 7).
- **[obs]** State: `0x254` phase, `0x258` direction (starts 1.0), `0x25c` 999.0, `0x1c0` = 5, the channel words `0x1e4..0x1f0`, `0x23c` = 1.0;
  the bump-spring offsets `0x144..0x14c` (position) and `0x154..0x15c` (angles) stay at 0 without events. The phase `0x254` is the only
  state word that changes in the scenarios; the golden test compares every word of `0x134..0x2a0`.

## 6. The bonnet camera follows the car's heading and keeps its up vector (`bonnet.rs`)

The camera is attached to a point of the bonnet in the frame of the car's **heading** and looks at a focal point ahead; it keeps the
car's up vector, so it banks and pitches with the car.

- **[obs]** `0xa92520` order: course (`0xaabef0`, the same function as the chase camera's `course_follow`: the heading blended with the
  velocity by `CourseFollow`, the landing blend of `InAirCourseFollow` with state `0x194` / `0x198`, the angle `ang1` in [0, 2 pi)) ->
  yaw filter (`0xaac3f0`, state `0x190`; **the camera does not use its result**, only `ang1`) -> angle `0x134 = wrap(st[0x158] + ang1)` ->
  offset `(0, Height + proximity, Distance + proximity)` turned by `-angle` and added to the car position (the nemesis proximity of `0xaae980`
  blends `Camera Height / Distance Offset` by the truck distance ratio with the damping of `Nemesis Proximity`, state `0x260 / 0x264`) ->
  vertical smoothing (`VerticalPositionChangeFractions`: the fraction `0x140` moves toward the up / down, ground / air target at
  `InterpolationRate`, then `y += (target_y - y) * min(1, fraction * dt)`, with `1/30` s when `dt == 0`) -> position words `0x164..0x16c`
  and output position.
- Focal point (`FocalPoint`: `Distance` along the heading, `Height + extra`, `extra` = `MaximumChange` scaled by speed up to `MaximumSpeed`,
  plus the proximity of `0xaaea20`, state `0x268`); the focal distance is negated while the rear-view flag `0x18c` is set **[obs]**.
- Look-around yaw (`LookYaw`): `LookYawScaleVsForwardSpeed(fwd) * LookYawVsSideSpeed(|side|)`, negated for `side > 0`, followed at
  `max(1, rate * dt)` with the per-second limit, state `0x138`; it turns the view vector about the vertical axis.
- Basis: forward = the view vector (normalised; it returns early when shorter than 1e-6 or when the car's up is parallel to it), up = the car's
  up made orthogonal, right = up x forward. Roll (`Roll`): `RollScaleVsForwardSpeed * RollVsSideSpeed(|side|)`, negated for `side < 0` and
  by `FlipDirection`, followed like the yaw (no doubled limit as in the chase camera), state `0x13c`; the basis turns by `0x13c + st[0x15c]`
  about the forward. **Quirk [obs]**: the roll spring `st[0x15c]` is added to the target and again to the angle, so a spring value counts
  twice (idle at 0). Pitch (`Pitch/Copy pitch from car factor`): the basis turns about its right axis by `-atan2(forward.y, up.y) * factor`.
- Field of view, speed shake as in section 5 (curve `SpeedToFOVCurve`, `Shake/SpeedShake` at `+0x214`), then
  `pos += s0 * right + s1 * up + s2 * forward` of the spring words `0x144..0x14c` (no 0.5 weight here).
- **[obs]** Base reset `0xa91c40`: heading angle from the car's forward `acos(z / hypot(x, z))` (2 pi - angle for x < 0), position as above
  at that angle with `Distance when looking back` when `0x18c` is set (the flag is cleared at the end), the view vector to the focal point
  (vertical case: `(0, 0, 1)`), `up = normalise(-v.x v.y, 1 - v.y^2, -v.z v.y)`, `right = up x v`, **forward left unnormalised**; the
  update normalises it. The 30 warm-up updates of 1/3 s settle the smoothing.

## 7. Golden vectors: state words bit exact, camera output within 1.3e-5

`tools/cameras/bb_golden.py` runs the original reset and update on 7 scenarios (rest 30 frames, accel 240, hill 240, jump 200, slide 300,
sweep 300, look 300; dt = 1/60) with two parameter sets, plus the bonnet-only `air` scenario (below), and writes `specs/data/bb-golden-<kind>-<scenario>-<real|pert>.tsv` (about 4.5 MB for the 30
files): the subject fields that differ from `Subject::default()`, optional pokes of the director's setters (`pb<off>` byte, `pf<off>` float),
the 14 output values (position, basis rows, vertical FoV and 4:3 value) and the non-zero state words `0x134..0x29c`, as hex bit patterns.
`real` is the sandbox car's file (`DefaultBonnet`, `MusclecarBumper`); `pert` moves every float of a file by up to +-25 % inside its range
(seed 11) and is committed as `specs/data/bb-golden-<kind>-params.txt`, so no game text is committed beyond that. For the bumper the
perturbed file is `MusclecarBumper`; for the bonnet it is `Musclecar_07Bonnet`, because `DefaultBonnet` lacks the live Pitch factor and FoV
curve the pert set must exercise (a perturbation of 0.0 stays 0.0). The `look` scenario pokes the split-screen, rear-view and stick words of
the object during the run, and before the reset (`qb<off>` on the `reset` line: the bonnet reset with the rear-view flag set, which picks
`Distance when looking back`); the position of the subject is copied per frame (section 9). The bonnet-only `air` scenario is the jump with a
subject that knows its time to landing (0.3 s while airborne; a vehicle's is always 0) and live `InAirCourseFollow` settings
(`specs/data/bb-golden-bonnet-air-params.txt`: the perturbed `Musclecar_07Bonnet` with 5 deg, 0 s, 4 /s instead of the shipped
`-2147483648`), so that the in-air course blend runs (53 frames have a non-zero blend word `0x198`). **[inf]** With a real vehicle subject
(`time_to_land` = 0) and the shipped values the blend never starts, whatever the settings: the branch is exercised only by this synthetic case.

Results of `cargo test -p ss-camera --test bb_golden` (camera error = |got - want| / max(1, |want|) over the 14 outputs, state error the same
over the words; "words" = state words compared, all bit exact):

| scenario | bonnet real | bonnet pert | bumper real | bumper pert |
|---|---|---|---|---|
| rest | 1.2e-7 | 3.0e-8 | 0 | 0 |
| accel | 1.0e-6 | 1.3e-6 | 7.5e-7 | 1.4e-6 |
| hill | **1.3e-5** | 9.4e-6 | 3.7e-6 | 3.7e-6 |
| jump | 1.2e-5 | 9.6e-6 | **9.6e-6** | 6.2e-6 |
| slide | 1.7e-6 | 1.5e-6 | 7.3e-7 | 1.0e-6 |
| sweep | 2.8e-6 | 3.1e-6 | 1.3e-6 | 1.7e-6 |
| look | 1.4e-6 | 1.2e-6 | 1.2e-6 | 1.2e-6 |
| air (bonnet only) | | 9.6e-6 | | |

**[obs]** Every state word of every frame is bit exact (0 error, e.g. 4514 of 4514 words for the bonnet slide). The camera output is within
1.3e-5 (absolute: the largest components are about 1); the worst values are `basis[1][2]` (up.z) in the hills and jumps, where the shake angles
are largest. The test asserts camera < 2e-4 and state < 1e-5, the bounds of the chase test. **[inf]** Cause of the residual: `0xaaceb0`
computes the shaken pose through a 3x3 inversion of the basis (`0x575290`) and the port composes the rotations directly, so the two differ by
a few ulp of binary32; the trigonometry is f64 rounded to f32, the x87 precision control being 24 bits (docs/27 section 8). Exact state
words come from the same ordering of float operations, taken from the symbolic traces (`bb_ssa.py`).

**[obs]** `tools/cameras/bb_idle.py`: while any of the helpers the port leaves out runs (`0xaac610` bump springs, `0xaacde0` / `0xaac9c0`
collision shakes, `0xaae270` / `0xaadef0` powerplay, `0xaada70` nemesis shake), no byte of the camera object, the output camera or the data
object changes (writes to the helper's own stack frame are not looked at; 6 helpers for the bonnet, 3 for the bumper, 510 calls in the
bonnet jump run). With the golden match this is the evidence for "idle without the event".

## 8. Not ported (what is not known yet and what is idle)

- The bump springs `0xaac610` (state `0x144..0x15c`), the collision shakes `0xaacde0` / `0xaac9c0` (data `Shake/Collisions_*`, channels
  `0x1c4..0x1f0`), the powerplay shakes `0xaae270` / `0xaadef0` (`Shake/PowerplayAudio`, `0x234..0x250`), the nemesis shake `0xaada70`
  and the proximity roll: all are event-driven, idle in the scenarios, and the events (impacts, powerplays, trucks) belong to the chase
  camera's event work. The state words they would write exist in the byte image and are compared (they stay at their initial value).
- The camera-collision sweep of the bumper `0xa8d540` (a sphere of radius `[this+0x2c8]` from the previous to the new position, a Havok
  query through `0xaab100` / `0xaaafd0`); the oracle hooks it as a no-op. The bonnet has none.
- The behavior list of `0xa52430` (empty in the oracle), `Landings` / `HighSpeedShake` / `SpeedDependence` / `HSplitScreen` groups (dead
  data), `FreeLookFieldOfView`, `AutoCorrectFov`, `ApproxDistanceBetweenFocalPointAndCarRear`, `ExtraHighSpeedFOV` and `Min height above
  ground` (registered, not read by reset or update) **[?]**.
- The subject fields `time_to_land`, the nemesis distance (`st[0x25c]` stays 999) are left at their defaults as in the chase port.
- Sandbox integration (`PlayerCameraKind` switching, the pokes) is the caller's.

## 9. Mistakes of this pass (details in the report; the supervisor merges them into `mistakes.md`)

1. **The brief said both resets run 30 warm-up updates.** Only the bonnet's does (`0xa92490`); the bumper's reset (`0xa8d4c0`) runs one
   update of 1/60 s. Found by reading both resets; the check pins both patterns.
2. **Registry groups assigned by the last path component and a range filter.** The first extraction put the bonnet's `Distance` under
   `BasicPosition/HSplitScreen` (the file's range differed from the code's) and took the top-level `Collisions_*` of the files for the live
   `Shake/Collisions_*`. Cause: the chase heuristic (leaf name + range) transposed to files of several generations. Fix: the exact group path
   from the registrar's push / pop stack, and a live / dead count per file.
3. **The bumper flag `+0x179` was first called "look back".** The four constants it uses are the registered tweak variables
   `BumperCameras/HorizontalSplitScreen/{Distance,FOV} Scale`, `InputThresholdForLookAround`, `AOE Shake Scale`: `+0x179` is the horizontal
   split screen and `+0x18c` the rear view. Found by reading the initializer `0xb8f770` names; the code and the doc use the real meaning.
4. **The existing chase golden vectors repeat the final subject position in every frame** (`chase_golden.frame_from` stores `sim["pos"]` by
   reference and `build` mutates the list afterwards). What is known: the oracle and the Rust replay both read the same constant final
   position, so the chase test is self-consistent, but a camera that mishandled the subject's translation would not be caught by it (the
   committed `chase-golden-*` lines carry `pos.2=43338000` in every frame). Not edited here (another agent owns the chase files); the
   bonnet / bumper writer copies the position per frame.
5. **The base-constructor hook had the arguments in the wrong order** (the stores happened to give the right object); the real signature of
   `0xa52890` is (name, out camera, subject).
6. **A perturbation of a file that carries 0.0 keeps 0.0.** The first bonnet `pert` set (perturbation of `DefaultBonnet`) never exercised the Pitch factor;
   the perturbed base is now `Musclecar_07Bonnet`.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Can the player reach the bonnet camera? | no: the button cycles chase and bumper; only the tweak `CameraDirector/Default Player Cam` = 2 selects it | [obs] on the code, [?] on what writes the tweak |
| How faithful is the port? | state words bit exact in every frame (15 bonnet runs, 14 bumper runs); camera output within 1.3e-5 and 9.6e-6 | [obs] |
| Do the data files match the code? | no: `DefaultBonnet` has 186 entries of which 82 reach a setting; the whole bonnet `Shake/*` tree runs on constructor defaults | [obs] |
| What does the reset do? | bonnet: 30 base updates of 1/3 s; bumper: one of 1/60 s (the brief was wrong, mistakes of section 9) | [obs] |
| What is idle in the scenarios? | bump springs, collision and powerplay shakes, nemesis shake: no byte changes while they run | [obs] (`bb_idle.py`) |

**What is not known yet.** What writes `CameraDirector/Default Player Cam` (and the unexplored `Update Default Player Cam`), the five bonnet constructor words at `0x570..0x580`, the behaviors the director attaches to the player's cameras, the bumper's camera-collision sweep `0xa8d540`, and the settings registered but never read (section 8).
