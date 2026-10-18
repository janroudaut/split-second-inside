# Chapter 6 — Driving and collisions: tuning is data, the rules around a contact are code

**The question.** A car in Split/Second drives like an arcade car and crashes like a film prop. Which code produces that, and which part of it is *data* that a port could take over
unchanged? The first answer of the analysis was "Havok's vehicle kit, with the studio's layer on top". That answer was wrong, and the chapter is organised around how it was
found wrong: who drives the car (§1), what the vehicle's settings are and how the code binds to them (§2 and §3), what happens on a contact (§4 to §6), the second settings tree that nothing
visibly reads (§7), what a port must keep (§8) and what is not known.

Tags: **[obs]** is measured by [`specs/checks/check_chapter6.py`](../../specs/checks/check_chapter6.py) (about 8 s) or by a check named next to the claim; **[inf]** is inferred; **[?]** is unknown; **[ctx]** is general
historical knowledge. Code excerpts are **disassembler output**, not original source. Detailed per-setting tables stay in [`docs/19`](../19-vehicle-collisions.md) (section A.6); this chapter gives the structure and the reasoning.

## Summary: what the code settled

| Question | Answer | Mark |
|---|---|---|
| Does Havok's vehicle kit drive the cars? | **No.** Its 14 classes are linked (88 functions, 21,131 bytes in one block) and **never constructed**; the only entry from outside is a type-info stub; no packfile names a kit class | [obs] |
| Then what moves the car? | the studio's own per-vehicle code around the Havok step: wheel rays, a 5,496-byte update, the per-vehicle update that writes forces and velocities back through the motion object (chapter 6b; the "arcade model" `0x7d4740` found here first is the Nemesis truck's), and a gravity-compensation action per vehicle; Havok keeps only the rigid body, the contacts and the world | [obs] structure, [inf] roles |
| Where are the driving parameters? | in **71 text files**, one per vehicle (`/Vehicles/Config/<name>`), bound **by name** to 227 settings declared by 17 registrar functions in a configuration object | [obs] |
| What shapes a crash? | a **32 x 32 table of collision types** (30 layer pairs, 17 types, 15 layers) filled at start-up, read by four callback methods and the timeline listener; mass factors and thresholds from the configuration | [obs] |
| Who decides how heavy a car is in a contact? | nine mass settings in the Chassis block, chosen by the categories of the two cars (standard, drone, boss); seven are read by the contact response | [obs] layout and values, [inf] categories |
| What is the second tree (`/Vehicles/Handling/Default`)? | 64 groups and 629 settings (612 with a quoted name) in the kit's naming (`Standard/...`) plus `Mods/...`; **no resolved path names it; only 2 settings are named in the exe, and their storage is never read**: nothing consumes it | [obs] |

---

## 1. Who drives the car?

The dead-code measurement of the kit across Havok as a whole (11.9 % of the library referenced by nothing, the kit as its largest self-contained dead module) is in [chapter 14](14-middleware.md) §3.

### 1.1 The first reading, and what contradicted it
The settings file `/Vehicles/Handling/Default` uses the vocabulary of Havok's vehicle kit: groups `Aerodynamics`, `Braking`, `Engine`, `Steering`, `Suspension`, `Transmission`, `VelocityDamping`,
`Wheels`, `InputRates` (with a `Havok_Specific` subgroup) and `RigidBody`, and six of its setting names are identical, up to case, to reflected Havok field names that also exist in the executable
(`maxFrictionSolverMassRatio`, `downshiftRPM`, `clutchDelayTime`, `springLength`...). The executable links the kit's classes. The conclusion drawn in `docs/19` section 4.B was that the base driving
model is Havok's, with a game layer on top, "to be confirmed by reachability".

The reachability test (`docs/12`, "What the game uses") then gave the opposite result. A name match shows a shared vocabulary; it does not show that the code behind the name runs.

```mermaid
flowchart TB
    N["Names of tree B equal<br/>Havok kit member names [obs]"] -->|"first reading [inf]"| K["the kit drives the cars"]
    L["14 kit classes linked<br/>block 0x68cb10..0x69279a [obs]"] -->|"first reading [inf]"| K
    T{"reachability test"} --> R1["one entry from outside:<br/>stub 0xb79080 -> 0x691310 [obs]"]
    T --> R2["no packfile names a kit class [obs]"]
    T --> R3["game's own chassis ray filter,<br/>not the kit's [obs]"]
    R1 --> X["kit linked, never built<br/>(corrected reading)"]
    R2 --> X
    R3 --> X
    K -. "contradicted" .-> X
```

### 1.2 The measurements
- **[obs]** The RTTI holds 13 `hkpVehicle*` names; one is the viewer (`hkpVehicleViewer`). The other 12 plus `hkpTyremarksInfo` and `hkpTyremarksWheel` make the **14 classes of the kit**
  (the first version of `docs/19` counted 13 because it included the viewer and left out the tyre-mark classes).
- **[obs]** Every class-specific vtable slot of the 14 classes (54 distinct functions) lies in one block `0x68cb10..0x69279a` of **88 functions and 21,131 bytes**.
- **[obs]** That block has **exactly one entry from outside**: a direct call from the type-info stub `0xb79080` (about 90 bytes, itself the target of no call) to `0x691310`. A scan of every `E8`/`E9` target and
  of every 4-byte word in `.text`, `.rdata` and `.data` finds nothing else, apart from four functions (`0x68d150`, `0x68d160`, `0x691360`, `0x691380`) that are slots of the vtables
  `0xbfa8e4` and `0xbfa8f4` of `hkpRejectRayChassisListener`, a kit class whose name falls outside the 14-name pattern. Those vtables are themselves referenced only from inside the block.
- **[obs]** None of the 193 packfiles contains the name of any kit class, not even in the reflection tables, so no level data creates a kit object.
- **[obs]** The game's own `cRejectRaycastChassisListener` (two copies, one for vehicles and one for keyframed trucks) derives from `hkpPhantomOverlapListener`, not from the kit's
  `hkpRejectRayChassisListener`: the chassis ray filter is the studio's.

**Conclusion [obs for the code, inf for the reading].** The kit is linked code that nothing calls. The settings file keeps its *vocabulary*, which points to a data layout inherited from the kit's design
(a tool or a prototype heritage **[inf]**). The driving model is the studio's.

> **Dig: 21 KB of vehicle code that never runs.** The linker pulled 88 functions of Havok's vehicle kit (21,131 bytes) into the 2010 executable although nothing builds them. **[ctx]** Static linking
> of a middleware library works at the granularity of the library's object files, so a class that is merely *referenced from a type-info table* brings its whole object along. Proof: `check_chapter6.py`, section A.

### 1.3 What does run
The per-substep order (chapter 5, section 11) puts the studio's vehicle code on both sides of the Havok step. Only the facts that this chapter re-measures are listed here **[obs]**:

| Piece | Evidence | Role |
|---|---|---|
| `0x8bcf60`, per vehicle | calls the factory `0x7aee60` with the chassis body `[vehicle+0x584]`, stores the result at `[vehicle+0x1930]`, adds it to the world (`0x62e7c0`); the factory stores vtable `0xc16a04` of `cUndoArtificialGravityAction`, an `hkpUnaryAction` | a gravity-compensation action: the world gravity is set high by a file (chapter 5) and each vehicle gets an upward force `(G - 9.81) x mass` **[inf]** |
| `0x8c1450` | 5,496-byte body; the next function starts 5,504 bytes later (chapter 5 quotes the start-to-start figure) | the per-vehicle update **[obs]**, transcribed in [chapter 6b](06b-vehicle-update.md) |
| `0x7d4740` | contains a `9.81` literal, an `fsin`, and indirect calls through slots `+0x44` and `+0x40` of the object at `body+0xd0` | **correction (6b §1):** not the cars' model: the update of the Nemesis keyframed truck component, with its own 0x260-byte settings object **[obs]** |

**[?]** The `9.81` literal of the truck model is the truck's; the cars' own `9.81` uses (the lateral gravity force and the weight transfer, chapter 6b §5 and §6.1) apply on top of the Havok gravity of the world, and the gravity-compensation action of the first row leaves the cars at 9.81 downwards (chapter 5).

---

## 2. The vehicle's settings: one object, 17 registrars

A vehicle has a **configuration object** (a pointer in the first field of the vehicle object **[obs]**: both reads of friction and restitution in the contact response go through a pointer taken at offset 0). The
object is described by 17 registrar functions, called 18 times by one loader, `0x8da2e0` (the second wheel axle reuses `0x8e29b0` with another base). The loader is called from four functions, two of which
(`0x8c3120`, `0x8c3590`) reference the string `Vehicles/Handling/Configs/` that builds the file name **[obs]**.

```mermaid
flowchart LR
    A["+0xac WeightTransfer 0x20"] --> B["+0xcc Drift 0x3c0"] --> C["+0x48c Engine 0x34c"] --> D["+0x7d8 Brake 0x138"]
    D --> E["+0x910 Rear Wheels 0x1d0"] --> F["+0xae0 Front Wheels 0x1d0"] --> G["+0xcb0 Suspension 0x1f0"]
    G --> H["+0xea0 Steering + Nudge 0x280"] --> I["+0x1120 Chassis 0xe0"] --> J["+0x1200 VelocityAssist 0x10"]
    J --> K["+0x1210 AeroDynamics 0x90"] --> L["+0x12a0 Collision 0xd8"] --> M["+0x1378 Draft 0x4c"]
    M --> N["+0x13c4 AreaOfEffect 0x10"] --> O["+0x13d4 HandlingModifiers 0x68"] --> P["+0x143c HighSpeedEffects 0xc"]
    P --> Q["+0x1448 LowSpeed 0x48"] --> R["+0x1490 BodyRoll 20 floats"]
```

| Registrar | Base | Block size | Floats | Curves | Vectors | Booleans |
|---|---|---:|---:|---:|---:|---:|
| `0x8e6830` WeightTransfer | `+0xac` | 0x20 | 8 | 0 | 0 | 0 |
| `0x8e5130` Drift | `+0xcc` | 0x3c0 | 6 | 13 | 0 | 0 |
| `0x8e3bc0` Engine | `+0x48c` | 0x34c | 15 | 7 | 0 | 0 |
| `0x8e3340` Brake | `+0x7d8` | 0x138 | 2 | 2 | 0 | 0 |
| `0x8e29b0` Rear / Front Wheels | `+0x910`, `+0xae0` | 0x1d0 each | 4 + 4 | 5 + 5 | 0 | 0 |
| `0x8e1ed0` Suspension | `+0xcb0` | 0x1f0 | 19 | 4 | 2 | 0 |
| `0x8e0130` Steering, NudgeInBehaviour | `+0xea0` | 0x280 | 31 | 7 | 0 | 1 |
| `0x8df100` Chassis | `+0x1120` | 0xe0 | 31 | 0 | 1 | 0 |
| `0x8ded40` VelocityAssist | `+0x1200` | 0x10 | 4 | 0 | 0 | 0 |
| `0x8de980` AeroDynamics | `+0x1210` | 0x90 | 0 | 2 | 0 | 0 |
| `0x8dde80` Collision | `+0x12a0` | 0xd8 | 18 | 2 | 0 | 0 |
| `0x8dda10` Draft | `+0x1378` | 0x4c | 1 | 1 | 0 | 0 |
| `0x8dd790` AreaOfEffect | `+0x13c4` | 0x10 | 4 | 0 | 0 | 0 |
| `0x8dd3a0` HandlingModifiers | `+0x13d4` | 0x68 | 4 | 0 | 0 | 0 |
| `0x8dd220` HighSpeedEffects | `+0x143c` | 0xc | 3 | 0 | 0 | 0 |
| `0x8dd000` LowSpeed | `+0x1448` | 0x48 | 0 | 1 | 0 | 0 |
| `0x8dc800` BodyRoll | `+0x1490` | (last) | 20 | 0 | 0 | 0 |
| **total** | | | **174** | **49** | **3** | **1** |

**[obs]** 227 settings in all: 174 floats, 49 curves, 3 vectors and 1 boolean (`analysis/vehicle-registry-all.tsv`, produced by `tools/vehicle/registry_extract.py` from the code and recomputed by
[`check_vehicle_registrars.py`](../../specs/checks/check_vehicle_registrars.py)). The block sizes are the gaps between consecutive bases; 14 of the 17 blocks end exactly where the next begins, and the three others
leave unregistered gaps of 0x54 bytes (Suspension), 4 (Steering) and 4 (Chassis) **[obs]**, which may hold fields that no file sets **[?]**.

### 2.1 How a setting is declared
Each registrar is a `thiscall` over its sub-block; per setting it calls a name helper (`0x829dc0`) then a declaration function with the address of the field and a range **[obs]**:
- **float** (`0x487ae0`): a 16-byte object (vtable `0xbb2468`, field pointer, minimum, maximum) entered in the registry of tweak variables (chapter 13). **The code carries no default value.**
- **curve** (`0x488620`): a 72-byte record that holds three (minimum, maximum) pairs; the files carry three lines per curve (the values, `<name>_<x>Max`, `<name>_<y>Scale`).
- **vector** (`0x82a080`, 12 bytes) and **boolean** (`0x487b40`, no range).

The float **setter** (slot 6 of `0xbb2468`, `0x487540`) is four instructions, `mov`, `fld`, `fstp`, `ret 0x14`: it stores the value **without comparing it to the range** **[obs]**. **[inf]** The range is therefore
file metadata, not an engine clamp. The serialiser's read path has not been traced, so a port must not clamp until it has been **[?]**.

---

## 3. The data: tree A, 71 files

The configuration files are text in the tweak-variable grammar (chapter 13; all 492,992 lines of the 1,302 settings files follow it, [`check_params_format.py`](../../specs/checks/check_params_format.py)).
There are **71** under `/Vehicles/Config/<name>`; the file called `Default` (hash `974adf53`, which is the hash of `vehicles/handling/configs/default.params` **[obs]**) holds 24 groups. Vehicles
differ in value, not in structure: the chassis mass runs from **800 to 2,500** over the 71 files with a median of **1,600** (the `Default` is 1,200) **[obs]**.

Measured against the code (all by [`check_vehicle_registrars.py`](../../specs/checks/check_vehicle_registrars.py) and [`check_vehicle_registry.py`](../../specs/checks/check_vehicle_registry.py)):
- every registered float and curve exists in the files by `(group, name)`, in registration order (22,007 rows, none out of order); matching by name alone is ambiguous for three settings registered twice
  in one group (`Steering/OverSteer/SkidAngleToReduceSteering`, `BodyRoll/Pitch/MaxVelocity`, `BodyRoll/Roll/MaxVelocity`);
- for the Chassis block, over **2,053** occurrences in the registered group, the range written in the file equals the range registered by the code and all values lie inside it; 980 other occurrences of the same
  names belong to other groups (`Friction` of the wheels...) and are excluded;
- the ranges differ in 360 occurrences of 10 settings (for instance the wheels' `LatAdhesiveLimit` and `LongAdhesiveLimit`), and 136 data values lie outside the registered range
  (6 settings, for instance `VelocityAssist/MaxSideSpeedAtFullScale` is 500 in 32 files, 50 in 25 and 40 in 14 for a registered range of 0 to 20). **[inf]** The files were written by an older version of the schema.

The consequence for a port: the numbers a player feels are in these files and are readable and editable without tools, and the shipped files are not constrained by the ranges in the code.

---

## 4. The collision callback

A contact between a chassis and anything else reaches the game through `cCollisionCallbackManager` (an `hkpCollisionListener`, chapter 5, section 6), which keeps a registered
`Physics::cCollisionCallbackInstance` per vehicle. The chassis class (vtable `0xc362e8`) has **six** slots **[obs]**; the base class (vtable `0xc6723c`) has the same six, four of them the shared empty stub `0x8881c0`.

| Slot | Chassis method | Size | Role |
|---|---|---:|---|
| 0 | `0x8c6520` | 36 B | own (destructor-like) **[inf]** |
| 1 | `0x8c6e10` | 1,857 B | **response**: friction, restitution, mass scaling |
| 2 | `0x8c7570` | 3,121 B | **event**: records the collision, corrects the normal |
| 3 | `0x8881c0` | 3 B | empty stub |
| 4 | `0x8c6760` | 103 B | **reaction** by type |
| 5 | `0x8c67f0` | 1,553 B | **filter**: accepts or rejects the contact |

```mermaid
sequenceDiagram
    participant H as Havok contact
    participant M as callback manager
    participant C as chassis instance
    participant T as type table 0xd830c0
    H->>M: contact added
    M->>C: slot 5, filter
    C->>T: type = table[layerA x 32 + layerB]
    C-->>M: accept or reject
    M->>C: slot 1, response
    C-->>H: friction (float), restitution x 128 (byte), masses
    H->>M: contact confirmed
    M->>C: slot 2, event
    H->>M: contact removed
    M->>C: slot 4, reaction
```

The order (filter then response on add, event on confirm, reaction on remove) is the one of chapter 5, section 6.1; it is measured in [`check_physics_rest.py`](../../specs/checks/check_physics_rest.py) (chapter 5) and not re-measured here.

---

## 5. The collision-type table

### 5.1 Where it comes from
The table `0xd830c0` is 32 x 32 **32-bit words**. It is not in the file: it lies in the zero-initialised tail of the data section, so reading the executable at that address returns another section's bytes (mistake 38). It is
filled at run time by `0x7d9b20`, which (in this order) clears `0x400` words with `rep stosd`, stores **34** values with immediate or register-held operands, and copies each cell onto its transpose **[obs]**.
The analysis replays the stores from the instructions themselves (`check_chapter6.py`, section C) and gets the matrix saved in `analysis/collision-type-matrix.tsv`, with one subtlety: the cell (5,7) is stored with 4 and the cell (7,5)
with 8; the mirror keeps 4, so type 8 survives only for the pair (6,7) **[obs]**.

Exactly **five** functions read the table (the response, the event, the reaction and the filter of the chassis callback, and the timeline listener `0x53fbe0`), and exactly one writes it **[obs]**; five other
functions contain a word in the table's address range, and a disassembly shows that none uses it as an operand.

### 5.2 What it contains
The matrix is symmetric, with **30 layer pairs**, **17 distinct types** (1 to 18, 7 never occurs) and **15 layers** in use (2, 3, 4, 5, 6, 7, 9, 16, 17, 19, 24, 26, 27, 28, 31) **[obs]**; every other cell is 0 ("nothing special").

| Type | Layer pairs |
|---|---|
| 1 | (4,4) (4,6) (6,6) |
| 2 | (3,9) (3,27) (6,9) (9,26) (26,28) |
| 3 | (2,5) |
| 4 | (5,7) (5,16) (6,16) |
| 5 | (3,19) (6,19) (19,26) |
| 6 | (5,17) |
| 8 | (6,7) |
| 9 | (3,31) (26,31) |
| 10 | (3,24) (6,24) (24,26) |
| 11 to 18 | one pair each: 11 = (2,9), 12 = (2,19), 13 = (2,2), 14 = (2,24), 15 = (9,24), 16 = (19,24), 17 = (24,24), 18 = (9,16) |

**[obs]** Layers 3, 6 and 26 meet layers 9, 19 and 24 with the same types (2, 5, 10), and 3 and 26 meet layer 31 with type 9 while 6 does not; **[inf]** they are three chassis families (for instance human player, AI,
special state), layer 9 a standard piece of scenery, and types 1 pairs vehicles with vehicles. The real layer names, and the meaning of types 11 to 18, are not known **[?]**; chapter 5, section 5, gives the layers
that the collision filter names.

### 5.3 What the handlers do with the type
The branch structure is read from the decompiled code (`docs/19` section 3) and not re-measured; the offsets and constants quoted below are re-measured by the check, and the meaning of each branch is **[inf]**.

- **Event (`0x8c7570`)**: puts the two bodies back in order (the chassis is "A"), then branches on the type: type 1 (vehicle against vehicle) increments impact counters on both; types 2, 5 and 10 (scenery) remove
  the part of the normal along a chassis axis when it is small, with a threshold read from the configuration at `+0x11c0`; type 3 does the same with the threshold at `+0x11bc`. Both thresholds are read from the object
  but **no registered setting covers those two offsets** (the Chassis block registers nothing at `+0x9c` and `+0xa0`), so their origin is open **[?]**.
- **Response (`0x8c6e10`)**: passes a float read at `+0x1178` to `0x665a10` and stores a byte equal to the value at `+0x117c` multiplied by the constant **128.0** (`0xbf1f2c`). With the registry, `+0x1178` is
  `Chassis/CarCarCollisions/Friction` and `+0x117c` is `Restitution` **[obs]**; an earlier reading had them the other way round (mistake 63). The default file gives restitution 0.2 and friction 0.025.
- **Filter (`0x8c67f0`)**: rejects a contact in several cases, among them a positive protection counter at `+0x189c`, some type-1 contacts depending on the float constants 0.3 and 0.75, and type-2 contacts depending on
  the speed at `+0x17fc` **[obs]** for the offsets and constants, **[inf]** for their meaning.

---

## 6. Mass in a contact

The nine "mass" settings of the Chassis block (`CarCarCollisions` group) occupy `+0x60` to `+0x80`, which is `+0x1180` to `+0x11a0` of the configuration object **[obs]**. The contact response does **not** read them at those
absolute offsets: it adds `0x1120` (the Chassis base) to two configuration pointers, one per vehicle, and reads `+0x60` to `+0x74` twice (once per side) and `+0x78` once; it never reads `+0x7c` or `+0x80` **[obs]**.
So **seven of the nine** are read by the response, and the readers of the last two ("lighter if AI", "remote cars lighter") are not found **[?]**.

| Setting ("Inverse mass scale if ...") | Block offset | Files holding it | Values in those files |
|---|---|---:|---|
| demolition boss vs drone | `+0x60` | 66 | 0.1 (66) |
| standard vs drone | `+0x64` | 66 | 0.3 (64), 0.1 (2) |
| standard vs crashed drone | `+0x68` | 57 | 0.1 (57) |
| drone vs demolition boss | `+0x6c` | 66 | 10 (66) |
| drone vs standard | `+0x70` | 66 | 3 (66) |
| crashed drone vs standard | `+0x74` | 57 | 10 (57) |
| "shunted cars lighter" | `+0x78` | 66 | 20 (48), 4 (18) |
| "this car lighter if AI" | `+0x7c` | 54 | 1 (54) |
| "remote cars lighter" | `+0x80` | 66 | 1.5 (66) |

**[inf]** The selection code compares the two vehicles' categories (0 standard, 1 drone, 2 demolition boss) and, for a drone, a state field at `+0x186c` equal to 5 ("crashed"); an inverse mass scale multiplies
the inverse mass, so below 1 a car counts as heavier and above 1 as lighter. On contact with a drone the standard car counts for 3 to 10 times more mass and the drone for 3 times less; against a boss the boss is
10 times heavier and the drone 10 times lighter. This asymmetric rule is the "arcade" crash tuning, and it lies **entirely in the data**.

---

## 7. Tree B: the file nothing visibly reads

The second tree is one file, `/Vehicles/Handling/Default` (hash `90cdaf0b`; **no resolved path hashes to it**, `docs/03`). It has **64 groups and 629 settings** (612 with a quoted name, 17 unquoted: 16 `Likelihood` and `ForcedPSTimer`): 44 groups under `Mods` and 20 under `Standard` **[obs]**.

- **`Standard`** reproduces the kit's component names (`Aerodynamics`, `Braking`, `Engine`, `InputRates`, `RigidBody`, `Steering`, `Suspension`, `Transmission`, `VelocityDamping`, `Wheels`) with ordinal-prefixed
  settings (`'018;Mass' = 1200.0`, `'020;Friction' = 0.25`...).
- **`Mods`** is richer than its name suggests: `AreaOfEffect`, three families of crash states (`CollisionCrashStates`, `ExplosionCrashStates`, `YawAndRollCrashState`), `Collisions` (`CarToCar`, `CarToEnvironment`,
  `CarToKeyframedObject`, `CarToSmallObjects`, `CarToWallLikeGeometry`, `WheelRaycast`), `PowerSlide` with three methods, `SlipStream`, `HighSpeedChassisVibration`, `VisualSteering`.
- **No reader (task T2, `check_vehicle_tree_b.py`).** Only two strings of the executable are paths into the tree (`…/Mods/AreaOfEffect/Time limit for Crash and Impulse` and `…/Impulse effect at boundary`). Each is bound once as a float tweak by a start-up thunk
  (`0xb83fd0..0xb84022`, `0x487ae0`); the storage and the handle have no other code reference, so the value is never read, and the compiled initial values (1.25, 0.25) differ from the file's (0.5, 0.6).
  The other 627 settings have no path string. Whether the file is loaded at all is unknown (its path does not hash from any candidate tried). **[inf]** It is an authoring-time or earlier-build file; the port keeps it as data only.
- **Link to the code (names).** 403 of its 424 ordinal-numbered setting names are not strings of the executable; of the 25 `Mods/Collisions` names only the six `CarToWallLikeGeometry` angular limits are (they are also
  registered by the Chassis registrar) ([`check_params_exe_names.py`](../../specs/checks/check_params_exe_names.py)). In the `PowerSlide` and `SlipStream` subtrees only the generic names `Common`, `Enabled` and `MaxSlipAngle` occur in the executable, plus the class name `PowerslideBehavior` (another spelling).
- **Agreement with tree A.** A few Default values agree: `Mass` 1,200, `CarCarFriction` 0.025 (tree A's `Chassis/CarCarCollisions/Friction`), `CarCarMassRatioWhenShunting` 20. The six `CarToWallLikeGeometry` limits **disagree**
  on pitch, roll and yaw (0.2 / 0.2 / 2.0 here against 0.05 / 0.05 / 20 in tree A) and agree on the three crash-state limits (15) **[obs]**.

**[inf]** Tree B is a second tuning layer of an earlier design, or the data of a feature the PC build does not use; the evidence is the absent names, the kit vocabulary of a kit that is not built, and values
that overlap with tree A. **[?]** Nothing shows that any shipped code reads it. A port should treat tree A as the source of truth and tree B as unread until a loader is found.

---

## 8. What the port must reproduce

| Behaviour | How | Notes |
|---|---|---|
| Collision-type table | store the 34 values and mirror them, or load `analysis/collision-type-matrix.tsv`; mind the (5,7) / (7,5) conflict, which resolves to 4 | §5.1 |
| Contact response | friction from `+0x1178`, restitution from `+0x117c` scaled to a byte by 128, mass factors from the Chassis block as in §6 | restitution as a byte quantises it to 1/128 **[inf]** |
| Mass factors | the nine settings by vehicle category, per side of the contact | §6 |
| Settings | read the per-vehicle files by name; keep values outside the registered ranges; do not clamp | §2.1, §3 |
| Vehicle model | do **not** port Havok's vehicle kit; the model is the studio's per-vehicle code and tree A | §1 |
| Tree B | ignore until a reader is found | §7 |

Fidelity note: the numbers that decide a crash are data (`Default`, 71 files). The rules around them (type table, thresholds, category selection) are code that can be copied exactly on top of any physics engine; what cannot be
copied is the solver's response to the same inputs (chapter 5).

---

## Port update (2026-10-18): the model is now code

Chapter 6 asked who drives the car and left the model open; chapter 6b (§13) and the crates `ss-vehicle` and `ss-driving` (`docs/36`) have since transcribed it. What changes for this chapter's questions:

- **Who drives the car.** Confirmed by transcription: the 27 steps of the update `0x8c1450` run on the studio's own rigid-body handling, not on Havok's vehicle kit, and there is no gearbox (the engine is a set of speed-to-acceleration curves; the transmission strings of the image are kit reflection data, chapter 6b §13.4). The 71 settings files of tree A feed it through the binder `0x8bd830`.
- **The collision callback of §4 and the mass rule of §6 are running code.** The chassis callback `0x8c7570` (all event types) with its response `0x8c6e10`, filter `0x8c67f0` and reaction `0x8c6760` are replayed against the original code on the interpreter (900, 1,500 and 2,500 cases) and wired to the `ss-physics` contact hooks by `ss-driving::chassis_feed` (chapter 6b §13.10); the inverse-mass scales of §6 reach the solver rows (`ContactEvent::inv_mass_scale`, chapter 5 update) **[obs]**.
- **A car on a real level.** `Musclecar_12`, spawned from its `.params` and `.rdata`, dropped on a flat slab settles on its four springs (suspension lengths 412 / 412 / 371 / 371 mm, origin 33 mm above the ground) and freezes after 3 s without input; with the steering at full lock after 4 s of throttle the heading changes by 51.3 degrees in 2 s at 56 mph (`docs/36` §6, `check_driving_crate.py`) **[obs]**. The wheel rays see only layer 9 and the chassis layer 27 and not 28 (the layer table of chapter 5, measured on the data).
- **The "mode state machine"** `0x8cd730` (crash states) is not a wheel thing; its data file is `Vehicles/CrashState/Generic.params`, and the registrar `0x8d9b50` registers 2,289 settings (chapter 6b §13.6, §13.9).
- **Still not read, as listed below:** the readers of the Chassis offsets `+0x7c` and `+0x80`, the origin of tree B, the meaning of types 11 to 18, the keyframed trucks' callback. The truck model `0x7d4740` is ported (chapter 6b §13.5), which closes only its arithmetic.

## What is not known yet
- **[?]** The model itself — partly answered in [chapter 6b](06b-vehicle-update.md): the readers were found by following the configuration pointers of the binder `0x8bd830`; 18 pieces of the update `0x8c1450` are transcribed (phase B added body roll, low speed, steering with its nudge, drift, wheel rotation and the named truck settings), collision, drive torque and the eight wheel handlers are bounded and inventoried but not transcribed. The "arcade model" `0x7d4740` is the truck's.
- **[?]** The readers of the Chassis offsets `+0x7c` and `+0x80`, the origin of the thresholds at object offsets `+0x11bc` and `+0x11c0`, and the three unregistered gaps (0x54, 4, 4 bytes).
- **[?]** Why tree B carries the kit's vocabulary and where its path went (nothing reads it, section 7).
- **[?]** The meaning of types 11 to 18. The 32 layer names are known (an enum table at `0xd37308`, docs/19 section 2): layers 3, 6 and 26 are the chassis skins `CAR_VS_ENV_SKIN`, `CAR_CORE_SKIN` and `CRASHINGCAR_VS_ENV_SKIN`, not player/opponent/special state.
- **[?]** Where default values come from: the code carries none, and the `Default` file covers only part of the groups.
- **[?]** The seventh word of the curve record (2 or 10), the names of the 12 surface materials of `HandlingModifiers`, and the serialiser's read path (clamping or not).
- **[?]** The keyframed trucks (`cKeyframedTruckCollisionCallbackInstance`). The filter `cRejectRaycastChassisListener` is solved: it rejects the car's own chassis collidable from the wheel-ray phantom (layer `CARWHEELS`), with no angle rule (docs/19 section C).

## Checks that lock this chapter
[`specs/checks/check_chapter6.py`](../../specs/checks/check_chapter6.py): A the vehicle kit (14 classes, the block, its single entry, absent from packfiles, the reject-ray listener, the correction in `docs/19`); B the
callback vtables, handler sizes and the readers and writer of the table; C the replay of `0x7d9b20` from its instructions, the matrix properties and the type pairs; the response, event and filter reads and constants; D the
loader, its callers, the 17 registrars and their table, the setter, trees A and B; E the mass settings and the Chassis mass spread; F the arcade-model hooks and the gravity action. Related:
`check_vehicle_registrars.py`, `check_vehicle_registry.py`, `check_vehicle_configs.py`, `check_params_exe_names.py`, `check_collision_matrix.py`, `check_havok_usage.py` and `check_physics_rest.py` (chapter 5).

## Mistakes related to this chapter
See `docs/mistakes.md` and the entries proposed in this chapter's report: the Havok vehicle kit inferred as the driving model from member names alone; the mass-factor slots said to be "exactly the slots read by the response" (the
response reads seven of the nine, through a block pointer, not at the absolute offsets); 13 kit classes counted where the kit has 14 (the viewer included, the tyre-mark classes left out); an offset-scan of the code for readers of the registered settings, which
returns mostly unrelated structures and had to be dropped.
