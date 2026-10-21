# 15 — Architecture of the original game: what a 2010 executable says about its own design (Split/Second)

**The question.** With no source code and a protected binary ([05](05-securom-and-limits.md)), **what architecture can be read from the executable alone, and how far can each statement be trusted?** The only structured evidence is what the compiler had to leave behind: MSVC RTTI class names, their virtual tables, strings, and decompiled code ([09](09-rtti-and-ark-classes.md)). This note assembles those clues into one map of `SplitSecond.exe` (PE32 x86, MSVC 2005), subsystem by subsystem, and ends with what the map implies for the port. It is a living document: it is extended as decompilation progresses.

> Provenance: written by Claude under human direction. Tags: **[obs]** observed directly (MSVC RTTI class names, virtual tables, strings, decompiled code), **[inf]** inferred from names and structures, not yet verified in the code, **[?]** unknown, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). The review chapters ([`review/01-overview.md`](review/01-overview.md)) develop each section; period facts are in [`review/digs.md`](review/digs.md).

**How to read the confidence levels**

| Mark | Meaning |
|---|---|
| **[obs]** | observed directly (MSVC RTTI class names, virtual tables, strings, decompiled code) |
| **[inf]** | inferred from names and structures, not yet verified in the code |
| **[?]** | unknown |

Main source: `analysis/rtti-all.txt` (2,930 unique classes, 4,552 virtual tables). **A class name is evidence of its existence, not of its behaviour.** Numbers in parentheses are RTTI class counts (instantiated templates included, hence the high totals for some namespaces).

---

## 1. The game is a layered in-house engine on top of statically linked middlewares

The game is a single C++ executable that statically links its middlewares. The in-house code is organised in sharply delimited namespaces. **[ctx]** For a 2008-2010 multiplatform title, buying physics (Havok), a Flash-based interface layer (Scaleform GFx), audio (FMOD) and video (Bink) as libraries and writing the rendering, camera, AI and game code in house was a common split. **[inf]** The class counts below are consistent with that split.

```mermaid
flowchart TB
    subgraph MW["Statically linked middlewares  [obs]"]
        HAV["Havok 5.5<br/>physics<br/>288 hk* classes"]
        SCA["Scaleform GFx<br/>Flash interface"]
        FMOD["FMOD Ex + FMOD Event<br/>audio"]
        QUA["Quazal<br/>online networking<br/>414 classes"]
        BINK["Bink<br/>videos"]
    end

    subgraph CORE["In-house foundations  [obs]"]
        MEM["Core, SysUtils<br/>allocators, clock, reference counting"]
        JOB["JobStream<br/>asynchronous job chains"]
        SER["Oats<br/>XML and binary serialisation"]
        TWK["TweakVar<br/>live tuning variables"]
        LOADER["Ark*, CachedLoader<br/>archive loading"]
    end

    subgraph ENG["Engine  [obs]"]
        REND["Crayon, Crayon2<br/>D3D9 rendering, textures, materials"]
        LIGHT["Lighting, SplitSecondPostProcess<br/>light, shadows, post-processing"]
        PART["Particles<br/>7 families"]
        CAM["Tripod, Cameras<br/>behaviour-driven cameras"]
        AUD["Audio, LLAudio2, DynamicMixer<br/>AudioStateMachine"]
        PHY["Physics, HavokExtensions<br/>VehiclePhysics<br/>in-house layer on Havok"]
        ENVI["EnvironmentSS<br/>levels split into sectors"]
    end

    subgraph GAME["Game  [obs]"]
        MODES["SSMegabowles<br/>game modes"]
        LOGIC["GameLogicNew, InGame<br/>player logic and controllers"]
        AI["SSAI, AIBase<br/>AI drivers"]
        NEM["SplitSecondNemesis<br/>helicopter, trucks, missiles"]
        TL["SplitSecondTimeline<br/>powerplays, scripting"]
        TT["TrackTivity, Scoring<br/>race events, score"]
        INP["PlayerInput<br/>inputs and replay"]
        PROF["PlayerProfile<br/>progression"]
    end

    subgraph UI["Interface  [obs]"]
        HUD["Hud, InGameUI<br/>CommonUI, Frontend, UI"]
    end

    MW --> ENG
    CORE --> ENG
    ENG --> GAME
    GAME --> UI
    SCA --> HUD
    FMOD --> AUD
    HAV --> PHY
    QUA --> NET["Net<br/>lobbies, competitions"]
    NET --> GAME
```

**Relative weight** (RTTI classes, templates included): global 579 · Quazal 414 · Hud 243 · GameLogicNew 165 · Tripod 134 · InGameUI 117 · Cameras 100 · Frontend 81 · Audio 74 · Net 56 · InGame 55 · SplitSecondNemesis 55 · SSAI 44 · LLAudio2 38 · SplitSecondTimeline 26 · Physics 25. The code specific to the game (modes, logic, AI, timelines) weighs less than the interface and the middlewares.

---

## 2. Loading: a multi-stage loader reads `.ark` archives and decompresses them incrementally

**[obs]** Data lives in `.ark` archives. Three name patterns are built in the code (`%s.Static.ark`, `%s.Stream.ark`, `%sPowerplays.ark`), plus `resident.ark`, `seclusion.ark` and `FrontendPowerplays.ark`. The compression decoder is function `0x5747c0` (LZSS, see [07](07-ghidra-confirms-lzss.md)).

```mermaid
flowchart LR
    LV["Level loading mode<br/>cLoadLevelMode [obs]"] --> FN["Function 0x7c6140<br/>builds archive names [obs]"]
    FN -->|"%s.Static.ark"| AF
    FN -->|"%s.Stream.ark"| AF
    FN -->|"%sPowerplays.ark"| AF

    AF["ArkFactory<br/>vtable 0xba0338 [obs]"] -->|"creates [inf]"| AL
    AL["ArkLoader<br/>vtable 0xba03a4 [obs]<br/>method 0x571390: open a member [obs]"] --> FIND["ArkFileFinder<br/>vtable 0xba03ec [obs]<br/>entry lookup [inf]"]
    AL --> CL["CachedLoader<br/>vtable 0xba08bc [obs]"]
    CL --> LZ["Decompressor stream<br/>0x5747c0, LZSS [obs]"]
    LZ --> BUF["Decompressed buffer"]

    BUF --> RM["cResourceManager of T [obs]<br/>cameras, behaviours, frontend models,<br/>texture groups [obs]"]
    BUF --> TEX["Crayon2::cTextureDataLoader [obs]"]
    BUF --> ENV["EnvironmentSS::cStreamModelResource<br/>cStreamTextureResource [obs]"]
    BUF --> HKX["cSSHavokBinaryPackfileReader<br/>hkx files [obs]"]
```

Details confirmed by decompilation:

- the level loader writes the value `0xba0338` into the object it creates, which is the virtual table of `ArkFactory`;
- `ArkLoader` opens an archive member (error message `open archive member`), looks up the entry, seeks in the stream, then prepares decompression;
- the LZSS decoder is **incremental**: it keeps its state in the object and reads its stream in blocks of 0x400 bytes;
- no format signature (`IRDS`, `SXET`, …) is tested as a constant in the exe (see [08](08-signature-dead-end.md)): the resource readers are not identified by their magic numbers **[obs]**.

**[obs]** The `IRDS` (material instances), `RDHS` (shader program schemas) and `r0108` (models) files are decoded on the data side ([17](17-irds-r0108-formats.md)); **[?]** their reading in the exe (the `cResourceManager<T>`) is not yet traced.

### The container format (recap of [02](02-ark-format.md))

```mermaid
flowchart TB
    subgraph ARK["Archive .ark  [obs]"]
        H["16-byte header<br/>0x00010000, end of table, entry count, 0x10"]
        T["Table of N 20-byte entries<br/>flag, offset, stored size, decompressed size, path hash"]
        D1["Entry 1 data<br/>4-byte decompressed size, then LZSS stream"]
        D2["Entry 2 data"]
        DN["…"]
    end
    H --> T --> D1 --> D2 --> DN
    HASH["Path hash<br/>h = h x 31 + c, 32 bits [obs]"] -.-> T
```

---

## 3. Levels are split into sectors and streamed continuously

**[obs]** The game does not load a level in one block: the `EnvironmentSS` namespace contains `cSectorModel`, `cSubSector`, `cSeclusionZoneGrid`, `cSeclusionZoneContainer` and `cOcclusionQueryClient`, as well as `cStreamResource`, `cStreamModelResource` and `cStreamTextureResource`.

```mermaid
flowchart LR
    LVL["Level<br/>Environments/Levels/NAME"] --> STATIC["NAME.Static.ark<br/>fixed content [inf]"]
    LVL --> STREAM["NAME.Stream.ark<br/>streamed content [inf]"]
    LVL --> PP["NAMEPowerplays.ark<br/>scripting [obs]"]

    STREAM --> SEC["cSectorModel / cSubSector [obs]"]
    SEC --> GRID["cSeclusionZoneGrid [obs]<br/>occlusion zones"]
    GRID --> OCC["cOcclusionQueryClient [obs]<br/>GPU occlusion queries"]
    SEC --> SR["cStreamModelResource<br/>cStreamTextureResource [obs]"]
```

**[inf]** "Static" and "Stream" correspond to resident geometry and to geometry loaded continuously during the race. To be verified in the code of `0x7c6140` and in the `cStream*Resource` classes.

**[obs]** The installation holds **42 archives** (4.3 GB), distributed as follows:

| Family | Count | Location | Observed content |
|---|---|---|---|
| Global | 3 | `data/` | `resident` (794 MB), `seclusion`, `frontendpowerplays` |
| Powerplays per level | 6 | `data/` | scripting (XML timelines): `airport_test_03`, `docks`, `downtown`, `end_sequence`, `graveyard`, `powerplant` |
| Level (`NAME.ark`) | 11 | `data/environments/levels/` | the 6 levels above (including `end_sequence`) + 5 "nem_" levels (`nem_downtown`, `nem_graveyard`, `nem_storm`, `nem_training`, `nem_warehouse`) |
| `.static.ark` | 11 | `…/levels/NAME/sectors/` | resident level content (all entries are stored uncompressed, flag 0) |
| `.stream.ark` | 11 | `…/levels/NAME/sectors/` | streamed level content (all entries compressed; the table copies the stored size there, see [02](02-ark-format.md)) |

The "nem_" levels correspond to the Nemesis scenarios (helicopter, trucks, training) **[inf on the link]**: the prefix is that of the `SplitSecondNemesis` namespace **[obs]**. The first six levels and the five "nem_" levels share the same three-archive organisation.

---

## 4. Physics: Havok underneath, an in-house layer that makes the game

**[obs]** Havok 5.5 (`hkp*`, 241 classes) is statically linked. On top of it, the game adds its own layer, which defines the feel: filtered collisions, vehicles, detachable parts, time rewind.

```mermaid
classDiagram
    class HavokHkp {
        hkpWorld, rigid bodies
        broadphase, agents
        constraint solver
        241 hkp classes
    }
    class Physics {
        cCollisionFilter
        cCollisionCallbackManager
        cHavokToiResourceManager
        cHavokTrigger
        cHavokPhantomCallbackShape
        cHavokBreakOffPartsListener
        cWorldPostSimulationListener
        cSSHavokBinaryPackfileReader
    }
    class RewindManagers {
        cVehicleRewindTimeManager
        cNonCriticalObjectRewindTimeManager
        cCOCORewindTimeManager
        cSICORewindTimeManager
        cTimelineRewindTimeManager
        cPlayerInputRewindTimeManager
    }
    class VehiclePhysics {
        cChassisCollisionCallbackInstance
        cRejectRaycastChassisListener
    }
    class VehicleConstraints {
        cHingeConstraintData
        cConeAndTwistData
        cUniversalJointConstraintData
        cAnimatedHingeConstraintData
        cDynamicPartConstraintData
    }
    class Nemesis {
        cNemesisKeyframedPhysicsComponent
        trucks and helicopter
    }
    HavokHkp <|-- Physics : builds on
    Physics --> RewindManagers : records and replays
    Physics --> VehiclePhysics
    HavokHkp <|-- VehicleConstraints : in-house constraints
    Physics --> Nemesis : animation-driven bodies
```

### Time rewind (the `RewindTime` system)

**[obs]** Rewind is a cross-cutting system: a `cRewindTimeSubsystem` interface with three operations (`ResetForRecording`, `ResumeRecording`, `ResetForPlayingBack`) implemented by **11 subsystems** (5 physics, 4 gameplay, 2 presentation), all created at once by function `0x4ab900`. The detail is in [13](13-in-house-physics-layer.md).

```mermaid
stateDiagram-v2
    [*] --> Recording
    Recording --> Playback : ResetForPlayingBack(t)
    Playback --> Recording : ResumeRecording
    Recording --> Recording : ResetForRecording
```

**[obs]** The vehicle manager allocates a history ring of **360 frames of 1,024 bytes** (6 s at 60 Hz): position, flags and quaternion of 32 vehicles per frame. Playback is kinematic: it restores position and orientation, then derives the velocity from a finite difference ([13](13-in-house-physics-layer.md)).

**[obs]** Rewind serves the **takedown replay cameras** (time marker on the impact, slow motion or pause, then the player regains control), with a separate debug control ([13](13-in-house-physics-layer.md), §7). The markers come from the powerplay timeline data (`CamSelectionAndRWTMarker`, [13](13-in-house-physics-layer.md) §7, T11).

---

## 5. Powerplays: scripting is data, driven by timelines

The core of the game (the events that can be triggered on the track) rests on **timelines**: XML files (for example `TimeLine_Total_Time`, `TimeLine_Looping`, `TimeLine_Number_Effects`, seen in the extracted `.xml` files) read by specialised managers.

```mermaid
flowchart TB
    PPX["XML timeline files<br/>in the powerplay archives [obs]"] --> TM

    subgraph TM["Managers  [obs]"]
        STD["cStandardTimelineManager"]
        VEH["cVehicleTimelineManager"]
        CAMT["cCameraTimelineManager"]
        COL["cCollisionTimelineManager"]
        AUDT["cAudioTimelineManager"]
        LVLT["cLevelLoadTimelineManager"]
        RWT["cTimelineRewindTimeManager"]
    end

    TM --> ENT

    subgraph ENT["Timeline entry types  [obs]"]
        A1["cAnimationEntry"]
        A2["cAudioEntry"]
        A3["cMovingAssetEntry"]
        A4["cPostProcessEntry"]
        A5["cCameraHelperEntry"]
        P1["cParticleEntry<br/>Geometry, Light, Screen, Flare"]
        Z1["cPowerplayHitBoxEntry"]
        Z2["cDangerZoneEntry"]
        Z3["cActionZoneEntry"]
        Z4["cAreaOfEffectEntry"]
    end

    Z1 --> COLL["Collisions<br/>cCollisionTimelineListener [obs]"]
    A3 --> MA["MovingAssets<br/>animated scenery nodes [obs]"]
    P1 --> PARTS["Particle systems"]
```

**[obs]** The entries cover everything a powerplay can do: animation, sound, moving scenery object, post-processing effect, camera, particles, danger zone, action zone, area of effect, collision box. This is the boundary between data (XML) and code: modifying a powerplay means editing data.

### The Nemesis: scripted adversaries built from components

**[obs]** `SplitSecondNemesis` (55 classes) models mobile threats as components: engines (car, helicopter), aggression, missiles, explosion, AI, audio, animation-driven physics (`cNemesisKeyframedPhysicsComponent`).

```mermaid
flowchart LR
    NC["cNemesisComponent"] --> ENGN["Engines<br/>cNemesisCarEngineComponent<br/>cNemesisAirEngineComponent"]
    NC --> AGG["cNemesisAggressionComponent"]
    NC --> MISS["cNemesisMissileTargetComponent<br/>cNemesisPlayerTriggerableComponent"]
    NC --> EXPL["cNemesisCarExplosionComponent"]
    NC --> KPH["cNemesisKeyframedPhysicsComponent"]
    NC --> AIH["cNemesisHelicopterAIComponent<br/>cNemesisDemolitionAIComponent"]
    NEV["cNemesisEvent<br/>BlowUp, Disabled, Enabled,<br/>EmergencyStop, Intro, MissileHit…"] --> NC
```

---

## 6. Game modes, race events and score: one input path serves everyone

**[obs]** The `SSMegabowles` namespace groups the modes. The name `cMapMakerMode` is relevant to the intended level editor: a "map maker" mode exists in the original code **[obs on the name, [?] on the content]**.

```mermaid
flowchart TB
    BASE["cSSMegabowlesMode<br/>base mode [obs]"] --> M1["cLoadLevelMode<br/>loading"]
    BASE --> M2["cTrackTivityMode<br/>race"]
    BASE --> M3["cMapMakerMode<br/>map maker"]
    BASE --> M4["cPowerplayScenario<br/>cSectorScenario, cScenario"]
    BASE --> M5["cAISkillTestsMode<br/>cProfileLapMode<br/>cTestrunMode<br/>cScreenshotsMode, cLDCMode"]
```

```mermaid
flowchart LR
    IN["PlayerInput<br/>cPlayerInputManager<br/>local, remote, AI streams [obs]"] --> LOG["GameLogicNew<br/>cPlayerLogicComponentOutput…<br/>165 classes [obs]"]
    AI["SSAI<br/>cAIManager, cAIPlayer<br/>cDrivingContext… [obs]"] --> IN
    LOG --> PHY["Physics, Havok"]
    PHY --> EV["TrackTivity<br/>cCrashEvent, cLapFinishedEvent<br/>cPowerplayTriggeredEvent<br/>cPlayerContactVehicle… [obs]"]
    EV --> SC["Scoring<br/>cScoreDrifting, cScoreJump<br/>cScoreDrafting<br/>cScoreDemolitionWreck… [obs]"]
    EV --> HUD["Hud, InGameUI<br/>commands to Scaleform [obs]"]
    SC --> HUD
```

**[inf]** The flow is "inputs → player logic → physics → events → score and interface". The names confirm the links, not their exact order at each frame; the actual order of the main loop remains **[?]** (the review chapter [`review/03-main-loop.md`](review/03-main-loop.md) goes further than this note).

`PlayerInput` contains a local input stream, a remote stream (`cRemoteInputStream`), an AI stream (`cAIInputStream`) and an event stream (`cTrackTivityInputStream`): the same input path therefore serves the player, the AI, the network and the replay **[inf]**. The replay works by replaying inputs and events (`cReplayASCIIFileDeserializer`) **[inf]**.

---

## 7. Rendering: an in-house D3D9 engine, post-processing, data-driven cameras

**[obs]** Rendering is the in-house "Crayon" engine (Direct3D 9, SM3: 1,271 `.cxf` `vs_3_0`/`ps_3_0` shader files in the archives (1,280 by magic), 925 of them in `resident`; corrected from 931, `check_cxf_links.py`). **[ctx]** Shader Model 3 was the common target of the PlayStation 3, the Xbox 360 and Direct3D 9 graphics cards of the time ([01](01-first-contact.md) §3).

```mermaid
flowchart TB
    subgraph CR["Crayon, Crayon2  [obs]"]
        RT["cRenderTargetManager"]
        MC["cMaterialComboManager<br/>shader combinations"]
        TX["cTextureManager<br/>Static, Dynamic, Proxy"]
        RB["cRenderable, cRenderableGeom"]
        DP["cDrawPrimitive, cLocalRenderEnv"]
    end
    subgraph FX["Effects  [obs]"]
        LIGHTM["Lighting<br/>cLightingManager, cShadowMap<br/>cGlobalLightPass"]
        PPR["SplitSecondPostProcess<br/>cSSBloomEffect, cSSColourCube<br/>cPostProcessManager"]
    end
    subgraph CAMS["Cameras  [obs]"]
        TRI["Tripod<br/>camera behaviours: 134 classes"]
        CAMF["Cameras<br/>Bloom, Blur… : 100 classes"]
    end
    RB --> RT
    MC --> RB
    TX --> MC
    LIGHTM --> RT
    PPR --> RT
    CAMS --> PPR
    TRI --> CAMF
```

**[obs]** Cameras are assemblies of **behaviours** (`...Behavior` + `...BehaviorData`) managed by `cResourceManager` instances: the viewpoint is therefore data-driven. Screen effects (bloom, blur) are also camera behaviours.

**Consequence for the port [inf]**: replacing D3D9 with `wgpu` requires porting the shaders and keeping the "material, shader combination, render target" organisation. See [11](11-wasm-architecture.md).

---

## 8. Audio: FMOD underneath, an in-house layer on top

**[obs]** Two tiers: FMOD (middleware) and an in-house `LLAudio2` layer (asynchronous loading, DSP, reverb, event groups), plus a dynamic mixer (`DynamicMixer`) and an audio state machine (`AudioStateMachine`, with FMOD parameters and bank-ratio change callbacks).

```mermaid
flowchart LR
    FM["FMOD Ex + FMOD Event"] --> LL["LLAudio2<br/>cAudioLoader, cAsyncAudioLoader<br/>cEventManager, cReverbManager [obs]"]
    LL --> DM["DynamicMixer<br/>cDSPSlot, groups [obs]"]
    DM --> ASM["AudioStateMachine<br/>cFModEventInstance, cFModParameter [obs]"]
    ASM --> GAMEA["Game audio components<br/>cNemesisAudioComponent<br/>cAudioTimelineManager [obs]"]
```

---

## 9. Interface: Scaleform driven by typed commands

**[obs]** The interface uses Scaleform (Flash `.gfx`, 136 files in the archives). The game drives the animations through a large number of **typed commands** (`Gfx…_T`: 223 in the `Hud` namespace, dozens in `InGameUI`, `Frontend`, `CommonUI`).

```mermaid
flowchart LR
    GL["Game logic / events"] -->|"typed Gfx…_T commands"| CMD["Hud, InGameUI, Frontend, CommonUI<br/>command queue [obs]"]
    CMD --> GFX["Scaleform GFx<br/>AppGfx::cRenderer, cLoader [obs]"]
    GFX --> SWF["Files .gfx<br/>in the archives [obs]"]
```

---

## 10. Network: Quazal underneath, an in-house `Net` layer, out of scope for now

**[obs]** `Quazal` (414 classes) is a third-party online middleware; `Net` (56 classes) is the in-house layer: `cCreateRoom`, `cFindRoom`, `cFoundRoomInfo`, `cCompetition_RegisterCompetitionEvent`, asynchronous tasks (`cAsyncTask`, `cAsyncTaskPool`). The original servers no longer exist; **for the port, the online part is not in the immediate scope** **[inf]**.

---

## 11. What this architecture implies for the port

| Need | Where it plays out in the original architecture | Consequence |
|---|---|---|
| Recent Xbox controllers | `PlayerInput` (+ XInput 1.3, already imported by the exe) **[obs]** | a single entry point to replace |
| High resolutions | `Crayon2::cRenderTargetManager`, `cLocalRenderEnv`, post-processing **[inf]** | render targets to size dynamically; full-screen effects depend on the size |
| Level editor | `EnvironmentSS` (sectors), XML timelines, `cMapMakerMode` **[obs]** | much of the content is already in editable data; the original "map maker" mode remains to be studied |
| Faithful physics | `Physics`, `VehiclePhysics`, rewind, Havok **[obs]** | in-house layer first ([12](12-havok.md), [13](13-in-house-physics-layer.md)) |
| Browser version | everything goes through Crayon, Scaleform, FMOD, Havok **[obs]** | four layers to replace ([11](11-wasm-architecture.md)); the game logic (`GameLogicNew`, `SSAI`, timelines) is the reusable part |

The first row needs the correction recorded in [21](21-decision-registry.md) (C6): XInput is imported for vibration only, and the gamepad itself is read through DirectInput 8.

## 12. Main unknowns (to be resolved in this order)

1. **[?]** Main loop: order of per-frame updates (inputs, AI, physics, timelines, rendering); the order of the three blocks is in [`review/03-main-loop.md`](review/03-main-loop.md).
2. ~~Location and format of the rewind history.~~ **Answered** in [13](13-in-house-physics-layer.md) §3: two rings in the vehicle manager, 360 frames and 800 events.
3. **[?]** Reading of `IRDS`, `r0108`, `RDHS` in the exe (via the `cResourceManager<T>`): the formats themselves are decoded ([17](17-irds-r0108-formats.md)).
4. **[?]** Actual content of `cMapMakerMode`.
5. ~~Where the `.Static` and `.Stream` level archives are located.~~ **Answered** in § 3: `data/environments/levels/NAME/sectors/`.

---

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| What is the game's overall shape? | a single C++ executable: in-house engine and game code over statically linked Havok 5.5, Scaleform, FMOD, Bink and Quazal | **[obs]** |
| How is data loaded? | `ArkFactory` (0xba0338) → `ArkLoader` → `CachedLoader` → incremental LZSS decoder (0x5747c0) | **[obs]** |
| What drives events on the track? | XML timelines read by specialised managers: data, not code | **[obs]** |
| Is rewind a special case? | no, it is cross-cutting: 11 subsystems behind one interface, history ring of 360 frames of 1,024 bytes | **[obs]** |
| Does one input path serve player, AI, network and replay? | yes, by the stream classes of `PlayerInput` | **[inf]** |
| Is the online part in scope? | no, for now | decision |

**What is not known yet.** The detailed order of the per-frame updates; how the exe reads `IRDS`, `r0108` and `RDHS`; what `cMapMakerMode` does. These are the open items of section 12 (items 2 and 5 are answered).

---

## Appendix: diagram validation

The 13 diagrams of this document pass the official Mermaid parser (v11.4.1). To re-check after a modification: install `mermaid` and `jsdom` in an isolated folder, then run `MMD=<folder> node tools/check_mermaid.mjs docs/15-original-game-architecture.md`. The diagrams render in any Markdown editor or viewer that supports Mermaid (VS Code with an extension, GitHub, GitLab…); in a terminal, they appear as text.
