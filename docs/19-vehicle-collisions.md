# 19 — Chassis collisions: the crash feel is a 32 × 32 table and a data schema, not the solver

**The question.** When a car touches anything, what makes the crash "feel"? Study of `VehiclePhysics::cChassisCollisionCallbackInstance`: the code that, on every contact between a vehicle chassis and another object, decides **whether the contact counts, how it bounces and which event it produces**. The constraint is that Havok ([12](12-havok.md)) is a black box with no symbols, so the studio's rules have to be found where they hook in: a callback object with five virtual slots, a collision-type table filled at run time, and 71 settings files whose schema is registered by the code.

**The finding in one paragraph.** The crash behaviour is **data plus local rules**: a 32 × 32 table of collision types (17 types, 30 distinct layer pairs, built by `0x7d9b20`), four handlers that read it (filter, response, event, reaction), and a settings schema of 227 registered rows in 17 sub-blocks of the vehicle object, whose ranges match the shipped data exactly. The mass asymmetry between standard cars, drones and bosses lives entirely in those files. **[ctx?]** For a console-first team, keeping this tuning in text files that can be reloaded without a rebuild is a common way to iterate on handling and crashes.

> Provenance: written by Claude under human direction. Tags: **[obs]** observed in the decompiled code (a check is named), **[inf]** inferred, **[?]** unknown, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). The review chapter is [chapter 6](review/06-driving-and-collisions.md); the Havok side is [12](12-havok.md) and the rewind side [13](13-in-house-physics-layer.md).

## 1. One callback object with five virtual slots receives every chassis contact

**[obs]** `Physics::cCollisionCallbackInstance` (vtable `0xc6723c`) defines five virtual operations, four of them empty by
default (`0x8881c0`). The chassis (vtable `0xc362e8`) overrides four:

| Slot | Address | Size | Observed role |
|---|---|---|---|
| 1 | `0x8c6e10` | 1,857 B | **set the contact response**: friction, restitution, mass scaling |
| 2 | `0x8c7570` | 3,121 B | **record the collision event** and correct the normal |
| 3 | `0x8881c0` | — | unchanged (empty) |
| 4 | `0x8c6760` | 103 B | reaction by type (small call table) |
| 5 | `0x8c67f0` | 1,553 B | **filter**: accepts or rejects the contact |

**[inf]** These five roles resemble the Havok contact callbacks (contact point added, processed, removed); the exact
correspondence with the Havok API names is not established.

## 2. The type table is 32 × 32 words and does not exist on disk: it is filled at startup

**[obs]** Every handler starts with the same operation: read a **collision type** from a 32 × 32-word table
`DAT_00d830c0`, at index `layer A × 32 + layer B`, where the two layers come from two fields of the contact. **The table is
not in the file**: it lies in the zero-initialised memory area **after** the end of the `.data` stored on disk (reading it
from the exe returns content of another section, see error no. 38). It is filled at run time by `0x7d9b20` (next to the
`cCollisionFilter` methods), which:

1. zeroes the 1,024 words;
2. writes 34 values at fixed addresses;
3. **makes the table symmetric** (each non-zero cell is copied to the transposed cell).

The function is fully deterministic, so it was replayed without running the game. Result in
`analysis/collision-type-matrix.tsv` (symmetry verified, 30 distinct pairs, 17 types).

```mermaid
flowchart LR
    H["Havok contact<br/>between two bodies"] --> CB["cChassisCollisionCallbackInstance"]
    CB --> L["Read the two layers<br/>contact fields 0x26 and 0x27 [obs]"]
    L --> T["32 x 32 table<br/>filled by 0x7d9b20 [obs]"]
    T --> TY{"collision type"}
    TY --> F["Filter 0x8c67f0<br/>accept or reject [obs]"]
    TY --> R["Response 0x8c6e10<br/>friction, restitution, masses [obs on shape, inf on meaning]"]
    TY --> E["Event 0x8c7570<br/>counters, normal, recording [obs]"]
```

### The 17 types and the layer pairs that produce them **[obs]**

| Type | Layer pairs (A, B) |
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
| 11 to 18 | one pair each: 11=(2,9) 12=(2,19) 13=(2,2) 14=(2,24) 15=(9,24) 16=(19,24) 17=(24,24) 18=(9,16) |

Fifteen layers are used (2, 3, 4, 5, 6, 7, 9, 16, 17, 19, 24, 26, 27, 28, 31); the other cells are 0 ("no special
handling").

### The 32 layer names **[obs]**

The executable carries the layer enum as a table of 32 string pointers at `0xd37308` (identifier = index; strings at
`0xc14ab4..0xc14d68`). The two placeholder entries spell their own index (`__unused_enum_entry_21__`, `..._25__`), which fixes the order.
No code reads the table (the names serve the export tools). The names are corroborated by the filter replayed from `0x7da200`: the three layers that collide with
layer 0 only (1, 18, 20) are exactly the three `NON_COLLIDABLE` ones, and the four layers named by the seven debug flags (2, 7, 11, 16) match.
Check: `specs/checks/check_vehicle_tree_b.py`.

| Id | Name | In the type matrix |
|---|---|---|
| 0 | `DONT_ASSIGN_TO_ANYTHING` | collides with all 32 layers in the filter |
| 1 | `NON_COLLIDABLE_RIGIDBODIES` | no (filter: layer 0 only) |
| 2 | `COLLIDABLE_RIGIDBODIES` | yes (furniture) |
| 3 | `CAR_VS_ENV_SKIN` | yes (chassis) |
| 4 | `CAR_VS_CAR_SKIN` | yes (chassis) |
| 5 | `CAR_VS_OBJECT_SKIN` | yes (chassis) |
| 6 | `CAR_CORE_SKIN` | yes (chassis) |
| 7 | `DYNAMIC_CAR_PART` | yes |
| 8 | `CARWHEELS` | no; filter info of the wheel-ray phantoms (section C below) |
| 9 | `ENVIRONMENT` | yes |
| 10 | `TRIGGERBOX` | no |
| 11 | `AREA_OF_EFFECT` | no |
| 12 | `RESPOT_BOX` | no |
| 13 | `HANDLING_MODIFIER_BOX` | no |
| 14 | `CRASH_STATE_RAYCASTS` | no |
| 15 | `FIX_RIGID_BODIES_PHANTOM` | no |
| 16 | `DEBRIS_COLLIDABLE` | yes |
| 17 | `ANIMATION_COLLIDABLE` | yes |
| 18 | `ANIMATION_NON_COLLIDABLE` | no (filter: layer 0 only) |
| 19 | `KEYFRAMED_RIGIDBODIES` | yes |
| 20 | `KEYFRAMED_RIGIDBODIES_NON_COLLIDABLE` | no (filter: layer 0 only) |
| 21 | unused | no |
| 22 | `CAMERA_COLLISION` | no |
| 23 | `CAMERA_LINEOFSIGHT` | no |
| 24 | `CUSTOM_RIGIDBODIES` | yes |
| 25 | unused | no |
| 26 | `CRASHINGCAR_VS_ENV_SKIN` | yes (chassis) |
| 27 | `DRIVE_TIME_MATERIAL` | yes |
| 28 | `CRASH_TIME_MATERIAL` | yes |
| 29 | `CAMERA_COLLISION_WITH_CARS` | no |
| 30 | `NEMESIS_TRUCKS` | no |
| 31 | `NEMESIS_TRUCKS_VS_CAR_SKIN` | yes |

**[obs]** Layers 3, 6 and 26 have identical type rows against 9, 19 and 24: they are the three chassis skins (against environment, core, and a car in crash state);
layers 4 and 6 meeting as type 1 are `CAR_VS_CAR_SKIN` and `CAR_CORE_SKIN`; layer 31 gives type 9 against 3 and 26 only (nemesis trucks against the
environment-skin layers). **[inf]** `DRIVE_TIME_MATERIAL` (27) meets 3 and `CRASH_TIME_MATERIAL` (28) meets 26, both as type 2, which suggests that a body
switches between a drive-time and a crash-time layer; the switch itself was not traced. The earlier guess "human player, AI, special state" for 3, 6 and 26 is
withdrawn.

## 3. Each type selects a filter, a response and an event (from the decompiled code)

**Event (`0x8c7570`) [obs]**: allocates an event record, copies positions, normals and the two bodies into it, **puts the
two bodies back in the right order** (the chassis is always "A", the normal is flipped if needed), then branches on the
type:

| Type | Observed handling | Event subtype written |
|---|---|---|
| 1 | contact with another vehicle: impact counters incremented on both, "touched" flag set, normal computed in the chassis frame; special case if both are in state `0x1d` | — |
| 2, 5, 10 | contact with scenery: counters, then **flattening of the normal** (its component along a chassis axis is removed if small; threshold read from the vehicle configuration at `+0x11c0`) | — |
| 3 | object of a specific kind (bytes 1, 0x0f, 0x10): data copied to the object, same flattening (threshold `+0x11bc`) | 2 |
| 4 | object of kind `0x11`: flag set | `0x10` |
| 6 | simple | `0x11` |
| 9 | object of kind `0x12`: dedicated counter (`+0x28`) | `0x1f` |

**Response (`0x8c6e10`)** sets two contact values according to the type: **a float** passed to `0x665a10` and **a byte** equal to a value
multiplied by 128, both read from the vehicle configuration. **[inf]** According to the configuration registry (§4, `Friction` at
`+0x58` and `Restitution` at `+0x5c` of the `CarCarCollisions` sub-block, i.e. `0x1178` and `0x117c`), for a vehicle-versus-vehicle
contact **the float is the friction and the byte ×128 is the restitution**. An earlier reading had them the other way round (error no. 63). For
vehicle-versus-vehicle contacts the response also applies **mass factors** chosen according to the categories of the two vehicles (§4, A.2).

**Filter (`0x8c67f0`) [obs]**: rejects the contact (sets a flag to 1) in several cases, including: a global debug flag;
a vehicle whose protection counter (`+0x189c`) is positive; some type 1 contacts depending on thresholds (0.3 and 0.75);
type 2 contacts depending on speed (`+0x17fc`) and tuning constants.

## 4. The settings are data: two vehicle-settings trees, and only one is read by the code

*Correction (see error no. 61)*: the first version of this section attributed the names registered by the code to the `Handling` file. There are in fact
**two distinct trees**, measured by `check_vehicle_configs.py`:

| | A. `/Vehicles/Config/<name>` | B. `/Vehicles/Handling/Default` |
|---|---|---|
| Files | **71** (one per vehicle configuration); `Default` = `974adf53` (hash of `vehicles/handling/configs/default.params`) | one file of shared settings (`90cdaf0b`, original name unresolved) |
| Nature | **game-specific** settings | settings that **reuse the member names of Havok's vehicle kit** (`Standard/…`; the kit itself is never built, section B) plus modifiers (`Mods/…`) |
| Link to the code | **by name**: the names registered by `0x8df100` exist in the files (25 in `Default`, all in the set; exact count in A.3) | **absent by name**: 281 of the 312 ordinal names (`NNN;Name`) are not in the exe |
| Loader | `0x8da2e0` (18 registration functions, one per group) called by `0x8c3120` and `0x8c3590`, which build `Vehicles/Handling/Configs/<name>.params` (and a companion `.rdata`, present in the archives for 39 of the 68 distinct car names: the four wheel centres, docs/36 section 5) | not traced **[?]** |

```mermaid
flowchart TB
    subgraph A["A. /Vehicles/Config/name: 71 files [obs]"]
        A1["Chassis, CarCarCollisions, GreasedWall,<br/>LimitAngVelInCollisions, Collision, Drift,<br/>Engine, Suspension, WeightTransfer…<br/>24 groups in Default"]
    end
    subgraph B["B. /Vehicles/Handling/Default: shared settings [obs]"]
        B1["Standard: Aerodynamics, Braking, Engine,<br/>Steering, Suspension, Transmission,<br/>VelocityDamping, Wheels, RigidBody"]
        B2["Mods: Collisions, AreaOfEffect,<br/>CrashStates…"]
    end
    LOAD["0x8da2e0: 18 group registrars<br/>called by 0x8c3120 / 0x8c3590 [obs]"] -->|"link by name"| A
    HK["Havok vehicle kit: 14 classes linked,<br/>never constructed [obs, corrected]"] -.->|"member names only [obs]"| B1
    B1 -.->|"read not traced [?]"| GAME["Game code"]
    B2 -.->|"read not traced [?]"| GAME
```

### A. The game-specific configuration **[obs]**
In `Default`: `Chassis` (mass 1,200, centre of gravity, inertia…), `Chassis/CarCarCollisions` (**restitution 0.2, friction
0.025**), `Chassis/GreasedWall` (`MaxSpeed` 2.5, `MinSteer` 0.5, `MinThrottle` 0.5, `TorqueMagnitude` 0.3),
`Chassis/LimitAngVelInCollisions` (pitch and roll 0.05, yaw 20; in crash state 15; `CarCarYawVelocityLimit` 0.2),
then `Collision` and `Collision/CrashCriterion`, `Drift` (extra torque, slip speeds), `Engine/TractionControl`,
`VelocityAssist`, `WeightTransfer`. The eight "Inverse mass scale if …" factors and the two "Make … lighter on collisions"
settings are in **other** files of these 71 than `Default` (they are missing there).

### A.1 Layout of the `Chassis` sub-block (registry `0x8df100`) **[obs]**
The function `0x8df100` registers **31** scalar settings (`Mass` at `+0x0`, 1 to 4,000, plus 30 others) and one vector, the centre of gravity `COM`, at `+0x10` (the first version of this section counted 30: `Mass` was missing, error no. 71), with their **offset in the sub-block** and their **range**; the full table is
`analysis/vehicle-chassis-registry.tsv`. The groups: `Chassis` (dampings `+0x30`/`+0x34`, inertia `+0x20…+0x2c`,
`YVelocityDamping` `+0xd8`, `BodyHeightOffset` `+0xa4`), `LimitAngVelInCollisions` (`+0xac…+0xc4`), `GreasedWall` (`+0xc8…+0xd4`) and
`CarCarCollisions` (`+0x58…+0x80`). **Measurement** (`check_vehicle_registry.py`): over **2,053** occurrences located in the registered
group, the `(min, max)` range written in the data files is **identical** to the one registered by the code, and all values lie within the range. The settings
files are therefore produced from the schema in the code. 980 other occurrences of these names are **collisions** with other groups (wheel `Friction`…), excluded.

### A.2 Mass factors between vehicle categories **[obs on layout and values, inf on interpretation]**
Six "Inverse mass scale" settings (`+0x60…+0x74`) and three "lighter" settings (`+0x78`, `+0x7c`, `+0x80`) occupy nine consecutive slots. With
a sub-block base of `0x1120`, they land on `0x1180…0x11a0`. *Corrected (chapter 6 check)*: the contact response (`0x8c6e10`) does
not use these absolute displacements; it adds `0x1120` to two configuration pointers (one per vehicle) and reads the Chassis block
at `+0x60…+0x74` (twice each, once per side) and `+0x78` (once), so **seven of the nine slots** are read there. The last two
(`+0x7c` "this car lighter if AI", `+0x80` "remote cars lighter") are not read by the response; their readers are not traced
**[?]**. Reading the selection code cross-checks the names: the vehicle categories are
**0 = standard, 1 = drone, 2 = demolition boss**, and state `5` (field `+0x186c`) = "crashed" drone.

| Factor ("inverse mass scale if …") | Slot | Range (code) | Values in the 71 files |
|---|---|---|---|
| boss vs drone | `0x1180` | 0 to 1 | 0.1 (66 files) |
| standard vs drone | `0x1184` | 0 to 1 | 0.1 or 0.3 (66) |
| standard vs crashed drone | `0x1188` | 0 to 1 | 0.1 (57) |
| drone vs boss | `0x118c` | 1 to 100 | 10 (66) |
| drone vs standard | `0x1190` | 1 to 100 | 3 (66) |
| crashed drone vs standard | `0x1194` | 1 to 100 | 10 (57) |
| shunted cars lighter | `0x1198` | 1 to 100 | 4 or 20 (66) |
| this car lighter if AI | `0x119c` | 1 to 100 | 1 (54) |
| remote cars lighter | `0x11a0` | 1 to 20 | 1.5 (66) |

**[inf]** An "inverse mass scale" multiplies the inverse mass of the vehicle in the contact: below 1 it becomes **heavier**, above 1
**lighter**. The original rule is therefore asymmetric: on contact with a drone, the standard vehicle counts for 3 to 10 times more mass
(×0.1 or ×0.3) and the drone for 3 times less (×3); against a boss, the boss is 10 times heavier (×0.1) and the drone 10 times lighter (×10);
a crashed drone is 10 times lighter. This is the "arcade" crash tuning, and it lies **entirely in the data**.

### A.3 The 17 other registrars: where they write in the vehicle object **[obs]**
`0x8da2e0` calls 17 functions 18 times (the `Chassis` sub-block of A.1 is one of them): each receives the address of **its sub-block** in the vehicle
object (`this + base`) and declares its settings `(group, name, offset, range)`. The full table, produced by `tools/vehicle/registry_extract.py`
by reading the exe code, is `analysis/vehicle-registry-all.tsv` (227 rows); `check_vehicle_registrars.py` recomputes it and compares.

| Registrar | Base | Size | Groups (in `/Vehicles/Config/<name>/`) | Floats | Curves | Others |
|---|---|---|---|---|---|---|
| `0x8e6830` | `+0xac` | 0x20 | WeightTransfer, …/LongSensitivity, …/LatSensitivity | 8 | 0 | |
| `0x8e5130` | `+0xcc` | 0x3c0 | Drift: Side Speed, Speed Maintain, Extra Torque, Extra Counter Torque, GameLogicDrifingState, SlipSpeedsToApplyEffects | 6 | 13 | |
| `0x8e3bc0` | `+0x48c` | 0x34c | Engine, …/TractionControl, …/HammerOn, …/GasTurningTorque | 15 | 7 | |
| `0x8e3340` | `+0x7d8` | 0x138 | Brake | 2 | 2 | |
| `0x8e29b0` | `+0x910` (arg 0) and `+0xae0` (arg 1) | 0x1d0 each | **Rear Wheels** (arg 0), **Front Wheels** (arg 1) | 4 | 5 | |
| `0x8e1ed0` | `+0xcb0` | 0x1f0 | Suspension, …/FrontAxle, …/RearAxle | 19 | 4 | 2 vectors |
| `0x8e0130` | `+0xea0` | 0x280 | Steering (+ OverSteer, SteeringDrag), NudgeInBehaviour (+ 5 subgroups) | 31 | 7 | 1 boolean |
| `0x8df100` | `+0x1120` | 0xe0 | Chassis (+ LimitAngVelInCollisions, GreasedWall, CarCarCollisions) | 31 | 0 | COM vector |
| `0x8ded40` | `+0x1200` | 0x10 | VelocityAssist | 4 | 0 | |
| `0x8de980` | `+0x1210` | 0x90 | AeroDynamics | 0 | 2 | |
| `0x8dde80` | `+0x12a0` | 0xd8 | Collision (+ CrashCriterion, Object Collisions, CollisionsWithNemesis) | 18 | 2 | |
| `0x8dda10` | `+0x1378` | 0x4c | Draft | 1 | 1 | |
| `0x8dd790` | `+0x13c4` | 0x10 | AreaOfEffect | 4 | 0 | |
| `0x8dd3a0` | `+0x13d4` | 0x68 | HandlingModifiers (SurfaceMaterials ×12, Acceleration Boxes, SlowDown Boxes) | 4 | 0 | |
| `0x8dd220` | `+0x143c` | 0xc | HighSpeedEffects | 3 | 0 | |
| `0x8dd000` | `+0x1448` | 0x48 | LowSpeed | 0 | 1 | |
| `0x8dc800` | `+0x1490` | ≥ 0x50 | BodyRoll/Pitch, BodyRoll/Roll | 20 | 0 | |

The size is the gap to the next base. **Measurements** (`check_vehicle_registrars.py`):
- the 18 calls and their bases are read from the code of `0x8da2e0`; the argument of `0x8e29b0` (0 = `Rear Wheels`, non-zero = `Front Wheels`) is read in the function;
- **no field overlaps another** within a sub-block (float 4 bytes, boolean 1, vector 12, curve **72 bytes**);
- **14 of 17 sub-blocks end exactly where the next one begins** (rounded to 4): the layout covers the object without gaps. The other three leave
  a gap of `0x54` bytes (Suspension), 4 (Steering) and 4 (Chassis): unregistered fields **[?]**.

```mermaid
flowchart LR
    W["+0xac WeightTransfer 0x20"] --> D["+0xcc Drift 0x3c0"] --> E["+0x48c Engine 0x34c"] --> B["+0x7d8 Brake 0x138"]
    B --> RW["+0x910 Rear Wheels 0x1d0"] --> FW["+0xae0 Front Wheels 0x1d0"] --> S["+0xcb0 Suspension 0x1f0<br/>gap 0x54"]
    S --> ST["+0xea0 Steering + Nudge 0x280"] --> C["+0x1120 Chassis 0xe0"] --> V["+0x1200 VelocityAssist"] --> A["+0x1210 AeroDynamics"]
    A --> CO["+0x12a0 Collision"] --> DR["+0x1378 Draft"] --> AE["+0x13c4 AreaOfEffect"] --> H["+0x13d4 HandlingModifiers"]
    H --> HS["+0x143c HighSpeed"] --> L["+0x1448 LowSpeed"] --> BR["+0x1490 BodyRoll"]
```

### A.4 The setting types **[obs]**
Four shapes, identified by the function called:
- **float** (`0x487ae0`): creates a 16-byte object (method table `0xbb2468`, pointer to the field, `min`, `max`) and enters it in the registry of
  tweak variables. **The code has no default value**: the call receives only `(pointer, min, max)`; the `Default` column of the tables
  below is the value from the `Default` file (`974adf53`), which covers only part of the groups (empty cells), and the median is over the 71 files.
  Booleans (`0x487b40`) have neither range nor default (only one: `OnlyAlignWheelsOnceCountersteered`, `+0x278`).
- **3D vector** (`0x82a080`, 12 bytes, common range): chassis `COM` (`+0x10`, −2 to 2) and `HardPoint` of each axle (−5 to 5); the files have
  the rows `COM.x`, `COM.y`, `COM.z` (three ordinals).
- **curve** (`0x488620`, **72-byte** record: offsets of the curves in one group are spaced by `0x48`): the initial record holds **three (min, max)
  pairs** and a seventh word; the files have **three rows** per curve: `Name` (array, range = 1st pair), `Name_<x axis>Max` (2nd pair) and
  `Name_<y axis>Scale` (3rd pair). Example (`Draft`): `SpeedToDraftAccelerationCurve` (0 to 1), `…_Speed MPHMax` (0 to 180), `…_acceleration MPHScale` (0 to 100).
  Over 3,302 occurrences, 3,084 have all three ranges **identical** to the record. The **seventh word** is 2 (35 curves) or 10 (Engine, Brake, Suspension):
  meaning unknown **[?]**. The number of points in the arrays varies between files (2, 5, 7, 10, 11, 20): it is not this word.
- **model group** (`0x8dd3a0`): a loop over **12** materials (name supplied by `0x7d7050`), each with `Friction` (0 to 1, `+8×i`) and `Drag` (0 to 50, `+8×i+4`);
  the 12 groups `handling cobbles … handling wood` in the files all have these two settings with these ranges. The names are not in the exe as fixed text **[?]**.

Two confirmed reading traps: (1) **three names are registered twice in their group**, at two offsets (`Steering/OverSteer/SkidAngleToReduceSteering` `+0x210`
and `+0x214`; `BodyRoll/{Pitch,Roll}/MaxVelocity` ordinals 004 and 009): matching by `(group, name)` is ambiguous there, the registration order or the ordinal is required;
(2) the names of some groups carry their ordinal in the exe text (`003;EngineBrakingVsSpeed`, with gaps: `HammerOn` skips `001`), those of the
`Chassis` sub-block do not (the file then adds the registration ordinal, `Mass` = 000).

### A.5 Code and data: what agrees, what diverges **[obs on measurements, inf on causes]**
Measured over the 71 files (`check_vehicle_registrars.py`):
- **all** registered floats and curves exist in the files by `(group, name)` (the material model group aside, verified separately);
- the row order within a group follows the **registration order** (22,007 rows, 0 out of order);
- the range written in the file is **identical** to the one in the code in 11,139 float occurrences; it **differs** in 360 occurrences, all in
  10 settings: `AreaOfEffect/SideAcceleration` (15 instead of 10, 2 files), `BodyRoll/{Pitch,Roll}/{SpringStrength,DriftSpringStrength}` (500 instead of 100, up to 13 files),
  `Front|Rear Wheels/{Lat,Long}AdhesiveLimit` (1 instead of 2, 70 files of 71), `WeightTransfer/LongSensitivity/LongAccelSensitivity` (5 instead of 20, 26 files);
  and for 7 curves (218 occurrences): `Brake/BrakingVsSpeed` (scale 50 instead of 400, 70 files), `SpeedToMaxSteeringDragCurve` (scale 1 instead of 50, 66 files),
  `DriftAngleToDownforceScale` of both axles, `TimeSteeringToSensitivity`, `RearSlipToApplySkidAccelCurve`, `SpeedToExtraBrakeTurningTorque`.
  **[inf]** These files were written by an older version of the schema: the range is **record metadata**, not a constraint; among
  the occurrences with a diverging range, 7 values are outside the file range, 5 of them within the code range (`BrakingVsSpeed`: value 150 for a file range of 0 to 50, code 0 to 400).
  Whole groups are also absent from the older files (`AreaOfEffect` has only one `Vulnerability` row in 11 files against 4 settings in the code;
  `CarCarCollisions` and `CrashCriterion`: 57 files against 9 with the current numbering) **[?]** not measured by a check.
- **136 data values are outside the registered range** (6 settings: `VelocityAssist/MaxSideSpeedAtFullScale` is 500 in 32 files, 50 in 25 and 40 in 14 for a range of 0 to 20 (corrected by `check_chapter6.py`: the first version said 50 in all 71 files),
  `MaxSideSpeedAtZeroScale`, `AreaOfEffect/DriftYaw`, `HighSpeedEffects/mHighSpeedMPH`, `MaxLongSensitivity`, `RearLatSlipToApplyAdhesiveLimitScale`).
- The **float setter** (method 6 of `0xbb2468`, `0x487540`) copies the value **without comparing it** to `min`/`max`; the bounds are used only when writing the file
  (method 1 `0x4874f0`, which passes value, `min` and `max` to an object received as argument). **[inf]** The range is an editor/file bound, not an engine clamp. The serialiser read path
  is not traced **[?]**: for fidelity, do not clamp until this is established.

### A.6 Settings tables (offset in the sub-block)
An offset is relative to the sub-block base (A.3). Curve: *y* = value range, then *x* axis (max range) and *y* axis (scale). `Default`: value from the `Default`
file when the group appears there; Median: over the 71 files (values with order of magnitude, not original code values). Generated by `tools/vehicle/registry_md.py`.

#### `0x8e6830` @ `+0xac`: WeightTransfer (0x20 bytes)

| Group | Setting | Off. | Type | Min / max | `Default` | Median |
|---|---|---|---|---|---|---|
| WeightTransfer/LongSensitivity | MinLongSensitivity | 0x8 | float | 0 .. 5 |  | 1 |
| WeightTransfer/LongSensitivity | MaxLongSensitivity | 0xc | float | 0 .. 5 |  | 5 |
| WeightTransfer/LongSensitivity | LongDecelSensitivityFromSteering | 0x10 | float | 0 .. 200 |  | 30 |
| WeightTransfer/LongSensitivity | LongDecelSensitivityFromNoSteering | 0x14 | float | -200 .. 0 |  | -5 |
| WeightTransfer/LongSensitivity | LongAccelSensitivity | 0x18 | float | 0 .. 20 |  | 5 |
| WeightTransfer/LatSensitivity | LatSensitivity | 0x1c | float | 0 .. 5 |  | 1 |
| WeightTransfer | WeightTransferYOffset | 0x0 | float | 0 .. 2 | 0.15 | 0.15 |
| WeightTransfer | WeightTransferZOffset | 0x4 | float | 0 .. 2 | 0.0 | 0 |

#### `0x8e5130` @ `+0xcc`: Drift (0x3c0 bytes)

| Group | Setting | Off. | Type | Min / max | `Default` | Median |
|---|---|---|---|---|---|---|
| Drift/Side Speed | SkidAngleToLatAdhesiveLimitScaleCurve | 0x0 | curve 10 pts | y 0..1 ; Angle 0..90 ; AdhesiveLimit 0..1 |  |  |
| Drift/Side Speed | SkidAngleToSideDampeningForce | 0x48 | curve 10 pts | y 0..1 ; Angle 0..90 ; Acceleration 0..60 |  |  |
| Drift/Side Speed | SkidAngleToSideDampeningWithoutGasCurve | 0x90 | curve 10 pts | y 0..1 ; Angle 0..90 ; Acceleration 0..60 |  |  |
| Drift/Side Speed | SkidAngleToSideDampeningWithSteeringIn | 0xd8 | curve 10 pts | y 0..1 ; Angle 0..90 ; Acceleration 0..60 |  |  |
| Drift/Side Speed | AtSpeedToMaxSideSpeed | 0x120 | curve 10 pts | y 0..1 ; AtSpeed 0..180 ; MaxSideSpeed 0..180 |  |  |
| Drift/Speed Maintain | SpeedToMaxMaintainAccel | 0x168 | curve 10 pts | y 0..1 ; Speed (MPH) 0..180 ; Accel (MPH) 0..180 |  |  |
| Drift/Speed Maintain | SpeedToExtraDriftAccel | 0x1b0 | curve 10 pts | y 0..1 ; Speed (MPH) 0..180 ; Accel (MPH) 0..180 |  |  |
| Drift/Extra Torque | SkidAngleToGasTorqueCurve | 0x1f8 | curve 10 pts | y 0..1 ; Angle 0..90 ; Acceleration 0..100 |  |  |
| Drift/Extra Torque | SkidAngleToNoGasTorqueCurve | 0x240 | curve 10 pts | y -1..1 ; Angle 0..90 ; Acceleration 0..100 |  |  |
| Drift/Extra Torque | SkidAngleToSteeringTorqueCurve | 0x288 | curve 10 pts | y 0..1 ; Angle 0..90 ; Acceleration 0..100 |  |  |
| Drift/Extra Torque | SkidAngleToSteeringAndBrakeTorqueCurve | 0x2d0 | curve 10 pts | y 0..1 ; Angle 0..90 ; Acceleration 0..100 |  |  |
| Drift/Extra Counter Torque | SkidAngleToCounterSteeringTorqueCurve | 0x318 | curve 10 pts | y 0..1 ; Angle 0..90 ; Acceleration 0..100 |  |  |
| Drift/Extra Counter Torque | SkidAngleToCounterSteeringAndBrakeTorqueCurve | 0x360 | curve 10 pts | y 0..1 ; Angle 0..90 ; Acceleration 0..100 |  |  |
| Drift/SlipSpeedsToApplyEffects | RearLatSlipToApplyAdhesiveLimitScale | 0x3a8 | float | 0 .. 10 | 5.0 | 3.75 |
| Drift/SlipSpeedsToApplyEffects | RearLatSlipToApplyExtraAcceleration | 0x3b0 | float | 0 .. 10 | 5.0 | 3.75 |
| Drift/SlipSpeedsToApplyEffects | RearLatSlipToApplyExtraTorque | 0x3ac | float | 0 .. 10 | 5.0 | 3 |
| Drift/SlipSpeedsToApplyEffects | RearLatSlipToApplyDampening | 0x3b4 | float | 0 .. 10 | 5.0 | 3 |
| Drift/GameLogicDrifingState | MinSpeed | 0x3b8 | float | 0 .. 150 | 50.0 | 50 |
| Drift/GameLogicDrifingState | RearLatSlipThreshold | 0x3bc | float | 0 .. 20 | 5.0 | 5 |

#### `0x8e3bc0` @ `+0x48c`: Engine (0x34c bytes)

| Group | Setting | Off. | Type | Min / max | `Default` | Median |
|---|---|---|---|---|---|---|
| Engine | AccelerationVsSpeed | 0x50 | curve 10 pts | y 0..1 ; Speed(mph) 0..140 ; Acceleration(mph per sec) 0..40 |  |  |
| Engine | SkidAccelerationVsSpeed | 0xc0 | curve 10 pts | y 0..1 ; Speed(mph) 0..140 ; Acceleration(mph per sec) 0..40 |  |  |
| Engine | RearSlipToApplySkidAccelCurve | 0x130 | curve 10 pts | y 0..1 ; Slip 0..1 ; Ratio 0..40 |  |  |
| Engine | EngineBrakingVsSpeed | 0x1a0 | curve 10 pts | y 0..1 ; Speed(mph) 0..140 ; EngineBraking(mph per sec) 0..40 |  |  |
| Engine | ReversingVsSpeed | 0x210 | curve 10 pts | y 0..1 ; Speed(mph) 0..50 ; Reversing(mph per sec) 0..40 |  |  |
| Engine | RearWheelPower | 0x280 | float | 0 .. 1 |  | 1 |
| Engine | FrontWheelPower | 0x284 | float | 0 .. 1 |  | 0 |
| Engine/TractionControl | StandardDrivingWheelSpinTractionControlCurve | 0x288 | curve 10 pts | y 0..1 ; WheelSpin 0..20 ; TractionControl 0..1 |  |  |
| Engine/TractionControl | StabaliseWheelSpinTractionControlCurve | 0x2d0 | curve 10 pts | y 0..1 ; WheelSpin 0..20 ; TractionControl 0..1 |  |  |
| Engine/TractionControl | TimeToStabaliseDriftExit | 0x318 | float | 0 .. 5 | 2.0 | 2 |
| Engine/TractionControl | TimeToStabaliseJumpLanding | 0x31c | float | 0 .. 5 | 2.0 | 2 |
| Engine/TractionControl | TimeToStabaliseCollision | 0x320 | float | 0 .. 5 | 2.0 | 2 |
| Engine/HammerOn | HammerOnEngineTorque | 0x324 | float | 0 .. 1 |  | 0.0199999 |
| Engine/HammerOn | HammerOnYawTorque | 0x328 | float | 0 .. 100000 |  | 20000 |
| Engine/HammerOn | ExtraHammerOnSteeringGrip | 0x32c | float | 0 .. 400 |  | 100 |
| Engine/HammerOn | ThresholdForLettingOff | 0x330 | float | 0 .. 1 |  | 0.05 |
| Engine/HammerOn | TimeToHammerOn | 0x334 | float | 0 .. 1 |  | 0.0199999 |
| Engine/GasTurningTorque | Increment | 0x338 | float | 0 .. 30 |  | 10 |
| Engine/GasTurningTorque | Decrement | 0x33c | float | 0 .. 30 |  | 0.5 |
| Engine/GasTurningTorque | Torque | 0x340 | float | 0 .. 40000 |  | 0 |
| Engine/GasTurningTorque | GasThreshold | 0x344 | float | 0 .. 1 |  | 0.4 |
| Engine/GasTurningTorque | MaxYaw | 0x348 | float | 0 .. 2 |  | 1 |

#### `0x8e3340` @ `+0x7d8`: Brake (0x138 bytes)

| Group | Setting | Off. | Type | Min / max | `Default` | Median |
|---|---|---|---|---|---|---|
| Brake | BrakingVsSpeed | 0x50 | curve 10 pts | y 0..1 ; Speed(mph) 0..140 ; Braking(mph per sec) 0..400 |  |  |
| Brake | FrontAxleBrakePercent | 0x130 | float | 0 .. 1 | 0.1 | 0.1 |
| Brake | HandBrakeAccel | 0x134 | float | 0 .. 400 | 250.0 | 250 |
| Brake | SpeedToExtraBrakeTurningTorque | 0xc0 | curve 10 pts | y 0..1 ; Speed(mph) 0..140 ; Torque 0..30000 |  |  |

#### `0x8e29b0` @ `+0x910`: Rear Wheels (`+0x910`, arg 0) and Front Wheels (`+0xae0`, arg 1), schémas identiques (0x1d0 bytes)

| Group | Setting | Off. | Type | Min / max | `Default` | Median |
|---|---|---|---|---|---|---|
| Rear Wheels | WheelInertia | 0xe4 | float | 0 .. 2000 | 100.0 | 100 |
| Rear Wheels | LongSlipRatioToGripCurve | 0x0 | curve 10 pts | y 0..1 ; Slip Ratio 0..1 ; Grip 0..100 |  |  |
| Rear Wheels | LatSlipAngleToGripCurve | 0x70 | curve 10 pts | y 0..1 ; Slip Ratio 0..1 ; Grip 0..100 |  |  |
| Rear Wheels | LongAdhesiveLimit | 0xec | float | 0 .. 2 | 0.5 | 0.5 |
| Rear Wheels | LatAdhesiveLimit | 0xe8 | float | 0 .. 2 | 0.85 | 0.85 |
| Rear Wheels | ForceApplicationOffset | 0xf4 | float | -1 .. 1 | -0.075 | -0.075 |
| Rear Wheels | VerticalLoadToLateralForce | 0xf8 | curve 10 pts | y 0..10000 ; Load(newtons) 0..10000 ; LateralForce 0..1 |  |  |
| Rear Wheels | SpeedToFrictionDownforceFactorCurve | 0x140 | curve 10 pts | y 0..1 ; SpeedMPH 0..200 ; DownForceFactor 0..10000 |  |  |
| Rear Wheels | DriftAngleToDownforceScale | 0x188 | curve 10 pts | y 0..1 ; Angle 0..90 ; Scale 0..1 |  |  |

#### `0x8e1ed0` @ `+0xcb0`: Suspension (0x1f0 bytes)

| Group | Setting | Off. | Type | Min / max | `Default` | Median |
|---|---|---|---|---|---|---|
| Suspension/FrontAxle | HardPoint | 0x0 | vector 3 | -5 .. 5 |  |  |
| Suspension/FrontAxle | SuspensionSpringLength | 0x20 | float | 0 .. 5 | 0.66 | 0.66 |
| Suspension/FrontAxle | WheelRadius | 0x28 | float | 0 .. 2 | 0.37 | 0.32 |
| Suspension/FrontAxle | RaycastNormalClippingAngle | 0x170 | float | 0 .. 1 | 0.3 | 0.3 |
| Suspension/FrontAxle | MaxSuspensionVelocity | 0x30 | float | 0 .. 15 | 10.0 | 10 |
| Suspension/FrontAxle | SuspensionForceVsExtension | 0x50 | curve 10 pts | y 0..1 ; Extension(metres) 0..1 ; SuspensionForce 0..50 |  |  |
| Suspension/FrontAxle | SuspensionRelaxVsSuspVelocity | 0xe0 | curve 10 pts | y 0..1 ; Velocity(m per s) 0..15 ; SuspensionRelax 0..20 |  |  |
| Suspension/FrontAxle | MinSuspensionLength | 0x38 | float | 0 .. 1 | 0.55 | 0.3 |
| Suspension/FrontAxle | MaxSuspensionLength | 0x40 | float | 0 .. 1 |  | 0.5 |
| Suspension/FrontAxle | Ride height adjustment | 0x178 | float | -1 .. 1 |  | 0.23 |
| Suspension/FrontAxle | MinGraphicalSuspensionLengths | 0x18c | float | -1 .. 1 |  | -1 |
| Suspension/FrontAxle | MaxGraphicalSuspensionLengths | 0x194 | float | -1 .. 1 |  | 0.3 |
| Suspension | WheelRayCastDisallowCosAngle | 0x188 | float | 0 .. 1 | 0.5 | 0.5 |
| Suspension/RearAxle | HardPoint | 0x10 | vector 3 | -5 .. 5 |  |  |
| Suspension/RearAxle | SuspensionSpringLength | 0x24 | float | 0 .. 5 | 0.5699999 | 0.57 |
| Suspension/RearAxle | WheelRadius | 0x2c | float | 0 .. 2 | 0.37 | 0.325 |
| Suspension/RearAxle | RaycastNormalClippingAngle | 0x174 | float | 0 .. 1 | 0.3 | 0.3 |
| Suspension/RearAxle | MaxSuspensionVelocity | 0x34 | float | 0 .. 15 | 10.0 | 10 |
| Suspension/RearAxle | SuspensionForceVsExtension | 0x98 | curve 10 pts | y 0..1 ; Extension(metres) 0..1 ; SuspensionForce 0..50 |  |  |
| Suspension/RearAxle | SuspensionRelaxVsSuspVelocity | 0x128 | curve 10 pts | y 0..1 ; Velocity(m per s) 0..15 ; SuspensionRelax 0..20 |  |  |
| Suspension/RearAxle | MinSuspensionLength | 0x3c | float | 0 .. 1 | 0.4699999 | 0.3 |
| Suspension/RearAxle | MaxSuspensionLength | 0x44 | float | 0 .. 1 |  | 0.5 |
| Suspension/RearAxle | Ride height adjustment | 0x17c | float | -1 .. 1 |  | 0.2 |
| Suspension/RearAxle | MinGraphicalSuspensionLengths | 0x190 | float | -1 .. 1 |  | -1 |
| Suspension/RearAxle | MaxGraphicalSuspensionLengths | 0x198 | float | -1 .. 1 |  | 0.3 |

#### `0x8e0130` @ `+0xea0`: NudgeInBehaviour + Steering (0x280 bytes)

| Group | Setting | Off. | Type | Min / max | `Default` | Median |
|---|---|---|---|---|---|---|
| NudgeInBehaviour | Total Multiplier (multiplies all the below parameters) | 0x220 | float | 0 .. 10 |  | 0 |
| NudgeInBehaviour | Steer away angle | 0x224 | float | 0 .. 45 |  | 0 |
| NudgeInBehaviour | Kick away (change speed) | 0x228 | float | 0 .. 5 |  | 0.75 |
| NudgeInBehaviour | Spin away (change angular velocity) | 0x22c | float | 0 .. 5 |  | 0 |
| NudgeInBehaviour | Repositions away (change position) | 0x230 | float | 0 .. 1 |  | 0 |
| NudgeInBehaviour | Rotate away (change orientation, rad) | 0x234 | float | 0 .. 0.1 |  | 0 |
| NudgeInBehaviour/TimeDependence | Effect hold time, s | 0x238 | float | 0 .. 1 |  | 0 |
| NudgeInBehaviour/TimeDependence | Effect decay time, s (after holding it decays with this time constant) | 0x23c | float | 0.01 .. 1 |  | 0.25 |
| NudgeInBehaviour/AzimuthDependence | This car is hit exactly at front | 0x240 | float | 0 .. 1 |  | 0 |
| NudgeInBehaviour/AzimuthDependence | ... at 60 deg front | 0x244 | float | 0 .. 1 |  | 0 |
| NudgeInBehaviour/AzimuthDependence | ... at 30 deg side-front | 0x248 | float | 0 .. 1 |  | 0 |
| NudgeInBehaviour/AzimuthDependence | ... exactly at side | 0x24c | float | 0 .. 1 |  | 0 |
| NudgeInBehaviour/AzimuthDependence | ... at 30 deg side-rear | 0x250 | float | 0 .. 1 |  | 0 |
| NudgeInBehaviour/AzimuthDependence | ... at 60 deg rear | 0x254 | float | 0 .. 1 |  | 0 |
| NudgeInBehaviour/AzimuthDependence | ... exactly at rear | 0x258 | float | 0 .. 1 |  | 0 |
| NudgeInBehaviour/PersistentSteeringDependence | Effect when no persistent steering detected | 0x25c | float | 0 .. 1 |  | 0 |
| NudgeInBehaviour/PersistentSteeringDependence | Effect when max persistent steering detected (after the max-out time below) | 0x260 | float | 0 .. 1 |  | 0 |
| NudgeInBehaviour/PersistentSteeringDependence | Persistence steering max-out time | 0x264 | float | 0 .. 10 |  | 0 |
| NudgeInBehaviour/CollisionSpeedDependence | Effect with no collision speed | 0x268 | float | 0 .. 1 |  | 0 |
| NudgeInBehaviour/CollisionSpeedDependence | Effect with max collisions speed (below) | 0x26c | float | 0 .. 1 |  | 1 |
| NudgeInBehaviour/CollisionSpeedDependence | Relative lateral collision speed for max effect, mps | 0x270 | float | 0 .. 10 |  | 3 |
| NudgeInBehaviour/MassDifference | Mass difference effect (0 - mass difference is disregarded, 1 - mass difference effect is physical, more - exaggerated) | 0x274 | float | 0 .. 10 |  | 1 |
| Steering | SpeedToAdditionalSteeringAngle(mph to deg) | 0x0 | curve 10 pts | y 0..1 ; Speed 0..180 ; SteeringAngle 0..50 |  |  |
| Steering | MaxSteeringAngle(deg) | 0x1f8 | float | 0 .. 200 | 37.0 | 50 |
| Steering | mMaxDriftBaseSteeringAngle(deg) | 0x1fc | float | 0 .. 200 | 37.0 | 25 |
| Steering | MaxSteeringRate(deg per second) | 0x200 | float | 0 .. 300 | 45.0 | 60 |
| Steering | MaxCounterSteeringRate(deg per second) | 0x204 | float | 0 .. 300 | 60.0 | 60 |
| Steering | TimeSteeringToSensitivity | 0x48 | curve 10 pts | y 0..1 ; Time 0..1 ; Sensitivity 0..1 |  |  |
| Steering | MaxSteeringGrip | 0x20c | float | 0 .. 1000 | 150.0 | 200 |
| Steering/OverSteer | SkidAngleToReduceSteering | 0x210 | float | 0 .. 100 |  | 2.89062 |
| Steering/OverSteer | SkidAngleToReduceSteering | 0x214 | float | 0 .. 100 |  | 2.89062 |
| Steering/OverSteer | SkidAngleRatioToSteeringInFactor | 0x90 | curve 10 pts | y 0..1 ; SkidAngleRatio 0..1 ; Factor 0..5 |  |  |
| Steering/OverSteer | SkidAngleRatioToCounterSteeringFactor | 0xd8 | curve 10 pts | y 0..1 ; SkidAngleRatio 0..1 ; Factor 0..5 |  |  |
| Steering/OverSteer | MinSkidAngleToAlignToVelocity | 0x218 | float | 0 .. 100 |  | 5 |
| Steering/OverSteer | MaxSkidAngleToAlignToVelocity | 0x21c | float | 0 .. 100 |  | 45 |
| Steering/OverSteer | SkidAngleRatioToMatchVelocityCurve | 0x120 | curve 10 pts | y 0..1 ; SkidAngleRatio 0..1 ; MatchVelocity 0..1 |  |  |
| Steering/OverSteer | OnlyAlignWheelsOnceCountersteered | 0x278 | boolean |  |  |  |
| Steering/SteeringDrag | SpeedToMaxSteeringDragCurve | 0x168 | curve 10 pts | y 0..1 ; Speed 0..200 ; Drag 0..50 |  |  |
| Steering/SteeringDrag | TimeSteeringToSteeringDragScaleCurve | 0x1b0 | curve 10 pts | y 0..1 ; Time 0..5 ; Scale 0..1 |  |  |

#### `0x8df100` @ `+0x1120`: Chassis (0xe0 bytes)

| Group | Setting | Off. | Type | Min / max | `Default` | Median |
|---|---|---|---|---|---|---|
| Chassis | Mass | 0x0 | float | 1 .. 4000 | 1200.0 | 1600 |
| Chassis | COM | 0x10 | vector 3 | -2 .. 2 |  |  |
| Chassis | BodyHeightOffset | 0xa4 | float | -2 .. 2 | 0.808 | 0.808 |
| Chassis | LinearDamping | 0x30 | float | 0 .. 10 | 0.0 | 0 |
| Chassis | AngularDamping | 0x34 | float | 0 .. 10 | 0.0 | 0 |
| Chassis | ChassisLengthForInertia | 0x20 | float | 0.1 .. 10 | 4.7483592 | 4.74836 |
| Chassis | ChassisWidthForInertia | 0x24 | float | 0.1 .. 10 | 1.6932813 | 1.86344 |
| Chassis | ChassisHeightForInertia | 0x28 | float | 0.1 .. 10 | 1.8634375 | 1.86344 |
| Chassis | InertiaScale | 0x2c | float | 0.1 .. 20 | 1.0 | 1 |
| Chassis | YVelocityDamping | 0xd8 | float | 0 .. 1 | 0.9499999 | 0.95 |
| Chassis/LimitAngVelInCollisions | PitchAngularVelocityLimit | 0xb8 | float | 0 .. 20 | 0.05 | 0.05 |
| Chassis/LimitAngVelInCollisions | RollAngularVelocityLimit | 0xbc | float | 0 .. 20 | 0.05 | 0.05 |
| Chassis/LimitAngVelInCollisions | YawAngularVelocityLimit | 0xc0 | float | 0 .. 20 | 20.0 | 20 |
| Chassis/LimitAngVelInCollisions | PitchAngularVelocityLimitCrashState | 0xac | float | 0 .. 20 | 15.0 | 15 |
| Chassis/LimitAngVelInCollisions | RollAngularVelocityLimitCrashState | 0xb0 | float | 0 .. 20 | 15.0 | 15 |
| Chassis/LimitAngVelInCollisions | YawAngularVelocityLimitCrashState | 0xb4 | float | 0 .. 20 | 15.0 | 15 |
| Chassis/LimitAngVelInCollisions | CarCarYawVelocityLimit | 0xc4 | float | 0 .. 10 | 0.2 | 0.2 |
| Chassis/GreasedWall | MaxSpeed | 0xc8 | float | 0 .. 5 | 2.5 | 2.5 |
| Chassis/GreasedWall | MinSteer | 0xcc | float | 0 .. 1 | 0.5 | 0.5 |
| Chassis/GreasedWall | MinThrottle | 0xd0 | float | 0 .. 1 | 0.5 | 0.5 |
| Chassis/GreasedWall | TorqueMagnitude | 0xd4 | float | 0 .. 1 | 0.3 | 0.3 |
| Chassis/CarCarCollisions | Restitution | 0x5c | float | 0 .. 1 | 0.2 | 0.2 |
| Chassis/CarCarCollisions | Friction | 0x58 | float | 0 .. 1 | 0.025 | 0.025 |
| Chassis/CarCarCollisions | Make remote cars lighter on collisions by this amount | 0x80 | float | 1 .. 20 |  | 1.5 |
| Chassis/CarCarCollisions | Make shunted cars lighter on collisions by this amount | 0x78 | float | 1 .. 100 |  | 20 |
| Chassis/CarCarCollisions | Inverse mass scale if demolition boss vs drone | 0x60 | float | 0 .. 1 |  | 0.1 |
| Chassis/CarCarCollisions | Inverse mass scale if standard vs drone | 0x64 | float | 0 .. 1 |  | 0.3 |
| Chassis/CarCarCollisions | Inverse mass scale if standard vs crashed drone | 0x68 | float | 0 .. 1 |  | 0.1 |
| Chassis/CarCarCollisions | Inverse mass scale if drone vs demolition boss | 0x6c | float | 1 .. 100 |  | 10 |
| Chassis/CarCarCollisions | Inverse mass scale if drone vs standard | 0x70 | float | 1 .. 100 |  | 3 |
| Chassis/CarCarCollisions | Inverse mass scale if crashed drone vs standard | 0x74 | float | 1 .. 100 |  | 10 |
| Chassis/CarCarCollisions | Make this car lighter on collisions by this amount if it is AI | 0x7c | float | 1 .. 100 |  | 1 |

#### `0x8ded40` @ `+0x1200`: VelocityAssist (0x10 bytes)

| Group | Setting | Off. | Type | Min / max | `Default` | Median |
|---|---|---|---|---|---|---|
| VelocityAssist | MaxSideSpeedAtZeroScale | 0x0 | float | 0 .. 20 | 20.0 | 20 |
| VelocityAssist | MaxSideSpeedAtFullScale | 0x4 | float | 0 .. 20 | 40.0 | 50 |
| VelocityAssist | GasToLatSpeedControlScale | 0x8 | float | 0 .. 20 | 1.0 | 1 |
| VelocityAssist | GasLetOffToLatSpeedControlScale | 0xc | float | -20 .. 0 | -1.0 | -1 |

#### `0x8de980` @ `+0x1210`: AeroDynamics (0x90 bytes)

| Group | Setting | Off. | Type | Min / max | `Default` | Median |
|---|---|---|---|---|---|---|
| AeroDynamics | SpeedToDownforceAccelerationCurve | 0x0 | curve 10 pts | y 0..1 ; Speed MPH 0..180 ; Downforce acceleration MPS 0..100 |  |  |
| AeroDynamics | SpeedToLinearDragCurve | 0x48 | curve 10 pts | y 0..1 ; Speed MPH 0..180 ; Drag acceleration MPH 0..100 |  |  |

#### `0x8dde80` @ `+0x12a0`: Collision (0xd8 bytes)

| Group | Setting | Off. | Type | Min / max | `Default` | Median |
|---|---|---|---|---|---|---|
| Collision | FrictionSpeedLossPerSecond | 0x0 | curve 10 pts | y 0..1 ; Speed MPH 0..180 ; deceleration MPH 0..100 |  |  |
| Collision | TimeToApplyYawCorrectionOnWorldCollisions | 0x48 | float | 0 .. 1 | 0.25 | 0.25 |
| Collision | TimeToApplyYawCorrectionOnCarCollisions | 0x4c | float | 0 .. 1 |  | 0.25 |
| Collision | UndersteerOnWorldCollisions | 0x50 | float | 0 .. 1 |  | 1 |
| Collision | UndersteerOnCarCollisions | 0x54 | float | 0 .. 1 |  | 1 |
| Collision | MinSpeedToApplySpeedLossAndYawCorrection | 0x58 | float | 0 .. 50 |  | 10 |
| Collision/CrashCriterion | Area of affect increases crash vulnerability by | 0x5c | float | 1 .. 10 | 1.5 | 1 |
| Collision/CrashCriterion | Below this speed Keyframed Bodies are considered to be Environment | 0x68 | float | 0 .. 20 |  | 0.2 |
| Collision/CrashCriterion | Speed Change On Collision For Crash - Forward - Keyframed bodies | 0x60 | float | 0 .. 200 |  | 30 |
| Collision/CrashCriterion | Speed Change On Collision For Crash - Lateral - Keyframed bodies | 0x64 | float | 0 .. 200 |  | 30 |
| Collision/CrashCriterion | Speed Change On Collision For Crash - Forward - Custom bodies | 0x6c | float | 0 .. 200 |  | 30 |
| Collision/CrashCriterion | Speed Change On Collision For Crash - Lateral - Custom bodies | 0x70 | float | 0 .. 200 |  | 30 |
| Collision/CrashCriterion | Speed Change On Collision For Crash - Forward - Environment | 0x74 | float | 0 .. 200 |  | 40 |
| Collision/CrashCriterion | Speed Change On Collision For Crash - Lateral - Environment | 0x78 | float | 0 .. 200 |  | 100 |
| Collision/Object Collisions | SpeedToMaxDecelerationCurve | 0x7c | curve 10 pts | y 0..1 ; Speed MPH 0..180 ; deceleration MPH 0..100 |  |  |
| Collision/Object Collisions | LightObjectEffectForFullDeceleration | 0xc4 | float | 0.1 .. 100 |  | 20 |
| Collision/Object Collisions | MediumObjectEffectForFullDeceleration | 0xc8 | float | 0.1 .. 100 |  | 1 |
| Collision/Object Collisions | HeavyObjectEffectForFullDeceleration | 0xcc | float | 0.1 .. 100 |  | 1 |
| Collision/CollisionsWithNemesis | TimeToApplyIncreasedDampingOnNemesisCollision | 0xd0 | float | 0 .. 3 |  | 0.3 |
| Collision/CollisionsWithNemesis | DampingOnNemesisCollision | 0xd4 | float | 0.8 .. 1 |  | 0.98 |

#### `0x8dda10` @ `+0x1378`: Draft (0x4c bytes)

| Group | Setting | Off. | Type | Min / max | `Default` | Median |
|---|---|---|---|---|---|---|
| Draft | SpeedToDraftAccelerationCurve | 0x0 | curve 10 pts | y 0..1 ; Speed MPH 0..180 ; acceleration MPH 0..100 |  |  |
| Draft | TimeForFullDraftAcceleration | 0x48 | float | 0.01 .. 10 |  | 1 |

#### `0x8dd790` @ `+0x13c4`: AreaOfEffect (0x10 bytes)

| Group | Setting | Off. | Type | Min / max | `Default` | Median |
|---|---|---|---|---|---|---|
| AreaOfEffect | ForcedDriftSpeedMaintain | 0x0 | float | 0 .. 1 |  | 0.25 |
| AreaOfEffect | SideAcceleration | 0x4 | float | 0 .. 10 |  | 5 |
| AreaOfEffect | ForceDriftTime | 0x8 | float | 0 .. 5 |  | 2 |
| AreaOfEffect | DriftYaw | 0xc | float | 0 .. 1 |  | 0.8 |

#### `0x8dd3a0` @ `+0x13d4`: HandlingModifiers (0x68 bytes)

| Group | Setting | Off. | Type | Min / max | `Default` | Median |
|---|---|---|---|---|---|---|
| HandlingModifiers/SurfaceMaterials/_ | Friction | 0x0 | float | 0 .. 1 |  |  |
| HandlingModifiers/SurfaceMaterials/_ | Drag | 0x4 | float | 0 .. 50 |  |  |
| HandlingModifiers/SlowDown Boxes | DecelerationRate | 0x60 | float | 0 .. 10 |  | 0.15 |
| HandlingModifiers/Acceleration Boxes | AccelerationRate | 0x64 | float | 0 .. 10 |  | 1 |

#### `0x8dd220` @ `+0x143c`: HighSpeedEffects (0xc bytes)

| Group | Setting | Off. | Type | Min / max | `Default` | Median |
|---|---|---|---|---|---|---|
| HighSpeedEffects | mHighSpeedMPH | 0x0 | float | 0 .. 160 |  | 130.5 |
| HighSpeedEffects | mTimeAtHighSpeedForFullScale | 0x4 | float | 0.05 .. 10 |  | 5 |
| HighSpeedEffects | mDecreaseScale | 0x8 | float | 0 .. 10 |  | 4 |

#### `0x8dd000` @ `+0x1448`: LowSpeed (0x48 bytes)

| Group | Setting | Off. | Type | Min / max | `Default` | Median |
|---|---|---|---|---|---|---|
| LowSpeed | GasToFakeWheelSpin | 0x0 | curve 10 pts | y 0..1 ; Speed MPH 0..180 ; Gas 0..1 |  |  |

#### `0x8dc800` @ `+0x1490`: BodyRoll

| Group | Setting | Off. | Type | Min / max | `Default` | Median |
|---|---|---|---|---|---|---|
| BodyRoll/Roll | SpringStrength | 0x0 | float | 0 .. 100 |  | 100 |
| BodyRoll/Roll | SpringDampening | 0x4 | float | 0 .. 1 |  | 0.1 |
| BodyRoll/Roll | InputScale | 0x8 | float | 0 .. 1 |  | 0.075 |
| BodyRoll/Roll | MaxVelocity | 0xc | float | 0 .. 100 |  | 10 |
| BodyRoll/Roll | MaxAngle | 0x10 | float | 0 .. 10 |  | 3 |
| BodyRoll/Roll | DriftSpringStrength | 0x14 | float | 0 .. 100 |  | 100 |
| BodyRoll/Roll | DriftSpringDampening | 0x18 | float | 0 .. 1 |  | 0.1 |
| BodyRoll/Roll | DriftInputScale | 0x1c | float | 0 .. 1 |  | 0.075 |
| BodyRoll/Roll | MaxVelocity | 0x20 | float | 0 .. 100 |  | 10 |
| BodyRoll/Roll | DriftMaxAngle | 0x24 | float | 0 .. 10 |  | 3 |
| BodyRoll/Pitch | SpringStrength | 0x28 | float | 0 .. 100 |  | 100 |
| BodyRoll/Pitch | SpringDampening | 0x2c | float | 0 .. 1 |  | 0.1 |
| BodyRoll/Pitch | InputScale | 0x30 | float | 0 .. 1 |  | 0.075 |
| BodyRoll/Pitch | MaxVelocity | 0x34 | float | 0 .. 100 |  | 10 |
| BodyRoll/Pitch | MaxAngle | 0x38 | float | 0 .. 10 |  | 3 |
| BodyRoll/Pitch | DriftSpringStrength | 0x3c | float | 0 .. 100 |  | 100 |
| BodyRoll/Pitch | DriftSpringDampening | 0x40 | float | 0 .. 1 |  | 0.1 |
| BodyRoll/Pitch | DriftInputScale | 0x44 | float | 0 .. 1 |  | 0.075 |
| BodyRoll/Pitch | MaxVelocity | 0x48 | float | 0 .. 100 |  | 10 |
| BodyRoll/Pitch | DriftMaxAngle | 0x4c | float | 0 .. 10 |  | 3 |


### B. Tree B and the Havok vehicle kit **[obs on names, corrected on use]**

> **Corrected (task T5, `docs/12` "What the game uses" section 6; check `specs/checks/check_chapter6.py`).** The first
> version of this section inferred from the member names below that the base driving model is Havok's vehicle kit, to be
> confirmed by reachability. The reachability test was then run: the kit's classes are **linked but never constructed**.
> The 14 classes (the 12 `hkpVehicle*` classes other than the viewer, plus `hkpTyremarksInfo` and `hkpTyremarksWheel`)
> occupy one block `0x68cb10..0x69279a` (88 functions, 21,131 bytes) whose only outside entry is the type-info stub
> `0xb79080`; no packfile names any of them. The member-name evidence below is kept, but it now means that the tuning
> file **reuses the kit's naming**, not that a kit runs. The driving model is the studio's (`VehiclePhysics::`, tree A and
> the per-vehicle code described in chapter 5, section 11). The sentence "the 13 classes" of the first version counted
> the viewer class `hkpVehicleViewer` and left out the two tyre-mark classes.

The `Standard/…` groups carry the names of the Havok vehicle kit components: `Aerodynamics`, `Braking`, `Engine`,
`Steering`, `Suspension`, `Transmission`, `VelocityDamping`, `Wheels`, `InputRates` (including a `Havok_Specific` subgroup),
`RigidBody`. The engine links the kit classes (`hkpVehicleData`, `…DefaultSuspension`, `…DefaultTransmission`,
`…DefaultEngine`, `…DefaultBrake`, `…DefaultSteering`, `…DefaultAerodynamics`, `…DefaultVelocityDamper`,
`…RaycastWheelCollide`, `…AnalogDriverInput`, `…Instance`…), and **six reflected Havok field names** (`maxFrictionSolverMassRatio`,
`maxVelocityForPositionalFriction`, `downshiftRPM`, `clutchDelayTime`, `springLength`, `frictionEqualizer`) are identical,
up to case, to names in the file **[obs]**. **[inf]** The file is therefore laid out after the kit's data classes (a tooling
or earlier-prototype heritage); no shipped code reads it **[obs]** (next subsection): 403 of its 424 ordinal-numbered setting names are absent from the
executable as strings, two settings are registered but never read, and no resolved path names the file.

#### What reads tree B: nothing **[obs]**, with one reservation

Check: `specs/checks/check_vehicle_tree_b.py`. The file has **64 groups and 629 settings** (the earlier figure 612 counted only the 612 settings with a quoted name;
17 names are unquoted: 16 `Likelihood` and `ForcedPSTimer`).

- **Names.** Only **two** strings of the executable are paths into the tree: `Vehicles/Handling/Default/Mods/AreaOfEffect/Time limit for Crash and Impulse` and
  `…/Impulse effect at boundary` (`0xc23438`, `0xc23488`). No other string contains `Handling/Default` or `/Mods/`, and the file hash `90cdaf0b` does not occur in the executable, so the
  path is not hard-coded as a hash either. The only other `Vehicles/Handling` string is the prefix `Vehicles/Handling/Configs/` of tree A.
- **Binding.** Each of the two is registered once as a float tweak variable by a start-up thunk (block `0xb83fd0..0xb84022`, call `0x487ae0`, the same registration function as
  the other tweak variables) with the range of the file (0 to 5, 0 to 1). The float storage (`0xd40fd4`, `0xd40fdc`) and the returned handle (`0xd40fd8`, `0xd40fe0`) each have a **single** code
  reference, the registration itself, and no pointer in `.rdata`/`.data` reaches them: **no code ever reads the value**.
- **Values.** The compiled initial values (1.25 and 0.25) differ from the file's (0.5 and 0.6); even a loaded file would change nothing observable.
- **The other 627 settings** have no path string at all: they cannot be bound by name.
- **Reservation [?].** Nothing proves the file is not *loaded* (its path is unknown: `vehicles/handling/default.params` and a dozen similar candidates do not hash to `90cdaf0b`).
  If it is loaded, its values land in a store nobody consults. **[inf]** Tree B is therefore an authoring-time or earlier-build tuning file (Havok kit naming plus the modifiers
  of a previous driving model) that the shipped game does not use; the port should keep it as data, not implement it.

A third family exists under the same directory **[obs]**: 32 `!directory: /Vehicles/Handling/<Car>` headers (`Musclecar_01`…`Unique_01`, `AI`; `Truck_03` occurs twice), besides `Default` and `Tuning/Default`, with ordinal names (`'000;Acceleration'`,
`'001;Speed'`, `'005;FrontRideHeightOffset'`, `'012;HardPoint_FrontAxle.x'`…). Their loader and names (`HardPoint_FrontAxle` is not a string of the executable) were not investigated here **[?]**.

Values in this file, for reference **[obs]**: mass 1,200 kg, `MaxFrictionSolverMassRatio` 30, `Friction` 0.25,
`RestituationCoeff` 0.1, linear and angular dampings (`LinearDampingStandard` 0, `AngularDampingStandard` 0.05),
suspension with 10-point curves, gear ratios, `DownshiftRPM` 3,500 and `UpshiftRPM` 6,500.

### The `Mods/Collisions` modifiers of file B **[obs on values, ? on interpretation]**

| Group | Settings (original value) |
|---|---|
| `CarToCar` | `CarCarTorqueModifier` 0.1; `CarCarFriction` 0.025; `CarCarMassRatioWhenShunting` **20**; `YVelocityDampingWhenShunting` 0.95 |
| `CarToEnvironment` | standard friction 0.02; when scraping a wall 0.15; restitution 0.2; friction in crash state 0.5; restitution in crash 0; max wheel height and max angle (45°) to suppress a contact |
| `CarToKeyframedObject` | friction 0.025 and 0.15; restitution 0.2; `HorizontaliseCollisionNormalYLimit` 0.7 |
| `CarToSmallObjects` | restitution 0.1; friction 0 |
| `CarToWallLikeGeometry` | angular limits 0.2 / 0.2 / 2.0 (15 in crash) |
| `WheelRaycast` | `MinRaycastCosAngleToCollide` 0.5 |

These names do not exist in the exe (except six angular limits, present in the `0x8df100` registry **and** in both
files): the code therefore does not read them by name. The values resemble those read by the collision handlers
(§3), but **no link is established**; the matches below remain hypotheses.

**Matches with the code, corrected.** `CarCarMassRatioWhenShunting` = 20 and `CarCarFriction` = 0.025 agree with tree A's values (§A.2), which says that both were authored from the
same numbers, not that tree B feeds them. `MinRaycastCosAngleToCollide` (0.5) was first read as the filter of `cRejectRaycastChassisListener`: **wrong**. That class has
no angle (section C below); the wheel-ray rule on non-vertical surfaces is the tweak `MGF/CarWheelRaycasts/RejectWheelRaycastWithNonVerticalSurfacesCosLimit`,
default **0.35**, read once at `0x8c604e` in `0x8c5c60` (a wheel-ray hit is skipped when the limit exceeds the field `[esi-0x10]` of the hit record, `comiss`/`jbe` at `0x8c6055`; the field is presumably the normal's vertical component **[inf]**) **[obs]**; tree B's 0.5 matches nothing.

**[obs/inf]** The mass factors of the `0x8df100` registry correspond to the slots `0x1180…0x11a0`; seven of the nine are read by the contact
response through the Chassis block pointer: see A.2 (corrected; `check_chapter6.py`).

### C. `cRejectRaycastChassisListener`: the wheel rays never hit their own car **[obs]**

Check: `specs/checks/check_vehicle_tree_b.py`. There are two classes of that name, `VehiclePhysics::` and `VehicleKeyframedPhysics::`, each with two vtables of three slots
(`0xc35f84`/`0xc35f94` and `0xc23e34`/`0xc23e44`); `physics-vtables.tsv`). They derive from `hkpPhantomOverlapListener` (chapter 5, section 4.4), and **slot 0 of both is the same function**, `0x8c4c00`:

```
void collidableAddedCallback(this, event)        // 22 bytes
    if (event.collidable == this.chassisCollidable)   // [event+4] vs [this+4]
        event.accept = 1;                             // [event+8] = reject
```

**[inf]** The event layout is that of Havok's `hkpCollidableAddedEvent` (phantom, collidable, accept flag), so the value 1 means "reject". The role is established by the setup code:

```mermaid
sequenceDiagram
    participant V as Vehicle object
    participant P as Phantom (0xd0 bytes)
    participant L as Listener (in the vehicle)
    participant W as Havok world
    V->>P: 0x8c5af0: construct (ctor 0x6307c0), filter info = 8 (CARWHEELS)
    V->>L: field [+0x37c] = chassis body [+0x584] + 0x10 (its collidable)
    V->>P: addPhantomOverlapListener (0x642a80)
    V->>W: addPhantom (0x62afb0)
    W->>L: a collidable enters the phantom
    L-->>W: chassis collidable: reject
```

- **Vehicle** (`0x8c5af0`): the phantom is stored at `[+0x1cc]`, the listener is the sub-object at `[+0x370]` (second vtable at `+0x378`), the rejected collidable at `[+0x37c]`.
  Destruction (`0x8c4c20`) removes the listener (`0x6429e0`).
- **Keyframed truck** (`0x82fb60`): same sequence; phantom at `[+0]`, listener at `[+0x130]`, collidable at `[+0x13c]` from the body at `[+0x330]`.
- Filter info 8 is the layer **`CARWHEELS`** (table above): the phantom is a query volume, absent from the type matrix.

**[inf]** The layer table (`docs/review/05`, section 5.2) lets `CARWHEELS` meet only `ENVIRONMENT` (9) and `KEYFRAMED_RIGIDBODIES` (19), never a car skin. The explicit
rejection is therefore needed where the chassis body itself sits on one of those layers, which fits the keyframed trucks (layer 19); the layer of a driven chassis body
was not read.

So the class is a **self-exclusion filter**: the area queried by the wheel rays must not report the car's own chassis. It carries no angle or surface rule. The rejection
of near-vertical surfaces is the tweak `MGF/CarWheelRaycasts/RejectWheelRaycastWithNonVerticalSurfacesCosLimit` (default 0.35), read in `0x8c5c60` (see the corrected paragraph above).
**[?]** What the phantom's AABB covers and how the ray jobs use the overlapping collidables was not traced.

### The `.params` format (observed on 1,302 files, 0 rows outside the grammar)
Text: `!directory: /Path`, groups `/Path/To/Group:`, rows `'name' = value (min, max);` (value: number, boolean,
string, array `[ … ]` or empty; range optional). It is the serialisation of the **tweak variables**
(`Oats::cSerialiseTweakVar`). The `NNN;` prefixes set the order. Hand-editable, which serves the "mods" goal.

### Rigid-body families (`generic/params/rigidbodies.params`) **[obs]**
Families (`Heavy` 50 kg, `Medium` 10 kg, `Light` 2 kg, `Static`, `TruckBarrel_Bouncy`…) with mass, friction, restitution,
dampings, explosion influence; three solidity levels (`Feeble` 10, `Medium` 50, `Tough` 100);
global dampings (`Global Speed limit` 15, `Global damping` 0.15). **[inf]** They are applied to the bodies of the Havok packfiles
at load time (action `Physics/RigidBodies/Families/Apply`), which explains the 1 kg export masses.

## 5. What the port takes over, and why it can sit on any physics engine
- **Crash behaviour is data plus local rules**, not the solver: the type table, the mass
  factors and the normal thresholds can be reproduced as they are on top of any physics
  engine (see `docs/12` and `docs/13`).
- The figures to take over first are in the `.params` files above, readable and editable without tools.

## 6. What is not known yet (T2)
- **[?]** The **read path** of the tweak variables: the float setter does not compare against `min`/`max` (A.5), but the serialiser called on read
  is not traced. Until this is done, out-of-range values in the files must not be clamped (136 occurrences).
- **[?]** The **seventh word** of a curve record (2 or 10), the **`0x54`-byte gap** at the end of the `Suspension` sub-block and the 4 bytes left
  after `Steering` and `Chassis`.
- **[?]** Where the **default values** come from: the code carries none (A.4); vehicle object constructor (not read) or `Default` file? The `Default` column
  of the tables is empty for most groups.
- **[?]** The **names of the 12 materials** (`0x7d7050`, `0x52faa0`, `0x530dc0`) and their link with the 17 types of the 32×32 table.
- **[?]** Why the files diverge from the code (A.5): presumed cause = older schema version, not demonstrated; groups absent from the older files (`AreaOfEffect`).
- **[?]** The "keyframed" trucks (`cKeyframedTruckCollisionCallbackInstance`). *Resolved in T2: the `Mods` of tree B have no reader (section B, "What reads tree B"); the 32 layer names are known (section 2);
  `cRejectRaycastChassisListener` is the wheel-ray self-exclusion filter (section C).* The place of the vehicle-object offsets `+0x1158…+0x11c0` was not revisited.
- **[?]** The original name of the handling file (`90cdaf0b`); `0x8c6760` and types 11 to 18.
- **[?]** The loading of tree B (path unknown; section B says nothing reads its values). Its wall-like angular limits (0.2 / 0.2 / 2.0) differ from tree A's (0.05 / 0.05 / 20);
  mass 1200, car-car friction 0.025 and shunting ratio 20 agree.
- **[?]** Readers of `+0x7c` and `+0x80` of the Chassis block ("lighter if AI", "remote cars lighter"), which the contact response does not read; the writers of
  the thresholds at object offsets `+0x11bc` and `+0x11c0` that the event handler reads (no registered setting covers them).

## 7. A rail contact is judged by the chassis callback: why the free-drive slice scraped 0.49 and the original does not (H36)

Question (docs/38, W35 wall contact): at about 10 degrees of heading and 33 to 38 mph the original keeps scraping the guard rail (speed after / before `[inf]` 0.7 or more) while the port fell from 36.2 to 17.6 to 8.1 mph (0.49, then 0.22); at about 55 mph the original wrecks (crash camera 0.8 s after the key) and the port did not.

**Cause `[obs]`.** The two port runs of W35 were made in the free-drive slice (`ss-native --camtrace`, no `--hud`, `--ai` or `--flying-start`): `Sim` built no chassis callback for the car there (`Car::enable_contacts` was only called by the crash machine of `Options::wrecks`, which needs a race, and by Survival). Without the callback the solver used the bodies' own materials: car family friction 0.5 and restitution 0.4 against the static layer (1.0 and 1.0), mixed to friction 0.72 (the 8-bit table of `0x665a10`) and restitution 0.63. A rail contact then bounced the car (velocity component along the rail normal reversed at 0.63 of its size, friction 0.72 on the tangent). In the original every chassis contact goes through the response `0x8c6e10` (section 3): type 2 (chassis against scenery, layers 9 and 3) sets the restitution byte from `cfg+0x1158` and the friction from `cfg+0x115c` or `cfg+0x1160` when the car is in the normal state `0x1d`, and the constructor `0x8deee0` leaves those unregistered words at 0 (docs/review/06b section 13.10: "a car's skin has no friction and no restitution against scenery unless the car is in a crash motion"). `ss_vehicle::chassis_response` already ports that rule, replayed against the golden file `vehicle-golden-callbackresp.tsv`; the listener `ss_driving::chassis_feed` applies it to every new contact point. With it, the rail points of the same hit carry friction 0.00 and restitution 0.00.

**Change.** `ss_sandbox::Sim::build` calls `Car::enable_contacts` for the car of a slice without a race (a race either runs the crash machine, which does it, or keeps the previous behaviour: the AI-driven player of the pinned powerplay figures changes when the listener is added, so races are left to `Options::wrecks`, set by `ss_sandbox::mode::options` for every plain race, Elimination and Time Trial). Nothing in `ss-physics` or `ss-vehicle` changed: the solver, the restitution and friction clamps, `collision.rs` (speed loss and yaw correction, section 3) and the crash thresholds of E34 were already the executable's.

**Figures** (`ss-sandbox/tests/h36_collision.rs`, truck_03, airport_test_03 A, slot 8; the keys of D4: throttle from 2.5 s, right held from 6.0 to 7.0 s):

| | before (listener absent) | after |
|---|---|---|
| speed before the contact | 36.9 mph | 36.9 mph |
| in the contact tick | 17.6 mph (0.48) | 30.0 mph (0.81) |
| 15 ticks later | 8.1 mph (0.22, W35 figure) | 29.3 mph (0.79) |
| friction / restitution of the rail points | 0.72 / 0.63 | 0.00 / 0.00 |

The original's ratio is not measured (no speedometer), only bounded `[inf]` at 0.7 or more; the port is inside the bound. The one-tick loss of 19 percent comes (`[inf]`) from the normal component of the velocity (the contact normal is 10 degrees off the road, the hit about 38 degrees off the rail after a full-lock second), not from friction.

**The wreck `[obs]` on the port, race with `Options::wrecks`** (same level and car, full throttle from the go, right held 1.0 s from 5.0 and from 5.6 s): the first hit, 51.7 mph into the rail, scrapes (44.4 mph 15 ticks later, car stays in state `0x1d`); the second, 57.1 mph, takes the crash machine to the motion state `0x16` in the contact tick (40.0 mph after 15 ticks, tumbling) and the respot of section 6.18 of docs/51 follows. The threshold is the E34 machine's (impulse and speed of the event record, `crash_state.rs`), unchanged; it depends on the angle as well as the speed, so 55 mph is a bracket (51.7 no, 57.1 yes) and not a value. The free-drive slice has no crash machine (it needs the rng and the respot of a race), so a wreck in `--camtrace` needs a race.

**Contact time `[inf]`.** In the D4 port trace the car is 1.80 m off its start line 0.2 s before the contact and 2.75 m at the contact: the original's contact 0.2 s earlier at the same keys is a rail about 0.95 m closer to the car's start line. The collision geometry (rail triangles, car box) is the level's and the car file's; the start lateral position of slot 8 is not the original's (docs/38 method limits), so the offset is attributed to the start position, not to a skin width, a ray length or the steering response (the yaw rates agree to 5 deg/s up to the contact, W35). Not separable from the data at hand.

**Not done.** `exe_solver` stays off: the only reference of the original is the camera yaw and an image-change proxy, no speed or position series, so no end-to-end comparison can arbitrate the executable solver. Races without `Options::wrecks` (AI cars, the helicopter modes) still run their cars without the callback. Check `specs/checks/check_h36_collision_feel.py`.

## 7b. A rejected point has no event, and the counters it would raise are never lowered (A40)

**Order of the slots [obs].** The manager's contactPointAdded `0x53cbd0` hands the point to `0x53c800`, which calls the filter (slot 5, `[vtbl + 0x14]`) of the callback instance of each body, calls the response (slot 1, `[vtbl + 4]`) only when the filter left its reject byte at 0, and writes 1 at `[event + 0x20]` when it rejected (`0x53c8ec`, `0x53c92c`). contactPointConfirmed `0x53ce90` calls `0x53c940`, which calls the event (slot 2, `[vtbl + 8]`, `0x53c9a5`, `0x53c9b9`), once per point: a byte at `+9` of the point's user record is tested and set (`0x53cf13`, `0x53cf2c`). contactPointRemoved `0x53c9d0` calls the reaction (slot 4, `[vtbl + 0x10]`, `0x53cae2`, `0x53caf6`) and frees the event slot (`0x53d820`). **[inf]** A rejected point is not kept in the manifold, so it is never confirmed and never removed: it produces no event and no reaction.

**The defect of the port [obs].** `ChassisListener::contact_added` queued the event of every new point, rejected or not, and the reaction (`chassis_response::reaction`, which lowers the counters `veh+0x1c` and `+0x20` that the event of a type 2 or 5 contact raised) came only for the points that leave the manifold, which a rejected point never does. The counters of a car that drove on a verge went up for good: on graveyard `veh+0x1c` of the AI cars reaches 24 to 549 and stays (`specs/data/a40/counters.txt`). The rejected contacts there are the underside of the skin on non-road ground: 428 of the 429 rejected contacts of the first 120 s are floor contacts of the materials 1, 3 and 10 (`specs/data/a40/reject_kinds.txt`), the wall rule of `0x8c67f0` (section 3: a contact below the plane at 0.36 m of the car frame, a non-road material, a car above 5 mph). The consumers of the counter are the reset of the contact flags (`process_events` clears `world_hit` and `car_hit` only at 0), the area-of-effect impulse (blocked while it is not 0) and the input of the mode machine (`crash_step.rs`); which of them costs the finishers is not separated, the vehicle ignoring the events or the listener not rejecting each restore them (`specs/data/a40/splits.txt`).

**Change.** The listener queues the event of a kept point only (unit test `a_rejected_point_queues_no_event`). The human is unaffected in the tests (`h36_collision`, `wreck`, `g35_wrecks`, `survival`, `race`, `replay`); the effect on the AI cars is in docs/44 section 5g.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| What does a chassis contact go through? | five virtual slots: response (`0x8c6e10`), event (`0x8c7570`), reaction by type (`0x8c6760`), filter (`0x8c67f0`) | [obs] |
| Where is the collision type decided? | a 32 × 32 word table filled at startup by `0x7d9b20`: 17 types, 30 distinct pairs, 15 layers used | [obs] |
| Which layers exist? | 32, with names in a string table at `0xd37308` | [obs] |
| Where do the numbers live? | two trees: A `/Vehicles/Config/<name>` (71 files, linked by name) and B `/Vehicles/Handling/Default` (nothing reads it) | [obs] |
| How faithful is the schema? | 2,053 occurrences with `(min, max)` identical to the code's registration | [obs] (`check_vehicle_registry.py`) |
| What makes the arcade crash feel? | asymmetric inverse-mass scales by vehicle category (standard, drone, boss) and normal-flattening thresholds | [inf] on the reading, [obs] on the values |
| Why did the free-drive slice lose half its speed on a rail? | no chassis callback was attached there: body materials (friction 0.72, restitution 0.63) instead of the response's 0 and 0 | [obs] (H36) |
| Does the wheel ray hit its own car? | no: `cRejectRaycastChassisListener` is the self-exclusion filter | [obs] |

## Method
The references to the table address (`tools/q.py refs`) showed the four reader methods and **a single
writing function** (`0x7d9b20`), then that function was replayed in Python (`analysis/collision-type-matrix.tsv`).
A cross-check on the size: the table holds **32-bit words** (`(&DAT)[a*0x20+b]` with `int`), not bytes
(an earlier reading, in bytes, was wrong).

For the registrars: `tools/vehicle/registry_extract.py` reads the code (`objdump` disassembly of the file on disk, tracking stack pointers, SSE
registers and the x87 stack), not the execution; it was validated on `0x8df100` (30 rows identical to the hand extraction) and then by the
cross-measurements against the data (A.5). Its outputs are authoritative only through `check_vehicle_registrars.py`.
