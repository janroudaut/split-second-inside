# 27c - The chase camera: event-driven parts, where the game's impacts shake the lens

**The question.** The idle chase camera ([27](27-camera-crate.md) section 8) follows the car smoothly and matches the original bit for bit. What makes it feel like a crash game is everything that happens *on an event*: contact shakes, bump springs, the proximity of a nemesis truck, the powerplay audio level, free look, an interest point, a collision test against the world. **Which of these can be ported and replayed against the original `cChaseCamera::Update` (`0xa89240`), what feeds them, and which pieces of data turn out to be dead?** The constraint is the same as for the other cameras: no source, an interpreter that runs the original bytes, and a camera whose inputs come from a vehicle, a director and a race table that are only partly ported.

**[ctx?]** A chase camera that reacts to impacts, to a proximity event and to a split-screen mode is the usual shape of a console racing camera, where the camera owns the feedback of the crash. **[obs]** Here the split-screen and the nemesis cases are both in the executable's update (section 6 and item a).

> Provenance: written by Claude under human direction. Tags below. Neighbours: [27](27-camera-crate.md), [27b](27b-bonnet-bumper-cameras.md); the impact side is [19](19-vehicle-collisions.md) and the rewind side [13](13-in-house-physics-layer.md).

Extends `docs/27-camera-crate.md` section 8. Code: `ss/ss-camera/src/chase_events.rs`, `chase_world.rs`
and the changes in `chase.rs`; checks: `specs/checks/check_chase_events.py`; replay: `tools/cameras/chase_events_golden.py` (oracle
`chase_oracle.py`, golden files `specs/data/chase-ev-<scenario>-<real|pert>.tsv`), Rust test `ss/ss-camera/tests/chase_events.rs`.
Marks: **[obs]** measured on the executable bytes by a check or replayed bit for bit, **[inf]** inferred, **[?]** open.

## 1. Every item is ported and replayed: 39 scenarios, 17,880 frames, state words bit-identical

Every item of the task is ported and replayed against the original `cChaseCamera::Update` (0xa89240) on the interpreter (`tools/vehicle/emu.py`):
39 scenarios x 2 parameter sets (the real `MuscleChaseLowEnd` values and the +-25 % perturbation of `chase_golden.py`), 17880 frames.
**[obs]** All state words of the camera object in the scenario's key range are bit-identical on every frame (the table below counts them);
the camera output (position, basis, FoV) stays within 5.6e-5 relative to max(1, |x|) in the worst scenario (`bump_mix`, perturbed set), the same
~1e-5 level as the idle golden files (x87 trigonometry rounding in the pose, not event code). The 12 idle golden files are unchanged
(`chase_golden.py check` passes, `cargo test -p ss-camera` passes, wasm32 builds).

| item | what | functions |
|---|---|---|
| a | Car / Environment / Collidable contact shakes (position about the focal point + roll) | 0xaac9c0, 0xaacde0 |
| a | Collision/Bump springs (3 axes, critical / under / over damped) | 0xaac610, 0xaaa750 |
| a | Nemesis Proximity shake and collision window | 0xaada70 |
| a | Powerplay audio shake | 0xaadef0, 0xaae270 |
| a | Collision/CarVsVarLean (disabled in the shipped data) | 0xaaaa60 |
| b | Free look: stick, look back, last input, rate cap, world-up quaternion (exact slerp), blended position and focal point | 0xaae330, 0xa89949.. |
| b | Interest point | 0xaaea90 |
| b | Camera adjustment offsets | 0xa86a60 fields, end of 0xa89240 |
| c | Camera collision against the world (`CameraWorld`) | 0xa87b90, 0xaab140, 0xaaafd0, 0xa88a30 |
| d | Split screen (scales, pull-back), degenerate view vector, landing spring gating | end of 0xa89240 |

## 2. What feeds the camera: the director's context and the subject's strongest contact [obs]

Two feeds reach the camera (`check_chase_events.py` decodes the store offsets from the executable):

1. **Values written into the camera object** by the game (struct `Inputs` in `chase_events.rs`, applied with `Inputs::apply` before each update;
   defaults = idle values). The director `0xa983d0` copies a context structure into the camera of the active mode every frame; three small
   setters write the rest.

| offset | field | writer | read by |
|---|---|---|---|
| 0x218..0x220 | `adjust_pos`: offset along the camera axes | setter 0xa86a60 (context +0x38) | end of the update |
| 0x228..0x230 | `adjust_rot`: x unused, 0x22c yaw added to the free-look target, 0x230 roll added to the roll | 0xa86a60 (context +0x48) | free look, roll |
| 0x238..0x240, 0x248 | `interest_point`, `interest_weight` | 0xa86aa0 (a sine pulse in the director) | 0xaaea90 |
| 0x260 | `flag_260`: no speed spring / pitch spring, no landing spring | [?] writer not found in the camera classes | update |
| 0x261, 0x262 | split screen (0.9 distance and FoV, 1.2 shake scale, 6 m pull-back) | director (context +0x268, +0x269) | update |
| 0x264, 0x268, 0x26c, 0x270 | stick x, y and two values clamped to [0, 1] | setter 0xa86ad0 | free look (0x26c, 0x270 unread [?]) |
| 0x274 | look-back button: forces the stick to (-1, 0) | 0xa86ad0 | update |
| 0x364 | powerplay audio level | director (context +0x58) | 0xaadef0 |
| 0x390 | distance to the nearest nemesis truck | director (+0x23c) | 0xaae980, 0xaada70 |
| 0x3a4, 0x3b4 | two vectors from the director (+0x240, +0x250) | director | only the dead branch of 0xaada70 [obs] |
| 0x3c4 | time since a nemesis collision | director (+0x260) | 0xaada70 collision window |
| 0x3c8 | float from the director (+0x264) | director | unread [?] |

2. **The subject's strongest contact** (`Subject::near_kind`, `near_dist`, `near_rel`, `near_pos`; the names are kept, the meaning is below).
   `0xa81c60` (the snapshot filler) walks the vehicle's contact list (head at vehicle +0x10, next at node +0x90) and keeps the contact
   with the largest `|node+0x30 - node+0x40|` (`near_dist`, the speed change of the impact: the data call it an impulse). The object type of the node
   (node +4, table at 0xa8227c) gives `near_kind`: type 4 -> 0 (Car), types 9, 17, 19 -> 1 (Environment), type 31 -> 3 (Nemesis truck), other types
   are skipped, 5 = none. **Kind 2 (Collidable) is never produced by a vehicle** [obs], the Collidable shake data is reachable only with a synthetic
   kind. `near_pos` is the contact vector (node +0x30) and `near_rel` the same expressed in the car frame (+ the car position difference).
   The shake size is *not* `near_dist`: it is `|near_pos - velocity|` (0xaac9c0), `near_dist > 1` only gates the event [obs, replayed].
   The sandbox must therefore fill `near_pos` with the post-impact velocity of the car relative to the contact and `near_dist` with the
   speed change, as the original does.

## 3. Item (a): contact shakes, bump springs, nemesis and powerplay shakes

**Contact shakes (0xaac9c0 / 0xaacde0)** [obs]. For kinds 0, 1, 2 (kind 1 is skipped while `Subject::drifting`, a quirk kept) state at `this+0x2d8`:
amount (+4k), noise clock (+0x10+4k), clock direction (+0x20+4k), smoothed pitch / yaw / roll noise (+0x30+16k+{0,4,8}).
The amount is raised to `(len - Min) * MaximumAngle / (Max - Min)` (`MaximumAngle` above `MaximumImpulse`, nothing below `Min`: the
executable's `kind` argument slot is overwritten by 0.0 inside the event block, so the "else" value is 0, not the kind bits - mistake 2).
While positive the camera position turns about the focal point by a pitch (axis: previous camera right) and a yaw (axis: previous camera up)
taken from `fbm_plain` noise at clock, clock + 20, smoothed with `Smoothing`; the amount decays by `DecayRate * dt`. The roll noise
(clock + 40, `RollScale`, shipped value 0) rotates the camera about its forward axis after the speed shake. The roll of kinds 1 and 2 uses
the **Car** group data (0xaacde0 is called three times with data +0x450) [obs]. The shake moves the camera, the view vector is then taken
from the shaken position to the (unshaken) focal point.
`Shake/Collisions_Nemesis_Truck` (+0x4d4..0x4fc) is **dead data**: no update code reads it [obs, `check_chase_events.py`].

**Bump (0xaac610, `Collision/Bump`)** [obs]. Answers "which events feed the bump springs": the springs at `this+0x1b8 / 0x1dc` ported earlier are
fed by `0xa88c40` (other cars near the camera, from the race table - not ported), *not* by `Collision/Bump`. The Collision/Bump data drives a
separate three-axis spring at `this+0x2a8` (position +0, velocity +0x10, time since the last bump +0x20, last kind +0x24, 5 = none). A contact
with `near_dist > 1` at least 2 s after the previous bump sets the three spring velocities to the contact vector in the car frame scaled by
`VelocityMultiplier{X,Y,Z}` of the kind (Car, Environment, Furniture, Nemesis truck - indexing by `near_kind`; Environment keeps Y only if
`flag_f1` or `air_time > 1`), when it is stronger than the current motion and above 1. The springs follow `0xaaa750`, a closed-form damped
spring (critical for `SpringCriticality == 1`, under- and over-damped otherwise; exp through `fldl2e / f2xm1 / fscale`, replayed bit-exact in
the three regimes), velocity limited to +-`MaximumSpringVelocity`. The position, rotated into the world by the subject, is added to the camera
position; for a Nemesis-truck bump the lateral position also feeds the nemesis shake roll (`mBankInheritanceFactorFromLateralBump`).

**Nemesis proximity shake (0xaada70)** [obs]. Inside `Shake Max Distance` (15 m) of a nemesis truck the camera turns by three noise angles (roll about
forward, yaw about up, pitch about right) of amplitude `Max * ShakeMaxDistance / (distance + 0.1)` (degrees to radians), multiplied by a window
after a collision (`0x3c4` between 0 and grow + decay: ramp up in `Time For Collision Shake To Grow`, down in `...To Decay`, factor
`Collision Shake Magnitude`). Clock at `this+0x3a0`, reset when out of range. The branch behind the null test of the roll pointer (uses
the data fields +0x674..0x688) is not reachable from the update (the pointer is always non-null) [obs].

**Powerplay audio shake (0xaadef0, 0xaae270)** [obs]. State at `this+0x348`. The audio level (`0x364`) between the two thresholds sets the
amount; a global (0xd9a4a4, kept as `ChaseCamera::powerplay_accum`) accumulates the seconds the shake stayed above `Shake Decay Threshold`
(fraction of `MaximumAngle`) and cuts it after `Shake Decay Time Max Threshold`. Position shake about the focal point like the contact shakes.
The roll half (0xaae270) only updates its smoothed noise; the rotation it builds is dropped by the executable.

**CarVsVarLean (0xaaaa60)** [obs, forced on in the replays; `Enabled = false` in the shipped data]. A car contact on the other side than the
current lean restarts a lean timer; the lean grows from `MinLeanTime` to `MaxLeanTime` and decays at `LeanDecay`; the camera moves by
`LeanOffset * lean` in the car frame.

## 4. Item (b): free look and interest point

**Free look (0xaae330)** [obs]. State at `this+0x27c`: active byte, blend time (+4, 0x280), last stick (+8, +0xc), world-up quaternion
(0x28c..0x298), looking-back byte (0x29c). A stick longer than 0.67 outside the dead zone (`x > 0 && |y| < DisableAtLessThanLeftRightInput`)
activates it: the stick x is normalised, the direction angle is `acos(x)` (2 pi - that for y < 0), the target yaw is course angle + that + the
course-follow correction (0x2a0); a direction inside 157.5..202.5 degrees sets the back flag (immediate, no smoothing). `UseLastInput` keeps the
last big stick while the real one is small. The yaw (0x1b0) follows the target at `YawChangeFractionRate` (capped by
`YawChangeRateMaximum` when `UseMaximumRate`). The blend (smooth-step of the blend time over `InterpolationTime`, 1 while looking back) moves the
camera toward `subject + (0, PositionHeight, PositionDistance)` turned by the camera heading and the world-up quaternion, and blends the focal
point toward `FocalPointHeight / Distance`. The world-up quaternion (0x579a40 matrix to quaternion, 0x579f70 slerp, both ported with the
executable's operation order) follows the ground normal at `UpInterpolationRate`. While free look is on, the landing spring and the speed
spring are off and the FoV is `FreeLook/FieldOfView`. The quaternion rotation of the position is 0xa869d0.
The look-back button (0x274) just forces the stick to (-1, 0) before the same code.

**Interest point (0xaaea90)** [obs]. Turns the camera basis by a yaw about the subject's up axis and a pitch about the subject's right axis (axes
from the *subject*, not the camera): each angle is the angle to the point in the camera frame, shrunk toward 0 by the weight
(`(cos - 1) * w + 1`) and limited by `Max Rotation Yaw / Pitch Change`. The orbit limits of the group are read only by a debug draw
(0x7d8120 is a bare `ret`). Skipped when the weight is 0 (the rotation is the identity then).

## 5. Item (c): the camera collision is a box cast through Havok, and the port hides it behind `CameraWorld`

`0xa87b90` runs every frame at the end of the update; the data `CameraCollision/Enabled` and `SphereRadius` are **not read** by it [obs]
(the oracle's `Enabled = false` only mattered because the whole function was hooked out). It casts a box (the camera near-plane volume:
half extents `(B2, A2, 0.025)` with `A = tan(fov/2) * near`, `B = A * 16/9`, scaled by speed: 0xaaafd0, state 0x3dc..0x3fc) through Havok
(`0x6305f0`; the constant 0x16 pushed with every cast is probably the collision layer [inf]), all by `0xaab140`:

1. gate: `air_time <= 0.1` and 2 s on the ground (`0x1a4`), or free look active;
2. cast 1 from `q0 = ref + D * A2` to `q1 = ref + D * proj` (`ref`, `D`: origin and up axis of the car's body box, `proj` = camera offset along `D`);
3. cast 2 from `(hit1 ? q0 : q1)` toward the camera nose `pos + forward * near`; a hit pushes the camera (and the saved previous position) by
   `hit point - end`, each component limited to +-10, and sets `0x454`;
4. if no push and the free-look blend is 0: cast 3 from the camera nose back toward the position moved against the car's up axis.

`CameraWorld::cast_box(from, to, half_extents, orientation) -> Option<CastHit { fraction, normal }>` is the whole interface (plus an optional
`set_region(min, max)` broad-phase hint). The normal is not used by the camera (the projection branch of 0xaab140 is never taken). The car's
body box is the input `Inputs::chassis` (`Chassis { pos, rot, local_min, local_max }` = race table +0xe5c, +0xe6c/0xe7c/0xe8c, +0xf2c, +0xf3c).
**Intended mapping in `ss-sandbox`** (not implemented here): `cast_box` = a swept oriented-box (or the bounding sphere of its half extents) query of
`ss-physics` against the static world and the other cars, skipping the player's own body (layer 0x16 [inf] plus the self-exclusion filter of docs/19), returning the first contact fraction; `Chassis` from the player's `ss-vehicle` chassis box; call
`ChaseCamera::update_in_world(dt, &subject, &inputs, &mut world, &mut camera)` and set `camera.near` (Tripod near plane, 0x64) beforehand.
`update` / `update_with` use `NoWorld` (never hits) and give the same camera when nothing is hit.

## 6. Item (d): split screen, degenerate view vector, landing-spring gating

- degenerate view vector (|f.y| within 1e-6 of 1, or zero length) ends the update early with the position already written [obs];
- the landing spring (0xa88820) is skipped while free look or `flag_260` is on, state included [obs] (mistake 5);
- split screen: base distance and FoV x 0.9, speed shake x 1.2 (0x262 too), and the camera is pulled back along its forward axis until the car is
  6 m ahead [obs].

## 7. Not ported, and what is not known yet

| item | reason |
|---|---|
| `0xa88c40` (camera pushed by the bodies of other cars: race table scan, springs 0x1b8 / 0x1dc fed) | needs the 32-car race table (positions, orientations, box extents); the springs stay idle [inf]. `Collision/Bump` is *not* this. |
| `Subject` fields `+0xe38`, `+0xe58` (race-table values) | left at their defaults [?] |
| writer of `flag_260`, readers of stick values 0x26c / 0x270 and `nemesis_c[1]` | not found in the camera classes [?] |
| exact bit patterns of the pose | the camera output follows the original within 5.6e-5; the pose still uses f32 Rust where the executable uses x87 ops (docs/27 section 8) |

## 8. Measured results: the worst deviation per scenario, relative to max(1, |x|)

`state words` counts the words of the scenario's key range compared on every frame (real + perturbed); `camera` is position / basis / FoV.
Coverage overrides (flags or zero fields forced in both parameter sets, recorded as `edit` lines of the files): `*_roll` RollScale 0.5 and Smoothing
0.6 on the three contact groups; `bump_mix_over` SpringCriticality 1.6 / 2.5 / 0.7; `nem_collision_grow` grow time 0.3; `pp_roll` RollScale / Smoothing;
`lean` CarVsVarLean enabled; `interest_wide` 60 degree limits; `fl_last` UseLastInput; `fl_rate` UseMaximumRate; `fl_instant` InterpolationTime 0;
`vertical` BasicPosition / FocalPoint distances 0 and focal height 3.

| scenario | frames | camera, real | camera, perturbed | state words bit-exact |
|---|---|---|---|---|
| `coll_car` | 110 | 6.2e-06 | 5.9e-06 | 5720 / 5720 |
| `coll_env` | 110 | 4.8e-06 | 3.6e-06 | 5720 / 5720 |
| `coll_col` | 110 | 3.1e-06 | 4.6e-06 | 5720 / 5720 |
| `coll_mix` | 110 | 4.3e-06 | 3.9e-06 | 5720 / 5720 |
| `coll_car_roll` | 110 | 6.2e-06 | 4.6e-06 | 5720 / 5720 |
| `coll_env_roll` | 110 | 5.8e-06 | 3.4e-06 | 5720 / 5720 |
| `coll_col_roll` | 110 | 3.9e-06 | 6.3e-06 | 5720 / 5720 |
| `coll_mix_roll` | 110 | 3.6e-06 | 7.8e-06 | 5720 / 5720 |
| `coll_drift` | 110 | 6.3e-06 | 7.7e-06 | 5720 / 5720 |
| `bump_car` | 360 | 1.8e-05 | 1.7e-05 | 8640 / 8640 |
| `bump_env` | 330 | 1.5e-05 | 1.5e-05 | 7920 / 7920 |
| `bump_env_flag` | 330 | 1.5e-05 | 1.5e-05 | 7920 / 7920 |
| `bump_env_air` | 330 | 1.4e-05 | 1.5e-05 | 7920 / 7920 |
| `bump_mix` | 720 | 3.6e-05 | 5.6e-05 | 17280 / 17280 |
| `bump_mix_over` | 720 | 3.2e-05 | 5.6e-05 | 17280 / 17280 |
| `nem_shake` | 180 | 2.7e-06 | 7.5e-06 | 27360 / 27360 |
| `nem_collision` | 220 | 3.4e-06 | 2.1e-06 | 33440 / 33440 |
| `nem_collision_grow` | 220 | 3.4e-06 | 2.1e-06 | 33440 / 33440 |
| `nem_bump` | 300 | 1.3e-05 | 1.4e-05 | 45600 / 45600 |
| `pp_ramp` | 400 | 2.1e-05 | 2.5e-05 | 6400 / 6400 |
| `pp_roll` | 400 | 2.7e-05 | 2.1e-05 | 6400 / 6400 |
| `lean` | 220 | 1.1e-05 | 1.3e-05 | 3080 / 3080 |
| `interest` | 180 | 2.9e-05 | 1.2e-05 | 11880 / 11880 |
| `interest_wide` | 180 | 2.9e-05 | 1.2e-05 | 11880 / 11880 |
| `adjust` | 120 | 1.1e-05 | 6.0e-06 | 7920 / 7920 |
| `fl_stick` | 260 | 1.8e-05 | 1.4e-05 | 32240 / 32240 |
| `fl_last` | 260 | 1.1e-05 | 9.1e-06 | 32240 / 32240 |
| `fl_rate` | 260 | 1.5e-05 | 1.9e-05 | 32240 / 32240 |
| `fl_back` | 200 | 1.1e-05 | 1.0e-05 | 24800 / 24800 |
| `fl_back_stick` | 200 | 1.0e-05 | 8.4e-06 | 24800 / 24800 |
| `fl_instant` | 200 | 8.6e-06 | 8.0e-06 | 24800 / 24800 |
| `fl_air` | 220 | 1.0e-05 | 1.3e-05 | 27280 / 27280 |
| `split` | 100 | 4.5e-06 | 5.3e-06 | 6600 / 6600 |
| `vertical` | 40 | 1.2e-07 | 2.4e-07 | 2640 / 2640 |
| `cc_none` | 200 | 1.4e-06 | 4.1e-06 | 12400 / 12400 |
| `cc_hit` | 200 | 1.4e-06 | 4.1e-06 | 12400 / 12400 |
| `cc_third` | 200 | 1.5e-06 | 4.2e-06 | 12400 / 12400 |
| `cc_free` | 200 | 1.1e-05 | 1.0e-05 | 12400 / 12400 |
| `cc_speed` | 200 | 6.7e-06 | 2.4e-05 | 12400 / 12400 |

The cast end points of `cc_*` are compared with the original's (0xaab140 arguments, logged by the oracle) to 0.02 m: they are differences of
positions that carry the ~1e-5 pose error (see above), so a tighter bound would test the pose, not the cast.

## 9. Mistakes (eight, each found by the replay or by reading the code)

| # | title | cause | fix |
|---|---|---|---|
| 1 | Contact "impulse" is not `near_dist` | assumed the shake size came from the subject's magnitude field | read 0xaac9c0: size = `|near_pos - velocity|`, `near_dist` only gates; the filler keeps the largest speed change of the contact list |
| 2 | Kind bits used as a float | `movss xmm0,[esp+0xac]` reads the argument slot of `kind`, which the compiler had reused as a local set to 0.0 inside the event block | value is 0.0 (found by the replay: the amount of Environment events was non-zero in Rust only) |
| 3 | Unseeded noise rounded once | `noise::plain` computed the blend in f64 and rounded at the end; the executable rounds every x87 operation to binary32 | rewrote 0x57a140 / 0x57a290 operation by operation; state words went from 1-ulp differences to bit-exact (the speed-shake output also moves by a few ulp) |
| 4 | Reset re-applied the camera inputs | the activation update ran with the inputs of the first frame, but 0xa87040 resets 0x390 to 999 and the activation does not read the director values | `reset` applies the idle `Inputs`; inputs are applied only by `update_with` |
| 5 | Landing spring ran during free look | the idle port had no free look, so `0xa88820` looked unconditional | gated by `0x27c` / `0x260` (a8a927), state included; found by `fl_air` (camera y 0.47 off) |
| 6 | Oracle hit struct shifted by 4 | the out pointer of the Havok cast is `esp+0x84` computed after a push: the structure starts at `esp+0x80` | fraction at +0x2c, flag at +0x30, normal at +0x20 of the argument |
| 7 | Key-range header with low > high compared 0 words and passed | the first `nem_*` file listed two ranges | one contiguous range per scenario; the test now asserts that words were compared |
| 8 | Another agent's `snapshot.sh` (no path) committed my files half written | shared working tree | committed my paths early and often; the intermediate commit 615f0e6 contains work in progress of this port |

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Can the event-driven chase camera be replayed against the original? | yes: 39 scenarios x 2 parameter sets, 17,880 frames, state words bit-identical on every frame | [obs] |
| How close is the camera output? | within 5.6e-5 in the worst scenario (`bump_mix`, perturbed set) | [obs] |
| What size is a contact shake? | `|near_pos - velocity|`; `near_dist > 1` only gates the event | [obs, replayed] |
| Does `Collision/Bump` feed the springs at `0x1b8` / `0x1dc`? | no: those come from `0xa88c40` (other cars); `Collision/Bump` drives a separate spring at `this+0x2a8` | [obs] |
| Is any shake data dead? | `Shake/Collisions_Nemesis_Truck` is read by no update code; the Collidable kind is never produced by a vehicle | [obs] |
| What does the camera collision need? | one function, `CameraWorld::cast_box`; the mapping onto `ss-physics` is intended, not implemented | [inf] |

**What is not known yet.** The camera push by the bodies of other cars (`0xa88c40`, which needs the 32-car race table), the race-table values `+0xe38` / `+0xe58`, the writer of `flag_260`, the readers of the stick values `0x26c` / `0x270` and of `nemesis_c[1]`, and the exact bit patterns of the pose (the port uses f32 where the executable uses x87 operations) (section 7).
