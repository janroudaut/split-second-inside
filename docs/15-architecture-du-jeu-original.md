# 15 — Architecture du jeu d'origine (Split/Second, 2010)

Description de l'architecture du jeu **tel qu'il apparaît dans l'exécutable** (`SplitSecond.exe`, PE32 x86, MSVC 2005).
Document vivant : il sera enrichi à mesure que la décompilation avance.

**Comment lire les niveaux de certitude**

| Marque | Sens |
|---|---|
| **[obs]** | observé directement (noms de classes du RTTI MSVC, tables virtuelles, chaînes, code décompilé) |
| **[inf]** | inféré à partir de noms et de structures, pas encore vérifié dans le code |
| **[?]** | inconnu |

Source principale : `analysis/rtti-all.txt` (2 930 classes uniques, 4 552 tables virtuelles). Le nom d'une classe est
une preuve de son existence, pas de son comportement. Les nombres entre parenthèses sont des nombres de classes RTTI
(patrons instanciés inclus, d'où des totaux élevés pour certains espaces de noms).

---

## 1. Vue d'ensemble : un moteur maison en couches, avec quatre middlewares

Le jeu est un exécutable unique, C++, qui lie statiquement ses middlewares. Le code maison est organisé en espaces de
noms très marqués.

```mermaid
flowchart TB
    subgraph MW["Middlewares liés statiquement  [obs]"]
        HAV["Havok 5.5<br/>physique<br/>288 classes hk*"]
        SCA["Scaleform GFx<br/>interface Flash"]
        FMOD["FMOD Ex + FMOD Event<br/>audio"]
        QUA["Quazal<br/>réseau en ligne<br/>398 classes"]
        BINK["Bink<br/>vidéos"]
    end

    subgraph CORE["Fondations maison  [obs]"]
        MEM["Core, SysUtils<br/>allocateurs, horloge, comptage de références"]
        JOB["JobStream<br/>chaînes de jobs asynchrones"]
        SER["Oats<br/>sérialisation XML et binaire"]
        TWK["TweakVar<br/>variables de réglage en direct"]
        LOADER["Ark*, CachedLoader<br/>chargement des archives"]
    end

    subgraph ENG["Moteur  [obs]"]
        REND["Crayon, Crayon2<br/>rendu D3D9, textures, matériaux"]
        LIGHT["Lighting, SplitSecondPostProcess<br/>lumière, ombres, post-traitement"]
        PART["Particules<br/>7 familles"]
        CAM["Tripod, Cameras<br/>caméras pilotées par comportements"]
        AUD["Audio, LLAudio2, DynamicMixer<br/>AudioStateMachine"]
        PHY["Physics, HavokExtensions<br/>VehiclePhysics<br/>couche maison sur Havok"]
        ENVI["EnvironmentSS<br/>niveaux découpés en secteurs"]
    end

    subgraph GAME["Jeu  [obs]"]
        MODES["SSMegabowles<br/>modes de jeu"]
        LOGIC["GameLogicNew, InGame<br/>logique du joueur et contrôleurs"]
        AI["SSAI, AIBase<br/>pilotes IA"]
        NEM["SplitSecondNemesis<br/>hélicoptère, camions, missiles"]
        TL["SplitSecondTimeline<br/>powerplays, scénarisation"]
        TT["TrackTivity, Scoring<br/>événements de course, score"]
        INP["PlayerInput<br/>entrées et rejeu"]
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
    QUA --> NET["Net<br/>salons, compétitions"]
    NET --> GAME
```

**Poids relatif** (classes RTTI, patrons inclus) : global 579 · Quazal 398 · Hud 243 · GameLogicNew 165 · Tripod 134 ·
InGameUI 117 · Cameras 100 · Frontend 81 · Audio 74 · Net 56 · InGame 55 · SplitSecondNemesis 55 · SSAI 44 ·
LLAudio2 38 · SplitSecondTimeline 26 · Physics 25. Le code propre au jeu (modes, logique, IA, timelines) pèse moins
que l'interface et les middlewares.

---

## 2. Chargement des ressources : archives `.ark`, un chargeur à plusieurs étages

**[obs]** Les données vivent dans des archives `.ark`. Trois patrons de noms sont construits dans le code
(`%s.Static.ark`, `%s.Stream.ark`, `%sPowerplays.ark`), plus `resident.ark`, `seclusion.ark` et
`FrontendPowerplays.ark`. Le décodeur de compression est la fonction `0x5747c0` (LZSS, voir `docs/07`).

```mermaid
flowchart LR
    LV["Mode de chargement de niveau<br/>cLoadLevelMode [obs]"] --> FN["Fonction 0x7c6140<br/>construit les noms d'archives [obs]"]
    FN -->|"%s.Static.ark"| AF
    FN -->|"%s.Stream.ark"| AF
    FN -->|"%sPowerplays.ark"| AF

    AF["ArkFactory<br/>vtable 0xba0338 [obs]"] -->|"crée [inf]"| AL
    AL["ArkLoader<br/>vtable 0xba03a4 [obs]<br/>méthode 0x571390 : ouvrir un membre [obs]"] --> FIND["ArkFileFinder<br/>vtable 0xba03ec [obs]<br/>recherche de l'entrée [inf]"]
    AL --> CL["CachedLoader<br/>vtable 0xba08bc [obs]"]
    CL --> LZ["Flux décompresseur<br/>0x5747c0, LZSS [obs]"]
    LZ --> BUF["Tampon décompressé"]

    BUF --> RM["cResourceManager de T [obs]<br/>cameras, comportements, modèles frontend,<br/>groupes de textures [obs]"]
    BUF --> TEX["Crayon2::cTextureDataLoader [obs]"]
    BUF --> ENV["EnvironmentSS::cStreamModelResource<br/>cStreamTextureResource [obs]"]
    BUF --> HKX["cSSHavokBinaryPackfileReader<br/>fichiers hkx [obs]"]
```

Détails confirmés par les décompilations :

- le chargeur de niveau écrit dans l'objet qu'il crée la valeur `0xba0338`, soit la table virtuelle d'`ArkFactory` ;
- `ArkLoader` ouvre un membre d'archive (message d'erreur `open archive member`), cherche l'entrée, se positionne dans
  le flux puis prépare la décompression ;
- le décodeur LZSS est **incrémental** : il garde son état dans l'objet et lit son flux par blocs de 0x400 octets ;
- aucune signature de format (`IRDS`, `SXET`, …) n'est testée comme constante dans l'exe (voir `docs/08`) : les
  lecteurs de ressources ne se repèrent pas par leurs magies **[obs]**.

**[obs]** Les fichiers `IRDS` (instances de matériau), `RDHS` (schémas de programmes de shader) et `r0108` (modèles) sont
décodés côté données (`docs/17`) ; **[?]** leur lecture dans l'exe (les `cResourceManager<T>`) n'est pas encore tracée.

### Le format du conteneur (rappel de `docs/02`)

```mermaid
flowchart TB
    subgraph ARK["Archive .ark  [obs]"]
        H["En-tête 16 octets<br/>0x00010000, fin de table, nombre d'entrées, 0x10"]
        T["Table de N entrées de 20 octets<br/>flag, offset, taille stockée, taille décompressée, hash du chemin"]
        D1["Données entrée 1<br/>taille décompressée sur 4 octets, puis flux LZSS"]
        D2["Données entrée 2"]
        DN["…"]
    end
    H --> T --> D1 --> D2 --> DN
    HASH["Hash du chemin<br/>h = h x 31 + c, 32 bits [obs]"] -.-> T
```

---

## 3. Les niveaux : découpage en secteurs et flux continu

**[obs]** Le jeu ne charge pas un niveau d'un bloc : l'espace `EnvironmentSS` contient `cSectorModel`, `cSubSector`,
`cSeclusionZoneGrid`, `cSeclusionZoneContainer` et `cOcclusionQueryClient`, ainsi que `cStreamResource`,
`cStreamModelResource` et `cStreamTextureResource`.

```mermaid
flowchart LR
    LVL["Niveau<br/>Environments/Levels/NOM"] --> STATIC["NOM.Static.ark<br/>contenu fixe [inf]"]
    LVL --> STREAM["NOM.Stream.ark<br/>contenu streamé [inf]"]
    LVL --> PP["NOMPowerplays.ark<br/>scénarisation [obs]"]

    STREAM --> SEC["cSectorModel / cSubSector [obs]"]
    SEC --> GRID["cSeclusionZoneGrid [obs]<br/>zones d'occultation"]
    GRID --> OCC["cOcclusionQueryClient [obs]<br/>requêtes d'occlusion GPU"]
    SEC --> SR["cStreamModelResource<br/>cStreamTextureResource [obs]"]
```

**[inf]** « Static » et « Stream » correspondent à la géométrie résidente et à celle chargée en continu pendant la
course. À vérifier dans le code de `0x7c6140` et dans les `cStream*Resource`.

**[obs]** L'installation compte **42 archives** (4,3 Go), réparties ainsi :

| Famille | Nombre | Emplacement | Contenu observé |
|---|---|---|---|
| Globales | 3 | `data/` | `resident` (794 Mo), `seclusion`, `frontendpowerplays` |
| Powerplays par niveau | 6 | `data/` | scénarisation (timelines XML) : `airport_test_03`, `docks`, `downtown`, `end_sequence`, `graveyard`, `powerplant` |
| Niveau (`NOM.ark`) | 11 | `data/environments/levels/` | les 6 niveaux ci-dessus (dont `end_sequence`) + 5 niveaux « nem_ » (`nem_downtown`, `nem_graveyard`, `nem_storm`, `nem_training`, `nem_warehouse`) |
| `.static.ark` | 11 | `…/levels/NOM/sectors/` | contenu résident du niveau (toutes les entrées sont stockées sans compression, flag 0) |
| `.stream.ark` | 11 | `…/levels/NOM/sectors/` | contenu streamé du niveau (toutes les entrées compressées ; la table y recopie la taille stockée, voir `docs/02`) |

Les niveaux « nem_ » correspondent aux scénarios Nemesis (hélicoptère, camions, entraînement) **[inf sur le lien]** : le
préfixe est celui de l'espace de noms `SplitSecondNemesis` **[obs]**. Les six premiers niveaux et les cinq « nem_ »
partagent la même organisation en trois archives.

---

## 4. Physique : Havok en dessous, une couche maison qui fait le jeu

**[obs]** Havok 5.5 (`hkp*`, 241 classes) est lié statiquement. Au-dessus, le jeu ajoute sa propre couche, qui définit
le ressenti : collisions filtrées, véhicules, pièces détachables, rembobinage du temps.

```mermaid
classDiagram
    class HavokHkp {
        hkpWorld, corps rigides
        broadphase, agents
        solveur de contraintes
        241 classes hkp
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
        camions et hélicoptère
    }
    HavokHkp <|-- Physics : s'appuie sur
    Physics --> RewindManagers : enregistre et rejoue
    Physics --> VehiclePhysics
    HavokHkp <|-- VehicleConstraints : contraintes maison
    Physics --> Nemesis : corps pilotés par animation
```

### Le rembobinage du temps (système `RewindTime`)

**[obs]** Le rembobinage est un système transversal : une interface `cRewindTimeSubsystem` à trois opérations
(`ResetForRecording`, `ResumeRecording`, `ResetForPlayingBack`) implémentée par **11 sous-systèmes** (5 de physique,
4 de gameplay, 2 de présentation), tous créés d'un coup par la fonction `0x4ab900`. Le détail est dans `docs/13`.

```mermaid
stateDiagram-v2
    [*] --> Enregistrement
    Enregistrement --> Relecture : ResetForPlayingBack(t)
    Relecture --> Enregistrement : ResumeRecording
    Enregistrement --> Enregistrement : ResetForRecording
```

**[obs]** Le gestionnaire de véhicules alloue un anneau d'historique de **360 images de 1 024 octets** (6 s à 60 Hz) :
position, drapeaux et quaternion de 32 véhicules par image. La relecture est cinématique : elle remet position et
orientation puis déduit la vitesse d'une différence finie (`docs/13`). **[obs]** Le rembobinage sert aux **caméras de replay des takedowns**
(marqueur temporel sur l'impact, ralenti ou pause, puis reprise de contrôle par le joueur), avec une commande de debug à part
(`docs/13`, §7). **[?]** Qui pose les marqueurs reste à établir.

---

## 5. Les « powerplays » : une scénarisation pilotée par des timelines

Le cœur du jeu (les événements déclenchables sur la piste) repose sur des **timelines** : des fichiers XML (par
exemple `TimeLine_Total_Time`, `TimeLine_Looping`, `TimeLine_Number_Effects`, vus dans les `.xml` extraits) lus par
des gestionnaires spécialisés.

```mermaid
flowchart TB
    PPX["Fichiers timeline XML<br/>dans les archives powerplays [obs]"] --> TM

    subgraph TM["Gestionnaires  [obs]"]
        STD["cStandardTimelineManager"]
        VEH["cVehicleTimelineManager"]
        CAMT["cCameraTimelineManager"]
        COL["cCollisionTimelineManager"]
        AUDT["cAudioTimelineManager"]
        LVLT["cLevelLoadTimelineManager"]
        RWT["cTimelineRewindTimeManager"]
    end

    TM --> ENT

    subgraph ENT["Types d'entrées d'une timeline  [obs]"]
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
    A3 --> MA["MovingAssets<br/>noeuds animés du décor [obs]"]
    P1 --> PARTS["Systèmes de particules"]
```

**[obs]** Les entrées couvrent tout ce qu'un powerplay peut faire : animation, son, objet du décor qui bouge, effet de
post-traitement, caméra, particules, zone de danger, zone d'action, zone d'effet, boîte de collision. C'est la
frontière entre données (XML) et code : pour modifier un powerplay, on édite des données.

### Les « Nemesis » : les adversaires scénarisés

**[obs]** `SplitSecondNemesis` (55 classes) modélise les menaces mobiles en composants : moteurs (voiture, hélicoptère),
agression, missiles, explosion, IA, audio, physique par animation (`cNemesisKeyframedPhysicsComponent`).

```mermaid
flowchart LR
    NC["cNemesisComponent"] --> ENGN["Moteurs<br/>cNemesisCarEngineComponent<br/>cNemesisAirEngineComponent"]
    NC --> AGG["cNemesisAggressionComponent"]
    NC --> MISS["cNemesisMissileTargetComponent<br/>cNemesisPlayerTriggerableComponent"]
    NC --> EXPL["cNemesisCarExplosionComponent"]
    NC --> KPH["cNemesisKeyframedPhysicsComponent"]
    NC --> AIH["cNemesisHelicopterAIComponent<br/>cNemesisDemolitionAIComponent"]
    NEV["cNemesisEvent<br/>BlowUp, Disabled, Enabled,<br/>EmergencyStop, Intro, MissileHit…"] --> NC
```

---

## 6. Modes de jeu, événements de course et score

**[obs]** L'espace `SSMegabowles` regroupe les modes. Le nom `cMapMakerMode` mérite attention pour l'éditeur de niveaux
voulu : un mode « créateur de cartes » existe dans le code d'origine **[obs sur le nom, [?] sur le contenu]**.

```mermaid
flowchart TB
    BASE["cSSMegabowlesMode<br/>mode de base [obs]"] --> M1["cLoadLevelMode<br/>chargement"]
    BASE --> M2["cTrackTivityMode<br/>course"]
    BASE --> M3["cMapMakerMode<br/>créateur de cartes"]
    BASE --> M4["cPowerplayScenario<br/>cSectorScenario, cScenario"]
    BASE --> M5["cAISkillTestsMode<br/>cProfileLapMode<br/>cTestrunMode<br/>cScreenshotsMode, cLDCMode"]
```

```mermaid
flowchart LR
    IN["PlayerInput<br/>cPlayerInputManager<br/>flux local, distant, IA [obs]"] --> LOG["GameLogicNew<br/>cPlayerLogicComponentOutput…<br/>165 classes [obs]"]
    AI["SSAI<br/>cAIManager, cAIPlayer<br/>cDrivingContext… [obs]"] --> IN
    LOG --> PHY["Physics, Havok"]
    PHY --> EV["TrackTivity<br/>cCrashEvent, cLapFinishedEvent<br/>cPowerplayTriggeredEvent<br/>cPlayerContactVehicle… [obs]"]
    EV --> SC["Scoring<br/>cScoreDrifting, cScoreJump<br/>cScoreDrafting<br/>cScoreDemolitionWreck… [obs]"]
    EV --> HUD["Hud, InGameUI<br/>commandes vers Scaleform [obs]"]
    SC --> HUD
```

**[inf]** Le flux est « entrées → logique du joueur → physique → événements → score et interface ». Les noms
confirment les maillons, pas leur ordre exact à chaque image ; l'ordre réel de la boucle principale reste **[?]**.

`PlayerInput` contient un flux d'entrées local, un flux distant (`cRemoteInputStream`), un flux IA (`cAIInputStream`) et
un flux d'événements (`cTrackTivityInputStream`) : le même chemin d'entrée sert donc au joueur, à l'IA, au réseau et au
rejeu **[inf]**. Le rejeu fonctionne par rejeu d'entrées et d'événements (`cReplayASCIIFileDeserializer`) **[inf]**.

---

## 7. Rendu : Crayon et Crayon2, post-traitement, caméras

**[obs]** Le rendu est le moteur maison « Crayon » (Direct3D 9, SM3 : 931 shaders `vs_3_0`/`ps_3_0` dans les archives).

```mermaid
flowchart TB
    subgraph CR["Crayon, Crayon2  [obs]"]
        RT["cRenderTargetManager"]
        MC["cMaterialComboManager<br/>combinaisons de shaders"]
        TX["cTextureManager<br/>Static, Dynamic, Proxy"]
        RB["cRenderable, cRenderableGeom"]
        DP["cDrawPrimitive, cLocalRenderEnv"]
    end
    subgraph FX["Effets  [obs]"]
        LIGHTM["Lighting<br/>cLightingManager, cShadowMap<br/>cGlobalLightPass"]
        PPR["SplitSecondPostProcess<br/>cSSBloomEffect, cSSColourCube<br/>cPostProcessManager"]
    end
    subgraph CAMS["Caméras  [obs]"]
        TRI["Tripod<br/>comportements de caméra : 134 classes"]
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

**[obs]** Les caméras sont des assemblages de **comportements** (`...Behavior` + `...BehaviorData`) gérés par des
`cResourceManager` : le point de vue est donc piloté par des données. Les effets d'écran (bloom, flou) sont aussi des
comportements de caméra.

**Conséquence pour le port [inf]** : remplacer D3D9 par `wgpu` suppose de porter les shaders et de conserver
l'organisation « matériau, combinaison de shaders, cible de rendu ». Voir `docs/11`.

---

## 8. Audio

**[obs]** Deux étages : FMOD (middleware) et une couche maison `LLAudio2` (chargement asynchrone, DSP, réverbération,
groupes d'événements), plus un mélangeur dynamique (`DynamicMixer`) et une machine à états audio
(`AudioStateMachine`, avec paramètres FMOD, rappels de changement de rapport de boîte).

```mermaid
flowchart LR
    FM["FMOD Ex + FMOD Event"] --> LL["LLAudio2<br/>cAudioLoader, cAsyncAudioLoader<br/>cEventManager, cReverbManager [obs]"]
    LL --> DM["DynamicMixer<br/>cDSPSlot, groupes [obs]"]
    DM --> ASM["AudioStateMachine<br/>cFModEventInstance, cFModParameter [obs]"]
    ASM --> GAMEA["Composants audio du jeu<br/>cNemesisAudioComponent<br/>cAudioTimelineManager [obs]"]
```

---

## 9. Interface

**[obs]** L'interface utilise Scaleform (Flash `.gfx`, 136 fichiers dans les archives). Le jeu pilote les animations
par un grand nombre de **commandes typées** (`Gfx…_T` : 223 dans l'espace `Hud`, des dizaines dans `InGameUI`,
`Frontend`, `CommonUI`).

```mermaid
flowchart LR
    GL["Logique du jeu / événements"] -->|"commandes typées Gfx…_T"| CMD["Hud, InGameUI, Frontend, CommonUI<br/>file de commandes [obs]"]
    CMD --> GFX["Scaleform GFx<br/>AppGfx::cRenderer, cLoader [obs]"]
    GFX --> SWF["Fichiers .gfx<br/>dans les archives [obs]"]
```

---

## 10. Réseau

**[obs]** `Quazal` (398 classes) est un middleware en ligne tiers ; `Net` (56 classes) est la couche maison :
`cCreateRoom`, `cFindRoom`, `cFoundRoomInfo`, `cCompetition_RegisterCompetitionEvent`, tâches asynchrones
(`cAsyncTask`, `cAsyncTaskPool`). Les serveurs d'origine n'existent plus ; **pour le port, la partie en ligne
n'est pas dans le périmètre immédiat** **[inf]**.

---

## 11. Ce que cette architecture implique pour le port

| Besoin | Où ça se joue dans l'architecture d'origine | Conséquence |
|---|---|---|
| Manettes Xbox récentes | `PlayerInput` (+ XInput 1.3, déjà importé par l'exe) **[obs]** | un seul point d'entrée à remplacer |
| Hautes résolutions | `Crayon2::cRenderTargetManager`, `cLocalRenderEnv`, post-traitement **[inf]** | cibles de rendu à dimensionner dynamiquement ; les effets plein écran dépendent de la taille |
| Éditeur de niveaux | `EnvironmentSS` (secteurs), timelines XML, `cMapMakerMode` **[obs]** | une grande partie du contenu est déjà en données éditables ; le mode « créateur de cartes » d'origine est à étudier |
| Physique fidèle | `Physics`, `VehiclePhysics`, rewind, Havok **[obs]** | couche maison d'abord (`docs/12`, `docs/13`) |
| Version navigateur | tout passe par Crayon, Scaleform, FMOD, Havok **[obs]** | quatre couches à remplacer (`docs/11`) ; la logique du jeu (`GameLogicNew`, `SSAI`, timelines) est la partie réutilisable |

## 12. Inconnues principales (à résoudre dans cet ordre)

1. **[?]** Boucle principale : ordre des mises à jour par image (entrées, IA, physique, timelines, rendu).
2. **[?]** Emplacement et format de l'historique du rembobinage.
3. **[?]** Lecture de `IRDS`, `r0108`, `RDHS` dans l'exe (via les `cResourceManager<T>`) : les formats eux-mêmes sont décodés (`docs/17`).
4. **[?]** Contenu réel de `cMapMakerMode`.
5. **[?]** Où se trouvent les archives `.Static` et `.Stream` des niveaux sur cette installation.

---

## Annexe : validation des diagrammes
Les 13 diagrammes de ce document passent le parseur officiel de Mermaid (v11.4.1). Pour revérifier après une
modification : installer `mermaid` et `jsdom` dans un dossier isolé puis
`MMD=<dossier> node tools/check_mermaid.mjs docs/15-architecture-du-jeu-original.md`.
Les diagrammes s'affichent dans tout éditeur ou visionneur Markdown qui gère Mermaid (VS Code avec une extension,
GitHub, GitLab…) ; dans un terminal, ils apparaissent comme du texte.
