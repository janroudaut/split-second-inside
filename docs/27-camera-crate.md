# 27 — The `ss-camera` crate

Pure math and data model of the camera system (`ss/ss-camera`): camera state, the Tripod behaviors whose update function was
read from the executable, the blenders, the `Cameras` modes and styles, and the CameraDirector plan grammar. No I/O: the
platform layer reads the `.params` text and hands it to the crate; `wasm32-unknown-unknown` builds. Phase 1 had only matched
the parameter signatures to classes ([`review/cameras.md`](review/cameras.md)); this chapter records the maths read from the
update and setter functions.

Marks: **[obs]** measured by [`specs/checks/check_camera_crate.py`](../specs/checks/check_camera_crate.py) (bytes, vtable slots,
setter offsets, constants) or by a Rust test on the extracted data; **[inf]** deduced from decompiled code; **[?]** unread.

## 1. Layout

| File | Content |
|---|---|
| `src/params_gen.rs` | generated: one `*Data` struct per class (86), `set(name, Value)` tweak-variable setter, `CLASSES` registry (name, vtable, parameter set) |
| `src/camera.rs` | `Camera`: position, basis rows, FoV, clip planes, outputs of time-warp and rail |
| `src/math.rs`, `src/noise.rs`, `src/curve.rs` | vectors and quaternions, the two noise generators, the shared piecewise-linear curve |
| `src/behaviors.rs` | `Behavior` trait, `Tripod` stack, 16 behaviors |
| `src/blender.rs` | linear, non-linear and orbital blends |
| `src/layers.rs`, `src/director.rs`, `src/params_text.rs` | modes, styles, plan grammar and the `.params` text reader |

The generator is `tools/cameras/gen_params.py` (`--check` compares with the committed file). Field types are measured in the
2,791 sections when the class has data and inferred from the name otherwise ([inf]: 38 classes have no section). Defaults are zero,
not the executable's constructor values [?].

## 2. Camera state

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

## 3. Behaviors read from the executable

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

## 4. Blenders

[obs] `CameraBlender` (`0xa73c80`): `lerp` position, shortest-arc slerp of the orientation quaternions (`0x579a40`, `0x579f70`,
normalised), `lerp` of FoV16:9, FoV4:3 and the two unknown floats. `NonLinearBlender` (`0xb2d260`): the same with the factor
eased by `(sin((t - 0.5)*pi) + 1)/2`. `OrbitalBlender` (`0xb2cd00`): the factor is eased only when the static tweak
`Tripod/Blenders/OrbitalBlend/Use Non Linear Time` (flag `0xd645c4`, default [?]) is set; the look-at-pivot orientations
(`0xb2cad0`: forward = normalised direction, right = up x forward) are slerped, the distances to the pivot interpolated, the
camera orientation is the slerp of the two cameras' own orientations. [inf] Position = `pivot - forward * distance` (the stack
slot read by the decompiled code is lost). No Bezier option exists in the blenders: `UseBezierCurve` belongs to
`cRandomMoveToOffsetBehaviorData` (not implemented).

## 5. Modes, styles and the director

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

## 6. Not done (documented TODO)

| Item | Question |
|---|---|
| Spline geometry | node format and construction (`0xa53440`, `0xa53760`: Catmull-Rom basis, 29 samples per segment, arc-length reparametrisation) read only in outline; the crate takes a `Spline` trait object |
| Base cameras on subjects, subject managers | `FixedToSubject`, `OffsetToSubject`, `LookAt*`, `Orbit*`, `Damping`, `SpringToIdealPos`, `Human*`, `Bonnet/Bumper` need `cGameCameraSubjectManager` |
| `FixedToWorld` application | `UseSetPosition/UseSetOrientation` semantics and the quaternion field order are [inf] (implemented as base camera) |
| ShakeV2 oscillator | per-axis randomly re-seeded sine pulses (`0xa577b0`, uses the game RNG `0x576540`) |
| Effects | blur, bloom, DOF, fade, vignette, SS motion blur, tone mapper, colour cube: parameters generated, no behavior (renderer territory) |
| Stack order, load order | `cCameraDataManager`, which behaviors stack for a style, default parameter values |
| Director | combination of cut criteria, distance cut direction, slow-motion factor and the exact meaning of `Time To Slow Motion Start/End` |
| `Shake` vs `RandomZoom` | identical parameter signature; the crate exposes both, the caller picks by class |

## 8. The chase camera (`ss_camera::chase`)

**[obs]** The race camera is `cChaseCamera` (vtable `0xc5ae50`, update = slot 5 `0xa89240`, reset `0xa87ad0`), parametrised by `cChaseCameraData` (vtable `0xc5ae04`, registrar `0xa824b0`, 263 settings in `analysis/chase-camera-registry.tsv`, struct in `chase_params.rs` generated by `tools/cameras/gen_chase.py`). Its data are **not absent**: they are the `resident.ark` entries `vehicles/cameras/chasecameras/<name>.params` (named in `ark-names.tsv` by the P11 rules, `docs/03`) (hash `h*31+c` of the lowercase path), one per `ChaseCamFile` of `vehicledatabase.xml` (9 files: MuscleChase, MuscleChaseLowEnd, SupercarChase, SupercarChaseLowEnd, SupercarHighChase, TruckChase, Truck_02Chase, Unique_01Chase and Unique_04Chase). The sandbox car Musclecar_12 uses MuscleChaseLowEnd: BasicPosition Distance -7.625, Height 0.992, FocalPoint ahead 2.117, vertical field of view 40.2 deg at rest rising to 75 deg with speed (SpeedToFOVCurve x FOVScale), not the inferred 55 deg / 6 m / 2.2 m.

**[obs]** Ported: course following, yaw and free-look-yaw springs, world-up quaternion, speed and elevation offsets, roll, FoV curve, speed shake, landing and bump springs, activation snap. State words match the original bit for bit on 6 scenarios x 2 parameter sets (`specs/data/chase-golden-*.tsv`, produced by running the original code on `tools/vehicle/emu.py`; oracle in `tools/cameras/chase_oracle.py`, path-following symbolic lifter `chase_lift.py`/`chase_ssa.py`/`chase_codegen.py`); camera output within 3e-5. Quirks kept: look-yaw and roll fractions use `max(1, rate*dt)`; trigonometry in f64 rounded to f32 (x87 24-bit precision control).

**Not ported** (idle without the event): interest point, bump / collision / powerplay / nemesis shakes, free-look stick, camera collision (Havok query `0xa87b90`, hooked as no-op in the oracle), split-screen, degenerate up-vector fallback. Subject fields `+0xe38`/`+0xe58` race-table values and nemesis fields are left at defaults **[?]**.

## 7. Checks and tests

- `specs/checks/check_camera_crate.py`: generated file equals the generator output and `camera-classes.tsv`; 16 update slots and 3 blend slots at the cited addresses; 20 setters (parameter-to-offset mapping); hash multipliers, `2^-30`, `60/0.01/100/20/40`, `0.75`, the 0.2 floor, `0.575`; forbid(unsafe), no I/O, `cargo test`, wasm32 check. When the shared workspace does not load (another crate unfinished), it runs cargo in an isolated one-member workspace.
- `ss/ss-camera/tests/camera.rs`: 22 tests with analytic expectations (roll quarter turn, dolly, ramp mid-point, near floor, drift cap, time-warp total, rail fractions, spring convergence, noise layer composition, quaternion round trip, blend ends, director grammar, CrashMode figures).
