# 25 — Physics crate (`ss-physics`, task P4)

Rigid-body world replacing the Havok 5.5 subset the game uses (docs/12 "What the game uses", docs/review/05). Code in `ss/ss-physics`. Marks: **[obs]** measured on the executable or its data by a check, **[inf]** inferred, **[?]** open. Checks: `specs/checks/check_physics_crate.py` (crate against the exe), `specs/checks/check_physics_rest.py` (the measurements the crate reuses), tests in `ss/ss-physics/tests/` (`scenarios.rs`, `geometry.rs`, `rules.rs`).

## 1. Result in one paragraph

**[obs]** The crate is pure computation: `#![forbid(unsafe_code)]`, no dependency, no I/O, no thread, no clock, no hash iteration, `wasm32-unknown-unknown` builds. One call of `World::step()` is one 1/60 s substep, deterministic (two runs are bit-identical, tested). Every number the exe fixes is a named constant in `config.rs` and is compared by the check with the replay of `hkpWorldCinfo` (`0x634190` + `0x53a110`), the TOI tweak defaults and the shipped `.params` files. **[inf]** The solver formulation, the manifold generation and the continuous-collision algorithm are the crate's own: the exe only gives their parameters and the rules around them. Where the exe gives nothing, the crate says so (section 12) and leaves the field configurable.

## 2. What replaces what

| Havok / studio part (docs/12, docs/review/05) | Module | Basis |
|---|---|---|
| `hkpWorld` cinfo, gravity, tolerance, border | `config.rs`, `world.rs` | [obs] values, section 3 |
| shapes: sphere, box, capsule, convex vertices, cylinder, list/transform, MOPP + extended mesh | `shape.rs`, `poly.rs`, `bvh.rs` | [obs] shape list from data (docs/16), [inf] MOPP replaced by an AABB tree |
| broadphase (`hkp3AxisSweep`, `hkpBroadPhaseBorder`) | `broadphase.rs`, `World::border` | [obs] border built, [inf] sweep-and-prune (class has no RTTI) |
| narrow phase / agents (GSK, box-box, ...) | `narrow.rs`, `gjk.rs` | [inf] (agent table filled by the dispatcher, not traced) |
| contact manager, material mixing | `contact.rs` | [obs] mixing (section 6), [inf] manifold |
| `cCollisionFilter` (`hkpGroupFilter`), layer table, type matrix | `filter.rs`, `tables.rs` (generated) | [obs] |
| contact solver (`SOLVER_TYPE_8ITERS_HARD`) | `solver.rs` | [obs] 8 / 0.9 / 1.1, [inf] formulation (the exe's solver `0x651390` is not ported, section 14) |
| motion integration (`hkSweptTransformUtil`-style step, exe `0x655040`) | `motion_step.rs`, used by `World::integrate` | [obs] replayed bit for bit (section 14) |
| `hkpResponseModifier::setInvMassScalingForContact` (exe `0xb0a950`) | `ContactEvent::inv_mass_scale`, `Row::scale` | [obs] role, [inf] that inertia is scaled with the mass (section 14) |
| `cConeAndTwistConstraintData`, `cUniversalJointData` | `constraint.rs` | [obs] two types exist, [?] their layout |
| deactivation, islands | `World::deactivate` | [obs] reference distance 0.1, [?] periods |
| `cHavokToiResourceManager`, linear casts | `toi.rs`, `ccd.rs` | [obs] policy constants, [inf] algorithm |
| `hkpSimpleWorldRayCaster`, `hkpAabbPhantom`, `cRejectRaycastChassisListener` | `query.rs` | [obs] classes, [inf] semantics |
| `cCollisionCallbackManager` roles (filter, response, event, reaction) | `contact.rs` `ContactListener` | [obs] roles, docs/review/05 6.1 |
| `cUndoArtificialGravityAction` | `World::set_undo_gravity` | [obs] formula `(G - 9.81) * m` |
| vehicle kit, visual debugger, snapshot, Havok Animation | not built | [obs] never constructed / off (docs/12) |

```mermaid
flowchart TD
  F["forces: gravity, (G-9.81) m compensation, damping"] --> B["broadphase update<br/>3-axis sweep and prune, pair set"]
  B --> P["pair filter<br/>group rule + 32 x 32 layer table"]
  P --> N["narrow phase<br/>SAT clip / GJK + EPA / mesh BVH"]
  N --> K["sub-shape filter (layer-9 rule)"]
  K --> M["manifolds: warm start, listener added / removed"]
  M --> S["rows: joints, friction, normals<br/>8 sweeps, tau 0.9, damping 1.1"]
  S --> C["listener confirmed"]
  S --> T["continuous bodies: casts + TOI policy"]
  T --> I["integrate"]
  I --> R["border, deactivation, phantoms"]
```

## 3. Constants and their sources

| Constant | Value | Source | Tag |
|---|---|---|---|
| step | 1/60 s | docs/review/03, 05 section 4.3 (one worker steps the world with the substep dt) | [obs] |
| gravity | (0, -16, 0) | `artificialgravity.params` `Gravity = 16.0` (cinfo `y` = minus the tweak) | [obs] |
| vehicle compensation | up force `(16 - 9.81) m` | `cUndoArtificialGravityAction`, constant 9.81 at `0xc169fc` | [obs] |
| solver | tau 0.9, damping 1.1, 8 iterations | replay of jump-table entry 8 (`SOLVER_TYPE_8ITERS_HARD`) | [obs] |
| collision tolerance | 0.05 | cinfo replay | [obs] |
| world box | +-3500 | `0x634060(7000.0)` | [obs] |
| border behaviour | 1, read as "fix the entity" | cinfo replay; enum order unread | [obs] value, [?] meaning |
| deactivation reference distance | 0.1 | cinfo replay | [obs] |
| deactivation periods | **unset** | neither `0x634190` nor `0x53a110` writes them | [obs] absence, [?] value |
| `contactRestingVelocity` | HK_REAL_MAX (3.40282e38) | cinfo replay | [obs] value, [?] semantics |
| TOI: early-out, iterations, queue | 0.005, 20, 100 | cinfo replay | [obs] |
| TOI policy | history 4, dot 0.8, time +0.004, effort (0,1) above 18, (1,2) above 12, else (3,4), limits (2,1000,1000,1000) | tweak defaults `0xd18fd0..0xd19010`, `0x540a90` | [obs] |
| min island size | 8 | cinfo replay | [obs] (no effect without threads, section 11) |
| friction mixing | `sqrt(fA * fB)`, stored as an 8-bit index into a 256-entry table (`0xbf46d0`, first entry >= value) | `0x63bd90`, `0x665a10` | [obs] |
| restitution mixing | `sqrt(rA * rB) * 128` rounded to a byte, read back as `byte / 128` | `0x63bd90`, constants `0xbf1f2c` = 128.0, `0xbf1f28` = 1/128 | [obs] |
| body families | Heavy 50 kg mu 0.3 e 0.1, Medium 10 / 0.6 / 0.1, Light 2 / 0.12 / 0.1, Static mu 0.5 e 0.5, damping 0.05 / 0.1 | `rigidbodies.params` | [obs] |
| convex radius | 0.05 | the four dummy bodies (docs/review/05 7.3) | [obs] on boxes, [inf] general |

**Findings of this task.** (1) The Havok block is **x87 code**: 26,410 x87 instructions, 59 `fsqrt`, no SSE move, arithmetic or square root; its only control-word change is a truncating float-to-int conversion (`0x62936f`) [obs]. The main thread runs the x87 unit in 24-bit precision because the device is created without `D3DCREATE_FPU_PRESERVE` (flags `0x44`, `0x50e295`, docs/review/06b) [obs flags, ctx effect]; the thread that steps the world is the Havok worker (`0x674250`), whose control word is the thread default (53-bit on Windows unless inherited) [?], so single-precision rounding of the physics is not established. The crate uses f32 operations and only `+ - * / sqrt` on the step path (IEEE-exact, identical on native and wasm): results are close to the original but no bit-exact replay is promised [inf]. (2) `contactRestingVelocity` is HK_REAL_MAX in the cinfo: read literally, no contact would ever bounce, although the data sets restitution up to 1.2; the crate derives a resting threshold (twice the speed gravity adds in one step) unless the configuration overrides it [inf]. (3) The friction table is geometric (about 7 % per step above 0.07), so a mixed friction of 1.0 is stored as 1.067 [obs, table; inf that the solver reads the table value].

## 4. Shapes and the static mesh

`Shape` has sphere, capsule, box, cylinder (axis Y), convex hull, mesh and compound (list / convex-transform, sub-shape key = child index). Convex hulls are built from points by brute force over vertex triples (`Poly::hull`, <= ~100 vertices), giving faces and edges for SAT; boxes build the same structure. Cylinders are shrunk by the 0.05 convex radius and rounded back, so a resting contact keeps the GJK cores apart (the EPA path produced sideways normals and a rolling cylinder gained speed before this). Inertia: closed forms for sphere, box, cylinder and capsule; hull, mesh and compound use the box of their AABB [inf] (the exe computes inertia in the data export).

The mesh is a median-split AABB tree over triangles (`bvh.rs`), deterministic for equal inputs. **[?]** The MOPP bytecode (`hkpMoppBvTreeShape`, in the packfiles) is not decoded; the tree has the same query interface (box and ray over triangle indices). A mesh may carry a per-triangle filter info for the layer-9 rule (section 5). Triangles are two-sided for collision and rays; internal-edge (ghost) contacts are not suppressed (the cinfo values `snapCollisionToConvexEdgeThreshold` 0.524 and the concave one 0.698 are kept as constants, unused) [?].

## 5. Collision filter

**[obs]** `filter.rs` reproduces `hkpGroupFilter::isCollisionEnabled` (`0x606050`): layer in bits 0-4, sub-system id 5-9, "don't collide with" id 10-14, system group 16-31; different or zero groups read bit `layerB` of `table[layerA]`; equal non-zero groups ignore the table and refuse only when a sub-system id equals the other's don't-collide id. 32 system groups are pre-allocated (next free id 33). The layer-9 rule (`0x7da090`): a collidable whose info is **exactly** 9 and whose shape carries per-key info is judged by the sub-shape's info (`is_collision_enabled_keyed`, applied to every contact point of a mesh pair).

`tables.rs` is **generated** by `tools/physics/gen_tables.py` from the replay of `0x7da200` (the filter, 112 operations, seven flags at their static values), `analysis/collision-type-matrix.tsv` (replay of `0x7d9b20`) and the friction table; `gen_tables.py --check` and the crate check compare the file with a fresh replay. Tests: 153 colliding layer pairs, layer 0 meets all, layers 1/18/20 meet layer 0 only, the five flag pairs, the wheel-ray layer 8 meets only 0, 9, 19, and 27 of the 30 typed pairs of docs/19 are enabled. `ContactEvent::collision_type` is `COLLISION_TYPE[layerA][layerB]`.

## 6. Contacts, materials, manifolds

`contact.rs`: `mix_friction` and `mix_restitution` are the formulas of `0x63bd90` (section 3). A `Manifold` holds up to 4 points per body pair (the `contactPointGeneration` value 2 is read as "reject many" [?]); each point keeps its place on both bodies, so its separation is re-evaluated from the current poses before the solve, and its accumulated impulses warm-start the next step. `ContactListener` mirrors the four callbacks of `cCollisionCallbackInstance`: `contact_added` (filter + response: may set `reject`, `friction`, `restitution`), `contact_confirmed` (event, after the solve, with the normal impulse), `contact_removed` (reaction).

**Narrow phase** (`narrow.rs`): sphere-sphere analytic; box/hull against box/hull/triangle by SAT over face and edge axes with Sutherland-Hodgman clipping of the incident face (up to 4 points, edge-edge gives one point); every other convex pair (sphere, capsule, cylinder against anything) by GJK (+ EPA when the cores overlap) on the rounded cores, then up to four more GJK queries with the shape tilted by 0.01 rad about two axes perpendicular to the normal, which moves the closest point to the edges of a flat or straight feature (a lying capsule gets both ends in one frame; a sphere gets one point). Big boxes are first cut to the neighbourhood of the other shape (`clip_box`): GJK on a 2 km slab loses all precision. **[inf]** Havok's GSK keeps an `hkpGskManifold` across frames; a first version of the crate did the same and rolling capsules gained speed, so the patch is rebuilt each frame instead. EPA stops at 1024 faces (`EPA_MAX_FACES`): a degenerate hull-cylinder pair once multiplied them without end. Mesh pairs query the BVH with the other shape's box, test each triangle, drop duplicates (1 mm) and keep the 4 best points.

## 7. Solver

**[obs]** 8 iterations, tau 0.9, damping 1.1 (`SOLVER_TYPE_8ITERS_HARD`, `solverMicrosteps` 1). **[inf]** The rows are velocity constraints solved by accumulated impulses with warm start. Per row: `delta = damping * m_eff * (target - jv - gamma * acc)`, clamped on the accumulated impulse; damping 1.1 is an over-relaxation factor (the iteration converges to `jv = target` for any value below 2). Targets: a separated point may approach by `dist / dt` (speculative contact inside the 0.05 tolerance); a penetrating one is pushed out at `min(tau * depth / dt, 5)` (the cap is the crate's, [?]); a bounce sets the target to `e * approach` when the approach exceeds the resting velocity and the contact will be reached this step. Friction is applied at the manifold centre (two tangents and a twist about the normal, bound `mu` times the summed normal impulse, solved before the normals); a first version with friction at every point made columns of boxes rock indefinitely.

**Softness (measured).** Hard rows with 8 sweeps cannot hold a column of boxes: three boxes chattered at up to 0.33 m/s between steps 150 and 500 (a frictionless column stayed still, so the coupling of friction and normals was the cause; 128 sweeps were needed to settle a column of four). Regularising only the resting normal rows by the constraint-force-mixing factor `min((1 - tau) / tau, 0.5)` makes the shipped 8 iterations stable: boxes of 1 m, mass 1, mu 0.5:

| Stack | max speed (steps 150-500) | max sag |
|---|---|---|
| 2 | 1e-5 m/s | 2.2 mm |
| 3 | 2e-5 | 5.0 mm |
| 4 | 3e-4 | 8.8 mm |
| 6 | 3.7e-3 | 2.0 cm |
| 8 | 5.0e-3 | 3.5 cm |

**[inf]** That `tau` and `damping` are the soft-constraint parameters of Havok's solver is a reading, not a measurement; `SOLVER_TYPE_..._HARD` against `_SOFT` in the enum names suggests it. Bounce rows, friction rows and joint rows stay hard: softness on the bounce rows brought the rebound below the 3 % tolerance of the restitution test, and softness on friction made a box creep 10 cm in 4 s on a slope it should hold. **[?]** The real solver's convergence is unknown; trace comparison against the original (docs/12 "Strategy") is the only way to close it.

## 8. Constraints

`constraint.rs`: ball-and-socket (3 rows on the world axes, error fed back at `tau / dt`), universal joint (ball-and-socket + one row keeping the two body-fixed axes perpendicular), cone-and-twist (ball-and-socket + cone limit as an inequality on `dot(axisA, axisB) >= cos(angle)` + twist limits in sine form, valid within +-90 degrees). **[obs]** the exe has exactly these two custom `hkpConstraintData` types (12-slot vtables), built by `0xad82f0` and `0xad8920`, wrapped by the vehicle's dynamic-part joints. **[?]** Their parameter layouts are not decoded: the models are the textbook joints the names describe, and the cone-twist angles are in radians with the twist measured between two reference axes (`with_refs`). Tests: a rod pendulum keeps its pivot to 3 cm and falls 1 m (energy), the universal joint keeps its axes perpendicular to 0.03, the cone limit holds the swing within 0.03 of `cos(30 deg)`.

## 9. Activation and deactivation

**[obs]** `enableDeactivation` 1, `enableSimulationIslands` 1, reference distance 0.1, **periods unset**. The crate keeps deactivation switched on but with no periods (`DEACTIVATION_PERIODS = None`), so bodies never sleep until a configuration gives `(high, low)` seconds. With periods: a body is "still" while `|v| + |w| * radius` stays below the reference distance [?] (per second; the unit is a guess), an island (dynamic bodies linked by live contacts and joints) sleeps when all its bodies have been still for the high period, and wakes when touched by an active body, by an impulse, a velocity, a pose or a constraint change; waking spreads through contacts and joints. A body in contact with a moving keyframed body never sleeps. The low period is unused [?]. Island size 8 only groups work for threads and has no effect on results.

## 10. Continuous collision

Bodies flagged `continuous` whose step displacement exceeds `max(tolerance, half the smallest extent)` are swept along their velocity against the step-start poses of every other body the filter allows (rotation not swept): convex leaves (primitives, mesh triangles near the swept box, compound children) are advanced by conservative advancement on the GJK distance, 20 iterations, early-out 0.005. A hit passes `toi::decide` (**[obs]** rules of `0x540610`/`0x540a90`: at most 4 per body, reject a normal with dot > 0.8 with a stored one, reject when a stored time exceeds the new time by more than 0.004; effort (0,1)/(1,2)/(3,4) by the number of TOIs so far; limits (2,1000,1000,1000) attached to the `ToiEvent`). An accepted hit moves the body to the impact and applies an impulse along the normal (mixed restitution above the resting speed), then the rest of the step goes on. **[?]** The single-body rejection (`0x5407c0`, owner kind `0x12` only) is not modelled; the Havok TOI solver (jobs, `+0xb20`-byte resource manager) is replaced by this one-contact response. Test: a 150 m/s sphere tunnels a 20 cm slab discretely and stops on top when continuous; a 180 m/s box stops at a zero-thickness mesh wall.

## 11. Queries, phantoms, threads

`World::cast_ray(from, to, filter_info, reject)` returns the closest hit (body, fraction, normal, position, sub-shape key): analytic for sphere and box, polyhedron planes through GJK for hull / cylinder / capsule (conservative advancement on the point-to-shape distance), BVH + Moller-Trumbore for meshes, recursion for compounds; rays starting inside a convex shape do not hit it [?], mesh hits are two-sided. `cast_ray_among` restricts the set (the overlaps of a phantom). Phantoms are AABBs with filter info and a `PhantomListener`; `RejectBody` drops one collidable (the chassis the wheel rays belong to). Tests: analytic hits on every shape (hull against plane intersection), the wheel layer 8 sees the environment (9) and keyframed bodies (19) but not the chassis skin (3), and the phantom listener removes its own chassis. The wheel rays of the game are 50 m long [obs, docs/review/05 section 11].

**Threads.** The exe steps the world on one worker thread while the game thread waits (docs/review/05 section 4.3) and the pool size is 1 in every mode [obs]; the crate has no thread. A threading wrapper (islands as jobs) is a later step: iteration is already in ascending body id and `BTreeMap` pair order, so a parallel version only has to keep that order for the final accumulation.

## 12. Open questions

1. **[?]** Solver internals of Havok 5.5 (how tau and damping enter, Jacobian order, friction anchor): the code is located (`0x651390`, `0x6369a0`, section 14) but not ported; resolved only by replaying an island image or by trace comparison.
2. **[?]** Deactivation periods and the unit of the reference distance.
3. **[?]** `contactRestingVelocity` semantics (HK_REAL_MAX); the crate derives a threshold.
4. **[?]** Layout and parameters of `cConeAndTwistConstraintData` / `cUniversalJointData`.
5. **[?]** MOPP bytecode and the edge-snapping thresholds (0.524, 0.698).
6. **[?]** The 5.5 enum behind `broadPhaseBorderBehaviour` = 1 and `contactPointGeneration` = 2.
7. **[?]** Single-body TOI rejection (`0x5407c0`); rotation in the sweep; whether the game's own response callbacks change the bounce (the cinfo threshold suggests the game or the vehicle layer may handle bounce itself).
8. **[?]** Whether the 4-point `hkpGskManifold` of the original, rather than per-frame patches, changes any gameplay-visible behaviour.
9. Hull and compound inertia use the box of the AABB, and bodies are centred on their frame: centre-of-mass offsets are not modelled.

## 14. The exe's code paths on a car frame, and what was compared (task R3)

**The path [obs].** `hkpSimulation`'s vtable (`0xbf0b54`) holds the step: slot `0x10` `0x6367f0` ("TtSimulate": stores the step times into the world, calls the island simulation), `0x14` `0x636120`, `0x18` `0x635f30` (post-simulation callbacks), `0x30` `0x637ad0` (one island: **`0x655040` integrate**, `0x651390` which refreshes each body's AABB for the broad phase (a shape `getAabb` virtual call, margin from the velocity, clamps against the previous box), `0x6371f0`, then `0x643b20` per body (collidable update, `0x71a7b0`) and `0x6369a0`, a 12 KB-frame routine that calls `acos` (`0x758980`), the axis-angle quaternion `0x667af0` and the matrix builder: the continuous/swept part), `0x34` `0x6376b0` ("TtCollide": the narrow phase `0x71bd50` per island and the island post-collide callbacks). Between the island steps `0x66a500` interpolates a body's transform to a time `t` (the swept transform used by the continuous collision and by the display). The whole block is x87 code at 24-bit precision, so the interpreter `tools/vehicle/emu.py` runs it.

**Integration `0x655040` [obs, replayed].** Per body (the motion object is at body `+0xd0`): (1) both velocities are reset to zero when any of their six components is not below 1e6 or is NaN; (2) the previous position and the step start time are saved; (3) the linear velocity is cut to the quantised limit `table[body +0xbc]` (the 256-entry table `0xbf46d0` that also quantises friction) when its squared length exceeds the limit squared; (4) `pos += v dt`; (5) the rotation: `h = dt/2`, `a = h w`, `f = |a|^2 * 0.4053`; the angular speed is cut so that the half-angle stays under the limit `table[body +0xbd] * dt` and at most 0.9; `cos` is replaced by the cubic `1 - 0.8229 f - 0.1305 f^2 - 0.0444 f^3`, the increment quaternion is `(a, cos)` (no sine: the vector part is `a` itself, not `sin(|a|) a/|a|`) and `q' = normalise(dq * q)`; the swept-rotation words `+0xa0` hold `2a` and `pi sqrt(f)`; (6) the rotation matrix (`0x6674d0`) and the frame origin `pos - R com`. `ss-physics::motion_step::step` is this function, bit for bit on 300 vectors of the interpreter (`vehicle-golden-motionstep.tsv`), and `World::integrate` calls it (limit index 127 = 202.8 m/s and rad/s: the exe's construction info holds 200.0 at `+0xa4` and `+0xa8` (`0xba62c0`), quantised by `0x665a10` into the bytes the step reads; a body that needs another limit has no field yet). **Measured against the first-order integrator the crate used before** (`q += dt/2 w q`, renormalised): per 1/60 s step the vector part of the increment of a body spinning at 30 rad/s is 0.2425 instead of the exe's 0.2474 (exact `sin` 0.2474), at 100 rad/s 0.640 instead of 0.740 (14 % of a step's rotation lost): fixed. The linear part (`pos += v dt`) was already the same.

**What is not ported [obs, not compared].** The contact solver itself is **not located yet**: `0x651390` (about 1,200 decompiled lines) turned out to be the broad-phase AABB refresh, not the Jacobian build; the 8-iteration solver is reached from the island step through `0x6371f0` or `0x6369a0` (the latter is large and calls `acos`, so it is the swept/continuous side). Whatever it is, it needs a whole island image (schemas, constraint atoms, solver results) that the interpreter cannot be given cheaply, so `solver.rs` stays a **velocity-level sequential-impulse solver whose formulation is inferred** (section 7): its results are not bit-comparable with the exe's, and no measured discrepancy exists for it. What can be said: material mixing and the friction quantisation are the exe's formulas (section 6); the integration is now the exe's; the broad phase, the manifolds (4 points, merge distance 2 cm) and the TOI algorithm are replacements. The pile-of-bodies scenario in `tests/scenarios.rs` is numerically fragile: changing the order of one sum in the row set-up made a body fall through the floor once, which is why unscaled rows keep the original expression.

**Inverse-mass scales.** A listener may set `ContactEvent::inv_mass_scale`; the rows of that manifold multiply each body's inverse mass and inverse inertia by its factor in both the effective mass and the impulse application, so a factor of 0 makes the body immovable for that pair and 1.75 or 1/1.75 reproduce the vehicle layer's general rule. **[inf]** that Havok scales the inertia with the mass (the name says "inverse mass scaling"; the exe passes the same factor for both); the check is the behavioural test in `tests/rules.rs`.

## 13. Checks and tests

`specs/checks/check_physics_crate.py` (also runs `cargo test -p ss-physics` and the wasm check): tables against a fresh replay and their shape (153 pairs, 30 typed pairs, 17 types, 27 enabled, 256 increasing friction entries), every cinfo constant against the replay, the TOI constants against the tweak defaults, gravity and the four families against the `.params`, the material-mixing code of `0x63bd90` and the friction table of `0x665a10`, 59 `fsqrt` and no SSE root in the Havok block, source rules (forbid unsafe, no I/O / thread / clock / hash map, no trigonometry on the step path, no dependency), and the presence of the scenario tests. Tests: `scenarios.rs` (free fall against the semi-implicit Euler closed form, gravity compensation, sphere / rolling bodies / capsule at rest, restitution `e * approach`, friction slope sticks at 20 degrees and slides with `g (sin - mu cos)` at 35, stacks, keyframed carrier, deactivation, tunnelling, determinism, border), `geometry.rs` (GJK / EPA, SAT clipping, edge-edge, hull = box, BVH against brute force, mesh floor, compound keys, broadphase against brute force), `rules.rs` (filter, listener, TOI policy, rays, phantoms, joints).
