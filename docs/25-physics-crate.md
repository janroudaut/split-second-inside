# 25 — Physics crate (`ss-physics`, task P4): a world that takes the exe's numbers and has to supply its own algorithms

**The question.** The original runs Havok 5.5, a middleware whose source is not available here and whose solver, broadphase and manifold code have no names in the binary. The port may not link it. **What does a clean-room rigid-body world need to reproduce, and which of its parts can be taken from the executable rather than guessed?** The answer splits in three: the *numbers* the exe fixes (cinfo, solver preset, TOI policy, material tables, integrator) are read off and replayed; the *rules* of the studio layer ([13](13-in-house-physics-layer.md), [19](19-vehicle-collisions.md)) are ported as they are; the *algorithms* (manifolds, solver formulation, continuous collision) are the crate's own until the exe's are ported piece by piece, which sections 14 to 18 do.

**[ctx]** A 32-bit Visual C++ 2005 build compiles `float` arithmetic to the x87 unit by default, with SSE2 only on request. **[obs]** The step block replayed in section 14 is x87 code, which is why the replays run on an interpreter (`tools/vehicle/emu.py`) and why bit-for-bit agreement is a meaningful test: the port must follow the exe's operation order, not only its formulas. **[ctx]** Sequential-impulse solvers with a fixed iteration budget per frame were the normal shape of game physics of the period; **[obs]** here the budget is 8 iterations per 1/60 s step (section 3).

Rigid-body world replacing the Havok 5.5 subset the game uses (docs/12 "What the game uses", docs/review/05). Code in `ss/ss-physics`.

> Provenance: written by Claude under human direction. Tags: **[obs]** measured on the executable or its data by a check, **[inf]** inferred, **[?]** open, **[ctx]** general historical knowledge never measured here (**[ctx?]** when uncertain). Checks: `specs/checks/check_physics_crate.py` (crate against the exe), `specs/checks/check_physics_rest.py` (the measurements the crate reuses), tests in `ss/ss-physics/tests/` (`scenarios.rs`, `geometry.rs`, `rules.rs`).

## 1. The crate is deterministic and pure; the exe fixes its constants, not its algorithms

**[obs]** The crate is pure computation: `#![forbid(unsafe_code)]`, no dependency, no I/O, no thread, no clock, no hash iteration, `wasm32-unknown-unknown` builds. One call of `World::step()` is one 1/60 s substep, deterministic (two runs are bit-identical, tested). Every number the exe fixes is a named constant in `config.rs` and is compared by the check with the replay of `hkpWorldCinfo` (`0x634190` + `0x53a110`), the TOI tweak defaults and the shipped `.params` files. **[inf]** The solver formulation, the manifold generation and the continuous-collision algorithm are the crate's own: the exe only gives their parameters and the rules around them. Where the exe gives nothing, the crate says so (section 12) and leaves the field configurable.

## 2. Every Havok part the game uses has a module; the vehicle kit has none

| Havok / studio part (docs/12, docs/review/05) | Module | Basis |
|---|---|---|
| `hkpWorld` cinfo, gravity, tolerance, border | `config.rs`, `world.rs` | [obs] values, section 3 |
| shapes: sphere, box, capsule, convex vertices, cylinder, list/transform, MOPP + extended mesh | `shape.rs`, `poly.rs`, `bvh.rs` | [obs] shape list from data (docs/16), [inf] MOPP replaced by an AABB tree |
| broadphase (`hkp3AxisSweep`, `hkpBroadPhaseBorder`) | `broadphase.rs`, `World::border` | [obs] border built, [inf] sweep-and-prune (class has no RTTI) |
| narrow phase / agents (GSK, box-box, ...) | `narrow.rs`, `gjk.rs` | [inf] (agent table filled by the dispatcher, not traced) |
| contact manager, material mixing | `contact.rs` | [obs] mixing (section 6), [inf] manifold |
| `cCollisionFilter` (`hkpGroupFilter`), layer table, type matrix | `filter.rs`, `tables.rs` (generated) | [obs] |
| contact solver (`SOLVER_TYPE_8ITERS_HARD`) | `solver.rs` | [obs] 8 / 0.9 / 1.1, [inf] formulation (the exe's solver is `0x6bf460` inside `0x6544f0`, located in section 15, ported piece by piece in sections 16 to 18 and wired only behind `exe_solver`, off by default) |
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

## 3. The constants come from the executable, each with its source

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

## 7. The solver is the crate's own formulation with the exe's parameters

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

## 8. Two home-made joint types, modelled as the textbook joints their names describe

`constraint.rs`: ball-and-socket (3 rows on the world axes, error fed back at `tau / dt`), universal joint (ball-and-socket + one row keeping the two body-fixed axes perpendicular), cone-and-twist (ball-and-socket + cone limit as an inequality on `dot(axisA, axisB) >= cos(angle)` + twist limits in sine form, valid within +-90 degrees). **[obs]** the exe has exactly these two custom `hkpConstraintData` types (12-slot vtables), built by `0xad82f0` and `0xad8920`, wrapped by the vehicle's dynamic-part joints. **[?]** Their parameter layouts are not decoded: the models are the textbook joints the names describe, and the cone-twist angles are in radians with the twist measured between two reference axes (`with_refs`). Tests: a rod pendulum keeps its pivot to 3 cm and falls 1 m (energy), the universal joint keeps its axes perpendicular to 0.03, the cone limit holds the swing within 0.03 of `cos(30 deg)`.

## 9. Deactivation is on, but the exe leaves its periods unset

**[obs]** `enableDeactivation` 1, `enableSimulationIslands` 1, reference distance 0.1, **periods unset**. The crate keeps deactivation switched on but with no periods (`DEACTIVATION_PERIODS = None`), so bodies never sleep until a configuration gives `(high, low)` seconds. With periods: a body is "still" while `|v| + |w| * radius` stays below the reference distance [?] (per second; the unit is a guess), an island (dynamic bodies linked by live contacts and joints) sleeps when all its bodies have been still for the high period, and wakes when touched by an active body, by an impulse, a velocity, a pose or a constraint change; waking spreads through contacts and joints. A body in contact with a moving keyframed body never sleeps. The low period is unused [?]. Island size 8 only groups work for threads and has no effect on results.

## 10. Continuous collision keeps the exe's TOI policy with the crate's own algorithm

Bodies flagged `continuous` whose step displacement exceeds `max(tolerance, half the smallest extent)` are swept along their velocity against the step-start poses of every other body the filter allows (rotation not swept): convex leaves (primitives, mesh triangles near the swept box, compound children) are advanced by conservative advancement on the GJK distance, 20 iterations, early-out 0.005. A hit passes `toi::decide` (**[obs]** rules of `0x540610`/`0x540a90`: at most 4 per body, reject a normal with dot > 0.8 with a stored one, reject when a stored time exceeds the new time by more than 0.004; effort (0,1)/(1,2)/(3,4) by the number of TOIs so far; limits (2,1000,1000,1000) attached to the `ToiEvent`). An accepted hit moves the body to the impact and applies an impulse along the normal (mixed restitution above the resting speed), then the rest of the step goes on. **[obs]** `enableToiWeldRejection` is on in the world cinfo of the exe (docs/review/05 section 4.1). **[inf]** The crate's rule for it (`WorldConfig::toi_weld_rejection`, default on; `ccd::weld_rejected`): a cast whose witness point on a mesh triangle is a vertex or an edge that another triangle shares is dropped unless its normal lies in the cone of the face normals around that feature (one face: the face normal; two faces: between them; three or more distinct faces: kept), a free edge keeps its impact. A box sliding flush along a wall (the skin of a car with friction 0, docs/19 section 7) meets the next triangle's vertex at the early-out distance with a normal turned towards the direction of travel; the downtown trace of docs/44 section 5g has such a normal 78 degrees off its triangle and 24 degrees off the wall, closing at 15.8 m/s and applied with the restitution 0.63 of the bodies' materials. Test `ss-physics/tests/toi_weld.rs`. **[?]** The packfile carries a welding array (`hkpExtendedMeshShape.weldingInfo`: one 16-bit word per triangle, 153,902 on downtown; `weldingType` `WELDING_TYPE_CLOCKWISE`; the shape's `disableWelding` is true; the 5-bit codes 0, 15 and 30 fill 133,174 of the 153,902 words in the first edge slot and 138,032 in the third); its edge code is not decoded and the crate's rule does not read it. **[?]** The single-body rejection (`0x5407c0`, owner kind `0x12` only) is not modelled; the Havok TOI solver (jobs, `+0xb20`-byte resource manager) is replaced by this one-contact response. Test: a 150 m/s sphere tunnels a 20 cm slab discretely and stops on top when continuous; a 180 m/s box stops at a zero-thickness mesh wall.

## 11. Queries and phantoms are ported; the exe uses one worker thread, the crate none

`World::cast_ray(from, to, filter_info, reject)` returns the closest hit (body, fraction, normal, position, sub-shape key): analytic for sphere and box, polyhedron planes through GJK for hull / cylinder / capsule (conservative advancement on the point-to-shape distance), BVH + Moller-Trumbore for meshes, recursion for compounds; rays starting inside a convex shape do not hit it [?], mesh hits are two-sided. `cast_ray_among` restricts the set (the overlaps of a phantom). Phantoms are AABBs with filter info and a `PhantomListener`; `RejectBody` drops one collidable (the chassis the wheel rays belong to). Tests: analytic hits on every shape (hull against plane intersection), the wheel layer 8 sees the environment (9) and keyframed bodies (19) but not the chassis skin (3), and the phantom listener removes its own chassis. The wheel rays of the game are 50 m long [obs, docs/review/05 section 11].

**Threads.** The exe steps the world on one worker thread while the game thread waits (docs/review/05 section 4.3) and the pool size is 1 in every mode [obs]; the crate has no thread. A threading wrapper (islands as jobs) is a later step: iteration is already in ascending body id and `BTreeMap` pair order, so a parallel version only has to keep that order for the final accumulation.

## 12. Open questions (what was not known when sections 1 to 11 were written)

1. **[?]** Solver internals of Havok 5.5 (how tau and damping enter, Jacobian order, friction anchor): the code is located (`0x6544f0`, `0x6bf460`, `0x6dbee0`, section 15; `0x651390` is the AABB refresh) but not ported; resolved only by replaying an island image or by trace comparison.
2. **[?]** Deactivation periods and the unit of the reference distance.
3. **[?]** `contactRestingVelocity` semantics (HK_REAL_MAX); the crate derives a threshold.
4. **[?]** Layout and parameters of `cConeAndTwistConstraintData` / `cUniversalJointData`.
5. **[?]** MOPP bytecode and the edge-snapping thresholds (0.524, 0.698).
6. **[?]** The 5.5 enum behind `broadPhaseBorderBehaviour` = 1 and `contactPointGeneration` = 2.
7. **[?]** Single-body TOI rejection (`0x5407c0`); rotation in the sweep; whether the game's own response callbacks change the bounce (the cinfo threshold suggests the game or the vehicle layer may handle bounce itself). The impact of the continuous collision does not go through the listener of the port (docs/review/06b section 13.11 reads the exe as reporting it through the same added-callbacks **[inf]**): its reject, friction and restitution are ignored, and the sweep ignores the per-triangle filter info that the discrete phase honours; the switches that apply them (`specs/data/a40/splits.txt`) move the finishers of the Z37 probe by one or two cars either way, which the single runs do not separate from the chaos of the field **[?]**.
8. **[?]** Whether the 4-point `hkpGskManifold` of the original, rather than per-frame patches, changes any gameplay-visible behaviour.
9. Hull and compound inertia use the box of the AABB, and bodies are centred on their frame: centre-of-mass offsets are not modelled.

## 14. The exe's integrator is replayed bit for bit (task R3: the code paths on a car frame, and what was compared)

**The path [obs].** *Corrected by section 15: the live class is `hkpMultiThreadedSimulation` (vtable `0xbf1e5c`); the vtable below is the discrete one, which the game does not instantiate.* `hkpSimulation`'s vtable (`0xbf0b54`) holds the step: slot `0x10` `0x6367f0` ("TtSimulate": stores the step times into the world, calls the island simulation), `0x14` `0x636120`, `0x18` `0x635f30` (post-simulation callbacks), `0x30` `0x637ad0` (one island: **`0x655040` integrate**, `0x651390` which refreshes each body's AABB for the broad phase (a shape `getAabb` virtual call, margin from the velocity, clamps against the previous box), `0x6371f0`, then `0x643b20` per body (collidable update, `0x71a7b0`) and `0x6369a0`, a 12 KB-frame routine that calls `acos` (`0x758980`), the axis-angle quaternion `0x667af0` and the matrix builder: the continuous/swept part), `0x34` `0x6376b0` ("TtCollide": the narrow phase `0x71bd50` per island and the island post-collide callbacks). Between the island steps `0x66a500` interpolates a body's transform to a time `t` (the swept transform used by the continuous collision and by the display). The whole block is x87 code at 24-bit precision, so the interpreter `tools/vehicle/emu.py` runs it.

**Integration `0x655040` [obs, replayed].** Per body (the motion object is at body `+0xd0`): (1) both velocities are reset to zero when any of their six components is not below 1e6 or is NaN; (2) the previous position and the step start time are saved; (3) the linear velocity is cut to the quantised limit `table[body +0xbc]` (the 256-entry table `0xbf46d0` that also quantises friction) when its squared length exceeds the limit squared; (4) `pos += v dt`; (5) the rotation: `h = dt/2`, `a = h w`, `f = |a|^2 * 0.4053`; the angular speed is cut so that the half-angle stays under the limit `table[body +0xbd] * dt` and at most 0.9; `cos` is replaced by the cubic `1 - 0.8229 f - 0.1305 f^2 - 0.0444 f^3`, the increment quaternion is `(a, cos)` (no sine: the vector part is `a` itself, not `sin(|a|) a/|a|`) and `q' = normalise(dq * q)`; the swept-rotation words `+0xa0` hold `2a` and `pi sqrt(f)`; (6) the rotation matrix (`0x6674d0`) and the frame origin `pos - R com`. `ss-physics::motion_step::step` is this function, bit for bit on 300 vectors of the interpreter (`vehicle-golden-motionstep.tsv`), and `World::integrate` calls it (limit index 127 = 202.8 m/s and rad/s: the exe's construction info holds 200.0 at `+0xa4` and `+0xa8` (`0xba62c0`), quantised by `0x665a10` into the bytes the step reads; a body that needs another limit has no field yet). **Measured against the first-order integrator the crate used before** (`q += dt/2 w q`, renormalised): per 1/60 s step the vector part of the increment of a body spinning at 30 rad/s is 0.2425 instead of the exe's 0.2474 (exact `sin` 0.2474), at 100 rad/s 0.640 instead of 0.740 (14 % of a step's rotation lost): fixed. The linear part (`pos += v dt`) was already the same.

**What is not ported [obs, not compared].** *Section 15 (task X2) locates the solver (`0x6bf460`, called by `0x6544f0`); the text below is the state at the end of R3.* The contact solver itself was **not located**: `0x651390` (about 1,200 decompiled lines) turned out to be the broad-phase AABB refresh, not the Jacobian build; the 8-iteration solver is reached from the island step through `0x6371f0` or `0x6369a0` (the latter is large and calls `acos`, so it is the swept/continuous side). Whatever it is, it needs a whole island image (schemas, constraint atoms, solver results) that the interpreter cannot be given cheaply, so `solver.rs` stays a **velocity-level sequential-impulse solver whose formulation is inferred** (section 7): its results are not bit-comparable with the exe's, and no measured discrepancy exists for it. What can be said: material mixing and the friction quantisation are the exe's formulas (section 6); the integration is now the exe's; the broad phase, the manifolds (4 points, merge distance 2 cm) and the TOI algorithm are replacements. The pile-of-bodies scenario in `tests/scenarios.rs` is numerically fragile: changing the order of one sum in the row set-up made a body fall through the floor once, which is why unscaled rows keep the original expression.

**Inverse-mass scales.** A listener may set `ContactEvent::inv_mass_scale`; the rows of that manifold multiply each body's inverse mass and inverse inertia by its factor in both the effective mass and the impulse application, so a factor of 0 makes the body immovable for that pair and 1.75 or 1/1.75 reproduce the vehicle layer's general rule. **[obs]** since task X2 (section 15.6) that Havok scales the inertia with the mass: the processor of the mass-changer atom multiplies the inverse mass and, with the same factor, the 12-float inertia block; the behavioural test is in `tests/rules.rs`.

## 15. Where the step, the contact constraints and the solver are (task X2)

Check: `specs/checks/check_x2_havok_step.py`. **[obs]** is a vtable slot, call edge, jump table or instruction sequence asserted by the check; the exe has no symbols, so every Havok name below (`stepDeltaTime`, `hkSolve`, "Jacobian", ...) is **[inf]**, taken from the RTTI vtables and from the profiler strings the Havok timers carry (`TtSimulate`, `Ltsolver`, `StBuildJacobians`, ...). Argument roles are read from the decompiler and the call sites; they are tagged **[inf]** unless the check pins the instructions. This section replaces the "not located" statements of sections 7, 12.1 and 14.

### 15.1 Which simulation runs

**[obs]** The world constructor dispatches the cinfo simulation type (`cinfo +0xbd`; a BSS byte `0xd78ef4` can force 3) to three constructors: 1 -> `0x635d40` (vtable `0xbf0b54`, `hkpSimulation`, the one section 14 followed), 2 -> `0x70ff30` (continuous), **3 -> `0x638a50`** (vtable `0xbf1e5c`, `hkpMultiThreadedSimulation`). The shipped cinfo says 3 (section 3), so the multithreaded class is the live one. Its vtable keeps the discrete `integrate` (slot 4 `0x6367f0`) and `collide` (slot 5 `0x636120`) but **its step, slot 3 `0x639510`, does not call them**: it calls `0x638760` (start of the step, builds the first job), `0x638340` (runs the jobs through the switch `0x638080`) and `0x638fd0` (finish), in that order. Slot 12 `0x711e20` (the continuous island integration) replaces the discrete `0x637ad0`, which is reachable only through `0xbf0b54`.

The worker thread count is 1 (docs/review/05 section 4.3), so the jobs run one after the other on the Havok worker; the job structure is nevertheless the one of a multithreaded step.

### 15.2 One step, in the order of the code

| # | Stage | Address (arguments) | Tag |
|---|---|---|---|
| 1 | game thread wakes the worker, waits | `0x53a390` -> semaphore `0x673e80` / `0x673ee0`, worker `0x674250` | [obs] (docs/review/05) |
| 2 | step entry | slot 3 `0x639510(sim, dt)`: critical section, counter at `sim +0xec`, then the three calls below | [obs] order |
| 3 | start of the step | `0x638760(sim, dt)`: step times `{t0 = sim+0x18, t1 = t0 + dt, dt, 1/dt}` into the world (`+0x190..0x19c`) and into `[world+0x6c] +0x50..0x5c`; maintenance hook `[[world+0x4c] +0x14](world, &step)`; `0x63ffc0(world)`; the derived solver values of 15.4; actions `0x636020` when `world +0xa0` is set; first job (type 0) queued with the island count | [inf] |
| 4 | job loop | `0x638340` -> `0x638080(queue)`: `movzx eax, word [job]; cmp eax, 0xf; jmp [eax*4 + 0x6382b8]`, 16 entries | [obs] |
| 5 | job 0, one per island | `0x65a9d0`: island actions (when `world +0xa0` is clear); then the routing of 15.3 | [obs] edges |
| 6 | island solved and integrated | `0x655670` (no constraints) or `0x6544f0` (15.3), each followed by `0x651390` (AABB refresh, section 14) | [obs] |
| 7 | collide, same island | `0x65a9d0` ends with `mov word [ebx], 0xc` (job 12 = broad phase `0x6585f0`, "TtBroadphase"), which ends with `mov word [ebx], 0xd` (job 13 = narrow phase `0x657d50`, "TtNarrowPhase"); job 14 `0x657ba0` is "StPostCollide"; job 15 is another entry of `0x657d50` | [obs] |
| 8 | finish | `0x638fd0`: sorts the islands, "LtInterIsland" (duplicates, sort, add agents `0x71b7f0` / `0x643920`, remove agents `0x643c60`), the world time `sim +0x18 += dt`, "TtPostCollideCB" `0x63e290` | [inf] |
| 9 | continuous side | slot 16 `0x712310` ("StSolveToi") -> `0x7112a0` -> `0x654050` / `0x654140`, which call the same contact kernel and `0x656de0` for one time of impact | [obs] edges |

Job handlers read from the table (index -> function): 0 `0x65a9d0`, 1 `0x6599c0`, 3 `0x659850`, 4 `0x659690`, 5 `0x658f00`, 6 `0x6593d0` ("StSolverExport", calls the solver), 7 `0x6590a0`, 8 `0x659150`, 9 `0x659260`, 10 `0x659320`, 11 `0x658fc0` (calls `0x656de0`), 12 `0x6585f0`, 13 and 15 `0x657d50`, 14 `0x657ba0`; 2 is the default (nothing) **[obs]**. Jobs 1 (`0x6568f0`), 3 (`0x65bbd0`), 4 (`0x6dbee0`, `0x65e760`, `0x6d41b0`), 6 (`0x6bf460`) and 11 (`0x656de0`) call the pieces of `0x6544f0` (accumulators, new contact points, Jacobian chunks, solver, integration) **[obs]** edges, so they are the same island solve split into tasks; with one worker they are used only by large islands **[inf]**. The roles of jobs 5 and 7 to 10 are **[?]**.

**Order against `ss-physics` [obs/inf].** The exe solves an island with the contact manifolds that the *previous* step's collide stage produced (the collide jobs of step 7 run after the integration of step 6), whereas `World::step` collides first and solves afterwards. The two orders are the same cycle shifted, so the trajectories agree in principle; what differs is the instant at which the contact listener and the position of the bodies are seen (docs/36: the chassis callback fires in the collide stage, after the integration).

### 15.3 The island solve `0x6544f0`

`0x6362f0` (the discrete driver) and the setup job `0x65a9d0` route an island: with `[island +0xc] == 0` (no constraint) to `0x655670` (15.5); otherwise to `0x6544f0(timestep = world+0x190, solverInfo = world+0x1a0, scratch, island, entities = [island+0x48], count = [island+0x4c])`, or, in the multithreaded driver, when the island size reaches the word `[ctx +4] +0xe8` of the job context (a field of the simulation object that its constructor `0x638a50` initialises; its value is **[?]**) to the task builder `0x659cf0` ("StSetupJobs") **[obs]** edges, **[inf]** thresholds. The cinfo `minDesiredIslandSize` (`cinfo +0xc0`, 8) is stored at `world +0xa4` by the type-3 branch of the world constructor and read by the deactivation sampling of `0x65a9d0` **[obs]**; `cinfo +0xc4` (`processActionsInSingleThread`) is copied to `world +0xa0`, the flag that moves the actions out of the island jobs (15.2 steps 3 and 5) **[obs]**. In `0x6544f0` the calls come in this order **[obs]**, with the Havok timer names in the code **[obs]** strings:

| Timer | Call | Role and arguments **[inf]** |
|---|---|---|
| `Ltsolver` / `Stmemory` | allocation of the scratch from the thread stack | accumulators `0x80 * (n + 1)` bytes, Jacobian stream, result array |
| `StBuildAccumulators` | `0x6568f0(timestep, entities, n, 0xd0, out)` | one 128-byte accumulator per body; stores `0x80 * (i + 1)` in the body at `+0x90`; returns the end pointer |
| `StBuildJacobians` | per constraint entry (0x30-byte records at `[body+0x98]`, count `ushort [body+0x9c]`): `0x65bbd0(data, ctx, atom)` for entries with flag 1 (contact points marked new), then `0x6dbee0` + `0x65e760` for a contact atom (type `0x16`) or `0x6d41b0` for every other atom | writes the "schema" stream the solver interprets |
| `Stsolve` | `0x6bf460(solverInfo, stream, accumulators, results)` | returns 1 when done |
| `StWriteBack` | `0x6df540` (a `jmp 0x6dd940`, 7 KB) | accumulated impulses back into the constraints (warm start) **[?]**; `0x63e4a0(world, buffer, count)` is called after the integration when the first word of the result array is not zero |
| `StIntegrate` | `0x656de0(solverInfo, timestep, accumulators, entities, n, 0xd0)` then `0x651390` | solver velocities into the bodies, positions and quaternions (the `0x655040` kernel, deactivation tail) |

`0x6568f0` **[obs]** (jump table `0x656db0` over the motion type byte `[body+8]`; all ten entries are checked): types 0, 4, 5, 8 build a full accumulator, 2 and 3 a sphere-inertia one, 9 a character one, 6 (keyframed) and 7 (fixed) copy the motion without damping, 1 writes nothing. For a full accumulator the **damping is applied here, in place, to the motion**: linear velocity `+0xd0..0xdc` is multiplied by `max(0, 1 - c_lin dt)` (`c_lin` = byte-quantised `+0xb4`), angular `+0xe0..0xec` by `max(0, 1 - c_ang dt)` (`+0xb8`); then the accumulator takes the velocities, the inverse mass and inertia diagonal (`+0xc0..0xcc`), the position interpolated between `+0x50` and `+0x60` at the step start time, the rotation matrix transposed by `0x668330` and the angular velocity expressed in the body frame (rows of that matrix). The record is `0x80` bytes; the layout is **[inf]** from the stores (words 4..7 velocity, 8..0xb angular velocity, 0xc..0xf inverse inertia and mass, 0x10..0x13 position, 0x14..0x1f matrix).

### 15.4 The solver `0x6bf460` and its numbers

**[obs]** The world constructor stores `cinfo +0x7c` (solverIterations, 8) at `world +0x2b4` and `1 / 8` at `+0x2c0`, `cinfo +0x80` (solverMicrosteps, 1) at `+0x2b8` and `1 / 1` at `+0x2bc`. The step prologue `0x6362f0` computes `world +0x2ac = [+0x2c0] * dt`, `+0x2b0 = (float)[+0x2b4] / dt`, `world +0x1b0 = gravity * [+0x2ac]` and `world +0x1c0 = gravity * dt` (`gravity` is the vector at `world +0x10`). The solver reads the two counts at `solverInfo +0x114` and `+0x118` (`solverInfo = world + 0x1a0`, so the same words) and returns at once when the first is not positive.

**[inf]** (decompiled control flow of the 27,240-byte, 2,000-instruction x87 routine; no call to a transcendental) The routine is the schema interpreter of Havok 5.5's `hkSolve`: it walks the stream, whose elements start with a type byte (0 = end of a pass, 1 and 3 = select the two accumulators, 2 = jump, 5 to 0x14 and 0x16 = rows of various kinds, 0x17, 0x18, 0x1a, 0x1b, 0x1c = modifier elements). The structure is

```
init pass over the accumulators:   velocity += gravity * dt / 8        (world +0x1b0)
for step in 0 .. [+0x114]-1:                                           (8)
    for micro in 0 .. [+0x118]-1:  one sweep over all rows              (1)
    pass over the accumulators:    blend the velocity of the step into the running ones,
                                   add gravity * dt / 8 again, except at the last step
                                   where the sum is scaled by [+0x120] * [+0x40]
```

which reads as **8 sub-steps of one sweep each** rather than 8 sweeps at one time level; the gravity bookkeeping is consistent with it (1 part in the init pass + 7 in the non-last steps = 8 * g dt / 8 = g dt). The rows are built before the solver from the poses of the step start; in `0x6dbee0` the position error enters row element 3 as `-error * ctx[+0x1c]` and the effective inverse mass is `ctx[+0x20] / (k + eps)`, where `ctx` is the build context of `0x6544f0`; this matches the role the crate gave to tau and to the damping factor (`omega * eff` in `solver.rs`) **[inf]**, but where those two words come from (probably `solverInfo[7]` and `[8]`, filled by `0x637d40` from fields that were not traced) and their values are **[?]**. The 2 x 2 coupled blocks (type `0x13`, built when a contact point has the "coupled" flag in its record, solved with a cone test on the second row) are **[?]** as to their role.

**Contact points `0x65bbd0` [inf].** For each point flagged new (bit 0 of the byte at `+0xf` of the 32-byte point record): relative velocity of the two bodies at the point projected on the normal; the two bodies' `0x63db00` / `0x63d0d0` callbacks (the collision-callback manager of docs/review/05 section 6.1); the restitution byte times `1/128` (`0xbf1f28`, section 3); the first impulse `(1 / (invMassA + invMassB + eps)) * (e + 1) * v_n` when the closing speed is below a world threshold, or the bounce response `0x65eb50` plus an event `0x63e4a0` otherwise; the flag bit is then cleared.

### 15.5 The three integrators

| Where | Address | Used for | Gravity | Damping |
|---|---|---|---|---|
| island without constraints | `0x655670` | free bodies (a car in the air) **[obs]** edges | added first: `v += g dt` (`world +0x1c0`), types 0 to 5 | then `max(0, 1 - c dt)` |
| island with constraints | `0x6544f0`: `0x6568f0` ... `0x656de0` | cars in contact **[obs]** | inside the solver, in 8 parts | **before** the gravity (15.3) |
| discrete and continuous island steps | `0x655040` (section 14) | `0x637ad0` (discrete class, not live) and `0x711e20` (time-of-impact re-integration) **[obs]** | none | none |

**Correction to section 14 [obs].** Section 14 presented `0x655040` as the integration of the car frame. It is reached only from `0x637ad0`, which belongs to the discrete simulation that this game does not instantiate, and from `0x711e20`, the continuous island step; in a normal step a body is integrated by `0x655670` or `0x656de0`. `motion_step::step` is therefore a port of the **time-of-impact** integrator, and `World::integrate` uses it for every step.

**`0x655670` [obs, replayed].** `single_step.rs` ports it bit for bit (`specs/data/vehicle-golden-singlestep.tsv`, 400 interpreter rows over the motion types 0 to 7 and 9; damping 0, 0.05 to 100, NaN and infinity; gravity vectors; NaN velocities): jump table `0x6568dc` (type 6 keyframed: neither gravity nor damping; 7 fixed: skipped; 9: damping only; 0 to 5: both; 8 has its own gyroscopic path, not ported), the damping factor `max(0, 1 - c dt)` for both velocities with a NaN passing through, then the work of `0x655040` **with other sums**: the half-angle `f1` is `((az^2 + ay^2) + ax^2) * 0.4053` (`0x655040`: `(ax^2 + az^2) + ay^2`) and the quaternion norm is summed `w, z, y, x` (`0x655040`: `x, w, z, y`). On the 47 keyframed rows of the golden file 8 differ from `motion_step::step` in a last-bit word of the quaternion, the matrix, the origin or the swept words. Not modelled: the deactivation bookkeeping of the tail (`[body+9]` counter, `+0xfc..` history vectors, the per-class table at `solverInfo +0x64 + class * 0x1c`, result = lowest level, compared with 5 by `0x6362f0` before `0x63f1a0` deactivates the island **[inf]**), and type 8. It is **not wired** into `World`: doing so would change the last digit of some quaternions in the replay TSVs, which the task forbids without re-promoting the baselines; the call would replace `motion_step::step` in `World::integrate` for bodies without constraints; whether `0x656de0`, the integrator of bodies in contact, uses the sums of `0x655040` or those of `0x655670` is **[?]**.

### 15.6 The per-contact modifiers

`0xb0a950` ("TtSetMassChang"), `0xb0aa80` ("TtSetSoftContact"), `0xb0ab90` ("TtSetSurfVel") find or build a 0x30-byte atom on the contact constraint (`0x65c390(constraint, type)`, `0x65c3f0` to add): types **0x18** (two floats at `+0x20`, `+0x24`; swapped when the body is the constraint's second body, `cmp eax, [constraint+0x18]`), **0x17** (soft contact, two floats) and **0x1a** (surface velocity, four floats, negated for the first body) **[obs]**. The contact constraint data's vtable (`0xbf1f4c`; slot 4 returns the constraint type `0xb`) holds two atom walkers, `0x65b960` and `0x65b9f0`, that dispatch these atoms to `0x645470` / `0x6451e0` / `0x645370` and `0x645240` / `0x645230` (empty) / `0x6453e0` **[obs]**. For type 0x18, `0x6451e0` multiplies **a scalar at `+0x40` and, through `0x668790`, the twelve floats at `+0x10`** of each of the two body structures by that body's scale **[obs]**; the structures are the inverse-mass and inverse-inertia records of the solver **[inf]**, so the reading of section 14 (the factor scales both the mass and the inertia) is now backed by the code: `ContactEvent::inv_mass_scale` is the right model.

### 15.7 What `ss-physics` does differently, measured or read

| Point | Exe | `ss-physics` | Status |
|---|---|---|---|
| iterations | 8 sub-steps of 1 sweep, gravity in 8 parts, relaxation of the velocities per step (15.4, measured in 16.4) | 8 sweeps at one time level | the exe's solver is transcribed for the contact rows (16.4, not wired); the `solver.rs` softness and its sag figures (section 7) are the crate's fit **[inf]** |
| gravity / damping order | constrained island: damping, then gravity; free body: gravity, then damping | gravity, then damping, for all | differs for bodies in contact: the exe damps the velocity before the gravity increment, `ss-physics` damps `v + g dt`; with `c dt` = 8.3e-4 (c = 0.05) to 1.7e-3 (c = 0.1) at 1/60 s the gravity increment is attenuated by that relative amount per step [inf]; left as is (changing it alters the replay TSVs) |
| stage order | solve (previous manifolds) -> integrate -> collide -> callbacks | collide -> solve -> integrate -> callbacks | same cycle, other phase of the listener (15.2) |
| integration | `0x656de0` in contact, `0x655670` free; `0x655040` only for times of impact | `motion_step::step` (the `0x655040` sums) | last-bit difference of the quaternion; `single_step::step` ports `0x655670`, not wired |
| mass scale | scalar + 12-float block scaled by the atom (15.6) | `Row::scale` on inverse mass and inertia | equivalent **[obs]** |
| friction and normal rows | coupled 2 x 2 blocks (type `0x13`), cone test | separate rows with a friction bound | **[?]** |
| deactivation | counters in the integrate tail, thresholds per class | `World::deactivate`, periods unset | **[?]** (section 9) |

Replays: with this section's code (a new module and constants made `pub(crate)`) `ss-native --level downtown --replay` writes the same 720 ticks, byte for byte, as before the change, and `native_replay.tsv` and `race-replay.tsv` of `out/first-lap` were not touched.

### 15.8 Open

1. **[obs]** Resolved in section 16: `0x6568f0` and `0x656de0` are ported (`island.rs`) and replayed bit for bit; `0x656de0` uses the sums of `0x655670`.
2. **[obs]** Resolved in section 18.1: the context words come from `0x637d40` (`+0x1c` is `(tau / damp) iterations / dt`, `+0x20` is the damping) and the class records from the world constructor.
3. **[?]** Whether the worker runs the x87 unit at 24 bits (the golden files assume it, section 3).
4. **[?]** The deactivation test and the TOI re-integration (`0x654050`, `0x654140`).

## 16. The accumulator pass, the island integration and what is known of the solver (task Y2)

Check: `specs/checks/check_y2_island.py`. Code: `ss/ss-physics/src/island.rs` (not wired into `World`), vectors `specs/data/vehicle-golden-accumulators.tsv` and `vehicle-golden-integrate.tsv` generated by `tools/vehicle/golden_island.py` from the executable bytes. The Rust code is the SSA of `tools/vehicle/ssa.py` written back as `f32` expressions in the operand order of the x87 code; the comparison is by word, on synthetic motion images (the driver of `0x6544f0` is not run).

### 16.1 `0x6568f0` and `0x656de0` replayed bit for bit

**[obs]** `island::accumulate` replays `0x6568f0` on 400 rows (motion types 0 to 10, damping 0 / 0.05 to 100 / NaN / infinity, all four times of the interpolation, inverse masses 0 / infinity): the 32 words of the accumulator (unwritten words pre-filled with `0xA5A5A5A5`), the eight damped velocity words of the motion and the returned pointer. Accumulator layout, from the stores: `+0` kind byte (0 full, 2 character, 1 keyframed or fixed), `+1` flag byte (0 full, 1 for all other kinds), `+4` the quantisation byte `[motion+0xbe]` (written for types 0, 2 to 5, 8, 9 only), `+0x10` linear velocity (damped), `+0x20` angular velocity in the body frame (the world velocity through the transposed matrix, lanes in the order `((r2 w2 + r1 w1) + r0 w0)`, but `z` as `((r0 w0 + r2 w2) + r1 w1)`; unrotated for kinds 2, 3, 9), `+0x30` inverse inertia diagonal and inverse mass, `+0x40` position interpolated between the previous and the current transform (`(t0 - prev.w) * pos.w` is the blend factor), `+0x50` the transposed 3 x 3 rotation (identity for the sphere kinds and for keyframed bodies, zero for fixed ones). Keyframed bodies copy the motion's own position and velocities, undamped.

**[obs]** `island::integrate_one` replays `0x656de0` on 651 rows (the 600 random rows plus the targeted ones: every lane of the two averaged velocity vectors NaN, infinite or 5e6, a zero quaternion; 1,025 of the 1,026 instructions of the routine are executed by the vectors, the one left is alignment padding). What the integrator does, in order:

1. **Which velocities it integrates.** Not the ones it stores. It integrates the accumulator's words `+0x40` (linear) and `+0x50` (angular), which the first pass of the solver clears (below) and which the sweeps are then expected to fill with the velocities averaged over the sub-steps **[inf]**, and stores into the motion the final ones: types 0, 4 and 8 take `+0x10` (linear) and `+0x20` (angular, rotated to the world frame by the matrix of the motion), types 2 and 9 take `+0x10` and `+0x20` unrotated, types 3 and 5 take `+0x40` and `+0x50` themselves, type 6 keeps its own, types 1 and 7 are not integrated. The angular average is rotated to the world for types 0, 4, 5 and 8 and used as it is for 2, 3, 6 and 9. The car chassis is motion type 4 (docs/36), so it stores the final velocities and integrates the averaged ones.
2. **Sanity.** The six words `x, y, z` of the two vectors must satisfy `|v| < 1e6` (a NaN fails); otherwise both vectors, all four lanes, are replaced by the four words at `0xd7a6d0`. The `w` lanes are loaded and compared but the final `and 0xe` leaves them out (a `w` of 5e6 alone does not reset).
3. **The kernel is the one of `0x655670`, not the one of `0x655040`** (section 14): speed `((vz^2 + vy^2) + vx^2)`, half-angle `((az^2 + ay^2) + ax^2) * 0.4053`, quaternion norm `w, z, y, x`, scaling of the linear average by `limit / sqrt(speed^2)` when `limit^2 < speed^2`, rotation clamp `min(limit * dt, 0.9)`, then the cubic cosine, `0x61f960`, `0x6674d0`, the swept words and the origin, with the same results to the last bit. The answer to the question of section 15.8.1 is therefore: the sums of `0x655670`.
4. **Type 8 (thin box) gyroscopic term.** After the kernel the angular velocity of the motion is recomputed from the world angular momentum `L = M (w_body / invI)` taken before the step: `w = N^T (invI * (N L))` with `N` the new matrix, three sums of three products in a fixed order (`island.rs`).
5. **Stored velocities.** The velocities now in the motion are clamped: `lin2 = vz^2 + (vy^2 + vx^2)`, scaled by `limit / sqrt(lin2)` when `limit^2 < lin2` or `lin2` is NaN (then replaced by the `0xd7a6d0` words); the angular one by the same rule with its own limit (replaced when the scale is NaN). The limits are the table at `0xbf46d0` indexed by the bytes `+0xbc` and `+0xbd`.
6. **Deactivation bookkeeping.** The byte `+9` counts steps; every 4th step slot 0 is sampled, every 16th slot 1 and the counter returns to 0, and at 256 it is set to `0xff` and no sample is taken. A sample keeps the largest "energy" `w^2 (w ang2) + lin2` (`w = min(1, [+0xb0])`) at `+0xfc + 16 slot`, compares the position with the reference at `+0xf0 + 16 slot` and the quaternion with the reference packed in four bytes at `+0x110 + 4 slot` (packer `0x6679f0`, ported as `pack_quat`) against the per-class thresholds of the solver info (class byte `+0xbe`, record `+0x64 + 28 class`: position threshold `+0x10 + 4 slot`, quaternion threshold as the high half of a float at `+0x18 + 2 slot`). Moved: both references are refreshed and the history word (`+0xa`, `+0xc`) becomes `((b << 7 | previous) << 7)`, `b` being the byte `solverInfo +0x125 + slot`; still: its low 7 bits count up to 64. The routine returns the larger low-7-bit counter of the body; the island routine keeps the minimum. The thresholds, `b` and the unit of the history are **[?]**.

### 16.2 Three findings on the way

* **[obs]** The vector the exe loads when a velocity is not finite or too large is `(1, 0, 0, 0)`, not zero: `0xd7a6d0` is filled by the static initialiser `0xb77b20` (a copy of the identity block at `0xd2ce40`, whose pointer sits in the table at `0xb9d1dc`, **[inf]** an initialiser table run at start-up). `motion_step.rs` and `single_step.rs` reset to zero because their vectors were generated on a zero BSS; this only matters for a velocity whose component reaches 1e6 or is NaN. Not changed here (the replay TSVs must stay identical); the new vectors run the initialiser first.
* **[obs]** The interpreter `tools/vehicle/emu.py` shared the x87 status word with EFLAGS: an integer instruction between an `fcom` and its `fnstsw` (the compiler interleaves `or` and `mov` there) changed the compare result. Fixed (a separate `fsw`); the 33 golden files of `tools/vehicle` and the checks that run the interpreter give the same results, so no earlier vector was affected.
* **[obs]** `0x6544f0` starts the accumulator array with a zero accumulator of kind 1 (so body `i` is at `0x80 (i + 1)`, which is what `[body+0x90]` receives) and ends it with a kind-3 terminator (`mov byte [eax], 3` after `0x6568f0` returns); the first pass of the solver walks the kinds with the jump table `0x6c5ed8` (kind 0 clears the words `+0x40..+0x4c` and `+0x50..+0x5c` and adds the gravity part, `solverInfo +0x10..+0x1c`, to the linear velocity `+0x10..+0x1c`; kinds 1 and 2 only clear the sums; 3 ends).

### 16.3 The optional path: the exe's order against the crate's, on a car on the ground

`WorldConfig::exe_island` (default `false`; nothing else in the crate reads it) switches two stages of `World::step` to what sections 15 and 16 measured: the velocities are damped **before** the gravity is added (`island::damping_factor`, the rule of `0x6568f0`) instead of after, and the integration of every moving body is `island::step_body`, i.e. `0x656de0` (motion type 4, the chassis; type 6 for keyframed bodies) instead of `motion_step::step` (the `0x655040` sums). With the option off the code path of `World::step` is the one it was before; the replay TSVs of `out/first-lap` regenerated headless with `ss-native --level downtown --replay` are byte for byte the ones of before the change **[obs]** (compared once, when the option was added).

**What it compares, and what it does not.** The rows, the 8 sweeps at one time level and the friction model are still the crate's (section 15.7: `solver.rs` is not the exe's solver); the "averaged" and "final" velocities of the exe (16.1) are the same words here, because the crate solves once per step. So the option measures the effect of the three transcribed pieces (damping order, the `0x655670` sums, the stored-velocity clamp and the `(1, 0, 0, 0)` reset vector), not of the solver. A comparison of the exe's solver with the crate's needs `0x6bf460` and the Jacobian builder `0x6dbee0` (16.4).

**Measured** (`ss/ss-physics/tests/exe_island.rs`; a 1,400 kg box 2 x 1 x 4.4 m, damping 0.05 / 0.05, dropped from 0.7 m above the shipped ground with 12 m/s forward and 0.3 rad/s of yaw, 240 steps of 1/60 s): both orders come to rest at the same height (0.4991 m, difference below 0.1 mm) and stop sliding at step 84. The difference is born in the fall (0.4 mm in height at step 14: the exe damps `v` and then adds `g dt`, the crate damps `v + g dt`, a relative difference `c dt` of 8.3e-4 per step on the gravity increment, section 15.7) and is amplified by the landing: the box bounces and rocks on its corners, the contact points switch on and off one step apart in the two orders (steps 58 to 62), which gives the worst velocity difference of the run, 0.32 m/s at step 59, and a final position difference of 6.8 mm along the slide (final `z` 8.6149 against 8.6082 m). **[inf]** The figures are those of the crate's solver with the exe's order of work; they say how sensitive the crate's contact phase is to the order, not how far the original is from either.

### 16.4 The solver `0x6bf460`, ported as far as the contact rows (the joint rows are in 18.4)

Code: `ss/ss-physics/src/hksolve.rs` (`solve`, not wired). Vectors: `specs/data/vehicle-golden-solve-skeleton.tsv` (548 rows: random islands of one to three bodies of the three accumulator kinds, 0 to 8 steps, 0 to 2 sweeps, class records around the thresholds, and every lane of both velocities of a full and of a character accumulator NaN, infinite or 5e6) and `vehicle-golden-solve-rows.tsv` (480 rows: one pair of bodies and one to three elements of each type 0xf to 0x16 in the stream). The island images are synthetic and laid out as `0x6544f0` lays them out (section 16.2): the interpreter runs `0x6bf460` itself, with the entry gate answered once and the C runtime `sqrt` replaced by a double-precision root (the real one switches the control word to 53 bits around `fsqrt`; the caller stores the result as binary32, and a binary32 root of a binary32 operand does not change by that double rounding **[inf]**).

**[obs] Flow.** (1) The gate: `cmp byte [0xd7bff8], 0`; when zero, `0x6e29b0(0)` is called once, its answer cached in the byte, and the solver returns 0 if it is zero (what the call tests is the Havok licence key, section 17.3). (2) First pass over the accumulators until kind 3 (jump table `0x6c5ed8`): kind 0 clears its sums (`+0x40..+0x5c`) and adds the gravity part, `solverInfo +0x10..+0x1c`, to the linear velocity `+0x10..+0x1c`; kinds 1 and 2 only clear the sums. (3) For `step` in 0 to `[si +0x114]` - 1 (8, section 15.4): `[si +0x118]` sweeps (1; at least one) over the whole stream, then the end pass over all accumulators (jump table `0x6c5f5c`). This is the "8 sub-steps of one sweep each" of section 15.4, now measured: the gravity is added in 8 equal parts (once in the first pass, once at the end of every step but the last), and the rows see the velocities between two sub-steps.

**[obs] End pass.** With `k = si[+0x30]` (the ratio solverTau / solverDamp, 0.9 / 1.1 for the shipped solver type: the world constructor stores `1.0` at `+0`, tau at `+4`, damp at `+8`, `tau / 2` at `+0xc`, `tau / damp` at `+0x30..+0x3c` and `damp / tau` at `+0x40..+0x4c`; cinfo `+0x74` = tau, `+0x78` = damp, checked on the replay of `0x634190`), for the eight lanes (linear then angular) of every accumulator: `d = v - s`, `s' = k d + s`; on the last step the sums are stored scaled, `s' * (si[+0x120] * si[+0x40])` (`1/8 * damp/tau`), and the velocities become `d`; on the other steps the velocities become `d + s'`, the linear ones `+ g` (kinds 0) or `+ 0` (kinds 1, 2; the words at `0xd7a680`, which no code writes, **[inf]** zero). These sums are what the integration reads as "averaged" velocities (16.1). Kinds 0 and 2 first apply a class limit to the velocities: with the class record at `si + 0x64 + 28 class` (class = dword at accumulator `+4`) the measure `m_i = rec[1] |w_i| + rec[0] |v_i|` of each lane (taken before the sanity test below), then, when the three first measures are within `si[+0]` (1.0 as constructed), the velocities are cleared if the three first measures are also within `rec[3]`, and multiplied by `rec[2]` otherwise. Velocities that are not finite below 1e6 (three first lanes) are replaced by the reset vector of 16.2 before that. The contents of the class records are **[?]**: the world constructor does not write them (the deactivation of 16.1 reads two more floats of the same record).

**[obs] Stream.** 16-byte headers (type 1: word `+4` and `+6` are the indices, in units of `0x80` from the accumulator base, of the two accumulators of the following elements; index 0 is the zero accumulator of fixed bodies), elements (type in the low byte of their first dword, which is also the first float of the element: the builder overwrites the low 8 bits of a Jacobian float with the type), type 0 ends the sweep, type 2 jumps by the dword at `+4`, type 3 skips 16 bytes. The result cursor advances by the byte table at `0xd2f590` per element and restarts at the results array on every sweep.

| Type | Handler | Size / results | Rows | Status |
|---|---|---|---|---|
| 0xf, 0x10 | `0x6c06f1` | 0x30 / 1 | one row, nothing applied when the residual `rhs - J (vA - vB) - angA wA - angB wB` is negative | ported, replayed |
| 0x11, 0x12 | `0x6c0a40` | 0x30 / 1 | as 0xf with the accumulated impulse (previous content of the result word) limited above by word 11 | ported, replayed |
| 0x13, 0x14 | `0x6bf61e`, copy `0x6c0077` | 0x70 / 2 | two rows with the 2 x 2 inverse block (words 11, 23, 24): both impulses when both are positive, otherwise one row alone with its own scale (words 7, 19) | ported, replayed |
| 0x15 | `0x6c1aa3` | 0x70 / 3 | the same two rows with a circular cone on word 25: both impulses scaled by `sqrt(mu^2 / (lb^2 + la^2))`, stored as the third result (1.0 inside) | ported, replayed |
| 0x16 | `0x6c11b0` | 0x90 / 4 | two rows plus an angular row (words 24 to 31) with a spherical cone on word 33, scale `(1 / sqrt(sum)) mu`, fourth result | ported, replayed |
| 5 to 14 | `0x6c3046` (5, 872 B), `0x6c33ae` (6, 1,773), `0x6c3e4b` (7, 1,381), `0x6c3a9b` (8, 944), `0x6c43b0` (9, 1,879), `0x6c4b07` (10, 851), `0x6c2e34` (11, 530), `0x6c2411` (12, 1,415), `0x6c21b1` (13, 608), `0x6c2998` (14, 1,180) | 0x30 to 0x50 / 1 to 3 | joint rows (section 18.4) | ported, replayed (section 18.4) |
| 23, 24 | `0x6c4e5a`, `0x6c4e91` | 0x20 / 0 | inverse masses copied into the accumulators; velocity kick weighted by the step index | ported, replayed (18.4) |
| 26 to 28 | `0x6c4f72` / `0x6c4fab` / `0x6c4fe9` | variable | call-outs to `0x6b5f10`, `0x6b65f0`, `0x6b8b50` (1,746 / 5,482 / 3,832 bytes) | not ported (18.6) |

The five contact types are the ones `0x6dbee0` writes (0xf, 0x11, 0x13, 0x15, 0x16); the car on the ground is solved by them. In the five handlers the interpreter reproduces every word of the accumulators and of the results, bit for bit, except the payload of a NaN that comes from a NaN operand (the interpreter does not model payloads; the Rust passes the operand's on, as the hardware does): the test counts two NaNs as equal.

**What is missing for a replay of a contact step.** The island image: the stream and the three derived words per element are written by `0x6dbee0` (6,201 bytes, the contact atom: relative velocity, effective masses through the bodies' inverse inertia, friction anchors, restitution through the quantised byte and the table at `0xbf46d0`), then post-processed by `0x65e760` (571 bytes: applies the per-contact modifier atoms 0x17, 0x18, 0x1a of section 15.6 through `0x65e520` and forms the 2 x 2 inverse of the coupled blocks); the new contact points (`0x65bbd0`); and the class records. These need the layout of the contact constraint data (a 0x30-byte header, then 32-byte points) and of the two solver bodies it reads (`+0x30` inverse inertia and mass, `+0x40` position, `+0x50` rotation rows). Read on a symbolic run of `0x6dbee0` (**[inf]**, one point, first call): the point record starts at constraint `+0x30` (32 bytes: position `+0..+8`, normal `+0x10..+0x18`, distance `+0x1c`), the element's linear Jacobian is the normal, its angular Jacobians are `M^T (r x n)` in each body's local frame (rows of the solver body at `+0x50`), the effective mass is `1 / (sum invI (J_ang)^2 + invMassA + invMassB + 2^-23)`, and the right-hand side goes through at least a dozen float comparisons (approach speed against `x[+0xc]` and `-0.05 * n.x`), so the port needs a path-by-path transcription not attempted here. `hksolve::solve` takes the stream as bytes, so the day `0x6dbee0` is ported the chain accumulate - build - solve - integrate (`island.rs`, `hksolve.rs`) is complete for a car on the ground. Section 17 is that day: `0x6dbee0`, `0x65e760` and the gate are ported and the chain is wired behind `WorldConfig::exe_solver`.

## 17. The contact Jacobians, the post-processing, the entry gate and the exe solver path (task B1)

Check: `specs/checks/check_b1_jacobian.py`. Code: `ss/ss-physics/src/jacobian.rs` (`build` = `0x6dbee0`, `postprocess` = `0x65e760` with `0x65e520`), `havok_key.rs` (`0x6e29b0`), `exe_solve.rs` (the optional path). Vectors: `specs/data/vehicle-golden-jacobian-contact.tsv` (832 rows), `-jacobian-post.tsv` (600 rows), `-havok-key.tsv` (301 rows), generated by `tools/vehicle/golden_jacobian.py` from the executable bytes. Together with sections 15 and 16 the chain accumulate - build - post-process - solve - integrate exists for a body on the ground; the joint builder and a dozen row handlers do not (17.4).

**[obs]** The interpreter `tools/vehicle/emu.py` read `qword ptr` operands of `fadd`, `fsub`, `fmul`, `fdiv` and `fcom` as binary32 (the low half of the double). No earlier vector used such an operand (all 33 files of `tools/vehicle` and the Y2 files regenerate unchanged after the fix), but `0x6dbee0` multiplies and compares against five doubles. Every double the routine reads except 2^-23 is a binary32 widened (`0.9999`, `0.1`, `0.9`, `0.99`), so the Rust compares and multiplies `f32` values.

### 17.1 The builder `0x6dbee0(constraint, context, header, &cursor)`

**[obs]** Replayed bit for bit on 832 rows (one to four points, both body flags, header or not, flagged pairs, limits, the three-way tangent-axis choice, the two normalisation branches, the three early exits). The constraint image is read and written back (axis `+0x12`, flags `+0x10` bit 2, mean distance `+0x14`, impulses `+0x1c` and `+0x24`, and the word `+0x10` of every property record); the stream gets the rows. Roles are **[inf]**, taken from the arithmetic.

| Object | Words read |
|---|---|
| constraint | `+4` u16 point count `n`, `+6` u16 capacity (the property records start at `0x30 + 32 cap`), `+0xa` u8 record stride, `+0x10` u16 flags, `+0x12` u16 tangent axis, `+0x14` mean distance, `+0x1c`, `+0x24` friction impulses, `+0x2c`, points at `0x30 + 32 k` (position xyz, normal xyz at `+0x10`, distance at `+0x1c`) |
| property record `k` | `+0` f32 (a scale, summed), `+4` f32, `+8` u32 (modifier atom pointer, read by `0x65e760`), `+0xc` u8 friction index into the table of `0x665a10`, `+0xe` u8 limit index, `+0xf` u8 flags (bit 1: the point pairs with the previous row), `+0x10` f32 (state, written back) |
| solver body | the accumulator of `0x6568f0`: `+1` byte (0: rows are rotated into the body frame), `+0x30` inverse inertia xyz and inverse mass, `+0x40` position, `+0x50` rotation rows |
| context | `+0x0c`, `+0x18`, `+0x1c`, `+0x20`, `+0x24` floats, `+0x48`, `+0x50`, `+0x54` words (copied to the header) |

Order of the work, per point `k` (a 0x30-byte row): normal, distance; lever arms to both bodies; angular Jacobians `rA x n` and `n x rB`, rotated into the body frames unless the body flag is set; effective mass `d = ((sum of invI jac^2 per axis) + invMassB + invMassA) + 2^-23`, stored at `+0x2c`, with `x20 / d` at `+0x1c`; the friction index sum and the property sum; the right-hand side from the property state (`t0 = dist - p`; `m = min(x0c, -0.05 p)`; the value is capped when `x0c + 2m` is below `-q - t0`; the state becomes `min(p + m, -2^-23)`), `-v x1c` at `+0xc`; the row type `0xf` (the type is the low byte of the first float, after adding 2^-23 to it), then `0x11` when the limit index is not zero (word 11 becomes the limit from the table). A flagged point instead joins the previous row: the products of the two rows' Jacobians give the coupling `e` (times 0.99), the 2 x 2 inverse replaces the two `d` words and the offset word `+0x30` of the second row, and the first row becomes type `0x13` (0x70 bytes in all).

After the points: `v88 = (sum of friction coefficients x sum of scales) / n`; the group is skipped when it is not positive. The mean normal is the first normal when the sum is already unit (`|sum|^2 / n^2 > 0.9999`), the normalised sum when `|sum|^2 > 0.1`, the first normal otherwise unless that one is shorter than 0.9 (then `(0, 1, 0)` and `v88 = 0`). The tangent seed is the axis `+0x12` of the identity block `0xd7a6d0`; when its cross product with the normal is shorter than `sqrt(0.1)` the axis with the smallest normal component replaces it and the stored impulses are zeroed. Two friction rows follow (the tangent `v = u x n` and `u`, applied at the mean contact point), then the coupling of the two (`e`, then `1 / (d1 d2 - e^2)` stored crosswise at words 11, 23, 24), the cone word `x18 v88` (word 25) and a pointer to `constraint + 0x18` (word 26): type `0x15`, 0x70 bytes. With more than one point, the mean distance is recomputed first when flag bit 2 is set (and the group stays at `0x15` when it is below 1e-6), then a torsional row `n` for both bodies is appended and the group becomes `0x16`, 0x90 bytes. The stream is the one `hksolve::solve` walks (section 16.4).

### 17.2 The post-processing `0x65e760` and the modifier rows `0x65e520`

**[obs]** Replayed on 600 rows. After the 16-byte header it walks the leading rows of type `0xf`, `0x10`, `0x13`, `0x14` and stops at the first other type (so a row with a limit, type `0x11`, ends the walk **[obs]**). For each point whose property record points to an atom whose byte `+4` is not zero, `0x65e520` rebuilds the angular Jacobians with the lever arm of body A scaled by `clamp(table[atom+5], 0, 1)` and the one of body B by `clamp(table[atom+6], 0, 1)` and recomputes `d` and `x20 / d`; every pair then gets its 2 x 2 inverse again with the same coupling formula as in 17.1 but another association of the sums. A property record whose atom pointer is null does not advance the record cursor (a quirk of the loop **[obs]**). The atoms belong to the contact modifiers of section 15.6; a car on the ground has none **[inf]**.

### 17.3 The entry gate `0x6e29b0`

**[obs]** It is Havok's licence key check, not a copy protection of the studio: the key text `CLIENT.PhAn.BlackRockSS` at `0xbca558` and the word at `0xbca570`; for each of the 12 words of the table at `0xbfdd7c` the word must equal `(h ^ product) & 0x7fffffff`, `h` being `23 h + c` over the text after the second dot (the first character skipped, one more step with zero). The shipped word `0x5ede4f83` has bit 31 clear and matches product 1, so the gate answers true without reading the clock. With bit 31 set the word is an expiry date (`word ^ product`) valid for the `0x209a5ad` seconds before it, and the clock is read for every product. A match is refused (the error reporter `0x669950`) when the argument is 1 or 2 and the product index is 6 to 9, or when the argument is not 4 and the index is 10 or more. `havok_key::gate` replays 301 rows; the solver path of the crate does not call it.

### 17.4 What is not ported

* **The class records** `si + 0x64 + 28 class` (world `+0x204 .. +0x273`): found in task B22. The world constructor `0x62c5c0` writes them in a loop of six iterations through `lea ecx, [esi + eax*4 + 0x204]`, an indexed address that the scan for `[reg + 0x204 .. 0x273]` stores of this section could not see; section 18.1 has the contents. (The scan was right about its own pattern and wrong about the conclusion.)
* **The joint builder `0x6d41b0`** (16,086 bytes): an interpreter of constraint atoms, 28 types through the jump table `0x6d8098`, which calls the contact builder four times, itself three times and about thirty helpers. It stores element types 0xe, 0xa and 0xc itself (plus the markers 3 and 1); the other joint types come from its helpers. Not transcribed (18.6).
* **The call-outs of types 26 to 28** (`0x6b5f10`, `0x6b65f0`, `0x6b8b50`, 1,746 / 5,482 / 3,832 bytes): not transcribed (18.6). The rows of types 5 to 14 and 23, 24 are (18.4).
* **`0x65bbd0`** (the new contact points) is ported in 18.2 and the way the context words are filled in 18.1; the export pass `0x6dd940` is 18.3.

### 17.5 The optional path `WorldConfig::exe_solver`

Default `false`; `exe_solve.rs` is the only reader. With the option on, `World::step` does broadphase and narrow phase as before, then the bodies that are part of a live manifold go through the chain of this section and sections 15 and 16 (external forces added to the velocities, `island::accumulate` with the damping of `0x6568f0`, one constraint image per manifold of at most four points, `jacobian::build` with the header, the stream closed by a zero element, `hksolve::solve` with 8 sub-steps of one sweep, `island::integrate_one`); the other bodies take the order of work of `exe_island`. The normal is passed from B to A (`-n` of the crate), the friction index is the table index of the mixed coefficient, the limit index and the flags are zero, the stored `p` and the friction state live in `World` between steps. The contact events `contact_confirmed` and the restitution are not produced by this path. Since task B22 the properties live as the exe keeps them (section 18.5).

**Superseded by section 18.5:** the inputs this section replaced by stated choices (context words, class records, property scales) are now the exe's own, derived in 18.1 and 18.2, and the measurements below were taken with the earlier choices.

**Measured** (`ss/ss-physics/tests/exe_solver.rs`; the 1,400 kg box 2 x 1 x 4.4 m of section 16.3 on the shipped ground, 240 steps of 1/60 s; crate / exe solver):

| Scenario | Crate | Exe chain |
|---|---|---|
| rest, released 2 cm above the ground | 0.4991 m | 0.4998 m |
| slide at 12 m/s with 0.3 rad/s of yaw: speed below 0.05 m/s at step | 84 | 91 |
| same: distance travelled | 8.36 m | 9.82 m |
| dropped from 2 m: lowest height | 0.4516 m | 0.4499 m |
| same: sideways drift when it lands | 0 | 0.046 m |

The resting height differs by 0.7 mm and the exe chain lands 1.7 mm deeper; both are within the collision tolerance. The slide is the weak figure: with the friction word at half the assumed value the box does not stop in 240 steps (25.8 m), at twice it stops at step 76 (8.36 m, the crate's distance), so the 17 % longer slide measures the choice of `x18`, not the solver. The right-hand side scale and the mass numerator move the resting height by 0.1 to 0.8 mm; a numerator of 2 lengthens the slide to 10.8 m. **[inf]** Nothing in these figures says which of the two solvers is closer to the original; the exe state that would fix `x18`, the class records and the context words is the open question.

## 18. The solver-info block, the new-contact routine, the export pass and the joint rows (task B22)

Check: `specs/checks/check_b22_solver.py`. Code: `ss/ss-physics/src/solver_info.rs` (world `+0x1a0 .. +0x2c8`, the step prologue and the query context), `new_points.rs` (`0x65bbd0`), `export.rs` (`0x6dd940`), `hksolve_joint.rs` (rows 5 to 14, generated) with the arms for 5 to 14, 23 and 24 in `hksolve.rs`, and the rewired `exe_solve.rs`. Vectors (all generated by the interpreter from the executable bytes): `vehicle-golden-class-records.tsv` (201 rows), `-step-context.tsv` (200), `-new-points.tsv` (301), `-export-rows.tsv` (320), `-solve-joints.tsv` (800), `-solve-steps.tsv` (160); generators `tools/vehicle/golden_class.py`, `golden_contact.py`, `golden_export.py`, `golden_joints.py`; the lifter `lift_rows.py` and the generator `gen_joint_rs.py` (18.4).

### 18.1 The solver info is built by the world constructor, and the context by `0x637d40`

**[obs]** The block of section 16 whose fields were read but never found written is written in one stretch of the world constructor (`0x62c954 .. 0x62cbdb`, run alone on 201 synthetic `hkpWorldCinfo` images; `solver_info::build`). With `T` = cinfo `+0x74` (solverTau), `D` = `+0x78` (solverDamp), `it` = `+0x7c`, `micro` = `+0x80`, `g` = `|gravity|` (cinfo `+0x10 .. +0x18`, 9.81 when zero) and `c` = cinfo `+0xa8`:

| Word | Value |
|---|---|
| `+0x00`, `+0x04`, `+0x08`, `+0x0c` | 1, `T`, `D`, `T / 2` |
| `+0x30 .. +0x3c`, `+0x54` | `T (1 / D)` (0.8182) |
| `+0x40 .. +0x4c`, `+0x50` | `D / T` (1.2222) |
| `+0x58`, `+0x5c` | `D / (T / 2)`, `(T / 2) (1 / D)` |
| `+0x60` | cinfo `+0x24` |
| `+0x114`, `+0x118` | `it`, `micro` (8, 1); `+0x120`, `+0x11c`: `1 / it`, `1 / micro` |
| `+0x124`, `+0x125 .. +0x127` | cinfo `+0x84`, `+0xa4 .. +0xa6` (bytes) |

**[obs]** Six class records of 28 bytes at `+0x64 + 28 class`, from the pairs `(A, B)` = (0, 1.2e-7), (0, 1.2e-7), (0.08, 0.01), (0.2, 0.017), (0.3, 0.02), (0.4, 0.025) of constants in `.rdata`: `rec[0] = 1 / (B g)`, `rec[1] = 1 / (B g 0.1 g)`, `rec[2] = 1 - (rec[0] A g / it) 0.016`, `rec[3] = (1 / it) / A 0.016` (the largest binary32 below 1e38 when `A = 0`), `rec[4] = c^2`, `rec[5] = (4 c)^2`, `rec[6]` two half-float quaternion thresholds (the high halves of `(2 c)^2` and of `8 c` times the former, both truncated). With the shipped `g = 16`, `c = 0.02`, `it = 8`:

| Class | `rec[0]` | `rec[1]` | `rec[2]` | `rec[3]` | read by the end pass as |
|---|---|---|---|---|---|
| 0, 1 | 524,288 | 327,680 | 1 | 2.1e37 | measure above `si[0]` = 1 for any real speed: no limit; zero velocities are cleared |
| 2 | 6.25 | 3.906 | 0.984 | 0.025 | below 0.16 m/s the velocities are scaled by 0.984 per step; below 0.004 m/s cleared |
| 3 | 3.676 | 2.298 | 0.976 | 0.010 | |
| 4 | 3.125 | 1.953 | 0.970 | 0.0067 | |
| 5 | 2.5 | 1.5625 | 0.968 | 0.005 | |

**[inf]** The six classes are Havok's solver-deactivation levels (invalid, off, low, medium, high, max): the motion constructor `0x645fb0` stores class 2 in the byte `+0xbe` of every motion **[obs]**, the rigid-body constructor may store another **[?]**; `ExeParams::deactivation_class` (default 2) selects it, and the measured scenarios do not depend on it beyond 1 mm (18.5).

**[obs]** The step prologue `0x6362f0` and the context constructor `0x637d40(ctx, solverInfo, timestep)` (replayed on 200 rows by `solver_info::prologue` and `context`): `si +0x10c = (1 / it) dt`, `si +0x110 = it (1 / dt)`, the gravity per sub-step at `si +0x10` and per step at `si +0x20`; the context handed to the Jacobian builders is `+0x00` sub-step `(1 / it) dt`, `+0x04` micro-step, `+0x08` `it / dt`, `+0x0c` `dt`, `+0x10` `1 / dt`, `+0x14` `1 / it`, `+0x18` `1 / (it micro)` (0.125), `+0x1c` `(T / D) it / dt` (392.7 for the shipped solver: the scale of a normal row's right-hand side), `+0x20` `D` (1.1: the numerator of every `1 / d`; section 17.5 had guessed 1.0), `+0x24` `(T / 2D) it / dt` (196.4), `+0x40` `T`, `+0x44` `D`. The friction cone of a group is `mu = (1/8) (sum of friction coefficients) (sum of property scales) / n`, so it is a Coulomb limit when the scale of a point is the normal impulse the point carried in the previous step (18.2, 18.3).

### 18.2 `0x65bbd0`: the first step of a contact point

**[obs]** For every point whose property record has flag bit 0 (set by the narrow phase for a new point), with `vn` the relative velocity of the two bodies at the point along the normal (point velocity = linear + angular x lever arm, the lever arms taken from the accumulator positions), `e = restitution byte / 128` and the sub-step `dt` of the context: normally `+0 = (1 + e) (1 / (invMassA + invMassB + 1e-10)) vn (-0.2)`, `+4 = (vn (byte dt) / 128) (-1.3)`, `+0x10 = +4 + distance`; when the approach is faster than `contactRestingVelocity` and `e > 0.3` the bounce branch sets `+0 = 0`, `+0x10 = distance` and calls `0x65eb50` (1,366 bytes, not ported). Flag bit 0 is cleared. `new_points::new_points` replays 301 rows (24 of them take the bounce branch). The threshold is read through `body +8 -> +0x6c -> +0x64 -> +0x70` (the chain is what the code does; what it points to in the shipped world is **[?]**, taken as HK_REAL_MAX as the cinfo says: the bounce branch is then never taken **[inf]**).

### 18.3 `0x6dd940`: the export pass

**[obs]** After the sweeps the exe walks the stream once more (`export::export`, 320 rows over the contact types 0xf to 0x16, null property pointers and the events of the limited rows included). Per normal row it stores the accumulated impulse of the step at the property record (`+0`) and the residual `rhs (D / T) sub - J (averaged velocities) it sub` at `+4`; a friction group stores `(impulse1, residual1 k, impulse2, residual2 k)` at constraint `+0x18 .. +0x24` (`k` the cone scale; the torsional row of a 0x16 group adds two more). So the next step's friction cone is built from the normal impulses of this one: the property word `+0` is a carried impulse, and a point that is new in a step (18.2) carries only the small estimate. A row of the bounded types 0x11 and 0x12 whose impulse exceeds 0.99 of its limit writes a 16-byte event over the stream from `stream + 0x10`; **[obs]** for the first event that is the row being exported, whose first three words are read afterwards (the replay depends on it). The export of the joint types (the arms at `0x6ddde4`, `0x6ddf65`, `0x6de20b` and following) and the three call-outs are not ported.

### 18.4 The joint rows 5 to 14 and the element types 23 and 24

**[obs]** Ten handlers lifted from the executable by symbolic execution of `0x6bf460` on one element at a time (`tools/vehicle/lift_rows.py`: the interpreter `emu.py` with symbolic accumulators, element, results and solver info; every compare of a symbolic value forks into the outcomes greater, less, equal and unordered; `gen_joint_rs.py` writes `hksolve_joint.rs` with one block per path and a `match` on the compare outcome). 800 vectors (80 per type, one to three elements) replay bit for bit, and they execute every instruction of the ten handlers but two alignment `lea esp, [esp]` (`0x6c33b9`, `0x6c241a`). The row column below is the reading of the lifted arithmetic **[inf]**; the arithmetic itself is **[obs]**.

| Type | Size / results | Row |
|---|---|---|
| 5 | 0x30 / 1 | bilateral row, layout of the contact row (words 0 to 2 linear, 3 right-hand side, 4 to 6 and 8 to 10 angular, 7 effective mass), no clamp |
| 6 | 0x40 / 1 | soft bilateral row: the residual mixes the averaged and the current velocities with words 12 (`gamma`) and 13 |
| 7 | 0x40 / 1 | two-sided: an impulse is applied when `R - w12 > 0`, a second one when `R - w13 < 0` (both can apply) |
| 8 | 0x40 / 2 | clamp at `w12` of the impulse magnitude, the second result is the scale `w12 / |lambda|` (1 otherwise) |
| 9 | 0x50 / 3 | soft row (words 14, 15) on the accumulated impulse, which is clamped between words 12 and 13; second result `bound / lambda` (1 inside), third the unclamped sum |
| 10 | 0x40 / 1 | bilateral row with two different linear Jacobians (words 0 to 2 for A, 4 to 6 for B), angular 8 to 10 and 12 to 14, effective mass word 11 |
| 11 | 0x20 / 1 | angular-only row (words 0 to 2 and 4 to 6, effective mass word 3, right-hand side 7) |
| 12 | 0x30 / 1 | as 7 in the layout of the 0x30-byte rows (bounds at words 8 and 9) |
| 13 | 0x30 / 2 | clamp at word 8 with the scale as second result |
| 14 | 0x40 / 3 | as 9 in the layout of the 0x40-byte rows (bounds at words 8 and 9, soft words 10 and 11) |
| 23 | 0x20 / 0 | copies eight words into the inverse inertia and mass of the two accumulators (`+0x30 .. +0x3c`) |
| 24 | 0x20 / 0 | adds a four-lane kick to the velocity of the accumulator chosen by the 0 / 1 flag at word 4, plus the kick times `(T / D)` the step index to the velocity and to the sums |

**[obs]** Reading these rows needed two tool fixes, both in the shared interpreter: `emu.py` divided by a negative zero on the x87 path as if it were positive (the SSE path was right; every earlier vector regenerates unchanged), and `ssa.py` lost the symbolic value of a float that the code copies with integer `mov` (the solver copies the averaged velocities that way, which showed up as `0.0 * x` terms until the register copies were tracked). The element types 8 and 13 (clamps) and the two-sided 14 pass through `fcom` / `test ah, 5` / `jp`, so a NaN selects the "inside" branch.

### 18.5 The exe path, rewired, and the decision on the default

`exe_solve.rs` now builds the solver info, the prologue and the context from the exe's own formulas (18.1), gives every new point its scale through `new_points` (18.2), runs `jacobian::build`, `hksolve::solve` (8 sub-steps of one sweep), `export::export` (18.3) and `island::integrate_one`, and keeps the property words, the tangent axis, the mean distance and the friction cache between steps as the exe keeps them in the constraint. `ExeParams` shrinks to the deactivation class. One glue choice remains **[inf]**: the crate's manifold re-creates a point whenever its position in body A's frame moves more than 2 cm, and a sliding box on a fixed ground re-creates all four every step; a point near one of last step's points (same sub-shape keys, within 2 cm in either body's frame) inherits its property words, which is what a persistent manifold gives. Without it every point is new at every step, carries a scale of about 0, and the box never stops sliding (speed 9.5 m/s after 4 s).

**Measured** (`ss/ss-physics/tests/exe_solver.rs`; the 1,400 kg box 2 x 1 x 4.4 m of section 16.3 on the shipped ground, 240 steps of 1/60 s; crate / exe chain):

| Scenario | Crate | Exe chain |
|---|---|---|
| rest, released 2 cm above the ground | 0.4991 m | 0.5000 m |
| slide at 12 m/s with 0.3 rad/s of yaw: speed below 0.05 m/s at step | 84 | 78 |
| same: distance travelled | 8.36 m | 7.49 m |
| dropped from 2 m: lowest height | 0.4516 m | 0.4499 m |
| same: sideways drift when it lands | 0 | 0.023 m |
| sum of the carried normal impulses after 60 steps at rest (unit test `exe_solve::tests`) | | within 2 % of 373 (= weight x step: 1,400 x 16 / 60) |

The classes 0 to 5 change the slide by one step and 1 mm, so the open class of the rigid-body constructor does not matter for these figures. **[inf]** The exe chain holds the box on the ground at the nominal height and carries the full Coulomb limit; the crate's own solver sags 0.9 mm and stops the slide 6 steps later. Neither is shown to be closer to the original: no reference trajectory of the original exists at this level.

**Decision: `exe_solver` stays off by default.** The reasons are measured or stated, not preferences: (1) the chain is exact piece by piece (the golden counts of this section and of 16 and 17), but there is no end-to-end vector, because `0x6544f0` needs an island image (entities, constraint entries, listener tables) that has not been built for the interpreter, and without it nothing shows that the glue (order of work, state carried between steps) is the exe's; (2) the contact points still come from the crate's narrow phase and manifold, which differ from the exe's (the inheritance rule above compensates one symptom); (3) four exe pieces are missing: the bounce routine `0x65eb50`, the contact-point listener calls and `contact_confirmed` events, the joint builder and the call-outs; (4) the flip changes every replay of the project for a gain that no measurement against the original supports. What would justify it: an island image for the interpreter (a trajectory golden at the `0x6544f0` level), or one reference trajectory of the original at the physics level (a recorded drop or slide), and the bounce routine.

### 18.6 What is still not ported

* **The joint builder `0x6d41b0`** (16,086 bytes): the element types it stores itself are 0xe, 0xa and 0xc (and the markers 3 and 1); the helpers that store the other joint types (and call the contact builder: `0x6cfc70`, `0x6d38d0`, `0x6d3b10`, `0x6d3d60`) were not read. The 28 atom types, their layouts and the roughly thirty helpers are the work.
* **The call-outs of types 26 to 28** (`0x6b5f10`, `0x6b65f0`, `0x6b8b50`): batch rows over a count of sub-rows (`0x6b5f10` walks `count` records of 60 bytes between two accumulator index lists); their element layouts and the second phase of each were not decoded.
* **The export of the joint types**, `0x65eb50` (bounce), the listener calls of `0x65bbd0` (`0x63db00`, `0x63d0d0`, `0x63e4a0`), the kick path of `0x654140` (`[vtable + 0x28]` of an atom) and the post-processing `0x65e760` in `exe_solve` (a no-op without modifier atoms and flagged pairs).

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Can the crate run deterministically with no unsafe code and on wasm? | yes: `#![forbid(unsafe_code)]`, no dependency, no thread, no clock, bit-identical runs | [obs] |
| Which numbers does the exe fix? | 1/60 s step, gravity 16, solver preset 8 iterations / tau 0.9 / damping 1.1, tolerance 0.05, world box +-3500, TOI policy, material mixing, body families | [obs] |
| What is the crate's own? | manifold generation, solver formulation (before section 17 and 18), continuous-collision algorithm, MOPP replacement | [inf] |
| Which exe pieces are ported exactly? | the integrator `0x655040`, `0x655670`, `0x6568f0`, `0x656de0`, the solver rows (sections 14 to 18) | [obs] (replayed against golden files) |
| Is the exe's solver the default? | no: `exe_solver` stays off, because no end-to-end vector and no reference trajectory exist | decision (section 18.5) |
| Is Havok's vehicle kit needed? | no: never constructed ([12](12-havok.md)) | [obs] |

**What is not known yet.** The open questions are kept where they were found: section 12 (solver internals, deactivation periods, `contactRestingVelocity`, the two joint layouts, MOPP bytecode, the enum behind the border and contact-point settings, single-body TOI rejection, the 4-point GSK manifold), section 15.8 (whether the worker runs the x87 unit at 24 bits, the deactivation test and TOI re-integration) and section 18.6 (the joint builder `0x6d41b0`, the call-outs of types 26 to 28, the export of the joint types, the bounce routine `0x65eb50`).

## 13. Checks and tests

`specs/checks/check_physics_crate.py` (also runs `cargo test -p ss-physics` and the wasm check): tables against a fresh replay and their shape (153 pairs, 30 typed pairs, 17 types, 27 enabled, 256 increasing friction entries), every cinfo constant against the replay, the TOI constants against the tweak defaults, gravity and the four families against the `.params`, the material-mixing code of `0x63bd90` and the friction table of `0x665a10`, 59 `fsqrt` and no SSE root in the Havok block, source rules (forbid unsafe, no I/O / thread / clock / hash map, no trigonometry on the step path, no dependency), and the presence of the scenario tests. Tests: `scenarios.rs` (free fall against the semi-implicit Euler closed form, gravity compensation, sphere / rolling bodies / capsule at rest, restitution `e * approach`, friction slope sticks at 20 degrees and slides with `g (sin - mu cos)` at 35, stacks, keyframed carrier, deactivation, tunnelling, determinism, border), `geometry.rs` (GJK / EPA, SAT clipping, edge-edge, hull = box, BVH against brute force, mesh floor, compound keys, broadphase against brute force), `rules.rs` (filter, listener, TOI policy, rays, phantoms, joints).

`specs/checks/check_x2_havok_step.py` (section 15, task X2): the simulation constructor switch and the vtable slots, the 16-entry job table, the call order of `0x6544f0`, the solver-info stores and reads, the accumulator and single-object jump tables, the callers of `0x655040` / `0x655670` / `0x656de0`, the mass-changer atom and its processor, the golden vectors of `0x655670` regenerated from the executable bytes, `cargo test -p ss-physics --lib single_step` and the wasm32 build.

`specs/checks/check_b1_jacobian.py` (section 17, task B1): the call site and sizes of the builders, the double and float constants and the absence of writers of the writable ones, the three golden files regenerated with instruction coverage, the licence key arithmetic, the joint builder's atom table, the world constructor's silence about the class records (superseded: the records are written through an indexed `lea`, section 18.1), `cargo test` of the replays and the exe solver scenarios, the default of the option, the wasm32 build.

`specs/checks/check_b22_solver.py` (section 18, task B22): the world constructor's class-record loop and the step context constructor, the constants of `0x65bbd0`, the export jump table and the element size table, the dispatch of the joint rows, the six golden files regenerated with instruction coverage, `cargo test` of the replays and the exe solver scenarios, the default of the option, the wasm32 build.
