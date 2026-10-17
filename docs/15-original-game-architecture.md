# 15 — Architecture of the original game (Split/Second, 2010)

Description of the game architecture **as it appears in the executable** (`SplitSecond.exe`, PE32 x86, MSVC 2005).
Living document: it is extended as decompilation progresses.

**How to read the confidence levels**

| Mark | Meaning |
|---|---|
| **[obs]** | observed directly (MSVC RTTI class names, virtual tables, strings, decompiled code) |
| **[inf]** | inferred from names and structures, not yet verified in the code |
| **[?]** | unknown |

Main source: `analysis/rtti-all.txt` (2,930 unique classes, 4,552 virtual tables). A class name is
evidence of its existence, not of its behaviour. Numbers in parentheses are RTTI class counts
(instantiated templates included, hence the high totals for some namespaces).

---

## 1. Overview: a layered in-house engine with four middlewares

The game is a single C++ executable that statically links its middlewares. The in-house code is organised in
sharply delimited namespaces.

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

**Relative weight** (RTTI classes, templates included): global 579 · Quazal 414 · Hud 243 · GameLogicNew 165 · Tripod 134 ·
InGameUI 117 · Cameras 100 · Frontend 81 · Audio 74 · Net 56 · InGame 55 · SplitSecondNemesis 55 · SSAI 44 ·
LLAudio2 38 · SplitSecondTimeline 26 · Physics 25. The code specific to the game (modes, logic, AI, timelines) weighs less
than the interface and the middlewares.

---

## 2. Resource loading: `.ark` archives, a multi-stage loader

**[obs]** Data lives in `.ark` archives. Three name patterns are built in the code
(`%s.Static.ark`, `%s.Stream.ark`, `%sPowerplays.ark`), plus `resident.ark`, `seclusion.ark` and
`FrontendPowerplays.ark`. The compression decoder is function `0x5747c0` (LZSS, see `docs/07`).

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
- `ArkLoader` opens an archive member (error message `open archive member`), looks up the entry, seeks in
  the stream, then prepares decompression;
- the LZSS decoder is **incremental**: it keeps its state in the object and reads its stream in blocks of 0x400 bytes;
- no format signature (`IRDS`, `SXET`, …) is tested as a constant in the exe (see `docs/08`): the
  resource readers are not identified by their magic numbers **[obs]**.

**[obs]** The `IRDS` (material instances), `RDHS` (shader program schemas) and `r0108` (models) files are
decoded on the data side (`docs/17`); **[?]** their reading in the exe (the `cResourceManager<T>`) is not yet traced.

### The container format (recap of `docs/02`)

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

## 3. Levels: split into sectors and streamed continuously

**[obs]** The game does not load a level in one block: the `EnvironmentSS` namespace contains `cSectorModel`, `cSubSector`,
`cSeclusionZoneGrid`, `cSeclusionZoneContainer` and `cOcclusionQueryClient`, as well as `cStreamResource`,
`cStreamModelResource` and `cStreamTextureResource`.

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

**[inf]** "Static" and "Stream" correspond to resident geometry and to geometry loaded continuously during the
race. To be verified in the code of `0x7c6140` and in the `cStream*Resource` classes.

**[obs]** The installation holds **42 archives** (4.3 GB), distributed as follows:

| Family | Count | Location | Observed content |
|---|---|---|---|
| Global | 3 | `data/` | `resident` (794 MB), `seclusion`, `frontendpowerplays` |
| Powerplays per level | 6 | `data/` | scripting (XML timelines): `airport_test_03`, `docks`, `downtown`, `end_sequence`, `graveyard`, `powerplant` |
| Level (`NAME.ark`) | 11 | `data/environments/levels/` | the 6 levels above (including `end_sequence`) + 5 "nem_" levels (`nem_downtown`, `nem_graveyard`, `nem_storm`, `nem_training`, `nem_warehouse`) |
| `.static.ark` | 11 | `…/levels/NAME/sectors/` | resident level content (all entries are stored uncompressed, flag 0) |
| `.stream.ark` | 11 | `…/levels/NAME/sectors/` | streamed level content (all entries compressed; the table copies the stored size there, see `docs/02`) |

The "nem_" levels correspond to the Nemesis scenarios (helicopter, trucks, training) **[inf on the link]**: the
prefix is that of the `SplitSecondNemesis` namespace **[obs]**. The first six levels and the five "nem_" levels
share the same three-archive organisation.

---

## 4. Physics: Havok underneath, an in-house layer that makes the game

**[obs]** Havok 5.5 (`hkp*`, 241 classes) is statically linked. On top of it, the game adds its own layer, which defines
the feel: filtered collisions, vehicles, detachable parts, time rewind.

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

**[obs]** Rewind is a cross-cutting system: a `cRewindTimeSubsystem` interface with three operations
(`ResetForRecording`, `ResumeRecording`, `ResetForPlayingBack`) implemented by **11 subsystems** (5 physics,
4 gameplay, 2 presentation), all created at once by function `0x4ab900`. The detail is in `docs/13`.

```mermaid
stateDiagram-v2
    [*] --> Recording
    Recording --> Playback : ResetForPlayingBack(t)
    Playback --> Recording : ResumeRecording
    Recording --> Recording : ResetForRecording
```

**[obs]** The vehicle manager allocates a history ring of **360 frames of 1,024 bytes** (6 s at 60 Hz):
position, flags and quaternion of 32 vehicles per frame. Playback is kinematic: it restores position and
orientation, then derives the velocity from a finite difference (`docs/13`). **[obs]** Rewind serves the **takedown replay cameras**
(time marker on the impact, slow motion or pause, then the player regains control), with a separate debug control
(`docs/13`, §7). **[?]** Who places the markers remains to be established.

---

## 5. "Powerplays": scripting driven by timelines

The core of the game (the events that can be triggered on the track) rests on **timelines**: XML files (for
example `TimeLine_Total_Time`, `TimeLine_Looping`, `TimeLine_Number_Effects`, seen in the extracted `.xml` files) read by
specialised managers.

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

**[obs]** The entries cover everything a powerplay can do: animation, sound, moving scenery object, post-processing
effect, camera, particles, danger zone, action zone, area of effect, collision box. This is the
boundary between data (XML) and code: modifying a powerplay means editing data.

### The "Nemesis": scripted adversaries

**[obs]** `SplitSecondNemesis` (55 classes) models mobile threats as components: engines (car, helicopter),
aggression, missiles, explosion, AI, audio, animation-driven physics (`cNemesisKeyframedPhysicsComponent`).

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

## 6. Game modes, race events and score

**[obs]** The `SSMegabowles` namespace groups the modes. The name `cMapMakerMode` is relevant to the intended level
editor: a "map maker" mode exists in the original code **[obs on the name, [?] on the content]**.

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

**[inf]** The flow is "inputs → player logic → physics → events → score and interface". The names
confirm the links, not their exact order at each frame; the actual order of the main loop remains **[?]**.

`PlayerInput` contains a local input stream, a remote stream (`cRemoteInputStream`), an AI stream (`cAIInputStream`) and
an event stream (`cTrackTivityInputStream`): the same input path therefore serves the player, the AI, the network and
the replay **[inf]**. The replay works by replaying inputs and events (`cReplayASCIIFileDeserializer`) **[inf]**.

---

## 7. Rendering: Crayon and Crayon2, post-processing, cameras

**[obs]** Rendering is the in-house "Crayon" engine (Direct3D 9, SM3: 1,271 `vs_3_0`/`ps_3_0` shaders in the archives, 925 of them in `resident`; corrected from 931, `check_cxf_links.py`).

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

**[obs]** Cameras are assemblies of **behaviours** (`...Behavior` + `...BehaviorData`) managed by
`cResourceManager` instances: the viewpoint is therefore data-driven. Screen effects (bloom, blur) are also
camera behaviours.

**Consequence for the port [inf]**: replacing D3D9 with `wgpu` requires porting the shaders and keeping
the "material, shader combination, render target" organisation. See `docs/11`.

---

## 8. Audio

**[obs]** Two tiers: FMOD (middleware) and an in-house `LLAudio2` layer (asynchronous loading, DSP, reverb,
event groups), plus a dynamic mixer (`DynamicMixer`) and an audio state machine
(`AudioStateMachine`, with FMOD parameters and bank-ratio change callbacks).

```mermaid
flowchart LR
    FM["FMOD Ex + FMOD Event"] --> LL["LLAudio2<br/>cAudioLoader, cAsyncAudioLoader<br/>cEventManager, cReverbManager [obs]"]
    LL --> DM["DynamicMixer<br/>cDSPSlot, groups [obs]"]
    DM --> ASM["AudioStateMachine<br/>cFModEventInstance, cFModParameter [obs]"]
    ASM --> GAMEA["Game audio components<br/>cNemesisAudioComponent<br/>cAudioTimelineManager [obs]"]
```

---

## 9. Interface

**[obs]** The interface uses Scaleform (Flash `.gfx`, 136 files in the archives). The game drives the animations
through a large number of **typed commands** (`Gfx…_T`: 223 in the `Hud` namespace, dozens in `InGameUI`,
`Frontend`, `CommonUI`).

```mermaid
flowchart LR
    GL["Game logic / events"] -->|"typed Gfx…_T commands"| CMD["Hud, InGameUI, Frontend, CommonUI<br/>command queue [obs]"]
    CMD --> GFX["Scaleform GFx<br/>AppGfx::cRenderer, cLoader [obs]"]
    GFX --> SWF["Files .gfx<br/>in the archives [obs]"]
```

---

## 10. Network

**[obs]** `Quazal` (414 classes) is a third-party online middleware; `Net` (56 classes) is the in-house layer:
`cCreateRoom`, `cFindRoom`, `cFoundRoomInfo`, `cCompetition_RegisterCompetitionEvent`, asynchronous tasks
(`cAsyncTask`, `cAsyncTaskPool`). The original servers no longer exist; **for the port, the online part
is not in the immediate scope** **[inf]**.

---

## 11. What this architecture implies for the port

| Need | Where it plays out in the original architecture | Consequence |
|---|---|---|
| Recent Xbox controllers | `PlayerInput` (+ XInput 1.3, already imported by the exe) **[obs]** | a single entry point to replace |
| High resolutions | `Crayon2::cRenderTargetManager`, `cLocalRenderEnv`, post-processing **[inf]** | render targets to size dynamically; full-screen effects depend on the size |
| Level editor | `EnvironmentSS` (sectors), XML timelines, `cMapMakerMode` **[obs]** | much of the content is already in editable data; the original "map maker" mode remains to be studied |
| Faithful physics | `Physics`, `VehiclePhysics`, rewind, Havok **[obs]** | in-house layer first (`docs/12`, `docs/13`) |
| Browser version | everything goes through Crayon, Scaleform, FMOD, Havok **[obs]** | four layers to replace (`docs/11`); the game logic (`GameLogicNew`, `SSAI`, timelines) is the reusable part |

## 12. Main unknowns (to be resolved in this order)

1. **[?]** Main loop: order of per-frame updates (inputs, AI, physics, timelines, rendering).
2. **[?]** Location and format of the rewind history.
3. **[?]** Reading of `IRDS`, `r0108`, `RDHS` in the exe (via the `cResourceManager<T>`): the formats themselves are decoded (`docs/17`).
4. **[?]** Actual content of `cMapMakerMode`.
5. **[?]** Where the `.Static` and `.Stream` level archives are located on this installation.

---

## Appendix: diagram validation
The 13 diagrams of this document pass the official Mermaid parser (v11.4.1). To re-check after a
modification: install `mermaid` and `jsdom` in an isolated folder, then run
`MMD=<folder> node tools/check_mermaid.mjs docs/15-original-game-architecture.md`.
The diagrams render in any Markdown editor or viewer that supports Mermaid (VS Code with an extension,
GitHub, GitLab…); in a terminal, they appear as text.
