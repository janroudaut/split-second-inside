# 36 — The driving crate `ss-driving`

Task P4b (phase 2). Code in `ss/ss-driving/`, check `specs/checks/check_driving_crate.py`. Marks: **[obs]** measured by the check or a test, **[inf]** inferred, **[?]** open. The crate puts a car of `ss-vehicle` on the rigid-body world of `ss-physics`, over the collision of a level read with `hkx` and `ss-level`.

## 1. Result in one sentence

**[obs]** A Musclecar_12 spawned from its `.params` file drops onto a plane and rests on four spring-loaded wheel rays, drives and steers under input, and, on the real collision of 10 of the 11 levels (world mesh, track mesh, props), stays on the road at its start slot; **[inf]** the forces that make it do so (spring, drive, grip) come from a placeholder, because the original's wheel handlers (13 KB, chapter 6b section 6.2) are not transcribed. The pieces around the placeholder (geometry, filtering, body creation, rays, command semantics, steering state, aero, rest) are the original's.

## 2. What is original and what is a stand-in

| Part | Source | Mark |
|---|---|---|
| Collision geometry of `.hkColl` | `HavokMaterialExport` records (section 3) | **[obs]** |
| Per-triangle layer, wheel rays seeing only layer 9, chassis seeing 27 and not 28 | `ss-physics` layer table + layer-9 rule, measured on the data | **[obs]** |
| Chassis mass, COM, damping, diagonal inertia | `0x8cfa70`, section 4 | **[obs]** |
| Chassis collision box | inertia dimensions, bottom on the origin plane | **[?]** |
| Wheel ray length 50.0 | literal `0xc35238` | **[obs]** |
| Ray start point | the hard point (chapter 6b section 7 says `origin + dir * len`; `len` is not resolved) | **[?]** |
| Reject-self listener, phantom on layer 8 | `RejectBody` over `Phantoms` | **[obs]** mechanism, **[?]** phantom box |
| Non-vertical hit rejection (cos limit 0.35) | `0x8c5c60`; measured against the car's up axis | **[obs]** value, **[?]** reference axis |
| Undo-gravity action: the car feels 9.81 under the world's 16 | `set_undo_gravity(body, 9.81)` | **[obs]** (docs/review/05 4.2) |
| Aero force, lateral gravity, roll-rate clamp, steering (`SteeringState::update`), rest freeze | `ss-vehicle`, called with the original's arguments | **[obs]** formulas, **[inf]** some inputs (section 6) |
| Suspension spring, drive force, lateral grip, coasting hold | `wheels::StandIn` | **[inf]**, not the original |
| Collision response `0x8d2720`, brake, handbrake, drift, weight transfer feed, body roll | not wired | TODO |

## 3. Geometry of a `.hkColl`

**[obs]** The `hkpExtendedMeshShape` of a collision packfile carries its subparts (`numTriangleShapes`, `numVertices`, `triangleOffset`) but `vertexBase` and `indexBase` are **null** in all 27 non-empty files (the 28th, a track file, has no mesh). The triangles are in `HavokMaterialExport` records, one per subpart: `SubpartIndex`, `Indices` (i32, three per triangle), `Vertices` (vector4, w unused), `MeshMaterial` (`cHavokMeshMaterial`: `filterInfo`, `type`) and the owning `rigidBody` (`environment_collision`, friction 0.5, restitution 0.4, motion fixed, identity transform, `collisionFilterInfo` 0). Totals over the 11 levels, world file plus subtracks A to D: 27 files, 211 subparts, **748,357 triangles**, **405,011 vertices**; every subpart's list lengths equal its declared counts, `triangleOffset` is the running triangle count, no subpart sets `flipAlternateTriangles`. `ss-level::collision::world_mesh` only counted them; the conversion is `mesh::parse`.

**[obs]** Per-triangle filter info (the subpart's material): **9** on 514,707 triangles, **27** (`DRIVE_TIME_MATERIAL`) on 51,487, **28** (`CRASH_TIME_MATERIAL`) on 182,163. With the shipped table the CARWHEELS row (layer 8) meets layers 0, 9, 19 only, so the wheel rays see the layer-9 triangles and nothing else; the chassis skin (layer 3) meets 27 and not 28, the crashing skin (26) meets 28. This is the layer-9 rule of docs/review/05 5.3 in the data: **[inf]** each level is split into surfaces for rays, for a driving car and for a crashed car, and a body whose own info is exactly 9 reads the triangle's. **[inf]** The loader gives the mesh body the info 9 (the file stores 0); the loader `0x53d910` was not read for it.

Props (`.hkRBs`): 731 rigid bodies over the 19 files, 714 dynamic. `props::parse_bodies` converts `hkpConvexVerticesShape` (the four-lane `rotatedVertices`, first `numVertices` points; the convex radius, 0.2 on a sample, is not applied), `hkpBoxShape` and `hkpCylinderShape`: **712 of 731** convert. Skipped: 16 `hkpMoppBvTreeShape` (the fixed body of a subtrack; its mesh goes through `mesh::parse`) and 3 `hkpConvexTranslateShape`. Dynamic props use layer 2 (`COLLIDABLE_RIGIDBODIES`) **[inf]**, with the mass from the file's inverse mass. The `.hkPPs` bodies (animated systems, trigger phantoms, areas of effect) are not built: they need the powerplay timeline, which belongs to the game crate.

## 4. The chassis body, from `0x8cfa70`

**[obs]** The creation function (the cinfo is built on the stack, `0x631310` creates the body, `0x631080` sets the inertia) reads from the `Chassis` block: mass `+0x00`, COM `+0x10..+0x18`, linear damping `+0x30`, angular damping `+0x34`, and `ChassisLengthForInertia` `+0x20`, `ChassisWidthForInertia` `+0x24`, `ChassisHeightForInertia` `+0x28`, `InertiaScale` `+0x2c`. The inertia is a **diagonal box tensor**:

```text
k  = InertiaScale * mass * 0.0833333358            (constant 0xc373ec)
Ix = k * (L^2 + H^2)     about the lateral axis
Iy = k * (W^2 + L^2)     about the up axis
Iz = k * (W^2 + H^2)     about the forward axis
```

and the cinfo gets motion type 4 (`MOTION_BOX_INERTIA`), two words 1.0 stored where the cinfo has friction and restitution (**[inf]** field names: the layout is Havok 5.5's `hkpRigidBodyCinfo`), quality 5 (`[body+0x2a]`). Musclecar_12: mass 1600, COM (0, 0.2, 0.2), L 4.748, W 1.693, H 1.863, scale 1. The chassis collision **shape** is passed in by the caller and was not traced **[?]**; the crate uses a box of the inertia dimensions with its bottom on the origin plane, layer 3 (`CAR_VS_ENV_SKIN`; the layer of a driven chassis is not read, docs/19 section C).

**Origin and centre of mass.** `ss-physics` has one position per body. The crate keeps it at the **centre of mass**, so `apply_impulse` and `velocity_at` use the right lever arm, and derives the original's origin (`+0x110`) as `com - R * Chassis/COM` (`BodyAdapter`, `Car::origin`). Columns: x lateral, y up, z forward (`rotation_columns`). The collision box is a compound child offset by `-COM`.

## 5. The substep and the command semantics

```mermaid
flowchart LR
  S["World::step<br/>gravity 16, undo-gravity +6.19 m"] --> R["Car::cast_rays<br/>phantom (layer 8) + RejectBody<br/>4 rays, 50 m"]
  R --> U["Car::update<br/>steering, aero, lateral gravity,<br/>WheelForceModel, roll clamp, rest"]
  U --> C["Command list<br/>replayed on BodyAdapter"]
  C --> S
```

**[obs]** Order as in chapter 6b section 10: Havok step, wheel rays, car update. `Command::apply` replays the update's outputs on `BodyAdapter`, with the motion-slot semantics, **not** with `World::apply_force` (which accumulates for the next step): `Force` is `v += F * dt / m` at once, `PointForce` is a point impulse about the centre of mass, `Torque` is `w += I^-1 * T * dt`; a test compares the adapter with `SimpleMotion`.

**Rays.** For each wheel the ray goes from the hard point (rotated into the world from the origin) along the car's down axis, 50 long. A phantom (filter info 8) covers the union of the segments and the chassis; `RejectBody(chassis)` refuses the chassis collidable when it enters; the rays then run `cast_ray_among` over the phantom's overlaps. Hits whose normal is below 0.35 of the car's up axis are dropped. **[inf]** The listener is redundant for a layer-3 chassis (layer 8 never meets 3); it matters if the chassis sits on 9 or 19.

## 6. The scenarios

All headless, 1/60 s steps, Musclecar_12 (rear-wheel drive) read from `vehicles/handling/configs/musclecar_12.params` of `resident.ark`.

| Scenario | Result | Mark |
|---|---|---|
| Drop from 0.4 m over a flat slab (layer 9) | rests after 170 steps with the four wheels in contact, upright (up.y > 0.995), speed < 0.05; compression 9.5 % (front) and 7.4 % (rear) of the spring stroke, origin 124 mm above the ground | rest and range **[obs]**; ride height **[inf]** (stand-in spring) |
| Full throttle, 5 s | speed grows, never above `curve max * scale * 5 s` (+5 %), straight line (|x| < 0.5 m); with the literal unit `StandIn::accel_scale = 1` the car gains **0.39 mph** in 5 s, with scale 60 it reaches 23.3 mph (peak 5.4 mph/s) | bound **[obs]** on the stand-in; unit **[?]** |
| Steering +1 / -1 after 4 s of throttle | wheel angle follows `SteeringState::update`; the heading changes by **+47.3 / -47.3 degrees** in 3 s | symmetry **[obs]**; sign convention (+ turns towards the +x axis, x = up x forward) **[?]** |
| Origin / centre of mass, point force, command semantics, rewind frame, ray rejection | unit tests | **[obs]** |
| Start slot 1 of each level, real collision cropped to 150 m, 4 s | the wheels find ground under the slot and the car stays within 1.5 m above it on **10 of 11 levels**; on 5 of them the authored slot is 0.49 to 0.51 m above the layer-9 ground (docks 494 mm, airport 496, downtown 504, nem_storm 509, powerplant 502), graveyard 448 mm | **[obs]** |

Levels that do not match: **nem_graveyard** has no triangle below its slot in any layer in the files read (world, subtrack a track, subtrack a props) **[?]**; **downtown** and **nem_downtown** end 734 and 287 mm above the sampled ground on two wheels (a slope, a kerb or a prop; not examined); **nem_downtown** and **nem_warehouse** have slots 6.5 m and 1.04 m above the ground; **nem_storm** ends 18 mm below the sampled point on three wheels.

**Start-grid frame.** **[obs]** The entity matrix has determinant -1 (a mirrored export frame). Row 0 is the driving direction on the 10 levels with a normal grid (cosine 0.96 to 1.0 against the grid's front direction; `end_sequence`, a cinematic, gives -0.47), row 1 is up; the crate builds a right-handed frame from row 0 and row 1 (`frame_from_forward_up`) and never converts the mirrored matrix itself.

## 7. The stand-in wheel model

`wheels::WheelForceModel` is the seam; `StandIn` is **not** the original and says so. Per wheel in reach (`distance < SpringLength + WheelRadius`): spring acceleration `SuspensionForceVsExtension(f)` on an equal quarter of the mass, with `f` the compressed fraction of the spring length, ramped over the first 10 % (the curve starts at 10 m/s^2 against a 9.81 equilibrium, so the car would otherwise sit on the top of the stroke and chatter), damping at half the critical value; drive acceleration `AccelerationVsSpeed(mph) * accel_scale` times the pedal and the axle power share; lateral grip that cancels half the sideways velocity per step up to `LatAdhesiveLimit * 9.81`; below 1 m/s with no pedal, the same on the longitudinal axis, because the aero drag (always along -forward in the original, even at rest) would walk a parked car backwards. Not used: `MinSuspensionLength`, `MaxSuspensionLength`, `Ride height adjustment`, `BodyHeightOffset`, `SuspensionRelaxVsSuspVelocity`, `MaxSuspensionVelocity`, brake, handbrake, reverse, traction control.

**Data gap.** The 71 files carry `Steering/TimeSteeringToSensitivity` and its `TimeMax` but not its scale row, so `VehicleSettings::load` yields an empty curve and the steering never moves. `CarSpec::from_params` sets the scale to 1.0 (the registered range is [0, 1]) **[inf]**; the constructor value of absent settings (chapter 6b question 4) would settle it.

## 8. Inputs that are guesses, collected

1. Ray start point (hard point versus `origin + dir * len`); phantom box.
2. Reference axis of the 0.35 cos limit (car up here).
3. Chassis collision shape and layer; mesh body filter info 9; prop layers.
4. `veh+0x538` / `veh+0x518` of the rest freeze, taken as the throttle and 0; ground state 1 when the four wheels carry the car.
5. Which hold-time field feeds `SteeringInput.time_sensitivity` and `.time_drag` (`pressed_time`, `same_sign_time` of a `SignedInputTimer`).
6. Unit of `Engine/AccelerationVsSpeed`: the registry label says mph per second, the 71 files give a scale of 0.06 to 0.22; one reading (mph per step, x60) gives plausible figures. The drive torque is being transcribed in `ss-vehicle` by another task; replace `StandIn`'s drive then.
7. Surface type (`WheelRay.surface_type`) is 0: the map from `cHavokMeshMaterial.type` (14, 22, ...) to the 12 `SurfaceMaterials` is open (chapter 6b question 5).

## 9. Not done

Collision response (`ss-vehicle::collision` is being written; `ContactState` has no writer: the chassis contact callback of docs/19 is not hooked to `ContactListener`), car-car contact, the rest of the 27 steps of `0x8c1450` (catch-up, drift, brake, weight transfer, body roll, high speed, low speed, in-air stabilisation), `.hkPPs` bodies, MOPP-less rays against moving props, multi-car stepping order, rewind restore (only the capture of a frame), the `Respot` boxes.

## 10. Check and tests

`specs/checks/check_driving_crate.py` (61 assertions): the geometry totals recomputed from `hkx-dump` against the Rust reader, the filter infos against the layer table, the chassis creation code and constants against the executable, the start-slot orientation, the Rust figures in range, the wasm32 build, no `unsafe`, no I/O. Rust: `cargo test --release -p ss-driving` (3 unit, 2 real-collision files, 1 level-start test of about 15 s, 9 scenarios); the tests that need the game folder skip cleanly without it.
