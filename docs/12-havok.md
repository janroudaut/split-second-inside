# 12 — Physics: Havok 5.5 and the in-house layer

User requirement: physics is essential, so "decompiling Havok" will be needed. First survey, with not a single
Havok function decompiled yet.

## Scale (measured via the RTTI, `analysis/rtti-all.txt`)
- **288 `hk*` classes** in the exe: 241 `hkp*` (the physics module) + 47 `hk*` (base/reflection).
- Very few source paths in clear text (8: `Common/Base/Memory`, `System`, `Reflection`) → *release* build without the
  detailed assertions: the file organization cannot be recovered from strings. List:
  `analysis/havok-source-paths.txt`.
- Havok is **statically** linked and has no symbols: it must be delimited through the RTTI and vtables, not names.

## What is NOT Havok: the in-house layer (`Physics::`, `VehiclePhysics::`, `HavokExtensions::`) — 31 classes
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
  W57[".hkx / w57 — 91 packfiles"] -.->|"self-describing via hkClass"| HKB
```

## Strategy (proposal, to be validated)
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

## Point of caution: license
Havok is proprietary middleware. Analyzing its behavior for personal use is one thing; **republishing code that is
a line-by-line transcription of it** is another (rights of Havok's publisher, independent of those of the game).
Proposal: decompile to **understand and document** (behavior specifications), write the Rust implementation from
that understanding, and publish no transcriptions. Same logic as for the game data (never embedded). Final decision
rests with the user.

## User decision (license)
"I am not going to publish the project, it is for personal use." → the reservation above is lifted for the
transcription of Havok's behavior: the decompiled code can be relied on directly. The project (and its data)
stays local; if that were to change, this decision would have to be revisited.

## Update (agent A, T4): the packfiles are readable
A Rust reader (`hkx/`, `docs/16`) parses and decodes all **193** packfiles without error (102,058 objects, 117
distinct classes, `hkpRigidBody` first with 7,389 occurrences). The `hkClass` classes are embedded in the files:
reflection alone suffices to decode the objects. Most dynamic bodies have a mass of 1 kg, probably the default
export value (to be confirmed).

## Update (T2): Havok's vehicle kit is linked, and its data is present
The engine links **13 classes of the vehicle kit** (`hkpVehicleData`, `…DefaultSuspension`, `…DefaultTransmission`, `…DefaultEngine`,
`…DefaultBrake`, `…DefaultSteering`, `…DefaultAerodynamics`, `…DefaultVelocityDamper`, `…RaycastWheelCollide`,
`…AnalogDriverInput`, `…Instance`, …), and a shared settings file (`/Vehicles/Handling/Default`) reuses the names of their
members (6 out of 7 tested identical up to case). **[inf]** The base driving would therefore be that of Havok's vehicle kit,
with the game's layer on top (`docs/19`). This matters for fidelity: the behavior of this kit's components
(raycast suspension, transmission, brakes) must be reproduced, not only the contact solver. To be confirmed by the
reachability of these classes' functions (T12, T5).
