# 27 — The `ss-camera` crate: a camera is a stack of small behaviors, and most of their maths can be read

**The question.** The game's cameras are not one function but a data-driven system: a base camera, a stack of *behaviors* (roll, dolly, shake, noise, spline rail, spring, look-at...), blenders between cameras, *modes* and *styles* chosen by a director, and `.params` text that fills it all. Phase 1 had only matched the parameter signatures to classes. **How much of the maths can be read from the update and setter functions of a protected, symbol-less executable, and how much can be checked against it?** The answer below is a table of 16 behaviors and 3 blenders with their addresses, plus replayed spline, base-camera and chase-camera code.

**[ctx]** Late-2000s console games had to serve both 4:3 standard-definition and 16:9 high-definition televisions. **[obs]** The camera object stores two field-of-view values, a 16:9 one and a 4:3 one, blended together, and the 4:3 value is never read (section 2). The same data-driven camera system is the one the takedown replays use ([13](13-in-house-physics-layer.md) section 7, [27c](27c-chase-camera-events.md)).

> Provenance: written by Claude under human direction. Tags below. Related notes: [27b](27b-bonnet-bumper-cameras.md) and [27c](27c-chase-camera-events.md) extend the chase camera of section 8.

Pure math and data model of the camera system (`ss/ss-camera`): camera state, the Tripod behaviors whose update function was
read from the executable, the blenders, the `Cameras` modes and styles, and the CameraDirector plan grammar. No I/O: the
platform layer reads the `.params` text and hands it to the crate; `wasm32-unknown-unknown` builds. Phase 1 had only matched
the parameter signatures to classes ([`review/cameras.md`](review/cameras.md)); this chapter records the maths read from the
update and setter functions.

Marks: **[obs]** measured by [`specs/checks/check_camera_crate.py`](../specs/checks/check_camera_crate.py) (bytes, vtable slots,
setter offsets, constants) or by a Rust test on the extracted data; **[inf]** deduced from decompiled code; **[?]** unread.

## 1. Layout: one file per concern, generated parameter structs

| File | Content |
|---|---|
| `src/params_gen.rs` | generated: one `*Data` struct per class (86), `set(name, Value)` tweak-variable setter, `CLASSES` registry (name, vtable, parameter set) |
| `src/camera.rs` | `Camera`: position, basis rows, FoV, clip planes, outputs of time-warp and rail |
| `src/math.rs`, `src/noise.rs`, `src/curve.rs` | vectors and quaternions, the two noise generators, the shared piecewise-linear curve |
| `src/behaviors.rs` | `Behavior` trait, `Tripod` stack, 16 behaviors |
| `src/blender.rs` | linear, non-linear and orbital blends |
| `src/layers.rs`, `src/director.rs`, `src/params_text.rs` | modes, styles, plan grammar and the `.params` text reader |
| `src/spline.rs`, `src/subject.rs`, `src/seq.rs` | splines (Catmull-Rom by arc length, squad rotations), subjects, the subject-relative behaviors and base cameras (section 9) |
| `src/rig.rs`, `src/takedown.rs` | camera library of a level (xml, data, splines), sequence player, takedown director (sections 9 and 10) |

The generator is `tools/cameras/gen_params.py` (`--check` compares with the committed file). Field types are measured in the
2,791 sections when the class has data and inferred from the name otherwise ([inf]: 38 classes have no section). Defaults are zero,
not the executable's constructor values [?].

## 2. Camera state: one object that every behavior reads and writes

[obs] The camera object read and written by the behaviors (`param_2` of every update):

```text
+0x04 pos (x y z)        +0x14 right (3 floats)   +0x24 up   +0x34 forward      rows stride 16 bytes
+0x44 FoV 16:9, radians  +0x48 FoV 4:3 (stored, blended, never read, see cameras.md)
+0x4c +0x50 two floats blended with the FoV, meaning unknown [?]
+0x58 flag +0x5c float   written by the time-warp behavior: camera-time delta
+0x60 flag +0x64 near +0x68 far   written by the clip-plane behavior
+0x6c progress +0x70 traversal time   written by the rail behavior
```

[obs] Rotations are built from three rows with `v' = R v` (`0x5768a0` axis-angle, `0x576770` quaternion, applied by `0x5025c0`);
`Camera::rotate_about` and `math::rotate` reproduce this. FoV is the vertical angle at 16:9 (decision C4); fitting other
viewports is the renderer's job.

## 3. Sixteen behaviors read from the executable, each with its update function

Every row: update function (vtable slot 2 of the `*Behavior` class), then the maths. Parameter offsets in the data object are
[obs] (setters read by the check). `t` is the behavior's own clock, `dt` the frame step.

| Behavior (class) | Update | Maths |
|---|---|---|
| `Roll` (`cRollBehavior`) | `0xa5f470` | rotate the three rows about forward by `RollAngle` degrees |
| `Dolly` (`cZoomBehavior`) | `0xa5c200` | `pos += forward * ZoomAmount`; the FoV is untouched, so "zoom" is a dolly |
| `ZoomLinear` | `0xa5c360` | `t += dt; u = clamp((t-StartTime)/(EndTime-StartTime), 0, 1)`; FoV16:9 = `lerp(FoVStart, FoVEnd, u)` degrees; FoV4:3 = the same **times 0.75** |
| `ClipPlane` | `0xa607c0` | `near = max(Near, 0.2)` (comiss/jbe), `far = Far`; the data median `Near = 0.067` is therefore raised to 0.2 at run time |
| `Shake` (`cShakeBehavior`) | `0xa57410` | phase += `dt*60*Frequency*dir*0.01`, ping-pong in [0, 100]; angles `Amplitude * noise(phase + {0,20,40})` radians about right, up, forward in turn |
| `RandomZoom` | `0xa5b770` | same phase law; `FoV16:9 += Amplitude * noise(phase)` and the same on the 4:3 value (unit [?]) |
| `NoisePosition` | `0xa61820` | `t += Frequency*dt`; `pos += Amplitude.xyz * fbm(t + {0,20,40})` in world axes |
| `NoiseRotation` | `0xa61670` | same clock; angles `Amplitude.xyz * 0.017453 * fbm(...)` about right, up, forward in turn; `ZoomCorrected` multiplies the amplitudes by `tan(fov/2)/tan(0.575)` |
| `NoisePositionTimeBased` | `0xa61bf0` | scale ramp 0 until `StartTime`, then `StartScale` to `EndScale` at `EndTime`; `ScaleFrequency` also scales the clock; offset is `(right*n.x + up*n.y + fwd*n.z) * Amplitude.xyz * scale` (amplitude applied after the rotation to world axes) |
| `NoiseRotationTimeBased` | `0xa619d0` | same ramp on the rotation amplitudes |
| `Drift` (`cLinearMovementBehavior`) | `0xa5a080` | distance `Speed*t`, capped at `MaxDistance` when non-zero; `pos += Direction * distance`, in camera axes when `Relative` |
| `Spin` (`cRotationMovementBehavior`) | `0xa5aa30` | rotation `Speed*t` radians about right / up / forward when the flag at `+0x50` / `+0x51` / `+0x52` is set (flag-to-name mapping [inf]) |
| `TimeWarp` (`cDeltaTimeBehavior`) | `0xa60500` | camera-time delta = `CameraTimeMultiplier * (curve(t'/GameTimeDuration) - curve(t/GameTimeDuration))`; after the duration the frame `dt` if `ContinueAfterGameDuration`, else 0 |
| `FollowSpline` (rail) | `0xa609b0` | position at `curve(PosOnSpline)` or, animated, `curve(t/TimeToTraverse)` times the spline length; `t < 0` gives the start, `t >= TimeToTraverse` the end; progress and traversal time are published in the camera |
| `SpringToLocation` | `0xa5d5f0` | position and look point each follow a damped spring (`v += (-k(p-target) - c v)/m * dt; p += v dt`); orientation looks from position to point with world up [inf] |
| `ShakeV2` envelopes | `0xa577b0` | time envelope (0 outside `(StartTime, EndTime)`, `(1-u)^2` with falloff) and proximity envelope (`(1-u)^2`, `u = (d-MaxShakeDistance)/(StartDistance-MaxShakeDistance)`, 0 beyond `StartDistance`); the oscillator is not read |

[obs] Behaviors are additive over the camera left by their predecessors: `Drift`, the noises and `Spin` add a total offset
every frame, so a stack must start with a camera that rewrites position and orientation each frame (fixed, spline). The
stack order itself is [?].

The `Seed`, `Octaves` and `Frequency` meanings, the noise functions and the curve are described below.

### 3.1 Noise

[obs] Two generators, both a sum of `Octaves - 1` layers (an octave count of 1 gives silence): layer `i` samples at
`trunc(Lacunarity^i) * x` and weighs `Roughness^i` (`Persistence` for the unseeded one, lacunarity 2).

- Seeded (`0xa74df0` tap, `0xa74f10` blend, `0xa74ff0` sum): `tap(i, seed) = 1 - ((n*n*0xec4d + 0x131071f)*n - 0x2df722f3 & 0x7fffffff) * 2^-30` with `n = (i*0x653 + seed*0x3f5 & 0x7fffffff) ^ (>>13)`; smoothed as `0.5*h(x) + 0.25*(h(x-1) + h(x+1))` (truncating `x-1`, `x+1` as floats), then a cubic blend of four smoothed taps; layer `i` uses seed `Seed + i`. The three channels sample at `t`, `t+20`, `t+40` (`0xa75660`).
- Unseeded (`0x57a140`, `0x57a290`, `0x57a330`): same smoothing with the hash `n = i ^ (i << 13)`, `(n*n*0x3d73 + 0xc0ae5)*n + 0xd208dd0d`; cosine blend `mu = (1 - cos(pi*frac))/2`.
- [obs, by test] seeded values stay within about 0.75 for `x >= 0` and are continuous. [inf] for `x < 0` the cubic blend keeps the positive-direction polynomial with a negative `t` and is discontinuous at integers; the camera clocks never go negative.
- x87 intermediates are rounded to f32/f64 differently from the executable; results agree to float precision, not bit for bit.

### 3.2 Curve

[obs] Data `<Name>` (values), `<Name>_NumValues`, `<Name>_AbscissaMax`, `<Name>_OrdinateScale` (`0x5792b0`, `0x5791f0`): uniform
piecewise-linear table on `[0, AbscissaMax]`, clamped at both ends, multiplied by `OrdinateScale` (`0x579220`). Used by the
rail (`PositionAlongSpline`), the time warp (`GameVsCameraTime`) and the interpolation curves of the human/variable
behaviors (not implemented).

## 4. Three blenders: linear, eased and orbital

[obs] `CameraBlender` (`0xa73c80`): `lerp` position, shortest-arc slerp of the orientation quaternions (`0x579a40`, `0x579f70`,
normalised), `lerp` of FoV16:9, FoV4:3 and the two unknown floats. `NonLinearBlender` (`0xb2d260`): the same with the factor
eased by `(sin((t - 0.5)*pi) + 1)/2`. `OrbitalBlender` (`0xb2cd00`): the factor is eased only when the static tweak
`Tripod/Blenders/OrbitalBlend/Use Non Linear Time` (flag `0xd645c4`, default [?]) is set; the look-at-pivot orientations
(`0xb2cad0`: forward = normalised direction, right = up x forward) are slerped, the distances to the pivot interpolated, the
camera orientation is the slerp of the two cameras' own orientations. [inf] Position = `pivot - forward * distance` (the stack
slot read by the decompiled code is lost). No Bezier option exists in the blenders: `UseBezierCurve` belongs to
`cRandomMoveToOffsetBehaviorData` (not implemented).

## 5. Eleven modes, fourteen styles and a director grammar

`layers::Mode` lists the 11 `cCameraMode` classes and `layers::Style` the 14 `cCameraStyle` classes (RTTI names). [obs] The
player mode returns mode id 5 (takedown) when a camera-selection marker fires ([`review/07-powerplays-and-rewind.md`](review/07-powerplays-and-rewind.md)).
[inf] `StyleChoice` maps the director strings "Powerplay Detonation", "Powerplay Scrolling", "Powerplay Closest Trackside"
and "Velocity Prediction" to their evident classes; "Tumble Cam", "Barrier Collision", "Low Down Crash Point", "Drive By Cam"
stay named strings.

`director::build` turns the groups of a `.params` file into scenarios and shots (grammar in the module header). [obs, test on
`out/resident/cameras/params/crashmode.params`]: 28 scenarios of 4 shots, 64 enabled shots all with a time cut between 0.1 and
3.0 s, 25 shots with rewind, 15 "Tumble Cam"; the groups without shots (`Emergency Overide`, `Instant_Crush`, ...) are returned
as `settings`. [inf] a secondary style is chosen when a uniform roll falls under `Chance Of Using Secondary Camera` (it is 0
everywhere in the shipped data).

## 6. Not done (documented TODO) and what is not known yet

| Item | Question |
|---|---|
| ~~Spline geometry~~ | done, section 9.1 |
| Base cameras on subjects | `FixedToSubject`, `OffsetToSubject`, `LookAt`, `LookAtThirds`, `Damping`, `FixedToSpline`, `FollowSpline`, `FixedToWorld` done (section 9.2); `Orbit*`, `LookAtSubject`, `LookAtPointInFrontOfSubject`, `SpringToIdealPos`, `Human*`, `AutoZoom` not read; the subject ids other than 0 are [?] |
| ~~`FixedToWorld` application~~ | corrected: the flags were read inverted (section 9.2) |
| ShakeV2 oscillator | per-axis randomly re-seeded sine pulses (`0xa577b0`, uses the game RNG `0x576540`) |
| Effects | blur, bloom, DOF, fade, vignette, SS motion blur, tone mapper, colour cube: parameters generated, no behavior (renderer territory) |
| Stack order, load order | `cCameraDataManager`, which behaviors stack for a style, default parameter values |
| Director | combination of cut criteria, distance cut direction, slow-motion factor and the exact meaning of `Time To Slow Motion Start/End` |
| `Shake` vs `RandomZoom` | identical parameter signature; the crate exposes both, the caller picks by class |

## 8. The chase camera is ported bit for bit on six scenarios and two parameter sets (`ss_camera::chase`)

**[obs]** The race camera is `cChaseCamera` (vtable `0xc5ae50`, update = slot 5 `0xa89240`, reset `0xa87ad0`), parametrised by `cChaseCameraData` (vtable `0xc5ae04`, registrar `0xa824b0`, 263 settings in `analysis/chase-camera-registry.tsv`, struct in `chase_params.rs` generated by `tools/cameras/gen_chase.py`). Its data are **not absent**: they are the `resident.ark` entries `vehicles/cameras/chasecameras/<name>.params` (named in `ark-names.tsv` by the P11 rules, `docs/03`) (hash `h*31+c` of the lowercase path), one per `ChaseCamFile` of `vehicledatabase.xml` (9 files: MuscleChase, MuscleChaseLowEnd, SupercarChase, SupercarChaseLowEnd, SupercarHighChase, TruckChase, Truck_02Chase, Unique_01Chase and Unique_04Chase). The sandbox car Musclecar_12 uses MuscleChaseLowEnd: BasicPosition Distance -7.625, Height 0.992, FocalPoint ahead 2.117, vertical field of view 40.2 deg at rest rising to 75 deg with speed (SpeedToFOVCurve x FOVScale), not the inferred 55 deg / 6 m / 2.2 m.

**[obs]** Ported: course following, yaw and free-look-yaw springs, world-up quaternion, speed and elevation offsets, roll, FoV curve, speed shake, landing and bump springs, activation snap. State words match the original bit for bit on 6 scenarios x 2 parameter sets (`specs/data/chase-golden-*.tsv`, produced by running the original code on `tools/vehicle/emu.py`; oracle in `tools/cameras/chase_oracle.py`, path-following symbolic lifter `chase_lift.py`/`chase_ssa.py`/`chase_codegen.py`); camera output within 3e-5. Quirks kept: look-yaw and roll fractions use `max(1, rate*dt)`; trigonometry in f64 rounded to f32 (x87 24-bit precision control).

**Not ported in this pass** (idle without the event; all of it, except the push by other cars, is ported and replayed in [27c](27c-chase-camera-events.md)): interest point, bump / collision / powerplay / nemesis shakes, free-look stick, camera collision (Havok query `0xa87b90`, hooked as no-op in the oracle), split-screen, degenerate up-vector fallback. Subject fields `+0xe38`/`+0xe58` race-table values and nemesis fields are left at defaults **[?]**.

## 7. Checks and tests

- `specs/checks/check_camera_crate.py`: generated file equals the generator output and `camera-classes.tsv`; 16 update slots and 3 blend slots at the cited addresses; 20 setters (parameter-to-offset mapping); hash multipliers, `2^-30`, `60/0.01/100/20/40`, `0.75`, the 0.2 floor, `0.575`; forbid(unsafe), no I/O, `cargo test`, wasm32 check. When the shared workspace does not load (another crate unfinished), it runs cargo in an isolated one-member workspace.
- `ss/ss-camera/tests/camera.rs`: 22 tests with analytic expectations (roll quarter turn, dolly, ramp mid-point, near floor, drift cap, time-warp total, rail fractions, spring convergence, noise layer composition, quaternion round trip, blend ends, director grammar, CrashMode figures).

## 9. Scripted cameras and the race sequences are replayed against the executable

Marks as above. **Replayed** means: the original function ran on the interpreter (`tools/vehicle/emu.py`, oracle `tools/cameras/seq_oracle.py`, vectors `specs/data/seq-golden-*.tsv` made by `tools/cameras/seq_golden.py` from seeded synthetic inputs, so no game text is stored) and `ss-camera/tests/seq_golden.rs` compares the Rust output; [`specs/checks/check_seq_camera.py`](../specs/checks/check_seq_camera.py) regenerates the vectors, checks the addresses, the setter offsets and the data.

### 9.1 Splines (`spline.rs`)

```text
camerasplines.xml
<Spline ID="904147234" Length="107.60235">          ID unsigned; the camera data hold it as signed 32 bit (-1 = none)
  <Transform> Row0..Row2 rotation, Row3 translation </Transform>     applied to every sample (190 of 973 splines translate)
  <Control_Point ID=".." SegmentLength="58.03">                      length of the segment to the next point
    <Transform> Row0..Row2 rotation rows, Row3 position </Transform>
```

- **[obs, replayed]** `Spline::sample(distance)` = `0xa54f20`: segments are skipped by cumulative `SegmentLength`, the curve of segment `i` is the uniform Catmull-Rom of `p[i-1], p[i], p[i+1], p[i+2]` (the ends repeat), walked in steps of `0.01` (`0xbc07ac`) adding chords until the distance is reached, the last step interpolated; past the cumulative length the last control point is returned raw (without the spline transform). Position error `8e-6` (random rotation and translation of the spline included), rotation `6e-7` against the executable.
- **[obs, replayed]** `Spline::sample_fraction(f)` = `0xa53760`, the evaluator of the rail behavior: the segment comes from the same cumulative lengths, then the fraction is turned into a parameter through a table of 29 chords (`t = k/29`, `0xc52a14`) whose own total length scales the target. It differs from `0xa54f20` (not the same curve parameterisation): error `2e-6`.
- **[obs]** `SegmentLength` of the data equals the 100-step chord sum on 1,377 of 1,385 segments (the other eight are near-degenerate): the shipped lengths were made by this evaluator.
- **[inf, replayed]** Rotation = squad of the four control rotations (`0xa531d0`, `0xa52fd0`, `0xa52e60`: hemisphere fix by negation, `s_i = q_i exp(-(log(q_i^-1 q_{i+1}) + log(q_i^-1 q_{i-1}))/4)`, `slerp(slerp(q1,q2,t), slerp(s1,s2,t), 2t(1-t))`): matches the executable to `6e-7`, so the reading is right even though only the structure of the code was followed.

### 9.2 Behaviors and base cameras (`seq.rs`, `behaviors.rs`), all replayed

| class | function | maths | worst error |
|---|---|---|---|
| `OffsetToSubject` | `0xa60d20` | position = subject position + camera position in the subject's rotation rows; camera rows times that rotation; slot `SubjectID`, else slot 0, else nothing | 2e-6 |
| `LookAt` | `0xa59280` | clock += dt; look basis (`0xa59280` via `0x576600`, up = +y) towards the subject; the previous orientation is kept until `Delay`, then slerped to the look over `Transition`; then moves `Offset` along forward. The `EnableLimits` path is not ported (off in every shipped race sequence) | 7e-7 |
| `LookAtThirds` | `0xa59950` | look basis, then `Rx(fov/6) Ry(hfov/6)` with signs from the jump table `0xa59b00` (third 1: yaw negated, 2: none, 3: both, 4: pitch negated), `hfov = 2 atan(tan(fov/2) 16/9)` | 3e-7 |
| `Damping` | `0xa5bdf0` | critically damped spring (`0xa58360`, zeta 1, omega 1/PosTau) on the position, per-frame slerp factor `OrientationTau` (not dt based), FoV blend that also uses `OrientationTau` (the executable never reads `FOVTau`) | 4e-7 |
| `FollowSpline` | `0xa609b0` | **writes the spline rotation too** (the first port set the position only), `0xa53760` | 2e-6 |
| `FixedToWorld` base | `0xa62e10` | data position/orientation when neither `InitFromPreviousCam` (+0x78) nor `UseSet*` (+0x79, +0x7a) is set, else the values set at run time; FoV from the data unless `InitFromPreviousCam`; copies the 4:3 value and `Range` (camera +0x54). **The first port had the flags inverted** | 0 |
| `FixedToSpline` base | `0xa630e0` | clock += dt; `0xa54f20` at `length * clock/TimeToTraverse` (animated form: position and rotation from the spline), progress 1.0 at the end, loop restarts | 6e-6 |
| `FixedToSubject` base | `0xa63a40` | `Offset * OffsetScale` in a rotation chosen by the flags (subject's, identity, heading of the subject, heading of its velocity, look basis of its horizontal forward), the data quaternion as own orientation, `FixToWorldOnInit` freezes the first frame; camera `+0x4c` = distance along the view axis to the horizontal plane of the subject (1000 m ray, `0x448920`) times 1000 | 1e-5 |

Common facts: **[obs]** every subject behavior takes the camera and the 16-slot subject array of the camera object (`+0xac`); a missing id falls back to slot 0; **[obs]** a new camera inherits subject 0 from the camera it replaces (`0xa4fe50` copies `[previous+0xac]`), so subject 0 is the player's car during a race; the ids 1..15 are filled for powerplay sequences from `powerplaycamerasubjects.xml` (animation bones). The ids 15 and 19 of the start cameras are never filled in a race and fall back to slot 0 **[inf]**. **[inf]** the stack runs in file order after the base camera (the data read in `cameras.xml` order give coherent chains: spline offset, subject transform, look-at, damping, zoom, shakes).

### 9.3 Library, sequences and player (`rig.rs`)

A level's cameras are `<Camera Type=.. Data="<n>.params" FriendlyName=..>` nodes with `<Behavior>` children (`Cameras.xml`), their data are `Cameras/Data/<n>.params` groups, their splines `camerasplines.xml`. In the archives these files are hashed entries without readable names, so the sandbox tells them apart by content (`ss-sandbox/src/intro.rs`).

- **[obs]** The exe loads `Cameras/GameModes/%s/%s/Cameras.xml` and four deeper variants (strings `0xc59760..0xc59880`) and `%s/CameraSplines.xml` from the same folder: camera sets exist per game mode, level, vehicle and nemesis truck. The same camera and data names carry **different values per set** (rear shot field of view 24.2, 49.3 or higher; spline y offset +3.8 for tall vehicles, +0.1 for low ones): 23 resident files define `startline_p` with 12 distinct shot lists. The folder names are not recoverable by hash search (only `Cameras/GameModes/Online/{Race,Elimination,NemesisBattle}/...` resolve), so a set cannot be chosen by name.
- **[obs]** Sequences are `/CameraDirector/PowerplaySequenceDirector/<name>/ShotN` groups: `Enabled`, `Start Time`, `Transition Length`, `Non Linear Transition`, `zb; Use Friendly Name`, `zc; Friendly Name`, plus `Sequence Length` and `Loop Sequence` on the sequence. A shot with `Use Friendly Name` false is **the player's camera**: `startline_p` ends with such a shot (start 3.0 s, transition 1.5 s, non-linear), which blends the picture back to the chase camera (`SequencePlayer`, `blender::non_linear`). Names used by the five race levels: `intro_p` (12 s, looping), `startline_p`, `finishline_p` (5.5 s), `outro_p` (18 s, plus `Intro Camera` fields not modelled).
- **[obs, check]** over the 5 race levels 1,783 enabled shots, 1,777 cameras and 8,814 data names resolve; the only dangling reference of the shipped data is the outro camera `ListingShipOutroShot3` (6 levels).
- **[inf]** a shot restarts its camera when it becomes active and stays up until the next enabled shot starts; during a transition the previous camera keeps running.
- Not ported: `ShakeV2Behavior` oscillator (skipped, listed in `Rig::skipped`), the effect behaviors (vignette, depth of field, blur, fade, motion blur, bloom: kept as `Rig::effects` parameters for the renderer), `LookAt` limits, the `Intro Camera` of `outro_p`.

### 9.4 The race start on the original (observed from outside)

Captured by walking the original to a Saison race on airport_test_03 and taking screenshots (`tools/ref`, measured numbers in `tools/ref/measurements.tsv`): after the logo flash the picture is **letterboxed (bars 12.75 percent of the height each)** and cuts through close, low, wide shots of the player's car on the grid (a long-lens side shot, a wide wheel/bumper shot, a wide rear three-quarter shot), then blends into the chase view and the bars go away at about 4.5 s: this is `startline_p` of the resident set that matches (`FarLookat1`, `BumperShot1`, `RearShot1`, then no camera, 5.0 s). The car then rolls to the start plate and **waits about 49 s with the HUD up and the gantry lights at red crosses** before leaving (the walk sent no key); the 3-2-1 of the port's countdown is not what the original shows in that state **[?]**. *Corrected by [38](38-reference-captures.md) section 6: the original has no countdown (a rolling start inside the 5.0 s sequence), the letterbox ends 5.05 s after the last Enter, and the 49 s wait was not reproduced.*

Port (`--intro`, race mode): `Options.intro` plays `startline_p` for its 5.0 s (`Race::pre` = 300 ticks, controls locked, countdown after), the `ORIGINAL_SET` of resident entries picked by content (rear shot 49 degrees, bumper 71, far 24, spline of the 3-file class; chosen because the renders agree with the captured shots: low rear three-quarter view with the wing at the right), subject 0 = the player's car, the letterbox drawn by `ss_sandbox::letterbox` in the offscreen and window paths, the chase camera cut in when the sequence ends (it was running underneath and is the blend target). Rendered with `ss-native --level airport_test_03 --slot 1 --intro --png 330 --every 15`.

### 9.5 The "grid camera" of d6 and e0 does not exist

`scratchpad/ref/d6.png` and `e0.png` (docs/40 section 13) were described as a grid camera higher and wider than the chase camera. Findings: **[obs]** the capture shows the player camera at rest after the car rolled in (same framing as 20 later frames); **[obs]** no data of a grid camera exists (no `StartGrid` camera, no `PreRace` camera in any camera file; `Start Grid` is only a post-processing state). What differs from the port is not a different camera: **[obs]** the car of d6 stands on the yellow start plate at the line, in front of the grid (the cars roll in, section 9.4), which is not a grid slot, and airport_test_03 has a single subtrack (`A`, the only entities file), so no slot of the port reproduces the picture. By eye on 960-pixel reductions against the port's chase camera at slot 1 (same gantry, plane and sign in view): the car is about 1.2 times wider and 1.25 times taller, the gantry 1.35 times wider (the car is nearer to it), the horizon at 0.42 of the height against 0.40 and the car's roof lower under it (the camera looks down on the car by about 4 degrees more). The chase files give at most 1.03 times at rest (`SupercarChase`), so the surplus is the car model (a different, larger car than Musclecar_12) and possibly the window fit: decision C4 (width fixed for 16:9, **[obs]** in the view path `0x50aaf0`) leaves a 16:10 window with a taller view than a vertical angle taken literally would, while a 16:9 picture scaled to fill the 16:10 window by cropping would enlarge everything by 1.11 uniformly **[?]**; capturing the same car on the plate settles it. The sandbox keeps the chase camera at the grid.

## 10. The takedown director picks a sequence by CRC-32 of its name (`takedown.rs`)

**[obs]** (structure of the code, docs/review/07 section 5): the player camera mode (`0xab3c40`) returns mode 5 when `0xab2c60` found an active type-4 marker and the trigger flag is up; the sequence comes from a sorted `(crc, entry)` table by CRC-32 of its name (seed all ones, no final inversion, the standard table at `0xbc53d8`: `crc32("123456789") = !0xcbf43926` in the test), first `%s%d` when the count is above one, then the bare name **[inf: a variant per number of wrecked cars]**; `0xab2a20` caps the replay at `min(3.0 s, (350 - age) * dt)`. The library plays the takedown scenarios with the time cut only: 333 active shots of the 108 scenarios, **204 select a camera by name and play now**, the style classes (`Powerplay Detonation` 53, `Scrolling` 2, `Closest Trackside` 1, `Tumble Cam` 7) pick among cameras by geometry **[?]**. On the airport library 99 scenarios load, 28 start with a camera that builds. The rewind frames of a shot are `ss-rewind::rule`; the hand-back timers `ss-rewind::handback`. The loop of `0xab3c40` over candidate cars (`0xab1700`) is still **[?]**.

## 11. Checks added

`specs/checks/check_seq_camera.py` (26 statements: slots, setter offsets, constants, data resolution over 5 levels and 23 resident variants, spline lengths, golden regeneration, `cargo test`, wasm32) and `ss-camera/tests/{seq_golden,sequences,takedown}.rs`.

## 12. The player's cameras and how they are picked

Details and golden figures: [`27b-bonnet-bumper-cameras.md`](27b-bonnet-bumper-cameras.md) (bonnet and bumper cameras), [`27c-chase-camera-events.md`](27c-chase-camera-events.md) (chase camera events).

- **[obs]** The player's camera list is `[chase, bumper, bonnet]` (cameraManager `+0x5a0/+0x5a4/+0x5a8`, built by `0xa97c20`), each file named by the car's `ChaseCamFile`, `BumperCamFile`, `BonnetCamFile` in `vehicledatabase.xml` (fallbacks `DefaultBumper`, `DefaultBonnet`, `MuscleChase`). There is **no "far chase" mode**: the chase variants are the 9 `ChaseCamFile`s chosen per car (MuscleChaseLowEnd 32 cars, MuscleChase 6, SupercarChase 10, SupercarChaseLowEnd 9, SupercarHighChase 2, TruckChase 8, Truck_02Chase 3, Unique_01Chase 5, Unique_04Chase 5).
- **[obs]** The button handler of the director update (`0xa99d70`, rising edge of input byte `+0x35`, latch `+0x635`) toggles **chase and bumper only**; the bonnet camera is reached through the static `[0xd9a2b8]` = tweak `CameraDirector/Default Player Cam` (0 cycled, 1 bumper, 2 bonnet; `ss_camera::camera_set::select`), whose writer is **[?]**. The physical binding of the button is **[?]**: the sandbox uses the right bumper and the key C.
- **[inf]** Only the active camera runs; switching restarts the new camera from the car (a cut). The sandbox does the same (`Chase::set_kind`, `--camera chase|bumper|bonnet`, `Session::camera_button`).

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Can the behaviors be read from the executable? | yes: 16 update slots and 3 blend slots at cited addresses, 20 setters | [obs] (`check_camera_crate.py`) |
| Does the chase camera match the original? | state words bit for bit on 6 scenarios x 2 parameter sets; camera output within 3e-5 | [obs] |
| Are the spline and base-camera maths right? | replayed against the interpreter: position `8e-6`, rotation `6e-7` | [obs] |
| What does a race start look like on the original? | letterboxed (bars 12.75 percent each), `startline_p` of the matching set, chase view at about 4.5 s | [obs] |
| Is there a grid camera? | no: the captures show the player camera, the car on the start plate | [obs] |
| How is a takedown sequence chosen? | by CRC-32 of its name in a sorted table, `0xab3c40` -> `0xab2c60` | [obs] structure, [inf] variant per wrecked car |

**What is not known yet.** Section 6 and the end of section 8 list it: the `ShakeV2` oscillator, the stack order and load order (`cCameraDataManager`), the default parameter values, the exact director combination of cut criteria and slow motion, the `Orbit*`, `Human*` and `AutoZoom` base cameras, the camera sets chosen per game mode and level (folder names are not recoverable by hash), the camera push by other cars' bodies in the chase camera (27c section 7), and the loop of `0xab3c40` over candidate cars.
