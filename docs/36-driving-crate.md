# 36 — The driving crate `ss-driving`: a car on four rays, driven by the original's 27-step update

**The question.** Havok's vehicle kit is linked but never built ([12](12-havok.md)), so the cars are driven by the studio's own update, which the port has transcribed from the executable (`ss-vehicle`, [19](19-vehicle-collisions.md)). **Does that update, placed on a rigid body of `ss-physics` ([25](25-physics-crate.md)) over the real collision of a level, behave like a car: does it settle on its springs, accelerate, steer, and sit correctly on the 19 authored start slots?** The constraint is that nothing in this chain may be a stand-in: each force has to come from a function of the executable, or be listed as a guess (section 9).

**[ctx]** A car simulated as one rigid body with a ray cast per wheel, the ray's hit feeding a spring, was a standard way to drive vehicles in game physics of this period. **[obs]** The executable follows it: four suspension rays per car, cast through a phantom on layer 8, with the spring impulse applied at the ray start (section 5). **[obs]** The same technique is what the unused kit's class `hkpVehicleRaycastWheelCollide` names, but the tuning data and the dynamics are the studio's ([12](12-havok.md) section 6).

> Provenance: written by Claude under human direction. Tags: **[obs]** measured by the check or a test, **[inf]** inferred, **[?]** open, **[ctx]** general historical knowledge never measured here (**[ctx?]** when uncertain). Tasks P4b, P3d and P3e (phase 2). Code in `ss/ss-driving/` and `ss/ss-vehicle/`, checks `specs/checks/check_driving_crate.py` and `specs/checks/check_vehicle_suspension.py`. The crate puts a car of `ss-vehicle` on the rigid-body world of `ss-physics`, over the collision of a level read with `hkx` and `ss-level`.

## 1. The car settles on four springs, accelerates and steers symmetrically on the real collision

**[obs]** A Musclecar_12 spawned from its `.params` and `.rdata` files is driven by `ss_vehicle::sim::VehicleSim` (the 27 steps of the original update `0x8c1450`, with its suspension unit `0x8bd9e0`, kinematic snapshot `0x8be590` and tyre, drive, engine, steering, drift and brake routines) on the rigid body of `ss-physics`, over the collision of a level read with `hkx` and `ss-level`: dropped on a plane it settles on its four springs (suspension lengths 412 / 412 / 371 / 371 mm, origin 33 mm above the layer-9 ground) and freezes after 3 s without input as the original does; with full throttle it gains 8.9 mph in the first second and 51 mph in five (peak 14 mph per second); steering +1 and -1 turn the car by equal and opposite angles; spawned at the authored start slot on the real collision (world mesh, track mesh, props) it rests on four wheels with the origin 32 to 36 mm above the ground at all 18 start slots that have ground under them (19 slots in 11 levels). Nothing in the forces is a stand-in any more (the placeholder spring, drive and grip of the first version are gone). What is not connected is listed in section 10.

## 2. What is original and what is a guess: only the chassis box, the phantom box and a few inputs

| Part | Source | Mark |
|---|---|---|
| Collision geometry of `.hkColl` | `HavokMaterialExport` records (section 3) | **[obs]** |
| Per-triangle layer, wheel rays seeing only layer 9, chassis seeing 27 and not 28 | `ss-physics` layer table + layer-9 rule, measured on the data | **[obs]** |
| Per-triangle material type, mapped to a surface slot (friction of the surface under a wheel) | `cHavokMeshMaterial.type` of the hit triangle, table `0xc1ad68` (section 5) | **[obs]** |
| Chassis mass, COM, damping, diagonal inertia | `0x8cfa70`, section 4 | **[obs]** |
| Chassis collision box | inertia dimensions, bottom 0.25 m above the origin plane | **[?]** |
| Wheel centres | `<car>.rdata` (`0x8da170`), constructor values for the cars without one (section 5) | **[obs]** |
| Suspension rays: start, direction, length `radius + spring length`, cast between the Havok step and the update from the previous update's starts, through a phantom | `0x8c5400`, `0x8c0a20`, `0x8c5c60` | **[obs]** |
| Spring impulse along the hit normal at the ray start; compression speed; graphical-penetration push | `0x8c5630`, `0x8bd9e0` | **[obs]** |
| Non-vertical hit rejection (normal.y below 0.35 and `|cos| < WheelRayCastDisallowCosAngle`) | `0x8c5c60`; the 0.35 is compared with the **world-up** component | **[obs]** |
| Reject-self listener, phantom on layer 8 | `RejectBody` over `Phantoms` | **[obs]** mechanism, **[?]** phantom box (the ray box of the previous update is used) |
| Undo-gravity action: the car feels 9.81 under the world's 16 | `set_undo_gravity(body, 9.81)` | **[obs]** (docs/review/05 4.2) |
| Aero, lateral gravity, roll-rate clamp, steering, drift, brake, weight transfer, body roll, engine, tyres, drive, low and high speed, in-air stabilisation, rest freeze, ground frame, clearance, hung-up timer, area effect, greased wall | `ss-vehicle`, steps 1..27 of `0x8c1450` | **[obs]** formulas (golden vectors), **[inf]** the inputs listed in section 9 |
| Collision response `0x8d2720` | ported; fed by the chassis callback `0x8c7570` (`ss-driving::chassis_feed`) and `0x8bf520` | **[obs]** callback, **[inf]** contact point and velocity |
| Mode state machine `0x8cd730` with its eight handlers, `0x8bf520`, dicking about `0x8bf170`, box push `0x8d1700`, draft feed `0x8d1510` | ported in `ss-vehicle`; the crash is driven end to end by the scenario of section 6; `0x8d1b10` and the application of car-car mass scales not ported (section 10) | **[obs]** (golden vectors) |

## 3. The collision triangles are not in the mesh shape: they sit in `HavokMaterialExport` records

**[obs]** The `hkpExtendedMeshShape` of a collision packfile carries its subparts (`numTriangleShapes`, `numVertices`, `triangleOffset`) but `vertexBase` and `indexBase` are **null** in all 27 non-empty files (the 28th, a track file, has no mesh). The triangles are in `HavokMaterialExport` records, one per subpart: `SubpartIndex`, `Indices` (i32, three per triangle), `Vertices` (vector4, w unused), `MeshMaterial` (`cHavokMeshMaterial`: `filterInfo`, `type`) and the owning `rigidBody` (`environment_collision`, friction 0.5, restitution 0.4, motion fixed, identity transform, `collisionFilterInfo` 0). Totals over the 11 levels, world file plus subtracks A to D: 27 files, 211 subparts, **748,357 triangles**, **405,011 vertices**; every subpart's list lengths equal its declared counts, `triangleOffset` is the running triangle count, no subpart sets `flipAlternateTriangles`. `ss-level::collision::world_mesh` only counted them; the conversion is `mesh::parse`.

**[obs]** Per-triangle filter info (the subpart's material): **9** on 514,707 triangles, **27** (`DRIVE_TIME_MATERIAL`) on 51,487, **28** (`CRASH_TIME_MATERIAL`) on 182,163. With the shipped table the CARWHEELS row (layer 8) meets layers 0, 9, 19 only, so the wheel rays see the layer-9 triangles and nothing else; the chassis skin (layer 3) meets 27 and not 28, the crashing skin (26) meets 28. This is the layer-9 rule of docs/review/05 5.3 in the data: **[inf]** each level is split into surfaces for rays, for a driving car and for a crashed car, and a body whose own info is exactly 9 reads the triangle's. **[inf]** The loader gives the mesh body the info 9 (the file stores 0); the loader `0x53d910` was not read for it.

Props (`.hkRBs`): 731 rigid bodies over the 19 files, 714 dynamic. `props::parse_bodies` converts `hkpConvexVerticesShape` (the four-lane `rotatedVertices`, first `numVertices` points; the convex radius, 0.2 on a sample, is not applied), `hkpBoxShape` and `hkpCylinderShape`: **712 of 731** convert. Skipped: 16 `hkpMoppBvTreeShape` (the fixed body of a subtrack; its mesh goes through `mesh::parse`) and 3 `hkpConvexTranslateShape`. Dynamic props use layer 2 (`COLLIDABLE_RIGIDBODIES`) **[inf]**, with the mass from the file's inverse mass. The `.hkPPs` bodies (animated systems, trigger phantoms, areas of effect) are not built: they need the powerplay timeline, which belongs to the game crate.

## 4. The chassis is a box-inertia body built by `0x8cfa70`

**[obs]** The creation function (the cinfo is built on the stack, `0x631310` creates the body, `0x631080` sets the inertia) reads from the `Chassis` block: mass `+0x00`, COM `+0x10..+0x18`, linear damping `+0x30`, angular damping `+0x34`, and `ChassisLengthForInertia` `+0x20`, `ChassisWidthForInertia` `+0x24`, `ChassisHeightForInertia` `+0x28`, `InertiaScale` `+0x2c`. The inertia is a **diagonal box tensor**:

```text
k  = InertiaScale * mass * 0.0833333358            (constant 0xc373ec)
Ix = k * (L^2 + H^2)     about the lateral axis
Iy = k * (W^2 + L^2)     about the up axis
Iz = k * (W^2 + H^2)     about the forward axis
```

and the cinfo gets motion type 4 (`MOTION_BOX_INERTIA`), two words 1.0 stored where the cinfo has friction and restitution (**[inf]** field names: the layout is Havok 5.5's `hkpRigidBodyCinfo`), quality 5 (`[body+0x2a]`). Musclecar_12: mass 1600, COM (0, 0.2, 0.2), L 4.748, W 1.693, H 1.863, scale 1. The chassis collision **shape** is passed in by the caller and was not traced **[?]**; the crate uses a box of the inertia dimensions with its bottom on the origin plane, layer 3 (`CAR_VS_ENV_SKIN`; the layer of a driven chassis is not read, docs/19 section C).

**Origin and centre of mass.** `ss-physics` has one position per body. The crate keeps it at the **centre of mass**, so `apply_impulse` and `velocity_at` use the right lever arm, and derives the original's origin (`+0x110`) as `com - R * Chassis/COM` (`BodyAdapter`, `Car::origin`). Columns: x lateral, y up, z forward (`rotation_columns`). The collision box is a compound child offset by `-COM`.

## 5. One substep: Havok step, wheel rays, car update

```mermaid
flowchart LR
  S["World::step<br/>gravity 16, undo-gravity +6.19 m"] --> R["Car::cast_suspension_rays<br/>from the starts and to the ends<br/>of the previous update<br/>(radius + spring long, phantom on layer 8)"]
  R --> L["Car::cast_clearance_rays<br/>50 m, wheels without a hit"]
  L --> U["VehicleSim::step<br/>27 steps of 0x8c1450:<br/>0x8bd9e0 recomputes starts and ends,<br/>turns the hits into contacts,<br/>applies the spring impulses"]
  U --> S
```

**[obs]** Order as in chapter 6b section 10: Havok step, wheel rays, car update. The update's outputs are applied to the body at once through `BodyAdapter` with the motion-slot semantics (`apply_force` is `v += F * dt / m`, `apply_point_impulse` is a point impulse about the centre of mass, `apply_torque` is `w += I^-1 * T * dt`), **not** with `World::apply_force` (which accumulates for the next step). `BodyAdapter` also implements `InertiaView` (`R D R^T`, one row per basis vector) for the effective-mass routine of the tyres and the grip sticks.

**Suspension rays [obs].** The ray of wheel `k` starts at the wheel centre of the rdata file, raised by the axle's spring length and lowered by `Ride height adjustment`, in the body frame (`0x8c4da0`), goes along the body's down axis and is `WheelRadius + SuspensionSpringLength` long (`0x8c5400`); chapter 6b first said 50 m from the hard point: 50 m is only the clearance job `0x8c0bf0` (wheels whose suspension ray found nothing, used for the air-time sum). The box of the four rays is the ray phantom's box; `0x8c0a20` casts the rays through the phantom **after** the Havok step but with the starts and ends the **previous** update computed, and the update recomputes them from the new pose before it reads the hits (the contact position is `new start + direction * distance`). A hit is kept when the collidable has a body, the normal's world-up component is at least 0.35 (tweak `RejectWheelRaycastWithNonVerticalSurfacesCosLimit`, answering the "reference axis" question of the first version: it is the world's up) and `|direction . normal|` is at least `WheelRayCastDisallowCosAngle`; the suspension length is `distance - radius` clamped to `[MinSuspensionLength, MaxSuspensionLength]`.

**Spring [obs].** `F = mass * ((spring_length - length) * (-1 / cos) * SuspensionForceVsExtension(1 - length / spring_length) - SuspensionRelaxVsSuspVelocity(|v|) * v)` with `v` the compression speed of the ground along the normal (clamped to `MaxSuspensionVelocity` in the airborne states 2 and 4); when `F > 0` the impulse `normal * F * dt` is applied at the ray **start** (the top of the spring), never a pull. The body is pushed up along its up axis by the largest compression past `Max...GraphicalSuspensionLengths` (at most 0.2 m, only when `veh+8` and the tweak `doSuspensionPenetrationCode` allow it; `veh+8` is the constructor argument and is off here **[?]**).

**Material and surface [obs].** The material type of the hit triangle (`cHavokMeshMaterial.type`, 1 to 25 on all 514,707 layer-9 triangles, the default 25 for a body without a table) indexes the first word of the 20-byte records at `0xc1ad68` (`0x7d7040`), giving a surface slot 0 to 11 whose name is the entry of the table `0xd3c258` that the `SurfaceMaterials` registrar walks: `HANDLING_TRACK, WETTRACK, CONCRETE, WETCONCRETE, DIRT, SAND, METAL, WET_METAL, COBBLES, WOOD, WATER, NOT_DRIVEABLE`. The file sections are **not** in alphabetical order of those slots (the first version of the `Params` helpers sorted them: fixed). The wheel handling modifier is the slot's `Friction` (0 for a wheel in the air); slot 11 (types 13 to 22 and 24: 94,463 of the 514,707 layer-9 triangles) makes the wheel gate `0x8d1890` fail, so no lateral gravity is applied there. Answers chapter 6b question 5.

**Wheel centres [obs].** The four wheel centres in the car frame are not in the `.params` file: `0x8c3590` reads `<car>.rdata` next to it (56 bytes: two header words 1 and 4, then 4 x 3 floats, front +x, front -x, rear +x, rear -x), `0x8da170` stores them in the suspension block with the axle's spring length added to y (`0x8e1cc0`), and the wheelbase and track (`veh+0x4f0`, `+0x4f4`) follow from them (`0x8c50d0`). The archives hold such a file for 39 of the 68 distinct car names (the 71 `.params` files repeat three header names); the 28 AI variants and `Default` have none; a car without one keeps the constructor values `0x8e1900` (x 0.86 / 0.92, z 1.32 / -1.31, y = 0.66 or 0.57 + 0.37). The first version said the companion file was absent from the archives (docs/19 A.3): it is not.

## 6. Headless scenarios check settling, acceleration, steering, a wall crash and the start slots

All headless, 1/60 s steps, Musclecar_12 (rear-wheel drive) read from `vehicles/handling/configs/musclecar_12.params` and `.rdata` of `resident.ark`.

| Scenario | Result | Mark |
|---|---|---|
| Drop 0.9 m over a flat slab (layer 9), 150 steps | the four wheels carry the car, upright, speed under the one step of gravity the spring cancels; suspension lengths 412 mm (front) and 371 mm (rear) inside [300, 500]; origin 33 mm above the ground; frozen by the rest rule after 3 more seconds | **[obs]** |
| The same for AIMusclecar_05 (no `.rdata`, constructor wheel centres) | four wheels, upright, origin -8 mm | **[obs]** |
| Full throttle, 5 s | 8.9, 20.4, 31.3, 41.6, 51.2 mph at the end of each second; peak 14.1 mph per second (under the 1.2 g tyre limit of 26) | **[obs]** formulas, the shape is the engine curve through the tyre model |
| Steering +1 / -1 after 4 s of throttle, 2 s | heading change -51.3 / +51.3 degrees at 56 mph (wheel angle 6.7 degrees); +1 turns towards -x | symmetry **[obs]** |
| Origin / centre of mass, point force, command semantics, rewind frame, ray rejection | unit tests | **[obs]** |
| Musclecar_12 settles 2 s, full throttle into a 300 m wide wall 80 m ahead (heading 29 degrees off the wall normal) | impact at step 483 at 62 mph; the callback records the continuous-collision contact; the classifier (generator at its static seed) picks state 3 (yaw and slide), spin 5.5 rad/s; the state stays 3 with the brakes on (ground state 5), 57 mph 6.7 s later; `Car::reset_mode` returns to `0x1d`, four wheels down. Observation: a drop from 0.9 m yaws the car about 28 degrees while it settles (explained in docs/41 section 5: drag along the forward axis plus the in-air yaw term on a vertical velocity, not a model bug) | **[obs]** callback, **[inf]** contact point and velocity |
| Car spawned at the authored position of slot 1 of every subtrack (19), real collision cropped to 150 m, 4 s | 18 slots: four wheels in contact, origin 32 to 36 mm above the layer-9 ground, upright; nem_downtown A falls 6.5 m and lands the same way | **[obs]** |

The authored slot is 0.46 to 0.54 m above the layer-9 ground on 12 of the 19 slots (docks A 494 mm, B 510, C 465, D 495; airport 496; downtown A 504, B 479, C 476; graveyard B 507; nem_storm 509; powerplant A 502, B 539), a drop of about 0.5 m onto a ride whose origin is 33 mm above the road (**[inf]** the original's start places the car just above its ride height). Other slots: graveyard A 448 mm, nem_graveyard B 201, nem_training 153, nem_warehouse 1,044, end_sequence 1,617, nem_downtown 6,500.

**nem_graveyard subtrack A** has no triangle below its slot in any layer in the world, track and rigid-body files read (the world floor is 1.73 m *above* the slot); subtrack B's slot is 0.2 m above the floor. **[?]** The A slot is probably served by geometry that belongs to the powerplay data (`.hkPPs`, not built); the test names this slot as the one exception.

**Start-grid frame.** **[obs]** The entity matrix has determinant -1 (a mirrored export frame). Row 0 is the driving direction on the 10 levels with a normal grid (cosine 0.96 to 1.0 against the grid's front direction; `end_sequence`, a cinematic, gives -0.47), row 1 is up; the crate builds a right-handed frame from row 0 and row 1 (`frame_from_forward_up`) and never converts the mirrored matrix itself.

## 7. The transcribed vehicle model replaced the stand-in forces

Section 7 of the first version described `wheels::StandIn` (an invented spring, drive and grip). It is removed: the forces come from the transcribed update. What `VehicleSim` needs from the world is the `CarBody` trait (view, commands, inverse inertia), the hits of the suspension rays (`RayHit`: fraction, normal, filter info of the body, material type, the hit body's motion), the long rays (`ClearanceRay`), and the driver's `Controls` (steering, gas, brake, handbrake byte). Settings that the files do not carry keep the values listed in section 9.

**Data gap.** The 71 files carry `Steering/TimeSteeringToSensitivity` and its `TimeMax` but not its scale row, so `VehicleSettings::load` yields an empty curve and the steering would never move. `CarSpec::from_params` sets the scale to 1.0 (the registered range is [0, 1]) **[inf]**; the constructor value of absent settings (chapter 6b question 4) would settle it.

## 8. A rotation defect in `ss-physics` rolled every yawed car over

**[obs]** `M3::tmul_v` computed `R v` instead of `R^T v`, which made every yawed car roll itself over. It was fixed in commit `bba542e` (`m[i]` instead of `col(i)`), the probe `physics_rotated_inertia_is_correct` and the "skip while the defect is present" guards are removed, and the yaw-dependent scenarios (steering, the 18 start slots) run unconditionally.

## 9. Inputs that are guesses, collected

1. Chassis collision shape and layer; mesh body filter info 9; prop layers; the ray phantom box is the box of the previous update's rays (the original's phantom box was not read beyond `0x8c5af0`).
2. `veh+0x8` (enables the penetration push): the constructor argument is `!bl` of the creation call `0x8c39a0`; which cars pass it is not known, the crate leaves the push off.
3. `veh+0x134`, `veh+0x14c`, `veh+0x150`, `veh+0x138`, `veh+0x124` and `veh+0x564` are not separate fields: they are the drift holder's `+0x04`, `+0x1c`, `+0x20`, `+0x08`, the engine holder's `+0x24` and the steering holder's `+0x14` (offsets of the holders at `veh+0x130`, `veh+0x100`, `veh+0x550`); the first version fed them as zeros, which produced a division by zero in the tyre friction ceiling (`veh+0x134` is the rear-wheel multiplier `a7`). **[obs]** from the holder layouts.
4. `veh+0x6a4` (grip scale) is 1.0: the mode-state dispatcher writes it only outside state `0x1d` **[inf]**.
5. The wheel centres' fourth lane (stack garbage in the original) is 0.
6. Body `+0x110` fourth lane (the origin's w) cannot be read through the trait and is passed as 0 to the position setters.
7. Which hold-time field feeds `SteeringInput.time_sensitivity` and `.time_drag` (`pressed_time`, `same_sign_time` of a `SignedInputTimer`).
8. The contact bytes `veh+0x30/0x31` and the collision response stay clear until the chassis contact callback is ported.

## 10. Not done (what is not connected yet)

The chassis callback, its response, filter and reaction are ported (`docs/review/06b` section 13.10) and wired to the `ss-physics` contact hooks; what changed in task R3 (`docs/review/06b` section 13.11): the car-car mass scales are applied (`ContactEvent::inv_mass_scale`, the pair's solver rows carry the factors), the debris call `0x8d2600` feeds the collision component (`CollisionState::debris_hit`), the proximity pass `0x8c3b30` is ported (`ss_vehicle::proximity::pass`, 120 manager images replayed; the race table of cars it needs is the AI session's), the filter's spark records are collected (`Car::take_sparks`; their consumer `0x8dbcf0` is not ported), the handling-box callbacks and the pure part of `0x8d1b10` are ported (`handling::CurrentBox`, `resample`; no trigger volumes are decoded, so the word `+0x24` stays -1). What stays open: impacts resolved by continuous collision are filtered only with `Car::filter_toi_impacts` (off: the one-box stand-in car makes the wall rule reject the nose point and the 62 mph wall scenario no longer crashes), the listener does not know the triangle material (25 is used), the race-wide table byte of `0x8bf170` (the first byte of the first trail entry of the vehicle's record in the effects manager, written by the trail code) is an input, and the integration is the exe's (`ss_physics::motion_step`) but the contact solver is not. The x87 transcendentals follow the stack (`ss_vehicle::x87`, section 4.1 of the chapter); the CRT `acos` is the binary64 routine of the SSE2 path. **A crash has no exit inside the machine:** the state returns to `0x1d` only through the reset `0x8c9270` (respawn) or the rewind restore, so `Car::reset_mode` is the scenario's "recovery"; while in a crash state the ground state is forced to 5 (neither drive nor brakes act). The `CrashParams` parser lives in `ss-driving::crash_params` (`CrashText::parse(..).config()`, equal word for word to the object the original's loader leaves); `ss-vehicle/tests/real_crash_state.rs` still carries its own copy. The generator `0xd48974` is owned by the caller (`Lcg::AT_START`).

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Is anything in the forces a stand-in? | no: the 27 steps of `0x8c1450` with `0x8bd9e0` drive the body | [obs] |
| Does a car settle correctly? | yes: suspension 412 / 412 / 371 / 371 mm, origin 33 mm above the layer-9 ground, frozen after 3 s | [obs] |
| Does it accelerate and steer plausibly? | 8.9 mph after 1 s, 51 mph after 5 s; steering +1 / -1 gives equal and opposite turns | [obs] formulas |
| Do the 19 start slots work? | 18 rest on four wheels at 32 to 36 mm; `nem_downtown` A falls 6.5 m and lands the same way; `nem_graveyard` A has no ground below its slot | [obs] |
| Where are the collision triangles? | `HavokMaterialExport` records: 748,357 triangles over 27 files | [obs] |
| What stays a guess? | the chassis shape and layer, the phantom box, eight inputs listed in section 9 | [?] |

**What is not known yet.** The chassis collision shape the original passes to `0x8cfa70`, the origin of the `veh+0x8` penetration-push argument, the consumer of the filter's spark records (`0x8dbcf0`), the unported contact solver of the original, the powerplay geometry that probably serves the `nem_graveyard` A slot, and the constructor value of the absent steering scale row (sections 6, 7, 9 and 10).

## 11. Check and tests

`specs/checks/check_driving_crate.py` (about 80 assertions): the geometry totals recomputed from `hkx-dump` against the Rust reader, the filter infos against the layer table, the material types of the layer-9 triangles against the executable's surface table, the chassis creation code and constants against the executable, the start-slot orientation, the Rust figures in range (settling, acceleration, steering, the 18 start slots, the car without `.rdata`), the wasm32 build, no `unsafe`, no I/O. `specs/checks/check_vehicle_crash_state.py` and `check_crash_state_registry.py`: the mode machine, its registry against `Generic.params`, the golden files; `check_vehicle_callback.py`: the chassis callback, response and filter. `specs/checks/check_vehicle_suspension.py`: the structure, literals and tables of the suspension unit, the snapshot, the clearance and the small hooks in the executable, the `.rdata` files in the archives, the golden vectors regenerated by the interpreter. Rust: `cargo test --release -p ss-driving` (3 unit, 2 real-collision files, 1 level-start test of about 18 s over 19 start slots, 10 scenarios, and `crash_scenario`: the wall crash and the slow touch) and `cargo test -p ss-vehicle` (the golden replays of `crashyawroll`, `crashroll`, `crashcorner2`, `crashmachine2`, `draftfeed`, `boxpush`, `callback`, `crashcorner`, `crashrng`, `crashramps`, `crashclassify`, `crashmachine`, `crashspin`, `crashstep`, `suspension`, `snapshot`, `clearance`, `hung_up`, `draft`, `area_effect`, `greased_wall` compare every output bit for bit with what the original bytes produce under `tools/vehicle/emu.py`); the tests that need the game folder skip cleanly without it.
