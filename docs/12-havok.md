# 12 — Havok 5.5 is in the binary, but its vehicle kit does not drive the cars

**The question.** User requirement: physics is essential, so "decompiling Havok" will be needed. Havok is proprietary middleware, linked statically into a release build, with no symbols. Before decompiling anything: **how big is Havok inside this executable, what is the studio's own code around it, and how much of Havok does the game actually run?** The first survey (the first four sections below) was written with not a single Havok function decompiled yet. The later updates (T4, T2, T5) answer the question with measurements, and one of them overturns the first reading.

> Provenance: written by Claude under human direction. Tags: **[obs]** measured (a check is named), **[inf]** inferred, **[?]** unknown, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). Period facts are collected in [`review/digs.md`](review/digs.md); the middleware census is [`22`](22-middleware-usage.md) and [chapter 14](review/14-middleware.md).

**The constraint.** The method has to work without names: Havok is delimited through the RTTI and the vtables, and "used" can only be measured as a bound (static analysis, indirect calls unresolved). **[ctx]** Physics middleware of this period was normally compiled into the game's own executable as a C++ library, so a retail binary carries it as anonymous code and the RTTI is the only index. **[ctx?]** Havok 5.5 belongs to the SDK generation that targeted the Xbox 360 and PlayStation 3, a few years older than the game's release; the data files agree ([16](16-havok-packfiles.md): all 193 are 5.5.0).

## 1. Havok is 288 classes with no symbols: the RTTI and the vtables are the only map (measured via the RTTI, `analysis/rtti-all.txt`)
- **288 `hk*` classes** in the exe: 241 `hkp*` (the physics module) + 47 `hk*` (base/reflection).
- Very few source paths in clear text (8: `Common/Base/Memory`, `System`, `Reflection`) → *release* build without the
  detailed assertions: the file organization cannot be recovered from strings. List:
  `analysis/havok-source-paths.txt`.
- Havok is **statically** linked and has no symbols: it must be delimited through the RTTI and vtables, not names.

## 2. What is not Havok: an in-house layer of 31 classes (`Physics::`, `VehiclePhysics::`, `HavokExtensions::`)
This layer defines the feel of the game and is the most important to understand:
- **Time rewind**: `cVehicleRewindTimeManager`, `cNonCriticalObjectRewindTimeManager`,
  `cCOCORewindTimeManager`, `cSICORewindTimeManager`… (rewind/replay mechanism).
- **Vehicles**: `VehiclePhysics::cChassisCollisionCallbackInstance`, `cRejectRaycastChassisListener`,
  `VehicleKeyframedPhysics` variants (keyframed trucks driven by animation).
- **Collisions and events**: `cCollisionFilter`, `cCollisionCallbackManager`, `cCollisionTimelineListener`
  (link with the "powerplays"), `cHavokTrigger`, `cHavokPhantomCallbackShape`, `cHavokBreakOffPartsListener`
  (parts that detach), `cCompound/SingleBodiesActivationListener`.
- **Havok integration**: `cHavokToiResourceManager` (continuous collision / time of impact),
  `cSSHavokBinaryPackfileReader` (reading `.hkx` packfiles), constraints `HavokExtensions::cConeAndTwist…`,
  `cUniversalJointData`, `cNemesisObjectPool` / `cObjectPool`.

```mermaid
flowchart TD
  G["Game: vehicles, powerplays, AI"] --> M
  subgraph M["In-house layer — 31 classes"]
    RW[Time rewind]
    VH[Vehicles and keyframed trucks]
    CO[Collisions, triggers, break-off]
    HX[HavokExtensions, pools, packfiles]
  end
  M --> HKP["Havok hkp* — 241 classes<br/>world, rigid bodies, broadphase, solver"]
  HKP --> HKB["Havok hk* — 47 classes<br/>base, memory, hkClass reflection"]
  W57[".hkx / w57 — 193 packfiles (91 in resident)"] -.->|"self-describing via hkClass"| HKB
```

## 3. The first-survey strategy (a proposal at the time, before T4 and T5)
1. **The in-house layer first**: it is small (31 classes), it encodes the driving model and the rewind;
   this is code to understand and rewrite in full.
2. **Havok: rebuild only what the game calls.** Start from the calls of the in-house layer into `hkp*`
   (rigid bodies, world, broadphase, collision agents, constraint solver, continuous simulation).
   Avoid the "all of Havok" approach: 241 `hkp` classes, probably several thousand functions.
3. **The `.hkx` packfiles** (193 files, 91 of them in `resident`; magic `57 E0 E0 57 10 C0 C0 10`) embed the **class reflection
   (`hkClass`)**: the serialized structures are self-describing → a Rust reader is feasible without reading the code.
4. **Validation by traces**: the exact behavior depends on the solver and the order of operations; to know
   whether the reimplementation is faithful, reference traces of the original are required (positions/velocities per
   step), hence a recording harness on the original game.

## 4. A point of caution: the Havok license
Havok is proprietary middleware. Analyzing its behavior for personal use is one thing; **republishing code that is
a line-by-line transcription of it** is another (rights of Havok's publisher, independent of those of the game).
Proposal: decompile to **understand and document** (behavior specifications), write the Rust implementation from
that understanding, and publish no transcriptions. Same logic as for the game data (never embedded). Final decision
rests with the user.

### The user's decision
"I am not going to publish the project, it is for personal use." → the reservation above is lifted for the
transcription of Havok's behavior: the decompiled code can be relied on directly. The project (and its data)
stays local; if that were to change, this decision would have to be revisited.

## 5. Update T4 (agent A): the packfiles are self-describing and readable
A Rust reader (`hkx/`, `docs/16`) parses and decodes all **193** packfiles without error (102,058 objects, 117
distinct classes, `hkpRigidBody` first with 7,389 occurrences). The `hkClass` classes are embedded in the files:
reflection alone suffices to decode the objects. Most dynamic bodies have a mass of 1 kg, probably the default
export value (to be confirmed).

## 6. Update T2: Havok's vehicle kit is linked and its data is present (first reading, superseded by T5)
The engine links **13 classes of the vehicle kit** (corrected: 14, `check_chapter6.py`, mistake 152) (`hkpVehicleData`, `…DefaultSuspension`, `…DefaultTransmission`, `…DefaultEngine`,
`…DefaultBrake`, `…DefaultSteering`, `…DefaultAerodynamics`, `…DefaultVelocityDamper`, `…RaycastWheelCollide`,
`…AnalogDriverInput`, `…Instance`, …), and a shared settings file (`/Vehicles/Handling/Default`) reuses the names of their
members (6 out of 7 tested identical up to case). **[inf]** The base driving would therefore be that of Havok's vehicle kit,
with the game's layer on top (`docs/19`). *Superseded by T5 (below): the reachability test was run and the kit is
linked but never constructed [obs]; the shared names reflect the data layout the studio kept, not a running kit.*

## 7. Update T5: what the game actually uses

Question: of the Havok 5.5 code linked into the exe, which parts does the game actually call: world, rigid bodies,
broadphase, solver, vehicle kit? Everything below is locked by `specs/checks/check_havok_usage.py` (42 assertions)
unless tagged otherwise. Static analysis only: an indirect call whose target is unknown can make a function look unused,
so every count is a bound, never a single exact figure (method of `docs/22`).

### Summary

| Part | Verdict | Tag |
|---|---|---|
| World (`hkpWorld`), multithreaded simulation, collision dispatcher, island manager, broadphase border | **used**: built once by `cPhysicsManager` (`0x53a110`) | [obs] |
| Rigid bodies, convex/box/sphere/mesh/MOPP shapes | **used**: built by game code and by the packfile loader | [obs] constructors, [inf] shape list from data |
| Continuous collision (TOI) | **used**, with a studio subclass of the TOI manager | [obs] |
| Contact solver | **used** through the world; no class of its own in the RTTI | [inf] |
| Constraints | **used** (instances built at run time); two home-made constraint types | [obs] |
| Ray and closest-point queries | **used** (`hkpSimpleWorldRayCaster`, `hkpClosestCdPointCollector`) | [obs] |
| Visual debugger (17 viewers), world snapshot | linked and wired, **off by default** | [obs] |
| **Vehicle kit** (14 classes) | **linked, never constructed**: the driving model is not Havok's | [obs] |
| Havok Animation (`hka*`) | linked, one user class | [obs] |

### 1. Where Havok sits in `.text`

Havok has no symbols; the blocks are delimited by the vtables of the 288 `hk*` classes of the RTTI. Two blocks hold
the code, plus a small set of type-info stubs:

```mermaid
flowchart LR
  Q["0x5ee000 Quazal code<br/>MD5KeyDerivation 0x5f3ed0"] --> H1
  H1["Block 1: 0x5f3fb0 - 0x755d54<br/>core, shapes, agents, serialization,<br/>vehicle kit at 0x68cb10"] --> T1["0x755d54: jmp [iat] thunks<br/>then CRT and STL"]
  Q2["Quazal 0xb0a000"] --> H2
  H2["Block 2: 0xb0a8d0 - 0xb18792<br/>break-off utility, registries,<br/>streams"] --> T2["0xb18792: jmp [iat] thunks"]
  S["0xb74e10 - 0xb79080<br/>11 type-info stubs"] -.->|".rdata initialiser table"| H1
```

- Block 1 starts at the first function storing an `hk` vtable after the Quazal code (`0x5f3fb0`, `hkpShapeContainer`)
  and ends where the 6-byte `jmp [iat]` thunks begin (`0x755d54`) [obs]. Block 2 spans `0xb0a8d0..0xb18792` [obs].
- Together: **4,434 functions, 1,355,901 bytes (1.29 MiB), 17 % of `.text`** (45,679 functions in the exe) [obs].
  The game's own `cSSHavokBinaryPackfileReader` (`0x739490..0x73d060`) sits inside block 1 because it extends
  `hkBinaryPackfileReader`; it is counted with Havok here.
- Thirty `hk` vtable slots lie outside the blocks; 23 of them are stubs shared with other classes or at most 8 bytes
  (ICF-merged `ret`) [obs]. The others are game overrides of Havok virtual functions.
- **11 type-info stubs** (`0xb74e10..0xb79080`, each ~90 bytes, no caller) are static initialisers listed in an
  `.rdata` table. Each builds a dummy object on the stack to read its vtable and fills an `hkTypeInfo` global (example
  `0xb79080`: class record `0xbfa818`, finish constructor `0x68d0f0`, cleanup `0x68d080`). They cover `hkpRigidBody`,
  `hkpFastMeshShape`, `hkpMouseSpringAction`, `hkpVehicleRaycastWheelCollide` and seven collision-filter classes [obs].
  How the other registered classes (spheres, boxes, MOPP...) get their vtable in the packfile loader is [?].

### 2. How "used" is measured: three nested bounds

| Bound | Definition | Functions | Share of 4,434 |
|---|---|---|---|
| **A** (strict) | closure from the system roots (as in `docs/review/10-interface.md`), direct `call`/`jmp` only | 638 | 14 % |
| **B** | A plus vtable slots of classes whose vtable a reached function stores, plus function-pointer immediates | 2,037 | 46 % |
| **C** (generous) | every Havok function referenced from any code outside the blocks (call, tail jmp, address taken, slot of a non-hk class), then Havok-internal calls, vtables and immediates | 2,415 (763,408 bytes) | 54 % (56 % of bytes) |

A <= B <= C holds [obs]. **Reading:** at most 54 % of the Havok code is referenced from the game, so at least
**2,019 functions / 592,493 bytes (44 % of Havok's bytes) are linked but never referenced** [obs, as a bound]. The
lower bounds A and B are too low: they miss every virtual call whose receiver is built in code the closure does not reach
(194 of the 270 entry functions have a caller inside the system closure, the other 76 do not). C counts references
from dead game code too. The truth lies between B and C.

The entry surface is **270 Havok functions called from game code** (`call` or tail `jmp`), 22 more whose address is
stored in game code, and 79 slots of non-hk classes (union 365). 24 `hk` classes have their vtable stored by code
outside Havok: stack-built collectors, listener bases, filters, the TOI manager base [obs].

### 3. Modules: linked versus built

"Built" = some function that stores the class's vtable is reached under the bound. Base classes are stored by every
derived constructor, so abstract bases count as built; classes created only by the packfile loader are under-counted.

| Module | Classes | Built (A / B / C) | Functions | KB |
|---|---|---|---|---|
| shapes | 44 | 9 / 19 / 30 | 389 | 66 |
| agents (narrow phase) | 43 | 0 / 12 / 12 | 273 | 58 |
| visual debugger, viewers, processes | 32 | 2 / 3 / 3 | 255 | 34 |
| constraints and motors | 32 | 4 / 8 / 14 | 190 | 18 |
| streams, IO, registries | 23 | 9 / 12 / 12 | 148 | 12 |
| motion, bodies, phantoms | 22 | 17 / 18 / 18 | 156 | 20 |
| collectors, ray casting | 16 | 3 / 13 / 13 | 49 | 12 |
| **vehicle kit** | 14 | **0 / 0 / 1** | 76 | 18 |
| world, simulation | 13 | 12 / 13 / 13 | 104 | 28 |
| collision filters | 11 | 6 / 6 / 11 | 117 | 10 |
| listeners, utilities | 9 | 4 / 4 / 9 | 54 | 9 |
| actions | 9 | 1 / 1 / 3 | 45 | 8 |
| memory | 8 | 5 / 8 / 8 | 71 | 8 |
| broadphase | 4 | 4 / 4 / 4 | 25 | 7 |
| contact managers | 4 | 2 / 4 / 4 | 34 | 4 |
| base objects | 3 | 1 / 1 / 1 | 174 | 24 |
| other (`hkpLinearParametricCurve`) | 1 | 0 / 0 / 0 | 13 | 3 |

Only 12 of 43 agent classes are ever built: the agent table (sphere-sphere, box-box, capsule, GSK, MOPP, list, transform,
triangle...) is registered by the dispatcher, so the unbuilt ones may still be reached through the table [inf].
Of the 9 action classes only 3 are built; the game uses its own `cUndoArtificialGravityAction` and a mouse-spring action
(type-info stub).

### 4. The world: `cPhysicsManager`

The Havok world lives in the physics manager at `+0xc018` (stored by `0x53a110`; the constructor `0x53a040` and
destructor `0x53af80` store zero) [obs]. `0x53b0d0` initialises the manager in labelled stages (`world`, `threading`,
`debugging`, `therest`, each bracketed by the same logging stub `0x56a680` with the string `<stage>.cPhysicsManager`).

```mermaid
flowchart TD
  I["0x53b0d0 init"] --> W["0x53a110 world<br/>hkpWorldCinfo 0x634190<br/>cinfo+0xbd: 2 -> 3<br/>hkpWorld ctor 0x62c5c0"]
  W --> T["install cHavokToiResourceManager<br/>world.simulation+0x3c"]
  I --> L["0x53aa20 listeners<br/>0x53c6f0 collision callback manager"]
  I --> TH["0x539e30 worker-thread pool (0x500 bytes)"]
  I --> D["0x53ace0 visual debugger (flag gated)"]
  W --> C["hkpWorld ctor builds:<br/>hkpMultiThreadedSimulation 0x638a50<br/>hkpCollisionDispatcher 0x611120<br/>hkpDefaultWorldMaintenanceMgr 0x642f50<br/>hkpBroadPhaseBorder 0x6433d0<br/>hkpSimulationIsland 0x6426f0"]
```

- **Simulation type.** The `hkpWorldCinfo` constructor writes `2` at `cinfo+0xbd`; `0x53a110` overwrites it with `3`
  (`mov byte [esp+0xcd],3`) [obs]. **[inf]** In the 5.5 enumeration these are continuous (2) and multithreaded (3),
  which agrees with the world constructor building `hkpMultiThreadedSimulation`. The world is therefore
  **multithreaded** with continuous collision.
- **World size.** `0x634060` receives the constant 7000.0 (`0xbca574`) [obs on the value]; **[inf]** the broadphase world
  size in metres. Gravity is `(0, -0.0 - tweak, 0)` where the tweak is read through the pointer `0xd710ac` [obs]; the
  value is [?].
- **TOI.** The studio subclass `cHavokToiResourceManager` (ctor `0x5409f0`, vtable `0xbcb0f8`) replaces the default
  manager stored at `simulation+0x3c`; each step first clears its event queue (`0x5405e0`) [obs].
- **Step.** `0x53a390(dt, ...)` (the step of `docs/review/03-main-loop.md` §7) clears the TOI queue, calls `0x629800`
  (a tail `jmp` to `0x638000`, a one-field setter), then **wakes the worker threads** with `ReleaseSemaphore`
  (`0x673e80` -> `0x667480`) and **joins** them with `WaitForSingleObject` (`0x673ee0` -> `0x667470`) [obs]. The pool
  object (`manager+0xc024`, built by `0x53ec60`) holds the thread count at `+0x178`. The calls into
  `hkpWorld::stepMultithreaded` itself happen in the worker threads [inf]; the thread procedure is not traced [?].
- **Queries.** `hkpSimpleWorldRayCaster` is built by `0x79e890` only, which is called by 13 game functions (among them
  `0x4c1360` and the inspection ray `0x53a580` with its log lines "inspection raycast: ..."; roles of the others [?]). Two functions
  (`0xaab140`, `0xaaf180`) build an `hkpClosestCdPointCollector` on the stack [obs].

### 5. Rigid bodies, broadphase, solver

- **Rigid bodies.** `hkpRigidBody`'s constructor `0x631310` is called by game code at `0x7ac530`, `0x81f2e0`, `0x7d4020`,
  `0x7d96c0`, `0x830da0`, `0x8cfa70` [obs]; data-driven bodies (7,389 in the packfiles, `docs/16`) are built by the
  packfile loader through the type-info registry. The game adds its own phantoms (`cFixRigidBodiesPhantom` on
  `hkpAabbPhantom`, `cHavokPhantomCallbackShape`).
- **Broadphase.** `hkpBroadPhaseBorder` (`0x6433d0`) is built by the world constructor. The sweep-and-prune broadphase class
  itself has no RTTI (not polymorphic), so it is invisible here [inf]; all four broadphase classes are built under every bound.
- **Solver.** There is no solver class in the RTTI either. What is visible: `hkpSimpleContactConstraintData` is built
  (`0x63bff0`, `0x65bf50`) and the contact managers (`hkpSimpleConstraintContactMgr`, `hkpReportContactMgr`,
  `hkpNullContactMgr`) are all built [obs], so the contact solver runs as part of `hkpWorld` [inf]. Its settings (tau,
  damping, iterations) are cinfo fields of which only the simulation type is identified [?].
- **Constraints.** `hkpConstraintInstance`'s constructor `0x643d00` is called by game code (`0x7d98f0`, `0xadcae0`) [obs].
  No packfile holds a constraint instance (docs/16), so constraints are created by code; the studio defines two
  constraint data types, `cConeAndTwistConstraintData` and `cUniversalJointData`, deriving straight from
  `hkpConstraintData` instead of using Havok's ragdoll/hinge data [obs].
- **Data side.** The 193 packfiles name 57 `hkp*` classes (reflection included), 28 of which have a vtable in the exe [obs].
  Shapes in data: convex vertices, box, sphere, convex transform/translate, MOPP + extended mesh, list, cylinder,
  BV shape (docs/16).

### 6. The vehicle kit is linked, not built

This corrects the inference of the T2 update above and in `docs/19` §4.B.

- The 14 classes (`hkpVehicleData`, `hkpVehicleInstance`, the eight `hkpVehicleDefault*`, `hkpVehicleRaycastWheelCollide`,
  `hkpVehicleDriverInputAnalogStatus`, `hkpTyremarksInfo`, `hkpTyremarksWheel`) occupy one contiguous block
  `0x68cb10..0x69279a`: **88 functions, 21,131 bytes** [obs].
- That block has **exactly one entry from outside**, by call, tail jump, immediate or data word: the type-info stub
  `0xb79080`, which calls `0x691310` [obs]. Their constructors have no caller, and their addresses appear nowhere in the
  file except in vtables.
- No vehicle-kit vtable is stored by code outside the block, except the dummy built by that stub.
- None of the 14 class names appears in the class-name section of any of the 193 packfiles, not even as reflection [obs].
- The game's `cRejectRaycastChassisListener` (two namespaces) derives from `hkpPhantomOverlapListener`, not from the kit's
  `hkpRejectRayChassisListener` [obs]: the chassis-raycast filter is the studio's.
- The visual-debugger switch `Physics/HavokVDB/Vehicles` would register an `hkpVehicleViewer` for objects that are
  never built.

**Conclusion [obs for the code, inf for the reading]:** the vehicle model is not run by Havok's kit. The tuning file
keeps the kit's member names (`docs/19`), which points to a data layout inherited from the kit's design, with the dynamics
reimplemented in the studio layer (`VehiclePhysics::`, `docs/19`). The type-info stub keeps the kit's wheel-collide class
loadable from a packfile, but no packfile carries it. **For the port: the suspension, transmission, brake and steering
code of Havok does not have to be reproduced; the studio's own model does (`docs/19`).**

### 7. Debug-only parts

- `0x53ace0` starts the Havok **visual debugger** (log "Havok hkVisualDebugger Initialized", port `0x61a9` = 25001) and
  registers up to 17 viewers, each behind a tweak variable `Physics/HavokVDB/<name>` (BroadPhase, MidPhase, constraints,
  convexRadius, contact points active / inactive / TOI, RB inertia tensor, RB center of mass, Mouse Picking, Phantoms,
  Shapes, Simulation Islands, Swept Transforms, Vehicles, WorldMemory, WorldSnapshot). Fifteen default to 0; **WorldMemory
  and WorldSnapshot default to 1** in the file [obs]. Whether the debugger is created at all in a retail run depends on
  the mode field `param+0x10` being 2 or 3 [obs on the test], its runtime value [?].
- `0x539d40` saves a **world snapshot** to `d:\Havoksnapshot` through `hkpHavokSnapshot`, called only by the step `0x53a390`
  behind the tweak `MGF/HavokSnapshotSavable` (default 0) [obs]. Effectively dead in retail.

### 8. Home-made layers over Havok

Twenty-nine non-Havok classes derive from an `hk*` class, twenty of them the studio's `c*` classes [obs]:

| Studio class | Havok base | Replaces or extends |
|---|---|---|
| `cCollisionFilter` | `hkpGroupFilter` (and four filter interfaces) | the collision matrix of `docs/19` |
| `cCollisionCallbackManager`, `cCollisionTimelineListener` | `hkpCollisionListener` | contact callbacks, powerplay timelines |
| `cHavokToiResourceManager` | `hkpToiResourceMgr` | continuous-collision resource policy |
| `cSSHavokBinaryPackfileReader` | `hkBinaryPackfileReader` | the `.hkx` reader |
| `cThreadMemoryNoOverflow`, `cHavokMemoryWatchdog` | `hkThreadMemory`, `hkWorldMemoryAvailableWatchDog` | Havok memory policy |
| `cUndoArtificialGravityAction` | `hkpUnaryAction` | per-body gravity compensation |
| `cFixRigidBodiesPhantom`, `cHavokPhantomCallbackShape` | `hkpAabbPhantom`, `hkpPhantomCallbackShape` | triggers and area queries |
| `cConeAndTwistConstraintData`, `cUniversalJointData` | `hkpConstraintData` | ragdoll-like joints |
| `cHavokBreakOffPartsListener` | `hkpBreakOffPartsListener` | detachable parts |
| `cSingleBodiesActivationListener`, `cCompoundBodiesActivationListener` | `hkpEntityActivationListener` | activation tracking |
| `cRejectRaycastChassisListener` x2 | `hkpPhantomOverlapListener` | chassis raycast rejection (instead of the kit's) |
| `cHavokPoseUserDataControl` | `hkaDefaultAnimationControl` | animated physics objects (Havok Animation) |

Havok Animation is linked (`hka*` has no vtable in the RTTI list) but only `cHavokPoseUserDataControl` uses it, and 14
packfiles carry `hkaSkeleton` and `hkaSplineSkeletalAnimation` data [obs].

### 9. Dead or unused code (bounded)

- **At least 2,019 functions / 592,493 bytes of the 4,434 are never referenced from the game** (bound C complement) [obs as
  a bound]. By module: the vehicle kit (88 functions, 21 KB) with certainty [obs]; 31 of 43 agent classes and 29 of 32
  viewer classes never built; 6 of 9 actions; hierarchy-only classes (`hkpTyremarks*`...).
- The hkVisualDebugger and snapshot code is reachable but switched off by default (§7).
- `hkpMultiThreadedSimulation` is used while `hkpSimulation` (single-threaded) is built only as its base [inf].

### 10. What the port must reproduce

1. A **multithreaded continuous** rigid-body world with the cinfo defaults of `0x634190` plus the overrides of `0x53a110`;
   the solver, broadphase and agents are Havok's behaviour, to be matched by trace comparison (see §3 above),
   not by line-for-line transcription.
2. The studio layer on top (§8), which carries the game's feel: collision filter, callbacks, TOI manager, break-off.
3. Shapes as stored in the packfiles (docs/16); constraints created by code with the two home-made types.
4. **Not** needed: Havok's vehicle kit, the visual debugger, the snapshot writer, most actions, 31 agent classes' worth of
   narrow-phase pairs not exercised by the shapes in the data [inf; to be confirmed against the pairs that occur].

### 11. What is not known yet

- Which `hkpWorldCinfo` fields the game overrides besides the simulation type (offsets `+0x64`, `+0xc4`, `+0xa4`,
  `+0xa8`, `+0xbc`, `+0xc0` are written from `0x53a110`; names and meanings [?]).
- The worker-thread procedure and the exact call into `stepMultithreaded`; the thread count.
- The actual contact-solver parameters (tau, damping, iterations) and the broadphase configuration.
- The run-time value of the debugger mode field (`param+0x10`) and who sets the 17 switches.
- How the packfile loader obtains vtables for classes without a type-info stub; whether classes missing from the stub
  list are registered by another table [?].
- Which narrow-phase agent pairs occur in play (the agent table is filled by the dispatcher, not traced).
- Vehicle dynamics: where the studio's equivalents of the kit's suspension/transmission sit (`docs/19` track).
- The 76 entry functions whose callers are outside the system closure: live or dead game code?

### 12. Checks

`specs/checks/check_havok_usage.py`: block delimitation, entry surface and bounds A/B/C, module table, `cPhysicsManager`
facts (world, simulation type, TOI, step, debugger, snapshot), queries, the vehicle block's single entry, derived classes.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| How big is Havok in the executable? | 4,434 functions, 1.29 MiB, 17 % of `.text`, in two blocks; 288 `hk*` classes | [obs] |
| Can the `.hkx` data be read without the code? | yes: 193 packfiles, 102,058 objects, reflection embedded | [obs] |
| Does Havok's vehicle kit drive the cars? | no: 14 classes linked, never constructed, one outside entry (a type-info stub) | [obs] |
| What carries the feel of the game? | the studio layer: collision filter, callbacks, TOI manager, break-off, home-made joints | [obs] for the classes, [inf] for the role |
| How much of Havok is dead weight? | at least 2,019 functions / 592,493 bytes are never referenced from game code (a bound) | [obs, as a bound] |
| What must the port reproduce? | a multithreaded continuous world, matched by trace comparison, plus the studio layer; not the vehicle kit | [inf] |
| May the decompiled code be relied on? | yes, for a project that stays local and personal | decision |

**What is not known yet.** The open items are listed in §11: the cinfo overrides, the worker-thread procedure, the solver parameters, the narrow-phase pairs that occur in play, and the 76 entry functions whose callers lie outside the system closure.
