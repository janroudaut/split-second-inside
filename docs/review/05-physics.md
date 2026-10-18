# Chapter 5 — Physics: Havok and its in-house layer

**The question.** The game links Havok 5.5 and puts about thirty classes of its own around it. What does that layer *do*: how is the world built
and stepped, what decides that two bodies collide, what happens on a contact, how are triggers, breakable furniture and time-of-impact
(TOI) events handled, and how much memory and how many objects does each of these use? And, for a port: which of it is Havok's default
behaviour (to be taken from a physics engine) and which is the game's own (to be reproduced exactly)?

**Marks.** **[obs]** = measured by [`specs/checks/check_physics_rest.py`](../../specs/checks/check_physics_rest.py) (114 assertions, under
2 s) or by one of the older checks named in the text; **[inf]** = inferred from decompiler output, Havok's known structure or names, not locked
by a check; **[?]** = unknown. Pseudo-code is decompiler output (Ghidra), not original source. Function names are the ones Ghidra invents
(`FUN_…`) except where RTTI or a string gives a class. Names such as `hkpWorld::setCollisionFilter` are *Havok 5.5 API names assigned from
structure* (called with the Havok argument shape, in the Havok class layout); the exe carries almost no Havok symbols, so these names are
**[inf]** unless a string or a reflection table pins them.

This chapter combines [docs/12](../12-havok.md) (scale and strategy), [docs/13](../13-in-house-physics-layer.md) (rewind, see chapter 7),
[docs/16](../16-havok-packfiles.md) (level packfiles) and [docs/19](../19-vehicle-collisions.md) (chassis collisions, see chapter 6), and adds the
rest of the `Physics::` layer.

---

## 1. The answers in one table

| Question | Answer | Mark |
|---|---|---|
| Where does physics start? | `0x4a9200` (game bring-up): a config of mode 0 (shipping), a **Havok heap** (`0x53b760`, 12,062,719 bytes by default), a 4-byte **gravity holder** (`0x7aecd0`), then the 0xc0d0-byte **`cPhysicsManager`** (`0x53a040`, init `0x53b0d0`) | [obs] order and sizes, [inf] that mode 0 is the shipping mode |
| What is the Havok world? | an `hkpWorld` built from an `hkpWorldCinfo` whose 42-member reflection table is in the exe: **multithreaded simulation type (3)**, broad phase ±3500, collision tolerance 0.05, solver **8 iterations, tau 0.9, damping 1.1**, TOI queue 100, deactivation and islands on | [obs] values, [inf] "multithreaded = 3" from the enum order |
| What is the gravity? | the **shipped file sets 16.0**, not 9.81 (the variable's default); each vehicle gets an action that adds `(G − 9.81) × mass` upward | [obs] formula and file, [inf] net effect on a vehicle |
| Who steps the world? | not the game thread: `0x53a390` releases a semaphore (`0x673e80`) that wakes **one Havok worker thread** (`0x674250`) and waits for it (`0x673ee0`); a step is therefore **synchronous** for the game | [obs] structure, [inf] the Havok names |
| How is "who collides with whom" decided? | `cCollisionFilter` **is an `hkpGroupFilter`**: a 32-entry layer table (153 colliding pairs, replayed from `0x7da200`) plus system-group rules, plus one game rule: a layer-9 body whose shape is type 0xb is filtered by its **sub-shape's** info | [obs] |
| What happens on a contact? | the game's `cCollisionCallbackManager` (an `hkpCollisionListener`) handles only contacts where a body has owner kind **0x12** (a vehicle); it keeps **256 event slots of 0xc0 bytes** and calls the registered `cCollisionCallbackInstance`: filter (slot 5) and response (slot 1) on add, event (slot 2) on confirm, reaction (slot 4) on remove | [obs] |
| Where do FX / sound timelines on impacts come from? | `cCollisionTimelineListener`: contacts where a body is furniture (kinds 0xf/0x10) or kind 0x11 are queued as **0x60-byte records, 1024 at most**, under a spin lock | [obs] queue, [inf] consumer |
| Triggers? | **256 `cHavokTrigger` of 0xb0 bytes**; phantoms built at level load from the packfile's `HavokTrigger…ExportUserData` objects, wrapped in a callback shape (type 0x1d) that queues **128 enter + 128 leave** pairs; triggers sit on filter layer **10** | [obs] |
| Breakable furniture? | single / compound body managers (0x2458 / 0x28d0 bytes), an `hkpBreakOffPartsListener`, activation listeners that flip a **byte per body** (paged table, ids of 26 bits), and a memory watchdog that makes the substep **reclaim up to 50 pieces** | [obs] |
| TOI? | an `hkpToiResourceMgr` of the game: 16 per-body histories, a 128 KiB budget per solve, a **rejection test** (≤ 4 per body, dot > 0.8, time epsilon 0.004) and a **solver-effort schedule** (above 18 TOIs per step: (0,1); above 12: (1,2); else (3,4)) | [obs] |
| Pools and sizes? | see §10: 32 vehicles, 256 contact events, 1024 timeline records, 256 triggers, 128+128 phantom events, 100 fix-phantom slots, 16 barrels, 16 TOI histories, an 11.5 MiB Havok heap… | [obs] |
| What is dead? | the three `HavokThreads` counts, the whole VDB / profiler machinery in shipping mode, three profiler stubs, the ray-cast worker group (0 threads) | [obs] guards and counts, [inf] "shipping mode" |

---

## 2. Havok in the executable

### 2.1 What is linked

**[obs]** The exe holds the Havok build tag `Havok-5.5.0-r1` (`0xbfdb90`, `0xc0056c`), the string `** Havok libs built with version [` in
`hkpWorld.cpp` (`0xbe9960`) and the version-check argument `0xc544` passed to the world constructor `0x62c5c0` at `0x53a243`. Havok's source
paths (`c:/projects/ss_dev_quick_tests/contrib/Havok/Havok550/Physics/…`) survive in assertion strings.

**[obs]** RTTI census (`rtti-all.txt`, rule: class name starts with `hk`): **272 names, 225 of them `hkp…`** (physics), 47 others; 298 names
contain `hk`. The figures 288 / 241 of docs/12 are not reproduced by this rule (mistakes log); [chapter 14](14-middleware.md) §2 and `check_havok_usage.py` still quote 288, a
different count (classes that own a virtual table, `?$hk` template instantiations included), so the two numbers describe two sets and the 16 classes between them are not itemised **[?]**. The simulation class is
**`hkpMultiThreadedSimulation`** (vtable `0xbf1e5c`), its three broad-phase listener classes are linked, the vehicle kit has 13
`hkpVehicle*` class names (docs/12), 14 classes with the two `hkpTyremarks*` ones, linked but never constructed ([chapter 6](06-driving-and-collisions.md) §1, [chapter 14](14-middleware.md) §3), and Havok Animation is present (spline, wavelet, delta-compressed animations; docs/16 counts 14 level files that
carry them).

> **Dig: the evaluation-key messages.** The retail exe still contains Havok's licence strings (`Havok Physics evaluation key has expired or is
> invalid`, `0xbfde30`; the same for Animation, `0xbfd348`) *[obs, `check_physics_rest.py`]*. Statically linked middleware of the time
> carried its licence check even in a licensed build, behind a flag *[ctx?]*.

### 2.2 The in-house layer

```mermaid
flowchart TB
    G["Game: vehicles, powerplays, AI, rewind"] --> M
    subgraph M["cPhysicsManager 0xc0d0 bytes, 0x53a040"]
        direction TB
        F["cCollisionFilter 0x110<br/>hkpGroupFilter"]
        CB["cCollisionCallbackManager 0x44<br/>hkpCollisionListener"]
        TL["cCollisionTimelineListener 0x18040<br/>hkpCollisionListener"]
        PL["post-collide / post-simulation<br/>listeners 8 bytes"]
        TOI["cHavokToiResourceManager 0xb20<br/>hkpToiResourceMgr"]
        JP["job pool 0x500<br/>ray-cast and task workers"]
        WD["cHavokMemoryWatchdog<br/>hkWorldMemoryAvailableWatchDog"]
    end
    FB["FurnitureBodies 0x7ae630<br/>singles 0x2458, compounds 0x28d0,<br/>break-off and activation listeners"]
    TR["Triggers 256 x 0xb0 and<br/>cHavokPhantomCallbackShape"]
    M --> W["hkpWorld, multithreaded simulation"]
    FB --> W
    TR --> W
    W --> SP["Havok step worker 0x674250"]
    PK["level .w57 packfiles<br/>cSSHavokBinaryPackfileReader"] --> W
```

The 31 `Physics::`, `VehiclePhysics::`, `VehicleKeyframedPhysics::` and `HavokExtensions::` classes of docs/12 split into: rewind managers (chapter 7),
vehicle callbacks (chapter 6), the filter, callbacks and timeline listener (§5–6), triggers and phantoms (§7), furniture (§8), TOI (§9), pools
and memory (§3, §10), packfile reader, and two custom constraint types. **[obs]** `HavokExtensions::cConeAndTwistConstraintData` and
`cUniversalJointData` are the studio's own `hkpConstraintData` subclasses (12 virtual slots each, each built from one vehicle-side function,
`0xad82f0` and `0xad8920`); the `Vehicle::cConeAndTwistData` / `cUniversalJointConstraintData` classes wrap them as dynamic-part joints.

### 2.3 What the level files feed it

**[obs]** The 193 `.w57` level packfiles (docs/16) carry the export classes this layer consumes, in this many files: trigger phantom containers
**14**, trigger systems **19**, area-of-effect containers **19**, furniture objects **16**, respot boxes **10**, animated systems **14**,
`SingleBody_UD` **27**, `CompoundBody_UD` **16**. docs/16 found no `hkpPhantom`, `hkpConstraintInstance` or `hkpAction` *instances* in the files:
phantoms and actions are created at run time from the export data (§7).

---

## 3. Bring-up: the manager, the heap and the start modes

```mermaid
flowchart TB
    A["0x4a9200 game bring-up"] --> C["config 0x2c bytes, zeroed<br/>0x53bfb0 fills it by start mode"]
    C --> H["Havok heap object 0x24 bytes<br/>ctor 0x53b760, stored in game+0xa8"]
    H --> GR["gravity holder 4 bytes<br/>0x7aecd0 reads ArtificialGravity.params"]
    GR --> M["cPhysicsManager 0xc0d0 bytes<br/>ctor 0x53a040 stored in game+0xac"]
    M --> T["type matrix fill 0x7d9b20<br/>256 event slots cleared"]
    T --> I["init 0x53b0d0"]
    I --> W["world 0x53a110"]
    W --> FI["filter 0x53aa20"]
    FI --> LI["listeners 0x539dd0, 0x539f20"]
    LI --> DB["4 dummy bodies 0x7d96c0"]
    DB --> JP["job pool 0x539e30"]
    JP --> VD["VDB 0x53ace0, replay 0x539ea0<br/>only in debug modes"]
    VD --> WT["world table 0x53ac60, buffers 0x53dac0"]
```

**[obs]** The order of `0x4a9200` is: config builder, heap, gravity holder, manager constructor, manager init; the manager constructor clears
**256 contact-event slots of 0xc0 bytes** (from `+0x10`) and runs `0x7d9b20`, the function that fills the 32×32 collision-type matrix of docs/19. The
init (`0x53b0d0`) calls, in this order, the world builder, the filter, the two listener holders, the dummy bodies, the job pool, the debug
objects, the world table and the path buffers, bracketed by the profiler markers `world.`, `threading.`, `debugging.`, `therest.cPhysicsManager`.

### 3.1 The manager's layout (offsets in the `cPhysicsManager` object)

| Offset | Content | Mark |
|---|---|---|
| `+0x10` .. `+0xc010` | 256 contact-event slots × 0xc0 bytes (in-use byte at slot+0x84, id at slot+0xa8) | [obs] |
| `+0xc010` | listener holder (8 bytes): post-collide and post-simulation listeners (`0x53e170`) | [obs] |
| `+0xc014` | `cCollisionTimelineListener` (0x18040 bytes) | [obs] |
| `+0xc018` | the `hkpWorld` | [obs] |
| `+0xc01c`, `+0xc020` | physics context (0x84 bytes) and visual debugger (0x90 bytes), built in debug modes only | [inf] sizes read from the decompiled allocations, [obs] mode guard |
| `+0xc024` | job pool (0x500 bytes) holding the step-thread pool at `[+0xc024][0]` | [obs] |
| `+0xc028` | 0x1144-byte object built only when cfg+0x10 = 1 (profiler mode) | [obs] |
| `+0xc02c` | `cCollisionFilter` | [obs] |
| `+0xc030` | `cCollisionCallbackManager` | [obs] |
| `+0xc034` | start mode (0..3) | [obs] |
| `+0xc0c4` | path buffers (0x430 bytes: two 256-byte strings) | [obs] size |
| `+0xc0cc` | four dummy rigid bodies | [obs] |

### 3.2 Start modes and the Havok heap

`0x53bfb0` fills the config from a string compared with `"profiler"`, `"VDB_lite"` and `"VDB_full"`. **[obs]** The string is the tweak variable
`game_setup/havok_tool` (`0xd73ecc`, a string, empty by default), falling back to the global `0xd728f0`; no shipped `.params` file sets it. The
shipping mode is therefore **mode 0** unless the variable is set at run time **[inf]**.

| Mode | String | Heap block (`+0x14`) | main stack (`+0x1c`) | worker stack (`+0x20`) [inf] | `+0x24` [?] | `+0x18` (watchdog threshold) [inf] | `+0x28` |
|---|---|---|---|---|---|---|---|
| **0** (shipping) | none | **0x700000** (7 MiB) | 0x80000 | 0x60000 | 0x100000 | 0x200000 | 0 |
| 1 | `profiler` | 0x1200000 | 0x200000 | 0x100000 | 0x100000 | 0x400 | 1 |
| 2 | `VDB_lite` | 0x1e00000 | 0x200000 | 0x200000 | 0x200000 | 0x100000 | 1 |
| 3 | `VDB_full` | 0x2800000 | 0x300000 | 0x300000 | 0x300000 | 0x100000 | 1 |

**[obs]** The heap is `(count − 1) × cfg[+0x20] + cfg[+0x14] + cfg[+0x1c] + 0x401000 + [0xd18b88]` bytes (`[0xd18b88]` = −1), logged as
`HAVOK HEAP: SHIPPING VERSION (blocksize=%d)`; in mode 0 that is **0xb80fff = 12,062,719 bytes**. The 0x24-byte heap object holds the block
(`+0`), its size (`+4`), the watchdog threshold (`+8`), a large-block allocator (0x18 bytes), a free-list memory manager (0xc38 bytes), a
thread-memory object (0x330 bytes), a stack of cfg+0x1c bytes and the watchdog (0x10 bytes). **[inf]** The class names (`hkLargeBlockAllocator`,
`hkFreeListMemory`, `hkThreadMemory`) come from the Havok structure; the `0x401000` term is a fixed overhead whose purpose is unknown.

The loading threads use a second kind of Havok thread memory, `cThreadMemoryNoOverflow` (`hkThreadMemory`), made by `0x53ba00` (tag `0x484b544d`) at
`0x414593`. **[obs]** That call is a raw `rel32` that `calls.tsv` does not contain: the class looks unused in the call graph but is live.

---

## 4. The world

### 4.1 Its configuration

The `hkpWorldCinfo` is built by the Havok constructor `0x634190`, overridden by `0x53a110` and by two helpers (`0x634060` sets the AABB,
`0x634090` the solver entry). **[obs]** The exe contains the class's reflection table (42 members, `gravity` at `+0x10` … `frameMarkerPsiSnap` at `+0xc8`),
so the replay below (a small x86/x87/SSE emulator inside the check) names every field it writes.

| Member | Value | Constructor default (`0x634190`) | Mark |
|---|---|---|---|
| `simulationType` | **3** (`SIMULATION_TYPE_MULTITHREADED`: the four enum strings are consecutive at `0xbeec10`) | 2 | [obs] value, [inf] enum order |
| `broadPhaseWorldAabb` | **±3500** on each axis (`0x634060(7000.0)`) | ±500 | [obs] |
| `collisionTolerance` | **0.05** | 0.1 | [obs] |
| `expectedMaxLinearVelocity` | 200 | 200 | [obs] |
| `expectedMinPsiDeltaTime` | 1/30 | 1/30 | [obs] |
| `sizeOfToiEventQueue` | **100** | 250 | [obs] |
| `solverTau`, `solverDamp`, `solverIterations` | **0.9, 1.1, 8** (`SOLVER_TYPE_8ITERS_HARD`) | 0.6, 1.0, 4 | [obs] |
| `enableDeactivation`, `enableSimulationIslands` | on, on | on, on | [obs] |
| `minDesiredIslandSize` | **8** | 64 | [obs] |
| `deactivationReferenceDistance` | **0.1** | 0.02 | [obs] |
| `enableToiWeldRejection` | **on** | off | [obs] |
| `iterativeLinearCastEarlyOutDistance`, `…MaxIterations` | **0.005**, 20 | 0.01, 20 | [obs] |
| `toiCollisionResponseRotateNormal` | **0** | 0.2 | [obs] |
| `processToisMultithreaded`, `processActionsInSingleThread` | on, on | on, on | [obs] |
| `snapCollisionToConvexEdgeThreshold`, `…Concave…` | 0.524 (30°), 0.698 (40°) | same | [obs] |
| `broadPhaseBorderBehaviour` | 1 | 0 | [obs] value |
| `memoryWatchDog` | the `cHavokMemoryWatchdog` (pointer set at run time) | none | [obs] |
| `collisionFilter` | none at creation; installed by `0x7da200` (`setCollisionFilter`, §5) | none | [obs] |
| `highFrequencyDeactivationPeriod`, `lowFrequencyDeactivationPeriod` | **not written** by the constructor nor by `0x53a110` | | [obs] absence, [?] effect |

The solver type is the tweak `Physics/SolverType/SolverType` (variable `0xd18b64`, enum, default 8); no shipped `.params` file sets it. The world is
created through `0x62c5c0` with the version-check argument `0xc544`; the 0x310-byte world object lives at `+0xc018`.

### 4.2 Gravity

```mermaid
flowchart LR
    F["ArtificialGravity.params<br/>Gravity = 16.0"] -->|"0x7aecd0 loads it"| V["tweak 0xd37b30<br/>default 9.81, range 0..49.05"]
    V --> H["gravity holder, 4 bytes<br/>pointer 0xd710ac"]
    H -->|"cinfo gravity y = minus G"| WG["world gravity 0,-16,0"]
    H -->|"every substep 0x7aedb0:<br/>if the tweak changed, setGravity"| WG
    H --> U["per vehicle: cUndoArtificialGravityAction<br/>force 0, (G - 9.81) x mass, 0"]
    U --> VB["chassis rigid body"]
```

**[obs]** The holder is built before the world (`0x4a9200` order). Its constructor loads `Generic/Params/ArtificialGravity.params`
(`0xabc460`, which looks like the `.params` parser: a jump table over token kinds **[inf]**), copies the tweak `Physics/ArtificialGravity/Gravity` into `[holder]` and logs
`Gravity is %f`. The **shipped file sets `Gravity = 16.0`** (range 0 to 49.05, i.e. 5 g), so the Havok world's gravity is **−16 m/s²**.
`0x7aedb0`, called every substep, rewrites the world gravity when the tweak changes (live tuning).

**[obs]** `cUndoArtificialGravityAction` (an `hkpUnaryAction`, vtable `0xc16a04`, apply slot `0x7aec00`) is created once per vehicle by `0x8bcf60` (at
`0x8bd034`, with the chassis body `[vehicle+0x584]`), stored at `vehicle+0x1930` and added to the world (`0x62e7c0`). Every step it computes the force
`(0, (G − 9.81) × m, 0, 0)` with `G` read through the holder pointer and `m = 1 / inverseMass` (`0x629150`), and passes it to the body's motion through
virtual slot `+0x58`. **[inf]** That slot is `applyForce(dt, force)`, so with G = 16 a vehicle receives an upward force of `6.19 m` and **feels 9.81**
while every other dynamic body (furniture, debris, barrels) falls at 16 m/s². **[?]** The Nemesis truck model (`0x7d4740`, §11; chapter 6b §1 corrects the earlier "arcade model of the cars" reading) also contains a
literal `9.81` in a velocity update; whether it adds to or replaces Havok's gravity is not resolved. The cars' own `9.81` uses are in chapter 6b.

### 4.3 Who steps the world, and on which thread

Chapter 3 listed `0x53a390` as the physics step but could not isolate a call to `hkpWorld::stepDeltaTime`. The answer is structural:

```mermaid
sequenceDiagram
    participant G as Game thread (substep)
    participant P as Step pool 0x6745c0
    participant W as Worker 0x674250
    G->>G: 0x5405e0 reset TOI counters
    G->>G: 0x629800 clear a world field
    G->>P: 0x673e80(dt): store dt, raise stepping byte
    P->>W: ReleaseSemaphore per worker, then job semaphore
    G->>P: 0x673ee0: wait on the done semaphore
    W->>W: init step with dt 0x6297c0, jobs 0x6297e0, finish 0x62a1a0
    W->>W: or dispatch by job type 0x67ce90
    W-->>P: done
    P-->>G: wait returns
```

**[obs]** `0x53a390` begins with the TOI manager reset (`0x5405e0`), then `0x629800`, then `0x673e80(dt)` and `0x673ee0()` back to back on the object at
`[manager+0xc024][0]`. `0x673e80` stores dt at `[+4]`, raises a "stepping" byte (`+0x24`) and calls `0x667480` (`ReleaseSemaphore`) once per worker and once
more with the worker count; `0x673ee0` calls `0x667470` (`WaitForSingleObject`, infinite) once per worker, then clears the byte. The worker loop (`0x674250`)
calls `0x6297c0(dt)`, `0x6297e0` and `0x62a1a0` (which brackets the memory watchdog with the Havok timer `TtWatchDog:FreeMem`) or, in the other
state, `0x67ce90`, a **dispatch over a 101-entry handler table indexed by job type** (types 0..0x64). The pool (`0x6745c0`) starts `min(count, 6)` workers
through the thread wrapper `0x662420`; the count is `cfg+8`, which `0x53bfb0` sets to **1** in every mode.
**[inf]** The three calls are Havok's `initMtStep`, `getNextJob`/process and `finishMtStep` of `hkpMultiThreadedSimulation`. The consequence is solid
either way: **the game thread blocks while one Havok worker steps the world with `dt` = the substep's 1/60 s**; a port can step its physics synchronously.

### 4.4 The game's own job pool

`0x53ec60` (built by `0x539e30`, kept at `+0xc024`) is a second thread pool, home-made: **[obs]** `+0x18 = cfg+8`, `+0x1c = cfg+8 − 1` ray-cast workers
(entry `0x540ff0`), `+0x20` = the tweak `Physics/Debug/num Asynch anim threads` (`0xd18ef8`, default 1) task workers (entry `0x540e60`); the six
per-thread entries `0xd7443c, 0xd18ec0 … 0xd18ee0` are read by it. With `cfg+8 = 1` that is **0 ray-cast workers and 1 task worker**. **[inf]** Read from the decompiled worker loops (not locked by a check): the ray-cast worker
transforms a ray into a collidable's local space and calls the shape's virtual ray cast (`+0x20`), the batch path for vehicle wheel rays (§11); the task worker
calls virtual slot `+0x10` of its registered task objects. **[?]** What the task objects are (the `num Asynch anim threads` name suggests Havok Animation).

---

## 5. Collision filtering

### 5.1 It is Havok's group filter

**[obs]** `Physics::cCollisionFilter` derives from `hkpGroupFilter`, `hkpCollisionFilter` and the four filter interfaces (RTTI hierarchy); it has five
vtables (4, 2, 4, 2, 2 slots; the collidable-collidable one overrides slot 0 with `0x7da120`). The base `isCollisionEnabled(infoA, infoB)` is `0x606050`:

- `info` bits **0–4** are the layer, bits **16–31** the system group, bits **5–9** a sub-system id and bits **10–14** a "don't collide with" sub-system id;
- if the two groups differ, or the group is 0: the answer is bit `layerB` of **`table[layerA]`** (32 words at `+0x34`);
- if the groups are equal and non-zero: the table is ignored; the answer is "no" when either sub-system id equals the other's don't-collide id, else "yes".

The base constructor (`0x606280`) sets all 32 words to `0xffffffff`; the game's constructor (`0x7d9ca0`) adds a system-group array at `+0x100`.

### 5.2 The layer table the game builds

`0x7da200` (called as `(world, 0x20)` from `0x53aa20`) is a straight line of **112 table operations** (`enable/disable pair`, `enable/disable bitfield`)
plus seven flag-guarded ones; its last act is the world's `setCollisionFilter`. The check **replays** it (like the type matrix of docs/19).

```mermaid
flowchart TB
    A["two collidables"] --> R["root collidables, owner offsets"]
    R --> S{"shape of A or B has type 0xb<br/>and info is exactly 9?"}
    S -->|"yes, 0x7da090"| K["take the sub-shape's filter info<br/>virtual call +0x10"]
    S -->|no| I["own infos"]
    K --> GF["hkpGroupFilter rule 0x606050"]
    I --> GF
    GF --> G{"same non-zero system group?"}
    G -->|yes| SS["sub-system ids decide"]
    G -->|no| T["layer table bit"]
    SS --> OUT["collide or not"]
    T --> OUT
```

**[obs]** Results of the replay with the static flag values: the table is **symmetric**; **153 unordered layer pairs** collide (self-pairs included); layer 0
collides with all 32; **layers 1, 18 and 20 collide with layer 0 only**. 32 system groups are pre-allocated (`0x7d9d90`: the array is resized to the argument 0x20
and filled with ids 1..32; the next free id is 32). Seven flags select pairs; their static values are five 1 (BSS-less `.data`) and two 0 (BSS):

| Flag (variable) | Tweak name | Effect | Static value |
|---|---|---|---|
| `0xd3c614` | `HavokVDB/AllowFurnitureCollisions` | 0 disables (2, 2) | 1 |
| `0xd3c61c` | `HavokVDB/Allow aoe debris collisions` | 0 disables (11, 16) | 1 |
| `0xd3c624` | `HavokVDB/Allow furniture debris collisions` | 0 disables (2, 16) | 1 |
| `0xd3c62c` | `Physics/Debug/EnableDynamicPartSelfCollision` | 1 enables (7, 7) | 1 |
| `0xd3c634` | `Physics/Debug/EnableDynamicPartsFurnitureCollision` | 1 enables (7, 2) | 1 |
| `0xd840c0` | `Physics/Debug/EnableDebrisSelfCollision` | 1 enables (16, 16) | 0 |
| `0xd840c8` | `Physics/Debug/EnableDebrisAoeCollision` | 1 enables (16, 11) | 0 |

**[obs]** The names of the flag tweaks give four layers a name **[inf]**: **2 = furniture, 7 = dynamic (vehicle) part, 11 = area-of-effect object, 16 = debris**. Flipping all seven
flags changes exactly five pairs: (2,2), (2,7), (2,16), (7,7), (16,16). No shipped `.params` file sets any of these tweaks (only
`artificialgravity.params` and `rigidbodies.params` touch `Physics`), so the static values are the game's values.

| Layer | Name | Partners (besides 0) | Types (docs/19) | Remarks |
|---|---|---|---|---|
| 0 | `DONT_ASSIGN_TO_ANYTHING` | all | | default layer, collides with everything |
| 1, 18, 20 | `NON_COLLIDABLE_RIGIDBODIES`, `ANIMATION_NON_COLLIDABLE`, `KEYFRAMED_RIGIDBODIES_NON_COLLIDABLE` | none | | collide with layer 0 only |
| 2 | `COLLIDABLE_RIGIDBODIES` | 2, 5, 6, 7, 9, 11, 15, 16, 17, 19, 21, 24, 25, 28, 30, 31 | 5:t3 9:t11 19:t12 24:t14 2:t13 | furniture (flag tweaks) |
| 3 | `CAR_VS_ENV_SKIN` | 9, 10, 11, 12, 13, 19, 24, 27 | 9:t2 19:t5 24:t10 27:t2 31:t9 | chassis skin **[obs]** |
| 4 | `CAR_VS_CAR_SKIN` | 4, 6, 29, 31 | 4:t1 6:t1 | vehicle vs vehicle |
| 5 | `CAR_VS_OBJECT_SKIN` | 2, 7, 16, 17 | 2:t3 7:t4 16:t4 17:t6 | |
| 6 | `CAR_CORE_SKIN` | 2, 4, 7, 9, 12, 13, 16, 17, 19, 24, 31 | 4:t1 6:t1 7:t8 9:t2 16:t4 19:t5 24:t10 | chassis skin; (6,6) not in the table |
| 7 | `DYNAMIC_CAR_PART` | 2, 5, 6, 7, 9, 17, 19, 28 | 5:t4 6:t8 | dynamic car part (flag tweaks) |
| 8 | `CARWHEELS` | 9, 19 | | filter info of the wheel-ray phantoms (docs/19, section C) **[obs]** |
| 9 | `ENVIRONMENT` | 2, 3, 6, 7, 8, 9, 14, 15, 16, 17, 21–26, 28, 29 | 2:t11 3:t2 6:t2 16:t18 24:t15 26:t2 | **environment**: the world mesh (the layer the 0x7da090 rule refers to) | |
| 10 | `TRIGGERBOX` | 3, 15, 21, 25, 26, 28 | | **triggers** (§7) |
| 11 | `AREA_OF_EFFECT` | 2, 3, 15, 21, 24, 25, 26, 28 | | **area of effect** |
| 12, 13 | `RESPOT_BOX`, `HANDLING_MODIFIER_BOX` | 3, 6, 26 | | identical partner sets |
| 14 | `CRASH_STATE_RAYCASTS` | 9, 17, 19, 24 | | |
| 15 | `FIX_RIGID_BODIES_PHANTOM` | 2, 9, 10, 11, 15, 16, 17, 19, 21, 24, 25, 28 | | filter info of the four dummy bodies and of the fix phantom |
| 16 | `DEBRIS_COLLIDABLE` | 2, 5, 6, 9, 15, 19, 24, 31 | 5:t4 6:t4 9:t18 | debris (flag tweaks) |
| 17 | `ANIMATION_COLLIDABLE` | 2, 5, 6, 7, 9, 14, 15, 19, 21–25, 28, 29 | 5:t6 | |
| 19 | `KEYFRAMED_RIGIDBODIES` | 2, 3, 6, 7, 8, 14–17, 21–26, 28, 29 | 2:t12 3:t5 6:t5 24:t16 26:t5 | |
| 21, 25 | unused, unused | 2, 9, 10, 11, 15, 17, 19, 21, 24, 25, 28 | | identical partner sets |
| 22 | `CAMERA_COLLISION` | 9, 17, 19, 24, 27, 31 | | |
| 23 | `CAMERA_LINEOFSIGHT` | 9, 17, 19, 24 | | |
| 24 | `CUSTOM_RIGIDBODIES` | 2, 3, 6, 9, 11, 14–17, 19, 21–26, 28, 29 | 2:t14 3:t10 6:t10 9:t15 19:t16 24:t17 26:t10 | |
| 26 | `CRASHINGCAR_VS_ENV_SKIN` | 9, 10, 11, 12, 13, 19, 24, 28 | 9:t2 19:t5 24:t10 28:t2 31:t9 | chassis skin **[obs]** |
| 27 | `DRIVE_TIME_MATERIAL` | 3, 22, 29 | 3:t2 | |
| 28 | `CRASH_TIME_MATERIAL` | 2, 7, 9, 10, 11, 15, 17, 19, 21, 24–26, 28 | 26:t2 | |
| 29 | `CAMERA_COLLISION_WITH_CARS` | 4, 9, 17, 19, 24, 27 | | |
| 30 | `NEMESIS_TRUCKS` | 2 | | |
| 31 | `NEMESIS_TRUCKS_VS_CAR_SKIN` | 2, 4, 6, 16, 22 | 3:t9 26:t9 | |

**[obs]** Cross-check with the docs/19 collision-type matrix (30 layer pairs have a type): **27 are enabled by this table; (3,31), (6,6) and (26,31) are not.**
**[?]** Such a pair can only reach the callback if the two bodies share a non-zero system group (the table is then not consulted) — or the entry is simply
dead. The types are unreachable otherwise.

**[obs]** Layers 3 and 26 have almost the same partners (they differ at 27 vs 28) and both meet the trigger layer 10 and the AoE layer 11; they are named `CAR_VS_ENV_SKIN` and `CRASHINGCAR_VS_ENV_SKIN` **[inf]** (the same skin before and in the crash state, docs/19). Layer 10 does **not** meet layers 4 or 6, so those are not the layers that trigger zones.

### 5.3 The layer-9 rule

`0x7da120` finds the root collidable of each side (following the parent chain), calls `0x7da090` and then either `0x606050` or `0x6060f0`. **[obs]** `0x7da090`:
when a collidable's shape has `m_type = 0xb` and its filter info is **exactly 9**, the info is replaced by the one the shape reports for the current sub-shape key
(a virtual call at `+0x10`). **[inf]** Layer 9 is the static world mesh; type 0xb is a shape collection; this lets individual triangles of the level carry
their own layer, using Havok's per-sub-shape filter info **[?]** (what the layers of the sub-shapes are in the level data is not examined).

---

## 6. Contacts and callbacks

### 6.1 The manager and the event pool

```mermaid
sequenceDiagram
    participant H as Havok contact
    participant M as cCollisionCallbackManager
    participant P as event pool, 256 x 0xc0
    participant I as cCollisionCallbackInstance
    H->>M: contactPointAdded 0x53cbd0
    M->>M: either owner kind 0x12 ?
    M->>P: 0x53a320 take a free slot, copy points and bodies
    M->>I: slot 5 filter (+0x14), if kept: slot 1 response (+4)
    H->>M: contactPointConfirmed 0x53ce90
    M->>I: slot 2 event (+8)
    H->>M: contactProcess 0x53cf60
    M->>I: slot 3 (+0xc, empty stub in both implementations)
    H->>M: contactPointRemoved 0x53c9d0
    M->>I: slot 4 reaction (+0x10), then free the slot
```

**[obs]** `cCollisionCallbackManager` is an `hkpCollisionListener` (5 slots: the four callbacks above plus the destructor `0x53c6d0`), created by `0x53c6f0` from the
manager init and stored at `+0xc030`. Each callback takes the lock `0x406400`, tests the **owner kind byte against 0x12 on both bodies** (the kind is the first byte
of the object pointed to by `owner+0xc`), and finds its event slot with `0x53a320` (added) or `0x53a350` (the others). The slot allocator scans **256 slots of 0xc0
bytes**; the lookup compares the id at `slot+0xa8`. The callback instance is found through the key stored at `body+0xc0` in a sorted container of the manager
(`0x53c5e0`). **[inf]** Kind 0x12 is the vehicle chassis (docs/19: kinds 1, 0xf, 0x10, 0x11, 0x12 appear in the type table's handlers).

**[obs]** `cCollisionCallbackInstance` has 6 slots, four of them the empty stub `0x8881c0`. The **chassis** instance overrides slots 0 (destructor), 1 (`0x8c6e10`, response),
2 (`0x8c7570`, event), 4 (`0x8c6760`, reaction) and 5 (`0x8c67f0`, filter); the **keyframed-truck** instance (`VehicleKeyframedPhysics`, vtable `0xc23fa0`) overrides
only slots 0 and 2. Their behaviour is chapter 6.

**[obs]** Two `cRejectRaycastChassisListener` classes (vehicle and keyframed-truck variants) are `hkpPhantomOverlapListener`s, each with two 3-slot vtables. **[inf]**
They keep the wheel-ray phantom (filter info 8, layer `CARWHEELS`) from reporting its own chassis: slot 0 (`0x8c4c00`, shared) sets the event's accept flag when the entering collidable is the chassis collidable the listener was given (docs/19, section C; `check_vehicle_tree_b.py`). The listener carries no angle rule.

### 6.2 Post-collide and post-simulation listeners

`0x53e170` creates two 0x10-byte listeners, `cWorldPostCollideListener` and `cWorldPostSimulationListener` (subclasses of the Havok listeners of the same names), and registers
them with the world (`0x62b300`, `0x62b2c0`). **[obs]** They are **empty**: their callback slots are the shared empty stubs (`0x8881c0`, `0x56a680`) and the only other slots are
destructor thunks (`0x53e150` and `0x53e160` do `sub ecx, 8 ; jmp` to the deleting destructors `0x53e230` / `0x53e280`). The hooks are left in place but unused.

**[inf]** `0x53a2e0` (→ `0x540bc0` → `0x53e750`) and `0x53a2f0` (→ `0x540c50`, which first waits through `0x53e430`) are the **dispatch and the wait of the ray-job queue**: they hand queued
0x30-byte ray records round-robin to the ray-cast workers' input arrays (`+0x494`) and reset the queue. With zero ray-cast workers (§4.4) the queue path is not
taken when the mode word `[0xd73ebc]` is 0 (§11, group 9) **[?]**.

### 6.3 The collision-timeline listener

**[obs]** `cCollisionTimelineListener` is another `hkpCollisionListener` with **one live slot** (contact added, `0x53fbe0`). The object is 0x18040 bytes: a queue of
**0x400 records of 0x60 bytes** from `+0x20`, the count at `+0x10`, a spin word at `+0x18030` (starting at 1, taken with `InterlockedCompareExchange`, four
append sites, each refusing the 0x401st record). The slot acts only when a body has owner kind **0xf or 0x10** (furniture) or **0x11**; it derives an impact magnitude
from the contact's separating velocity and the bodies' relative speeds, reads the **type matrix** `0xd830c0[layerA × 32 + layerB]` (for types 1 to 10 the record also stores a field of the kind-0x12 object, the vehicle **[inf]**) and appends one record per qualifying body. The tweaks `Physics/Collision timelines/*` bound the output downstream: at most **1 timeline per body and
3 per barrel**, "close" and "far" proximity thresholds **400 and 6400** (squared metres: 20 m and 80 m), priority flags (high on, middle and low off). **[inf]** The records
feed the `SplitSecondTimeline::cCollisionTimelineManager` (chapter 7's timeline family), which plays sound / particle timelines on impacts; the draining code is not
traced **[?]**.

---

## 7. Triggers and phantoms

### 7.1 The trigger table

**[obs]** `0x79d800` builds an array of **0x100 (256) `cHavokTrigger` of 0xb0 bytes** (`_vector_constructor_iterator_(…, 0xb0, 0x100, 0x79cda0, 0x79cde0)`), with the live count
at `+0xb000` (= 256 × 0xb0). `cHavokTrigger` is a plain object with a one-slot vtable (destructor `0x79ce00`); its clear function resets an "enabled" byte (`+0x10`) and a
float (`+0x58`), and `0x79ce20` sets enabled and copies three vectors of an oriented box from the level data **[inf]** (the tweaks `powerplays/Render/Enabled Trigger Boxes` and `Disabled Trigger Boxes` draw them).

### 7.2 Phantoms built from the level

**[obs]** `0x7abcf0` reads two user-data containers from the packfile by name, `HavokTriggerPhantomExportUserDataContainer` and `HavokTriggerSystemExportUserData`. For each
trigger phantom it writes 3 into a 16-bit field at `+0x2a` (the broad-phase handle's quality type **[inf]**), gives the phantom **filter info 10**, and, when the phantom's shape has type `0x1a`, allocates a **0x81c-byte
`cHavokPhantomCallbackShape`** (ctor `0x8101c0`) and installs it as the child shape. The callback shape is an `hkpPhantomCallbackShape` (shape type `0x1d`): its
enter and leave callbacks (vtable slots 9 and 10, `0x8100f0` and `0x810130`) **queue pairs of colliding bodies, 128 entries each** (`+0x18..` and `+0x418..`), ignoring
any pair where a shape has type 0xb. **[?]** Which code drains these queues and how an entry becomes a gameplay event (`trigger_message`, `EnableTrigger`,
`AICanTrigger`, the powerplay "Trigger Index") is not traced; `0x8102a0` (per-substep, via `0x7abac0` → `0x817fc0`) collects body/shape overlaps into similar
128-entry arrays for the furniture / dynamic-part bodies but was not tied to the trigger phantoms.

### 7.3 Utility bodies

- **`cFixRigidBodiesPhantom`** (an `hkpAabbPhantom`, built once by `0x7ab4a0`): **[obs]** AABB from (−3490, −3490, −3490) to (3490, **−200**, 3490), filter info **0xf**, a
  buffer of 100 pointers (0x190 bytes) and capacity 100. **[inf]** It catches bodies that fall below y = −200 and freezes ("fixes") them, so debris cannot fall forever.
- **Four dummy rigid bodies** (`0x7d96c0`, global `0xd830b8`): **[obs]** 0.5 box shapes with convex radius 0.05, filter info 0xf, motion type 6, mass 10, friction 0.4, at
  (0, −100, 10·i), i = 0..3. **[inf]** Motion type 6 is keyframed. **[?]** Their purpose (world anchors for constraints is the working guess: users are `0x7e1220`, `0x7e12f0`,
  `0x7e15e0`, `0x816de0`).

---

## 8. Furniture, break-off and activation

`0x7ae630` (log marker `ctor.FurnitureBodies`, singleton `0xd7126c`) builds the system for destructible scenery: a **single-bodies manager** (0x2458 bytes, ctor `0x81ac30`), a
**compound-bodies manager** (0x28d0 bytes, ctor `0x81f870`) and an `hkpBreakOffPartsListener`, and registers the listener with the world through `0x822500`. **[obs]** The
level files feed them with `SingleBody_UD` (27 files) and `CompoundBody_UD` (16 files); the families (`Heavy` 50 kg, `Medium` 10 kg, `Light` 2 kg, `Static`,
barrels…) are in `rigidbodies.params` (docs/19).

### 8.1 Break-off

**[obs]** `cHavokBreakOffPartsListener` (8 bytes, vtable `0xc22a4c`, slots `0x822420` = destructor, `0x822590`) derives from `hkpBreakOffPartsListener`. Slot 1 reads the
contact event and looks at the body's **shape type**: `10` → a compound whose owner kind must be `0x10` (handler `0x820b90`); `0xb` → it asks `0x821e00` for the
sub-part's owner, kind `0xf` (single, `0x81b270`) or `0x10` (compound, `0x81d1b0` then `0x81fed0`). The function returns 0 when a handler ran and 1 otherwise. When a
handler reports a break, a field of the event equals 2 and the flag `0xd8b450` is on, it calls `0x54bf20` with a pointer into another object **[?]**. **[inf]** The return value
is Havok's "allow this contact normally / part was handled"; `0x54bf20` looks like a gameplay notification.

### 8.2 Activation

**[obs]** `cSingleBodiesActivationListener` and `cCompoundBodiesActivationListener` are `hkpEntityActivationListener`s (vtables `0xc27d68`, `0xc27d78`, three slots). Their
slots 1 and 2 are tail jumps to four 48/64-byte handlers that **store a byte**: `0x818aa0` and `0x81be90` store 0, `0x818a70` and `0x81be50` store 1. The byte lives in a
paged table indexed by the body's packed id: **singles** (root at `manager+0x243c`) use id bits 6–15 for the page and bits 16–25 for the byte (1024 × 1024); **compounds**
(root at `+0x284c`) use bits 6–15, 16–25 and 26–31 (up to 64 parts). **[inf]** Havok declares the deactivated callback first, so slot 1 = deactivated (byte 0) and slot 2 =
activated (byte 1): the table is an "is awake" flag per body that the furniture code (and the replay of chapter 7) can test cheaply.

### 8.3 Memory pressure

**[obs]** `cHavokMemoryWatchdog` (vtable `0xbcad10`, 4 slots, an `hkWorldMemoryAvailableWatchDog`; singleton `0xd71268`) is installed in the cinfo. Its 4th slot (`0x53d110`)
sets a flag (`+0xc`) and logs `HavokMemoryWatchdog: workingFree = %d -- will free some up`. Every substep reads and clears the flag (`0x53d0d0`) and runs
`0x7ad540` (`Furniture Reclaim Mem: num removed = %d`), which removes furniture through `0x81b680` and `0x821750` until the tweak
`Physics/ReclaimMemory/Num Furniture to remove` (`0xd37a54`, **default 50**) is reached. A port with ample memory never needs this path.

### 8.4 The `.params` that tune the bodies

**[obs]** `rigidbodies.params` overrides three of the five damping defaults of the exe: `Up Speed limit` 2 → **5**, `Up damping` 0.3 → **0.34**, `Global damping` 0.1 → **0.15**
(`Global Speed limit` 15 and `Body car collision age` 1 are unchanged). Everything else in the file is docs/19's table of body families.

---

## 9. Time of impact

Havok's continuous simulation resolves fast bodies with TOI events. The world asks for a queue of 100 (§4.1), welds rejected, linear casts with a 0.005 early-out and 20
iterations; the game then replaces Havok's resource manager.

```mermaid
flowchart TB
    S["physics step starts<br/>0x53a390 -> 0x5405e0"] --> Z["counters +0xb10, +0xb14 and the first<br/>words of 16 histories set to 0"]
    Z --> E["TOI event"]
    E --> R{"master switch 0xd19010<br/>Do Toi Rejection, default on"}
    R -->|off| B["allocate 0x20000 bytes, effort (3,4)"]
    R -->|on| SB["single body rejection 0x5408f0<br/>owner kind 0x12 only, 0x5407c0"]
    SB -->|rejected| X["no solve, TOI dropped"]
    SB -->|kept| H["per body history 0x540610:<br/>at most 4, dot 0.8, time +0.004"]
    H -->|rejected| X
    H -->|kept| Q{"TOIs this step, +0xb14"}
    Q -->|"> 18"| L0["effort (0,1)"]
    Q -->|"> 12"| L1["effort (1,2)"]
    Q -->|else| L3["effort (3,4)"]
    L0 --> B2["limits (2,1000,1000,1000)"]
    L1 --> B2
    L3 --> B2
    B --> B2
```

**[obs]** `cHavokToiResourceManager` is an `hkpToiResourceMgr` (7 vtable slots), a **0xb20-byte object**: 16 entries of 0xb0 bytes from `+0x10` (0x10 + 16 × 0xb0 = 0xb10), a per-solve memory
budget `[+8] = 0x20000` (128 KiB, taken from the thread-memory stack, rounded to 16), the world at `+0xc` and two per-step counters at `+0xb10` and `+0xb14`. `0x53a110`
installs it at `[simulation+0x3c]`. The slot `0x540a90` (the decision for one TOI) behaves as the diagram shows; every TOI it keeps receives the limits `(2, 1000, 1000,
1000)` at `[out+0], +4, +8, +0xc`.

**[obs]** The rejection test (`0x540610`) works on a per-body history: it stops accepting at `[0xd18fe8]` (**4**) stored TOIs; it rejects when the dot product of the new
normal with a stored one exceeds `[0xd18fe0]` (**0.8**) if `0xd18ff8` is on, when a stored time exceeds `new time + 0.004` if `0xd19000` is on, or on a downward test against
`[0xd19008]` (0.8) if `0xd7444c` is on (off by default). The single-body test (`0x5408f0`) applies only to bodies of owner kind 0x12 and, with `0xd18ff0` on, one rejecting body is enough.

| Tweak | Variable | Default | Range |
|---|---|---|---|
| `Physics/Tois/m; Num tois per frame to force lowest solver iterations` | `0xd18fd0` | **18** | 0–64 |
| `Physics/Tois/l; Num tois per frame to force low solver iterations` | `0xd18fd8` | **12** | 0–64 |
| `Physics/Tois/d; Toi rejection dot product threshold` | `0xd18fe0` | **0.8** | 0–1 |
| `Physics/Tois/a; max num tois per body` | `0xd18fe8` | **4** | 0–16 |
| `Physics/Tois/b; Reject toi on basis of single body reject` | `0xd18ff0` | on | |
| `Physics/Tois/m; Reject near downwards contacts` | `0xd7444c` | **off** | |
| `Physics/Tois/m; Reject similar direction tois` | `0xd18ff8` | on | |
| `Physics/Tois/m; Reject similar time tois` | `0xd19000` | on | |
| `Physics/Tois/m; Downward Toi rejection dot product threshold` | `0xd19008` | 0.8 | 0–1 |
| `Physics/Tois/z; Do Toi Rejection` | `0xd19010` | on | |

No shipped `.params` file sets them. **[inf]** The history record holds room for 4 normals and 4 times (stride 0xb0), so raising `max num tois per body` above 4
(the range allows 16) would overrun a record; the shipped value cannot. **[?]** The meaning of the pair written at `[out+0x10]`, `[out+0x14]`: it is the solver's
(minimum, maximum) iteration count in Havok's TOI solver info **[inf]**.

---

## 10. Pools, queues and sizes

| Structure | Size / capacity | Where | Mark |
|---|---|---|---|
| Havok heap | **0xb80fff** bytes (mode 0), 0x7 MiB block + 0x80000 + 0x401000 | `0x53b760` | [obs] |
| Havok thread-memory stack | 0x80000 (512 KiB) | `heap+0x20` | [obs] |
| Watchdog threshold | 0x200000 (2 MiB) | `heap+8` | [obs] |
| Vehicles | **32** slots × 0xfa8 bytes (`0xd6a04c`), 32 "updated" bytes at `+0x1f500` | `0x8c3ed0` | [obs] |
| Contact-event slots | **256** × 0xc0 | manager `+0x10` | [obs] |
| Collision-timeline queue | **1024** × 0x60 (+ spin word) | listener `+0x20` | [obs] |
| Triggers | **256** × 0xb0, count at `+0xb000` | `0x79d800` | [obs] |
| Phantom-callback queues | **128** enter + **128** leave pairs (8 bytes each), shape 0x81c bytes | `0x8101c0` | [obs] |
| Fix-rigid-bodies phantom | **100** pointers (0x190) | `0x817080` | [obs] |
| TOI histories | **16** × 0xb0, budget 0x20000 per solve | `0x5409f0` | [obs] |
| Nemesis barrel pool | **0x10 (16)** entries of 0x58 bytes; barrel type index 5, or 6 when `UseBouncyBarrels` (on) | `0x54cae0` | [obs] |
| Furniture singles / compounds | page tables of 1024 × 1024 / 1024 × 1024 × 64 bytes; managers 0x2458 / 0x28d0 | `0x7ae630` | [obs] |
| Step workers | `min(cfg+8, 6)` = **1** | `0x6745c0` | [obs] |
| Ray-cast workers / task workers | **0** / **1** | `0x53ec60` | [obs] |
| Dummy bodies | 4 | `0x7d96c0` | [obs] |
| World | 0x310 bytes (object), TOI queue 100 | `0x53a110` | [obs] |

**[obs]** `cNemesisObjectPool` (derived from `cObjectPool`) is built with capacity 0x10 by `0x502790`; each entry holds an identity transform, a state (2), a body created through a
virtual factory call and an in-use byte; `0x54c250` pushes the barrel type index (5, or 6 with the bouncy-barrels tweak) into every body (`0x7da9c0`).

---

## 11. One substep, call by call

Chapter 3 gave the order of the 18 call groups of a substep (`0x4b2dd0`–`0x4b31be`). **[obs]** The body makes exactly 38 direct calls (listed in the check); the observer at `+0x370`
brackets them with two indirect calls. The whole body is gated by the tweaks `Physics/Run physics` (`0xd11388`) and `Screenshot/Run physics` (`0xd11390`), both on. If the
byte `[game+0xda8]` is set, the substep reduces to `0x8c3ed0` (the vehicle slots only) and skips everything else **[obs]**. Roles below are **[inf]** unless noted.

| # | Call(s) | What it is | Evidence |
|---|---|---|---|
| 1 | `0x7bd820` | rewind frame counter | docs/13 |
| 2–3 | tweak tests | `Physics/SlowPhysics/Phys frame every X frames`, `Physics/Change Phys dt/*` (dt × multiplier) | chapter 3 |
| 4 | `0x53d0d0`, `0x7ad540` | consume the watchdog flag; **reclaim up to 50 furniture bodies** | [obs] §8.3 |
| 5 | `0x8c3b00` | per vehicle `0x8bc690` (a 16-byte reset of one global and one vehicle field) over the 32 slots | [obs] |
| 6 | `0x7bd7c0`, then `0x7ccdc0`, `0x7cca00`, `0x7cc170`, `0x7ca8b0`, (`0x7c9760`) | replay: **restore** the recorded state if rewinding | chapter 7 |
| 7 | `0x8c3de0` | world fetched from the world table, then per vehicle `0x8bc6a0` (a world operation through `0x62d960`), until the first empty slot | [obs] structure |
| 8 | **`0x53a390`** | **reset the TOI counters, start the Havok worker with dt and wait for it** (§4.3); in debug modes also the visual-debugger hooks | [obs] |
| 9 | `0x8c3d60`, `0x8c3ce0` | per vehicle `0x8c0bf0` (builds one ray per wheel: from the anchor along its direction, length **50**) and `0x8c0a20` (casts them immediately and flushes `0x540c50`, or posts them to the ray-job queue depending on `[0xd73ebc]`) | [obs] ray length, [inf] roles |
| 10 | `0x7be150(dt)` | per vehicle `0x7d4680`: copies the vehicle's state into its Havok body fields and runs the pre-step of the vehicle model | [inf] |
| 11 | `0x53a2e0` | dispatch of the ray-job queue to the ray workers (`0x540bc0` → `0x53e750`) | [inf] §6.2 |
| 12 | `0x7ad3b0`, `0x7abac0`, `0x7bbb50`, `0x8c4030`, `0x4bd520` | furniture step (`0x81d160`); a loop over the 1000-odd 0x6c8-byte records at `0xd7446c` (`0x817fc0` each, which includes the phantom overlap collector `0x8102a0`); a particle / object cleanup pass; per vehicle show / hide toggles from a mask; a scan that sends kind-4 entries to `0x519190` | [obs] loops, [?] roles |
| 13 | `0x53a580`, `0x53a010` | the debug inspection ray (`Physics/Debug/inspection raycast`) and a flush | [obs] strings |
| 14 | `0x7ad390(dt)`, `0x53a2f0`, `0x8c4340` | furniture update (`0x821d00`, `0x8221f0`); wait for the ray-job queue and reset it (`0x540c50`); the big **per-vehicle update** (`0x8c1450`, 5,504 bytes, and others) | [obs] |
| 15 | `0x7be400(dt)` | `0x7be390` (per vehicle `0x7d3b20`), then per Nemesis truck slot `0x7d4740` (**correction, chapter 6b §1:** these are the keyframed-truck components, not the cars): a velocity update with a literal `9.81`, `sin`, steering, written back to the Havok body through motion virtual slots `+0x40` / `+0x44` (velocity setters, resolved in 6b §4.3) | [obs] constants and the two velocity-setter calls |
| 16 | `0x7bd7c0`, then `0x4afcd0`, `0x7cd060`, `0x7cc810`, `0x7cc490`, (`0x7c9770`) | **record** the state if not rewinding | chapter 7 |
| 17 | `0x7ad990` | reset two per-step counters of the furniture managers (`[mgr0+0x28]`, `[mgr1+0x428]`) | [obs] |
| 18 | observer `+0x14` | end of substep | chapter 3 |

**[obs]** `0x7d8120`, called three times with the manager (or the heap) in `ecx` (around the step and at the end), is a single `ret` byte (`0xc3`): a stripped profiling hook, shared
with more than 2,000 other call sites. **[inf]** The substep is therefore: restore (rewind) → vehicle pre-steps → **Havok step** → wheel rays → truck pre-step (`0x7be150`, not a vehicle step) → ray-queue wait → car update (`0x8c4340` -> `0x8c1450`, chapter 6b) → truck model (`0x7d4740`) →
record (rewind).

---

## 12. Dead code and unused parts

| Item | Status | Mark |
|---|---|---|
| `Physics/Havok Setup/HavokThreads/number`, `ppuNumber`, `spuNumber` | registered (defaults 3, 1, 2) and never read: no instruction outside the registration area embeds their address | [obs] |
| `0x53aaa0`, `0x53a4f0` | act only in modes 2 and 3 (visual debugger); `0x53a530` and the tail of `0x53a390` only in mode 1 with `+0xc028`; `0x53ace0` returns at once when cfg+0x10 = 0; `0x539ea0` builds its object only when cfg+0x10 = 1 | [obs] guards, [inf] dead in shipping |
| Visual debugger (server on port 25001, `0x7470d0(0x61a9)`), `d:\Havoksnapshot`, `Physics/HavokVDB/*` | debug modes only | [obs] guards, [inf] port role |
| `cWorldPostCollideListener`, `cWorldPostSimulationListener` | registered with the world but every callback slot is an empty stub | [obs] |
| `0x7d8120` stubs | single `ret` | [obs] |
| Ray-cast worker group (`0x540ff0`) | **0 threads** with `cfg+8 = 1` | [obs] |
| `cThreadMemoryNoOverflow` | **not dead**: reached only through the rel32 at `0x414593`, missing from `calls.tsv` | [obs] |
| `Physics/Debug/…` tweaks, `HavokVDB/*` flags in the filter | the seven filter flags are *live data* at filter-build time (§5.2) although named as debug options | [obs] |

---

## 13. Home-made versus middleware

| Subject | Havok provides | The game adds or replaces | Mark |
|---|---|---|---|
| World, solver, continuous simulation | `hkpWorld`, `hkpMultiThreadedSimulation` | configuration only (§4.1); a synchronous step through one worker thread | [obs] |
| Filtering | `hkpGroupFilter` | the layer table, 32 pre-allocated system groups, the layer-9 per-sub-shape remap | [obs] |
| Contact dispatch | `hkpCollisionListener` | the whole manager, 256-slot event pool, instance registry keyed by `body+0xc0` | [obs] |
| TOI | `hkpToiResourceMgr` (default manager) | the game's manager with rejection and effort schedule | [obs] |
| Memory | `hkMemory`, watchdog interface | a heap carved from the game allocator, watchdog hooked to furniture removal | [obs] |
| Gravity | `setGravity` | tweak/file driven value, per-vehicle compensation action | [obs] |
| Break-off | `hkpBreakOffPartsListener` / util | single / compound managers, id-paged activation bytes | [obs] |
| Triggers | `hkpPhantomCallbackShape`, `hkpPhantom` | 256-trigger table, level-export user data, deferred enter / leave queues | [obs] |
| Constraints | `hkpConstraintData` | cone-and-twist and universal-joint data types | [obs] |
| Threads | `hkJobQueue`-style job processing | a second, home-made pool for ray-cast and task workers | [obs] |
| Packfiles | `hkBinaryPackfileReader` | `cSSHavokBinaryPackfileReader` (15 slots) and the three per-level file names `Physics/%s.hkHBXs`, `.hkRBXs`, `.hkColl` | [obs] names |

---

## 14. What the port must reproduce

| Behaviour | How to reproduce it | Notes |
|---|---|---|
| Step | `dt` = 1/60 s per substep, synchronous; the world uses a tolerance of 0.05, solver 8 iterations / tau 0.9 / damping 1.1, islands on, deactivation on | §4.1 |
| Gravity | world −16 m/s²; vehicles compensated to −9.81 by an upward `(G − 9.81) m` force; furniture / debris fall at 16 | §4.2; check against the arcade model first |
| Filter | build the 32-word table by replaying the 112 operations (or load the `analysis` dump), keep the system-group rule, the layer-9 sub-shape remap and the seven flags at their static values | §5 |
| Callbacks | order: filter (slot 5) then response (slot 1) on add, event (slot 2) on confirm, reaction (slot 4) on remove; only for owner kind 0x12 contacts | §6.1, chapter 6 |
| Impact timelines | furniture / kind 0x11 contacts append records (max 1024 per step) with an impact magnitude; per-body limit 1, per-barrel 3, proximity 20 m / 80 m | §6.3 |
| Triggers | 256 triggers, filter layer 10 (meets layers 3, 15, 21, 25, 26, 28), enter / leave queues of 128 | §7 |
| Furniture | per-body awake byte; break-off through the listener; reclaim 50 pieces under memory pressure (optional) | §8 |
| TOI | per-body history of 4, dot 0.8, epsilon 0.004; effort (0,1) above 18 TOIs, (1,2) above 12, else (3,4); 128 KiB budget | §9 |
| Fall-off | a phantom box below y = −200 freezes bodies | §7.3 |
| Capacities | 32 vehicles, 256 contact events, 1024 timeline records, 256 triggers, 16 barrels | §10 |

Fidelity note: the numbers above are the **shipping defaults**; none can be changed by a shipped data file except gravity and the three damping overrides. Moving to another
physics engine changes the solver itself (impulse order, friction model, speculative contacts); the parts that can be copied exactly are the *rules around the solver*: filter,
callbacks, TOI selection, gravity, pools.

---

## Port update (2026-10-18): the world rebuilt as `ss-physics`

The crate `ss/ss-physics` replaces the Havok subset this chapter described (`docs/25`). It is pure computation (`#![forbid(unsafe_code)]`, no dependency, no I/O, no clock, `wasm32` builds), and one `World::step()` is one 1/60 s substep, deterministic (two runs are bit-identical, tested) **[obs]**.

- **What is the executable's.** Every constant the executable fixes is a named constant compared by `check_physics_crate.py` with the replay of the `hkpWorldCinfo` constructor (`0x634190` plus `0x53a110`), the TOI tweak defaults and the shipped `.params` files; the layer table and the 32 x 32 type matrix are generated from the executable (`filter.rs`, `tables.rs`) **[obs]**. The speed limit is the 256-entry quantisation table `0xbf46d0` at index 127, 202.8 m/s (rad/s).
- **What the port had to infer.** The solver formulation (a velocity-level sequential-impulse solver with the 8 iterations, 0.9 and 1.1 constants of §4.1), the manifold generation (4 points, 2 cm merge distance), the broad phase (sweep and prune: the class has no RTTI) and the continuous-collision algorithm are the crate's own **[inf]**; the MOPP trees are replaced by an AABB tree. The package files (`docs/16`) are read with the `hkx` crate: 193 files and 102,058 objects with no error.
- **The Havok block is x87 code.** 26,410 x87 instructions, 59 `fsqrt`, no SSE move, arithmetic or square root; its only control-word change is a truncating float-to-int conversion at `0x62936f` **[obs]**. Whether the worker thread that steps the world runs at 24-bit or 53-bit precision is not established **[?]** (the main thread is 24-bit, chapter 6b §1), so bit-exact replay of the whole step is not promised.
- **The step path was located from the vtable** (task R3, `docs/25` §14). `hkpSimulation`'s vtable `0xbf0b54` holds the step: slot `0x10` `0x6367f0` (stores the step times, runs the island simulation), `0x18` `0x635f30` (post-simulation callbacks), `0x30` `0x637ad0` (one island: integrate `0x655040`, then `0x651390`, `0x6371f0`, `0x643b20` per body and `0x6369a0`), `0x34` `0x6376b0` (the narrow phase `0x71bd50` per island). The integration `0x655040` is ported and replayed bit for bit on 300 interpreter vectors; the old first-order rotation lost 14 % of the rotation of a 100 rad/s step (vector part 0.640 against 0.740). `0x651390` turned out to be the broad-phase AABB refresh, not a solver. Task X2 (`docs/25` §15) then located the rest: the live class is `hkpMultiThreadedSimulation` (vtable `0xbf1e5c`, step `0x639510`, a 16-entry job switch `0x638080`), the island solve is `0x6544f0` (accumulators `0x6568f0`, contact points `0x65bbd0`, Jacobians `0x6dbee0` / `0x6d41b0`, the solver `0x6bf460`, integration `0x656de0`), a free body is integrated by `0x655670`, and `0x655040` serves only the time-of-impact re-integration; the solver is not ported.
- **Per-contact inverse-mass scaling.** `0xb0a950` is `hkpResponseModifier::setInvMassScalingForContact` **[obs]** (role); the crate exposes it as `ContactEvent::inv_mass_scale` and applies the factor to mass and inertia, which the atom's processor `0x6451e0` confirms **[obs]** (`docs/25` §15.6). The car-car "inverse mass scale" settings of chapter 6 §6 (values from 0.1 to 20 in the data) reach the solver through it.
- **A bug the port found in its own replacement, not in the original.** `World::step` did not return for a car at rest on downtown (tick 238) and on `airport_test_03`: in the expanding-polytope step (`gjk.rs`) a degenerate hull-cylinder pair left the polytope horizon open and the face count multiplied at each iteration. A cap of 1,024 faces ends the expansion; the regression test `rest_ticks_return` and two more statements in `check_physics_crate.py` pin it (`docs/44` §6, mistakes 568 to 571).
- **What runs on it.** A car on the rigid-body world over the real collision of a level (157,303 triangles on downtown, about 3 ms per tick; `docs/36`, `39`) and, with the AI on, eight cars in the same world (`docs/44`).

## What is not known yet

1. **[?]** The *names* of the Havok functions behind `0x6297c0`, `0x6297e0`, `0x62a1a0`, `0x67ce90` are inferred; the 101-entry job handler table is not enumerated, so which
   Havok jobs run on the worker (collide, solve, TOI) is not listed.
2. **[?]** `highFrequencyDeactivationPeriod` and `lowFrequencyDeactivationPeriod`: neither the cinfo constructor nor `0x53a110` writes them; the effective values, and thus when
   bodies fall asleep, are not fixed by the exe.
3. **[?]** The consumers of the phantom enter / leave queues and the mapping to powerplay triggers; the draining code of the timeline queue.
4. **[?]** The purpose of the four dummy keyframed bodies; whether the truck model's literal 9.81 adds to Havok's gravity on top of the compensation action.
5. **[?]** Roles of `0x7bbb50`, `0x8c4030`, `0x4bd520` and of the 1000-record array at `0xd7446c` in group 12; the content of the 256-slot event record beyond the fields named.
6. **[?]** Who registers the callback instances in the manager's sorted container and under which key (`body+0xc0`); docs/19's registrars suggest the vehicle code.
7. **[?]** Whether `game_setup/havok_tool` can be set from a menu in the shipping game, and so whether modes 1–3 are reachable; the origin of the fallback string `0xd728f0`.
8. **[?]** The runtime use of layers 21/25 (placeholder names in the enum, yet 11 partners each in the filter) and of 27–31 (names known: the 32 layer names are an enum table at `0xd37308`, docs/19); whether (3,31), (6,6), (26,31) are reachable through shared system groups.
9. **[?]** What the `0x401000` term of the heap size is, and whether the Havok heap is the only allocator Havok uses (chapter 12: routing not traced).
10. **[?]** The meaning of the types written at `[out+0x10]/[out+0x14]` of the TOI solver info and of the `0x54bf20` notification in the break-off handler.

## Checks that lock this chapter

`specs/checks/check_physics_rest.py` (115 assertions): A bring-up, start modes, heap object, manager layout and init order; B world cinfo (replayed with a small emulator) and
gravity; C the group filter, the replay of the 112 operations, flags and the cross-check with the type matrix; D callback manager, dispatch offsets, event pool, timeline
listener; E triggers, phantom callback shape, fix phantom, break-off, activation handlers, memory watchdog, levels' export classes; F TOI manager, rejection, effort schedule,
tweak table; G step thread, job pool, pools, dead tweaks, debug-only code, `.params` overrides; H the 38 calls of the substep; I smaller facts (gravity action, `Run physics` gate,
reject-ray listeners, file names, dummy bodies, RTTI census, custom constraints); J arcade model, wheel rays, empty listeners, licence strings. Related: `check_collision_matrix.py`, `check_vehicle_registry.py`, `check_main_loop.py`.

## Mistakes related to this chapter

See `docs/mistakes.md` (entries of T3 once merged): event slots taken for 0xb0 bytes (they are 0xc0), a "physics step" that is a start-and-wait on a worker, a gravity default
quoted instead of the shipped 16.0, a caller missing from `calls.tsv`, a truncated function size in the filter replay, tautological assertions in the first draft of the check.
