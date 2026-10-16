# 12 — La physique : Havok 5.5 et la couche maison

Exigence de l'utilisateur : la physique est essentielle, il faudra donc « décompiler Havok ». Premier état des lieux,
sans encore avoir décompilé une seule fonction Havok.

## Ampleur (mesurée via le RTTI, `analysis/rtti-all.txt`)
- **288 classes `hk*`** dans l'exe : 241 `hkp*` (le module physique) + 47 `hk*` (base/réflexion).
- Très peu de chemins source en clair (8 : `Common/Base/Memory`, `System`, `Reflection`) → build *release* sans les
  assertions détaillées : on ne retrouvera pas l'organisation des fichiers par les chaînes. Liste :
  `analysis/havok-source-paths.txt`.
- Havok y est lié **statiquement** et sans symboles : il faut le délimiter par le RTTI et les vtables, pas par des noms.

## Ce qui n'est PAS Havok : la couche maison (`Physics::`, `VehiclePhysics::`, `HavokExtensions::`) — 31 classes
C'est elle qui définit le ressenti du jeu et elle est la plus importante à comprendre :
- **Rembobinage du temps** : `cVehicleRewindTimeManager`, `cNonCriticalObjectRewindTimeManager`,
  `cCOCORewindTimeManager`, `cSICORewindTimeManager`… (mécanisme de rewind/replay).
- **Véhicules** : `VehiclePhysics::cChassisCollisionCallbackInstance`, `cRejectRaycastChassisListener`,
  variantes `VehicleKeyframedPhysics` (camions « keyframed » pilotés par l'animation).
- **Collisions et événements** : `cCollisionFilter`, `cCollisionCallbackManager`, `cCollisionTimelineListener`
  (lien avec les « powerplays »), `cHavokTrigger`, `cHavokPhantomCallbackShape`, `cHavokBreakOffPartsListener`
  (pièces qui se détachent), `cCompound/SingleBodiesActivationListener`.
- **Intégration Havok** : `cHavokToiResourceManager` (collision continue / temps d'impact),
  `cSSHavokBinaryPackfileReader` (lecture des packfiles `.hkx`), contraintes `HavokExtensions::cConeAndTwist…`,
  `cUniversalJointData`, `cNemesisObjectPool` / `cObjectPool`.

```mermaid
flowchart TD
  G["Jeu : véhicules, powerplays, IA"] --> M
  subgraph M["Couche maison — 31 classes"]
    RW[Rembobinage du temps]
    VH[Véhicules et camions keyframed]
    CO[Collisions, triggers, break-off]
    HX[HavokExtensions, pools, packfiles]
  end
  M --> HKP["Havok hkp* — 241 classes<br/>monde, corps rigides, broadphase, solveur"]
  HKP --> HKB["Havok hk* — 47 classes<br/>base, mémoire, réflexion hkClass"]
  W57[".hkx / w57 — 91 packfiles"] -.->|"auto-descriptifs via hkClass"| HKB
```

## Stratégie (proposition, à valider)
1. **D'abord la couche maison** : elle est petite (31 classes), c'est elle qui encode le modèle de conduite et le
   rewind ; c'est du code à comprendre et réécrire en entier.
2. **Havok : ne reconstruire que ce que le jeu appelle.** Partir des appels de la couche maison vers `hkp*`
   (corps rigides, monde, broadphase, agents de collision, solveur de contraintes, simulation continue).
   Éviter le « tout Havok » : 241 classes `hkp`, probablement plusieurs milliers de fonctions.
3. **Les packfiles `.hkx`** (193 fichiers dont 91 dans `resident` ; magie `57 E0 E0 57 10 C0 C0 10`) embarquent la **réflexion des classes
   (`hkClass`)** : les structures sérialisées sont auto-descriptives → lecteur Rust faisable sans lire le code.
4. **Validation par traces** : le comportement exact dépend du solveur et de l'ordre des opérations ; pour savoir
   si la réimplémentation est fidèle, il faut des traces de référence de l'original (positions/vitesses par pas),
   donc un harnais d'enregistrement sur le jeu d'origine.

## Point de vigilance : licence
Havok est un middleware propriétaire. Analyser son comportement pour son propre usage est une chose ; **republier un
code qui en est la transcription ligne à ligne** en est une autre (droits de l'éditeur de Havok, indépendants de ceux
du jeu). Je propose : décompiler pour **comprendre et documenter** (spécifications de comportement), écrire
l'implémentation Rust à partir de cette compréhension, et ne pas publier de transcriptions. Même logique que pour les
données du jeu (jamais embarquées). Décision finale à l'utilisateur.

## Décision de l'utilisateur (licence)
« Je ne vais pas publier le projet, c'est pour une utilisation personnelle. » → la réserve ci-dessus est levée pour
la transcription du comportement de Havok : on peut s'appuyer directement sur le code décompilé. Le projet (et ses
données) reste local ; si cela devait changer, cette décision serait à revoir.

## Mise à jour (agent A, T4) : les packfiles sont lisibles
Un lecteur Rust (`hkx/`, `docs/16`) parse et décode les **193** packfiles sans erreur (102 058 objets, 117 classes
distinctes, `hkpRigidBody` en tête avec 7 389 occurrences). Les classes `hkClass` sont embarquées dans les fichiers :
la réflexion suffit à décoder les objets. La majorité des corps dynamiques a une masse de 1 kg, valeur d'export par
défaut probable (à confirmer).

## Mise à jour (T2) : le kit véhicule de Havok est lié, et ses données sont présentes
Le moteur lie **13 classes du kit véhicule** (`hkpVehicleData`, `…DefaultSuspension`, `…DefaultTransmission`, `…DefaultEngine`,
`…DefaultBrake`, `…DefaultSteering`, `…DefaultAerodynamics`, `…DefaultVelocityDamper`, `…RaycastWheelCollide`,
`…AnalogDriverInput`, `…Instance`, …), et un fichier de réglages communs (`/Vehicles/Handling/Default`) reprend les noms de leurs
membres (6 sur 7 testés identiques à la casse près). **[inf]** La conduite de base serait donc celle du kit véhicule de Havok,
avec la couche du jeu par-dessus (`docs/19`). C'est important pour la fidélité : il faudra reproduire le comportement des
composants de ce kit (suspension à raycast, transmission, freins), pas seulement le solveur de contacts. À confirmer par
l'atteignabilité des fonctions de ces classes (T12, T5).
