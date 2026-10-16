# 19 — Les collisions du châssis : table de types, réglages des véhicules (T2, en cours)

Étude de `VehiclePhysics::cChassisCollisionCallbackInstance` : le code qui, à chaque contact entre le châssis d'un
véhicule et un autre objet, décide **s'il compte, comment il rebondit et quel événement il produit**. C'est le cœur du
« feeling » des chocs. Marques : **[obs]** observé dans le code décompilé, **[inf]** inféré, **[?]** inconnu.

## 1. L'interface de rappel

**[obs]** `Physics::cCollisionCallbackInstance` (vtable `0xc6723c`) définit cinq opérations virtuelles dont quatre
vides par défaut (`0x8881c0`). Le châssis (vtable `0xc362e8`) en redéfinit quatre :

| Slot | Adresse | Taille | Rôle observé |
|---|---|---|---|
| 1 | `0x8c6e10` | 1 857 o | **régler la réponse** du contact : frottement, restitution, mise à l'échelle des masses |
| 2 | `0x8c7570` | 3 121 o | **enregistrer l'événement de collision** et corriger la normale |
| 3 | `0x8881c0` | — | inchangé (vide) |
| 4 | `0x8c6760` | 103 o | réaction par type (petite table d'appels) |
| 5 | `0x8c67f0` | 1 553 o | **filtre** : accepte ou rejette le contact |

**[inf]** Ces cinq rôles ressemblent aux rappels de contact de Havok (point de contact ajouté, traité, retiré) ; la
correspondance exacte avec les noms de l'API Havok n'est pas établie.

## 2. La table de types : 32 × 32, remplie au démarrage

**[obs]** Tous les traitements commencent par la même opération : lire un **type de collision** dans une table
`DAT_00d830c0` de 32 × 32 mots, à l'indice `couche A × 32 + couche B`, où les deux couches viennent de deux champs du
contact. **La table n'est pas dans le fichier** : elle est dans la zone mémoire initialisée à zéro **après** la fin de
`.data` stockée sur disque (la lire dans l'exe donne du contenu d'une autre section, voir erreur n° 38). Elle est
remplie à l'exécution par `0x7d9b20` (voisine des méthodes de `cCollisionFilter`), qui :

1. met les 1 024 mots à zéro ;
2. inscrit 34 valeurs à des adresses fixes ;
3. **rend la table symétrique** (chaque cellule non nulle est recopiée dans la cellule transposée).

Comme la fonction est entièrement déterministe, j'ai pu la rejouer sans lancer le jeu : résultat dans
`analysis/collision-type-matrix.tsv` (symétrie vérifiée, 30 paires distinctes, 17 types).

```mermaid
flowchart LR
    H["Contact Havok<br/>entre deux corps"] --> CB["cChassisCollisionCallbackInstance"]
    CB --> L["Lire les deux couches<br/>champs 0x26 et 0x27 du contact [obs]"]
    L --> T["Table 32 x 32<br/>remplie par 0x7d9b20 [obs]"]
    T --> TY{"type de collision"}
    TY --> F["Filtre 0x8c67f0<br/>accepter ou rejeter [obs]"]
    TY --> R["Réponse 0x8c6e10<br/>frottement, restitution, masses [obs sur la forme, inf sur le sens]"]
    TY --> E["Événement 0x8c7570<br/>compteurs, normale, enregistrement [obs]"]
```

### Les 17 types et les paires de couches qui les produisent **[obs]**

| Type | Paires de couches (A, B) |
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
| 11 à 18 | une paire chacun : 11=(2,9) 12=(2,19) 13=(2,2) 14=(2,24) 15=(9,24) 16=(19,24) 17=(24,24) 18=(9,16) |

Quinze couches sont utilisées (2, 3, 4, 5, 6, 7, 9, 16, 17, 19, 24, 26, 27, 28, 31) ; les autres cellules valent 0 (« pas de
traitement particulier »).

**[inf] Lecture de la structure** : les couches **3, 6 et 26** se comportent de la même façon vis-à-vis des mêmes
couches (9 → type 2, 19 → type 5, 24 → type 10, 31 → type 9) : ce sont probablement trois familles de châssis (par
exemple joueur humain, IA, état particulier). Les couches **4 et 6** se rencontrent entre elles en **type 1**, ce qui
ressemble à des contacts véhicule contre véhicule. La couche 9 donne le type 2 contre plusieurs châssis : un décor
« standard ». Les noms réels des couches **[?]** viennent du filtre de collision et des données de niveau.

## 3. Ce que fait chaque type (extraits du code décompilé)

**Événement (`0x8c7570`) [obs]** : alloue un enregistrement d'événement, y copie positions, normales et les deux corps,
**remet les deux corps dans le bon ordre** (le châssis est toujours « A », la normale est inversée au besoin), puis
branche sur le type :

| Type | Traitement observé | Sous-type d'événement écrit |
|---|---|---|
| 1 | contact avec un autre véhicule : compteurs de chocs incrémentés sur les deux, drapeau « touché » posé, calcul de la normale dans le repère du châssis ; cas particulier si les deux sont à l'état `0x1d` | — |
| 2, 5, 10 | contact avec le décor : compteurs, puis **aplatissement de la normale** (retrait de sa composante le long d'un axe du châssis si elle est petite, seuil lu dans la configuration du véhicule en `+0x11c0`) | — |
| 3 | objet d'un genre précis (octets 1, 0x0f, 0x10) : recopie de données vers l'objet, même aplatissement (seuil `+0x11bc`) | 2 |
| 4 | objet de genre `0x11` : drapeau posé | `0x10` |
| 6 | simple | `0x11` |
| 9 | objet de genre `0x12` : compteur dédié (`+0x28`) | `0x1f` |

**Réponse (`0x8c6e10`)** règle deux valeurs du contact selon le type : **un flottant** passé à `0x665a10` et **un octet** égal à une valeur
multipliée par 128, lues dans la configuration du véhicule. **[inf]** D'après le registre de la configuration (§4, `Friction` à
`+0x58` et `Restitution` à `+0x5c` du sous-bloc `CarCarCollisions`, soit `0x1178` et `0x117c`), pour un contact véhicule contre
véhicule **le flottant est le frottement et l'octet ×128 est la restitution** : j'avais écrit l'inverse (erreur n° 63). Pour les contacts
véhicule contre véhicule elle applique aussi des **facteurs de masse** choisis selon les catégories des deux véhicules (§4, A.2).

**Filtre (`0x8c67f0`) [obs]** : rejette le contact (met un drapeau à 1) dans plusieurs cas, dont : un drapeau global de
débogage ; un véhicule dont un compteur de protection (`+0x189c`) est positif ; certains contacts de type 1 selon des
seuils (0,3 et 0,75) ; des contacts de type 2 selon la vitesse (`+0x17fc`) et des constantes de réglage.

## 4. Les réglages sont des données : deux arborescences de réglages de véhicule

*Correction (voir erreur n° 61)* : la première version de cette section attribuait au fichier `Handling` les noms enregistrés par le
code. Il existe en fait **deux arborescences distinctes**, mesurées par `check_vehicle_configs.py` :

| | A. `/Vehicles/Config/<nom>` | B. `/Vehicles/Handling/Default` |
|---|---|---|
| Fichiers | **71** (un par configuration de véhicule) ; `Default` = `974adf53` (hash de `vehicles/handling/configs/default.params`) | un fichier de réglages communs (`90cdaf0b`, nom d'origine non résolu) |
| Nature | réglages **propres au jeu** | **données du kit véhicule de Havok** plus des modificateurs (`Mods/…`) |
| Liaison au code | **par nom** : les noms enregistrés par `0x8df100` existent dans les fichiers (25 dans `Default`, tous dans l'ensemble ; décompte exact en A.3) | **absente par nom** : 281 des 312 noms ordinaux (`NNN;Nom`) ne sont pas dans l'exe |
| Chargeur | `0x8da2e0` (18 fonctions d'enregistrement, une par groupe) appelé par `0x8c3120` et `0x8c3590`, qui construisent `Vehicles/Handling/Configs/<nom>.params` (et un compagnon `.rdata` absent des archives) | non tracé **[?]** |

```mermaid
flowchart TB
    subgraph A["A. /Vehicles/Config/nom : 71 fichiers [obs]"]
        A1["Chassis, CarCarCollisions, GreasedWall,<br/>LimitAngVelInCollisions, Collision, Drift,<br/>Engine, Suspension, WeightTransfer…<br/>24 groupes dans Default"]
    end
    subgraph B["B. /Vehicles/Handling/Default : réglages communs [obs]"]
        B1["Standard : Aerodynamics, Braking, Engine,<br/>Steering, Suspension, Transmission,<br/>VelocityDamping, Wheels, RigidBody"]
        B2["Mods : Collisions, AreaOfEffect,<br/>CrashStates…"]
    end
    LOAD["0x8da2e0 : 18 enregistreurs de groupes<br/>appelé par 0x8c3120 / 0x8c3590 [obs]"] -->|"liaison par nom"| A
    HK["Kit véhicule Havok lié<br/>13 classes hkpVehicle* [obs]"] -.->|"mêmes noms de membres [obs]"| B1
    B2 -.->|"lecture non tracée [?]"| GAME["Code du jeu"]
```

### A. La configuration propre au jeu **[obs]**
Dans `Default` : `Chassis` (masse 1 200, centre de gravité, inertie…), `Chassis/CarCarCollisions` (**restitution 0,2, frottement
0,025**), `Chassis/GreasedWall` (`MaxSpeed` 2,5, `MinSteer` 0,5, `MinThrottle` 0,5, `TorqueMagnitude` 0,3),
`Chassis/LimitAngVelInCollisions` (tangage et roulis 0,05, lacet 20 ; en état de crash 15 ; `CarCarYawVelocityLimit` 0,2),
puis `Collision` et `Collision/CrashCriterion`, `Drift` (couple supplémentaire, vitesses de glissement), `Engine/TractionControl`,
`VelocityAssist`, `WeightTransfer`. Les huit facteurs « Inverse mass scale if … » et les deux « Make … lighter on collisions »
sont dans **d'autres** de ces 71 fichiers que `Default` (ils y manquent).

### A.1 Le plan du sous-bloc `Chassis` (registre `0x8df100`) **[obs]**
La fonction `0x8df100` enregistre **31** réglages scalaires (`Mass` à `+0x0`, 1 à 4 000, plus 30 autres) et un vecteur, le centre de gravité `COM`, à `+0x10` (la première version de cette section en comptait 30 : `Mass` manquait, erreur n° 71) avec leur **décalage dans le sous-bloc** et leur **plage** ; la table complète est
`analysis/vehicle-chassis-registry.tsv`. Les groupes : `Chassis` (amortissements `+0x30`/`+0x34`, inertie `+0x20…+0x2c`,
`YVelocityDamping` `+0xd8`, `BodyHeightOffset` `+0xa4`), `LimitAngVelInCollisions` (`+0xac…+0xc4`), `GreasedWall` (`+0xc8…+0xd4`) et
`CarCarCollisions` (`+0x58…+0x80`). **Mesure** (`check_vehicle_registry.py`) : sur **2 053** occurrences situées dans le groupe
enregistré, la plage `(min, max)` écrite dans les fichiers de données est **identique** à celle enregistrée par le code, et toutes les
valeurs sont dans la plage. Les fichiers de réglages sont donc produits à partir du schéma du code. 980 autres occurrences de ces
noms sont des **collisions** avec d'autres groupes (`Friction` des roues…), exclues.

### A.2 Les facteurs de masse entre catégories de véhicules **[obs sur le plan et les valeurs, inf sur la lecture]**
Six « Inverse mass scale » (`+0x60…+0x74`) et trois « lighter » (`+0x78`, `+0x7c`, `+0x80`) occupent neuf emplacements consécutifs. Avec
une base de `0x1120` pour le sous-bloc, ils tombent sur `0x1180…0x11a0` : **exactement les emplacements lus par la réponse de contact**
(`0x8c6e10`). La lecture du code de sélection recoupe trois fois les noms : les catégories du véhicule valent
**0 = standard, 1 = drone, 2 = boss de démolition**, et l'état `5` (champ `+0x186c`) = drone « crashé ».

| Facteur (« inverse mass scale if … ») | Emplacement | Plage (code) | Valeurs dans les 71 fichiers |
|---|---|---|---|
| boss vs drone | `0x1180` | 0 à 1 | 0,1 (66 fichiers) |
| standard vs drone | `0x1184` | 0 à 1 | 0,1 ou 0,3 (66) |
| standard vs crashed drone | `0x1188` | 0 à 1 | 0,1 (57) |
| drone vs boss | `0x118c` | 1 à 100 | 10 (66) |
| drone vs standard | `0x1190` | 1 à 100 | 3 (66) |
| crashed drone vs standard | `0x1194` | 1 à 100 | 10 (57) |
| shunted cars lighter | `0x1198` | 1 à 100 | 4 ou 20 (66) |
| this car lighter if AI | `0x119c` | 1 à 100 | 1 (54) |
| remote cars lighter | `0x11a0` | 1 à 20 | 1,5 (66) |

**[inf]** Un « inverse mass scale » multiplie la masse inverse du véhicule dans le contact : sous 1 il devient **plus lourd**, au-dessus de 1
**plus léger**. La règle d'origine est donc asymétrique : au contact d'un drone, le véhicule standard compte 3 à 10 fois plus de masse
(×0,1 ou ×0,3) et le drone 3 fois moins (×3) ; face à un boss, le boss est 10 fois plus lourd (×0,1) et le drone 10 fois plus léger (×10) ;
un drone crashé est 10 fois plus léger. C'est le réglage « arcade » des chocs, et il est **entièrement dans les données**.

### A.3 Les 17 autres enregistreurs : où ils écrivent dans l'objet véhicule **[obs]**
`0x8da2e0` appelle 18 fois 17 fonctions (le sous-bloc `Chassis` d'A.1 en est une) : chacune reçoit l'adresse de **son sous-bloc** dans l'objet
véhicule (`this + base`) et déclare ses réglages `(groupe, nom, décalage, plage)`. Le tableau complet, produit par `tools/vehicle/registry_extract.py`
en lisant le code de l'exe, est `analysis/vehicle-registry-all.tsv` (227 lignes) ; `check_vehicle_registrars.py` le recalcule et le compare.

| Enregistreur | Base | Taille | Groupes (dans `/Vehicles/Config/<nom>/`) | Flottants | Courbes | Autres |
|---|---|---|---|---|---|---|
| `0x8e6830` | `+0xac` | 0x20 | WeightTransfer, …/LongSensitivity, …/LatSensitivity | 8 | 0 | |
| `0x8e5130` | `+0xcc` | 0x3c0 | Drift : Side Speed, Speed Maintain, Extra Torque, Extra Counter Torque, GameLogicDrifingState, SlipSpeedsToApplyEffects | 6 | 13 | |
| `0x8e3bc0` | `+0x48c` | 0x34c | Engine, …/TractionControl, …/HammerOn, …/GasTurningTorque | 15 | 7 | |
| `0x8e3340` | `+0x7d8` | 0x138 | Brake | 2 | 2 | |
| `0x8e29b0` | `+0x910` (arg 0) et `+0xae0` (arg 1) | 0x1d0 chacun | **Rear Wheels** (arg 0), **Front Wheels** (arg 1) | 4 | 5 | |
| `0x8e1ed0` | `+0xcb0` | 0x1f0 | Suspension, …/FrontAxle, …/RearAxle | 19 | 4 | 2 vecteurs |
| `0x8e0130` | `+0xea0` | 0x280 | Steering (+ OverSteer, SteeringDrag), NudgeInBehaviour (+ 5 sous-groupes) | 31 | 7 | 1 booléen |
| `0x8df100` | `+0x1120` | 0xe0 | Chassis (+ LimitAngVelInCollisions, GreasedWall, CarCarCollisions) | 31 | 0 | vecteur COM |
| `0x8ded40` | `+0x1200` | 0x10 | VelocityAssist | 4 | 0 | |
| `0x8de980` | `+0x1210` | 0x90 | AeroDynamics | 0 | 2 | |
| `0x8dde80` | `+0x12a0` | 0xd8 | Collision (+ CrashCriterion, Object Collisions, CollisionsWithNemesis) | 18 | 2 | |
| `0x8dda10` | `+0x1378` | 0x4c | Draft | 1 | 1 | |
| `0x8dd790` | `+0x13c4` | 0x10 | AreaOfEffect | 4 | 0 | |
| `0x8dd3a0` | `+0x13d4` | 0x68 | HandlingModifiers (SurfaceMaterials ×12, Acceleration Boxes, SlowDown Boxes) | 4 | 0 | |
| `0x8dd220` | `+0x143c` | 0xc | HighSpeedEffects | 3 | 0 | |
| `0x8dd000` | `+0x1448` | 0x48 | LowSpeed | 0 | 1 | |
| `0x8dc800` | `+0x1490` | ≥ 0x50 | BodyRoll/Pitch, BodyRoll/Roll | 20 | 0 | |

La taille est l'écart avec la base suivante. **Mesures** (`check_vehicle_registrars.py`) :
- les 18 appels et leurs bases sont lus dans le code de `0x8da2e0` ; l'argument d'`0x8e29b0` (0 = `Rear Wheels`, non nul = `Front Wheels`) est lu dans la fonction ;
- **aucun champ ne chevauche un autre** dans un sous-bloc (flottant 4 octets, booléen 1, vecteur 12, courbe **72 octets**) ;
- **14 sous-blocs sur 17 se terminent exactement où le suivant commence** (arrondi à 4) : le plan couvre l'objet sans trou. Les trois autres laissent
  un vide de `0x54` octets (Suspension), 4 (Steering) et 4 (Chassis) : champs non enregistrés **[?]**.

```mermaid
flowchart LR
    W["+0xac WeightTransfer 0x20"] --> D["+0xcc Drift 0x3c0"] --> E["+0x48c Engine 0x34c"] --> B["+0x7d8 Brake 0x138"]
    B --> RW["+0x910 Rear Wheels 0x1d0"] --> FW["+0xae0 Front Wheels 0x1d0"] --> S["+0xcb0 Suspension 0x1f0<br/>vide 0x54"]
    S --> ST["+0xea0 Steering + Nudge 0x280"] --> C["+0x1120 Chassis 0xe0"] --> V["+0x1200 VelocityAssist"] --> A["+0x1210 AeroDynamics"]
    A --> CO["+0x12a0 Collision"] --> DR["+0x1378 Draft"] --> AE["+0x13c4 AreaOfEffect"] --> H["+0x13d4 HandlingModifiers"]
    H --> HS["+0x143c HighSpeed"] --> L["+0x1448 LowSpeed"] --> BR["+0x1490 BodyRoll"]
```

### A.4 Les types de réglages **[obs]**
Quatre formes, repérées par la fonction appelée :
- **flottant** (`0x487ae0`) : crée un objet de 16 octets (table de méthodes `0xbb2468`, pointeur vers le champ, `min`, `max`) et l'inscrit dans le registre des
  variables de réglage. **Le code n'a pas de valeur par défaut** : l'appel ne reçoit que `(pointeur, min, max)` ; la colonne `Default` des tableaux
  ci-dessous est la valeur du fichier `Default` (`974adf53`), qui ne couvre qu'une partie des groupes (cases vides), et la médiane est celle des 71 fichiers.
  Les booléens (`0x487b40`) n'ont ni plage ni défaut (un seul : `OnlyAlignWheelsOnceCountersteered`, `+0x278`).
- **vecteur 3D** (`0x82a080`, 12 octets, plage commune) : `COM` du châssis (`+0x10`, −2 à 2) et `HardPoint` de chaque essieu (−5 à 5) ; les fichiers ont
  les lignes `COM.x`, `COM.y`, `COM.z` (trois ordinaux).
- **courbe** (`0x488620`, enregistrement de **72 octets** : décalages des courbes d'un même groupe espacés de `0x48`) : l'enregistrement initial porte **trois paires
  (min, max)** et un septième mot ; les fichiers ont **trois lignes** par courbe : `Nom` (tableau, plage = 1re paire), `Nom_<axe x>Max` (2e paire) et
  `Nom_<axe y>Scale` (3e paire). Exemple (`Draft`) : `SpeedToDraftAccelerationCurve` (0 à 1), `…_Speed MPHMax` (0 à 180), `…_acceleration MPHScale` (0 à 100).
  Sur 3 302 occurrences, 3 084 ont les trois plages **identiques** à l'enregistrement. Le **septième mot** vaut 2 (35 courbes) ou 10 (Engine, Brake, Suspension) :
  sens inconnu **[?]**. Le nombre de points des tableaux varie selon les fichiers (2, 5, 7, 10, 11, 20) : ce n'est pas ce mot.
- **groupe modèle** (`0x8dd3a0`) : une boucle de **12** matériaux (nom fourni par `0x7d7050`), chacun avec `Friction` (0 à 1, `+8×i`) et `Drag` (0 à 50, `+8×i+4`) ;
  les 12 groupes `handling cobbles … handling wood` des fichiers ont tous ces deux réglages avec ces plages. Les noms ne sont pas dans l'exe comme texte fixe **[?]**.

Deux pièges de lecture confirmés : (1) **trois noms sont enregistrés deux fois dans leur groupe**, à deux décalages (`Steering/OverSteer/SkidAngleToReduceSteering` `+0x210`
et `+0x214` ; `BodyRoll/{Pitch,Roll}/MaxVelocity` ordinaux 004 et 009) : l'appariement par `(groupe, nom)` y est ambigu, il faut l'ordre d'enregistrement ou l'ordinal ;
(2) les noms de certains groupes portent leur ordinal dans le texte de l'exe (`003;EngineBrakingVsSpeed`, avec des trous : `HammerOn` saute `001`), ceux du
sous-bloc `Chassis` non (le fichier ajoute alors l'ordinal d'enregistrement, `Mass` = 000).

### A.5 Code et données : ce qui concorde, ce qui diverge **[obs sur les mesures, inf sur les causes]**
Mesuré sur les 71 fichiers (`check_vehicle_registrars.py`) :
- **tous** les flottants et courbes enregistrés existent dans les fichiers par `(groupe, nom)` (le groupe modèle des matériaux mis à part, vérifié à part) ;
- l'ordre des lignes d'un groupe suit **l'ordre d'enregistrement** (22 007 lignes, 0 hors ordre) ;
- la plage écrite dans le fichier est **identique** à celle du code dans 11 139 occurrences de flottants ; elle **diffère** dans 360 occurrences, toutes dans
  10 réglages : `AreaOfEffect/SideAcceleration` (15 au lieu de 10, 2 fichiers), `BodyRoll/{Pitch,Roll}/{SpringStrength,DriftSpringStrength}` (500 au lieu de 100, jusqu'à 13 fichiers),
  `Front|Rear Wheels/{Lat,Long}AdhesiveLimit` (1 au lieu de 2, 70 fichiers sur 71), `WeightTransfer/LongSensitivity/LongAccelSensitivity` (5 au lieu de 20, 26 fichiers) ;
  et pour 7 courbes (218 occurrences) : `Brake/BrakingVsSpeed` (échelle 50 au lieu de 400, 70 fichiers), `SpeedToMaxSteeringDragCurve` (échelle 1 au lieu de 50, 66 fichiers),
  `DriftAngleToDownforceScale` des deux essieux, `TimeSteeringToSensitivity`, `RearSlipToApplySkidAccelCurve`, `SpeedToExtraBrakeTurningTorque`.
  **[inf]** Ces fichiers ont été écrits par une version plus ancienne du schéma : la plage est la **métadonnée de l'enregistrement**, pas une contrainte ; parmi
  les occurrences à plage divergente, 7 valeurs sont hors de la plage du fichier, dont 5 dans celle du code (`BrakingVsSpeed` : valeur 150 pour une plage de fichier 0 à 50, code 0 à 400).
  Il y a aussi des groupes entiers absents des anciens fichiers (`AreaOfEffect` n'a qu'une ligne `Vulnerability` dans 11 fichiers contre 4 réglages dans le code ;
  `CarCarCollisions` et `CrashCriterion` : 57 fichiers contre 9 avec la numérotation courante) **[?]** non mesuré par un check.
- **136 valeurs des données sont hors de la plage enregistrée** (6 réglages : `VelocityAssist/MaxSideSpeedAtFullScale` vaut 50 dans les 71 fichiers pour une plage 0 à 20,
  `MaxSideSpeedAtZeroScale`, `AreaOfEffect/DriftYaw`, `HighSpeedEffects/mHighSpeedMPH`, `MaxLongSensitivity`, `RearLatSlipToApplyAdhesiveLimitScale`).
- Le **setter du flottant** (méthode 6 de `0xbb2468`, `0x487540`) copie la valeur **sans la comparer** à `min`/`max` ; les bornes ne servent qu'à l'écriture du fichier
  (méthode 1 `0x4874f0`, qui transmet valeur, `min` et `max` à un objet reçu en argument). **[inf]** La plage est une borne d'éditeur/de fichier, pas un clamp du moteur. Le chemin de lecture du sérialiseur
  n'est pas tracé **[?]** : pour la fidélité, ne pas écrêter tant que ce n'est pas établi.

### A.6 Tableaux des réglages (décalage dans le sous-bloc)
Un décalage est relatif à la base du sous-bloc (A.3). Courbe : *y* = plage des valeurs, puis axe *x* (plage max) et axe *y* (échelle). `Default` : valeur du fichier
`Default` quand le groupe y figure ; Médiane : sur les 71 fichiers (valeurs avec ordre de grandeur, pas valeurs d'origine du code). Généré par `tools/vehicle/registry_md.py`.

#### `0x8e6830` @ `+0xac` : WeightTransfer (0x20 octets)

| Groupe | Réglage | Déc. | Type | Min / max | `Default` | Médiane |
|---|---|---|---|---|---|---|
| WeightTransfer/LongSensitivity | MinLongSensitivity | 0x8 | flottant | 0 .. 5 |  | 1 |
| WeightTransfer/LongSensitivity | MaxLongSensitivity | 0xc | flottant | 0 .. 5 |  | 5 |
| WeightTransfer/LongSensitivity | LongDecelSensitivityFromSteering | 0x10 | flottant | 0 .. 200 |  | 30 |
| WeightTransfer/LongSensitivity | LongDecelSensitivityFromNoSteering | 0x14 | flottant | -200 .. 0 |  | -5 |
| WeightTransfer/LongSensitivity | LongAccelSensitivity | 0x18 | flottant | 0 .. 20 |  | 5 |
| WeightTransfer/LatSensitivity | LatSensitivity | 0x1c | flottant | 0 .. 5 |  | 1 |
| WeightTransfer | WeightTransferYOffset | 0x0 | flottant | 0 .. 2 | 0.15 | 0.15 |
| WeightTransfer | WeightTransferZOffset | 0x4 | flottant | 0 .. 2 | 0.0 | 0 |

#### `0x8e5130` @ `+0xcc` : Drift (0x3c0 octets)

| Groupe | Réglage | Déc. | Type | Min / max | `Default` | Médiane |
|---|---|---|---|---|---|---|
| Drift/Side Speed | SkidAngleToLatAdhesiveLimitScaleCurve | 0x0 | courbe 10 pts | y 0..1 ; Angle 0..90 ; AdhesiveLimit 0..1 |  |  |
| Drift/Side Speed | SkidAngleToSideDampeningForce | 0x48 | courbe 10 pts | y 0..1 ; Angle 0..90 ; Acceleration 0..60 |  |  |
| Drift/Side Speed | SkidAngleToSideDampeningWithoutGasCurve | 0x90 | courbe 10 pts | y 0..1 ; Angle 0..90 ; Acceleration 0..60 |  |  |
| Drift/Side Speed | SkidAngleToSideDampeningWithSteeringIn | 0xd8 | courbe 10 pts | y 0..1 ; Angle 0..90 ; Acceleration 0..60 |  |  |
| Drift/Side Speed | AtSpeedToMaxSideSpeed | 0x120 | courbe 10 pts | y 0..1 ; AtSpeed 0..180 ; MaxSideSpeed 0..180 |  |  |
| Drift/Speed Maintain | SpeedToMaxMaintainAccel | 0x168 | courbe 10 pts | y 0..1 ; Speed (MPH) 0..180 ; Accel (MPH) 0..180 |  |  |
| Drift/Speed Maintain | SpeedToExtraDriftAccel | 0x1b0 | courbe 10 pts | y 0..1 ; Speed (MPH) 0..180 ; Accel (MPH) 0..180 |  |  |
| Drift/Extra Torque | SkidAngleToGasTorqueCurve | 0x1f8 | courbe 10 pts | y 0..1 ; Angle 0..90 ; Acceleration 0..100 |  |  |
| Drift/Extra Torque | SkidAngleToNoGasTorqueCurve | 0x240 | courbe 10 pts | y -1..1 ; Angle 0..90 ; Acceleration 0..100 |  |  |
| Drift/Extra Torque | SkidAngleToSteeringTorqueCurve | 0x288 | courbe 10 pts | y 0..1 ; Angle 0..90 ; Acceleration 0..100 |  |  |
| Drift/Extra Torque | SkidAngleToSteeringAndBrakeTorqueCurve | 0x2d0 | courbe 10 pts | y 0..1 ; Angle 0..90 ; Acceleration 0..100 |  |  |
| Drift/Extra Counter Torque | SkidAngleToCounterSteeringTorqueCurve | 0x318 | courbe 10 pts | y 0..1 ; Angle 0..90 ; Acceleration 0..100 |  |  |
| Drift/Extra Counter Torque | SkidAngleToCounterSteeringAndBrakeTorqueCurve | 0x360 | courbe 10 pts | y 0..1 ; Angle 0..90 ; Acceleration 0..100 |  |  |
| Drift/SlipSpeedsToApplyEffects | RearLatSlipToApplyAdhesiveLimitScale | 0x3a8 | flottant | 0 .. 10 | 5.0 | 3.75 |
| Drift/SlipSpeedsToApplyEffects | RearLatSlipToApplyExtraAcceleration | 0x3b0 | flottant | 0 .. 10 | 5.0 | 3.75 |
| Drift/SlipSpeedsToApplyEffects | RearLatSlipToApplyExtraTorque | 0x3ac | flottant | 0 .. 10 | 5.0 | 3 |
| Drift/SlipSpeedsToApplyEffects | RearLatSlipToApplyDampening | 0x3b4 | flottant | 0 .. 10 | 5.0 | 3 |
| Drift/GameLogicDrifingState | MinSpeed | 0x3b8 | flottant | 0 .. 150 | 50.0 | 50 |
| Drift/GameLogicDrifingState | RearLatSlipThreshold | 0x3bc | flottant | 0 .. 20 | 5.0 | 5 |

#### `0x8e3bc0` @ `+0x48c` : Engine (0x34c octets)

| Groupe | Réglage | Déc. | Type | Min / max | `Default` | Médiane |
|---|---|---|---|---|---|---|
| Engine | AccelerationVsSpeed | 0x50 | courbe 10 pts | y 0..1 ; Speed(mph) 0..140 ; Acceleration(mph per sec) 0..40 |  |  |
| Engine | SkidAccelerationVsSpeed | 0xc0 | courbe 10 pts | y 0..1 ; Speed(mph) 0..140 ; Acceleration(mph per sec) 0..40 |  |  |
| Engine | RearSlipToApplySkidAccelCurve | 0x130 | courbe 10 pts | y 0..1 ; Slip 0..1 ; Ratio 0..40 |  |  |
| Engine | EngineBrakingVsSpeed | 0x1a0 | courbe 10 pts | y 0..1 ; Speed(mph) 0..140 ; EngineBraking(mph per sec) 0..40 |  |  |
| Engine | ReversingVsSpeed | 0x210 | courbe 10 pts | y 0..1 ; Speed(mph) 0..50 ; Reversing(mph per sec) 0..40 |  |  |
| Engine | RearWheelPower | 0x280 | flottant | 0 .. 1 |  | 1 |
| Engine | FrontWheelPower | 0x284 | flottant | 0 .. 1 |  | 0 |
| Engine/TractionControl | StandardDrivingWheelSpinTractionControlCurve | 0x288 | courbe 10 pts | y 0..1 ; WheelSpin 0..20 ; TractionControl 0..1 |  |  |
| Engine/TractionControl | StabaliseWheelSpinTractionControlCurve | 0x2d0 | courbe 10 pts | y 0..1 ; WheelSpin 0..20 ; TractionControl 0..1 |  |  |
| Engine/TractionControl | TimeToStabaliseDriftExit | 0x318 | flottant | 0 .. 5 | 2.0 | 2 |
| Engine/TractionControl | TimeToStabaliseJumpLanding | 0x31c | flottant | 0 .. 5 | 2.0 | 2 |
| Engine/TractionControl | TimeToStabaliseCollision | 0x320 | flottant | 0 .. 5 | 2.0 | 2 |
| Engine/HammerOn | HammerOnEngineTorque | 0x324 | flottant | 0 .. 1 |  | 0.0199999 |
| Engine/HammerOn | HammerOnYawTorque | 0x328 | flottant | 0 .. 100000 |  | 20000 |
| Engine/HammerOn | ExtraHammerOnSteeringGrip | 0x32c | flottant | 0 .. 400 |  | 100 |
| Engine/HammerOn | ThresholdForLettingOff | 0x330 | flottant | 0 .. 1 |  | 0.05 |
| Engine/HammerOn | TimeToHammerOn | 0x334 | flottant | 0 .. 1 |  | 0.0199999 |
| Engine/GasTurningTorque | Increment | 0x338 | flottant | 0 .. 30 |  | 10 |
| Engine/GasTurningTorque | Decrement | 0x33c | flottant | 0 .. 30 |  | 0.5 |
| Engine/GasTurningTorque | Torque | 0x340 | flottant | 0 .. 40000 |  | 0 |
| Engine/GasTurningTorque | GasThreshold | 0x344 | flottant | 0 .. 1 |  | 0.4 |
| Engine/GasTurningTorque | MaxYaw | 0x348 | flottant | 0 .. 2 |  | 1 |

#### `0x8e3340` @ `+0x7d8` : Brake (0x138 octets)

| Groupe | Réglage | Déc. | Type | Min / max | `Default` | Médiane |
|---|---|---|---|---|---|---|
| Brake | BrakingVsSpeed | 0x50 | courbe 10 pts | y 0..1 ; Speed(mph) 0..140 ; Braking(mph per sec) 0..400 |  |  |
| Brake | FrontAxleBrakePercent | 0x130 | flottant | 0 .. 1 | 0.1 | 0.1 |
| Brake | HandBrakeAccel | 0x134 | flottant | 0 .. 400 | 250.0 | 250 |
| Brake | SpeedToExtraBrakeTurningTorque | 0xc0 | courbe 10 pts | y 0..1 ; Speed(mph) 0..140 ; Torque 0..30000 |  |  |

#### `0x8e29b0` @ `+0x910` : Rear Wheels (`+0x910`, arg 0) et Front Wheels (`+0xae0`, arg 1), schémas identiques (0x1d0 octets)

| Groupe | Réglage | Déc. | Type | Min / max | `Default` | Médiane |
|---|---|---|---|---|---|---|
| Rear Wheels | WheelInertia | 0xe4 | flottant | 0 .. 2000 | 100.0 | 100 |
| Rear Wheels | LongSlipRatioToGripCurve | 0x0 | courbe 10 pts | y 0..1 ; Slip Ratio 0..1 ; Grip 0..100 |  |  |
| Rear Wheels | LatSlipAngleToGripCurve | 0x70 | courbe 10 pts | y 0..1 ; Slip Ratio 0..1 ; Grip 0..100 |  |  |
| Rear Wheels | LongAdhesiveLimit | 0xec | flottant | 0 .. 2 | 0.5 | 0.5 |
| Rear Wheels | LatAdhesiveLimit | 0xe8 | flottant | 0 .. 2 | 0.85 | 0.85 |
| Rear Wheels | ForceApplicationOffset | 0xf4 | flottant | -1 .. 1 | -0.075 | -0.075 |
| Rear Wheels | VerticalLoadToLateralForce | 0xf8 | courbe 10 pts | y 0..10000 ; Load(newtons) 0..10000 ; LateralForce 0..1 |  |  |
| Rear Wheels | SpeedToFrictionDownforceFactorCurve | 0x140 | courbe 10 pts | y 0..1 ; SpeedMPH 0..200 ; DownForceFactor 0..10000 |  |  |
| Rear Wheels | DriftAngleToDownforceScale | 0x188 | courbe 10 pts | y 0..1 ; Angle 0..90 ; Scale 0..1 |  |  |

#### `0x8e1ed0` @ `+0xcb0` : Suspension (0x1f0 octets)

| Groupe | Réglage | Déc. | Type | Min / max | `Default` | Médiane |
|---|---|---|---|---|---|---|
| Suspension/FrontAxle | HardPoint | 0x0 | vecteur 3 | -5 .. 5 |  |  |
| Suspension/FrontAxle | SuspensionSpringLength | 0x20 | flottant | 0 .. 5 | 0.66 | 0.66 |
| Suspension/FrontAxle | WheelRadius | 0x28 | flottant | 0 .. 2 | 0.37 | 0.32 |
| Suspension/FrontAxle | RaycastNormalClippingAngle | 0x170 | flottant | 0 .. 1 | 0.3 | 0.3 |
| Suspension/FrontAxle | MaxSuspensionVelocity | 0x30 | flottant | 0 .. 15 | 10.0 | 10 |
| Suspension/FrontAxle | SuspensionForceVsExtension | 0x50 | courbe 10 pts | y 0..1 ; Extension(metres) 0..1 ; SuspensionForce 0..50 |  |  |
| Suspension/FrontAxle | SuspensionRelaxVsSuspVelocity | 0xe0 | courbe 10 pts | y 0..1 ; Velocity(m per s) 0..15 ; SuspensionRelax 0..20 |  |  |
| Suspension/FrontAxle | MinSuspensionLength | 0x38 | flottant | 0 .. 1 | 0.55 | 0.3 |
| Suspension/FrontAxle | MaxSuspensionLength | 0x40 | flottant | 0 .. 1 |  | 0.5 |
| Suspension/FrontAxle | Ride height adjustment | 0x178 | flottant | -1 .. 1 |  | 0.23 |
| Suspension/FrontAxle | MinGraphicalSuspensionLengths | 0x18c | flottant | -1 .. 1 |  | -1 |
| Suspension/FrontAxle | MaxGraphicalSuspensionLengths | 0x194 | flottant | -1 .. 1 |  | 0.3 |
| Suspension | WheelRayCastDisallowCosAngle | 0x188 | flottant | 0 .. 1 | 0.5 | 0.5 |
| Suspension/RearAxle | HardPoint | 0x10 | vecteur 3 | -5 .. 5 |  |  |
| Suspension/RearAxle | SuspensionSpringLength | 0x24 | flottant | 0 .. 5 | 0.5699999 | 0.57 |
| Suspension/RearAxle | WheelRadius | 0x2c | flottant | 0 .. 2 | 0.37 | 0.325 |
| Suspension/RearAxle | RaycastNormalClippingAngle | 0x174 | flottant | 0 .. 1 | 0.3 | 0.3 |
| Suspension/RearAxle | MaxSuspensionVelocity | 0x34 | flottant | 0 .. 15 | 10.0 | 10 |
| Suspension/RearAxle | SuspensionForceVsExtension | 0x98 | courbe 10 pts | y 0..1 ; Extension(metres) 0..1 ; SuspensionForce 0..50 |  |  |
| Suspension/RearAxle | SuspensionRelaxVsSuspVelocity | 0x128 | courbe 10 pts | y 0..1 ; Velocity(m per s) 0..15 ; SuspensionRelax 0..20 |  |  |
| Suspension/RearAxle | MinSuspensionLength | 0x3c | flottant | 0 .. 1 | 0.4699999 | 0.3 |
| Suspension/RearAxle | MaxSuspensionLength | 0x44 | flottant | 0 .. 1 |  | 0.5 |
| Suspension/RearAxle | Ride height adjustment | 0x17c | flottant | -1 .. 1 |  | 0.2 |
| Suspension/RearAxle | MinGraphicalSuspensionLengths | 0x190 | flottant | -1 .. 1 |  | -1 |
| Suspension/RearAxle | MaxGraphicalSuspensionLengths | 0x198 | flottant | -1 .. 1 |  | 0.3 |

#### `0x8e0130` @ `+0xea0` : NudgeInBehaviour + Steering (0x280 octets)

| Groupe | Réglage | Déc. | Type | Min / max | `Default` | Médiane |
|---|---|---|---|---|---|---|
| NudgeInBehaviour | Total Multiplier (multiplies all the below parameters) | 0x220 | flottant | 0 .. 10 |  | 0 |
| NudgeInBehaviour | Steer away angle | 0x224 | flottant | 0 .. 45 |  | 0 |
| NudgeInBehaviour | Kick away (change speed) | 0x228 | flottant | 0 .. 5 |  | 0.75 |
| NudgeInBehaviour | Spin away (change angular velocity) | 0x22c | flottant | 0 .. 5 |  | 0 |
| NudgeInBehaviour | Repositions away (change position) | 0x230 | flottant | 0 .. 1 |  | 0 |
| NudgeInBehaviour | Rotate away (change orientation, rad) | 0x234 | flottant | 0 .. 0.1 |  | 0 |
| NudgeInBehaviour/TimeDependence | Effect hold time, s | 0x238 | flottant | 0 .. 1 |  | 0 |
| NudgeInBehaviour/TimeDependence | Effect decay time, s (after holding it decays with this time constant) | 0x23c | flottant | 0.01 .. 1 |  | 0.25 |
| NudgeInBehaviour/AzimuthDependence | This car is hit exactly at front | 0x240 | flottant | 0 .. 1 |  | 0 |
| NudgeInBehaviour/AzimuthDependence | ... at 60 deg front | 0x244 | flottant | 0 .. 1 |  | 0 |
| NudgeInBehaviour/AzimuthDependence | ... at 30 deg side-front | 0x248 | flottant | 0 .. 1 |  | 0 |
| NudgeInBehaviour/AzimuthDependence | ... exactly at side | 0x24c | flottant | 0 .. 1 |  | 0 |
| NudgeInBehaviour/AzimuthDependence | ... at 30 deg side-rear | 0x250 | flottant | 0 .. 1 |  | 0 |
| NudgeInBehaviour/AzimuthDependence | ... at 60 deg rear | 0x254 | flottant | 0 .. 1 |  | 0 |
| NudgeInBehaviour/AzimuthDependence | ... exactly at rear | 0x258 | flottant | 0 .. 1 |  | 0 |
| NudgeInBehaviour/PersistentSteeringDependence | Effect when no persistent steering detected | 0x25c | flottant | 0 .. 1 |  | 0 |
| NudgeInBehaviour/PersistentSteeringDependence | Effect when max persistent steering detected (after the max-out time below) | 0x260 | flottant | 0 .. 1 |  | 0 |
| NudgeInBehaviour/PersistentSteeringDependence | Persistence steering max-out time | 0x264 | flottant | 0 .. 10 |  | 0 |
| NudgeInBehaviour/CollisionSpeedDependence | Effect with no collision speed | 0x268 | flottant | 0 .. 1 |  | 0 |
| NudgeInBehaviour/CollisionSpeedDependence | Effect with max collisions speed (below) | 0x26c | flottant | 0 .. 1 |  | 1 |
| NudgeInBehaviour/CollisionSpeedDependence | Relative lateral collision speed for max effect, mps | 0x270 | flottant | 0 .. 10 |  | 3 |
| NudgeInBehaviour/MassDifference | Mass difference effect (0 - mass difference is disregarded, 1 - mass difference effect is physical, more - exaggerated) | 0x274 | flottant | 0 .. 10 |  | 1 |
| Steering | SpeedToAdditionalSteeringAngle(mph to deg) | 0x0 | courbe 10 pts | y 0..1 ; Speed 0..180 ; SteeringAngle 0..50 |  |  |
| Steering | MaxSteeringAngle(deg) | 0x1f8 | flottant | 0 .. 200 | 37.0 | 50 |
| Steering | mMaxDriftBaseSteeringAngle(deg) | 0x1fc | flottant | 0 .. 200 | 37.0 | 25 |
| Steering | MaxSteeringRate(deg per second) | 0x200 | flottant | 0 .. 300 | 45.0 | 60 |
| Steering | MaxCounterSteeringRate(deg per second) | 0x204 | flottant | 0 .. 300 | 60.0 | 60 |
| Steering | TimeSteeringToSensitivity | 0x48 | courbe 10 pts | y 0..1 ; Time 0..1 ; Sensitivity 0..1 |  |  |
| Steering | MaxSteeringGrip | 0x20c | flottant | 0 .. 1000 | 150.0 | 200 |
| Steering/OverSteer | SkidAngleToReduceSteering | 0x210 | flottant | 0 .. 100 |  | 2.89062 |
| Steering/OverSteer | SkidAngleToReduceSteering | 0x214 | flottant | 0 .. 100 |  | 2.89062 |
| Steering/OverSteer | SkidAngleRatioToSteeringInFactor | 0x90 | courbe 10 pts | y 0..1 ; SkidAngleRatio 0..1 ; Factor 0..5 |  |  |
| Steering/OverSteer | SkidAngleRatioToCounterSteeringFactor | 0xd8 | courbe 10 pts | y 0..1 ; SkidAngleRatio 0..1 ; Factor 0..5 |  |  |
| Steering/OverSteer | MinSkidAngleToAlignToVelocity | 0x218 | flottant | 0 .. 100 |  | 5 |
| Steering/OverSteer | MaxSkidAngleToAlignToVelocity | 0x21c | flottant | 0 .. 100 |  | 45 |
| Steering/OverSteer | SkidAngleRatioToMatchVelocityCurve | 0x120 | courbe 10 pts | y 0..1 ; SkidAngleRatio 0..1 ; MatchVelocity 0..1 |  |  |
| Steering/OverSteer | OnlyAlignWheelsOnceCountersteered | 0x278 | booléen |  |  |  |
| Steering/SteeringDrag | SpeedToMaxSteeringDragCurve | 0x168 | courbe 10 pts | y 0..1 ; Speed 0..200 ; Drag 0..50 |  |  |
| Steering/SteeringDrag | TimeSteeringToSteeringDragScaleCurve | 0x1b0 | courbe 10 pts | y 0..1 ; Time 0..5 ; Scale 0..1 |  |  |

#### `0x8df100` @ `+0x1120` : Chassis (0xe0 octets)

| Groupe | Réglage | Déc. | Type | Min / max | `Default` | Médiane |
|---|---|---|---|---|---|---|
| Chassis | Mass | 0x0 | flottant | 1 .. 4000 | 1200.0 | 1600 |
| Chassis | COM | 0x10 | vecteur 3 | -2 .. 2 |  |  |
| Chassis | BodyHeightOffset | 0xa4 | flottant | -2 .. 2 | 0.808 | 0.808 |
| Chassis | LinearDamping | 0x30 | flottant | 0 .. 10 | 0.0 | 0 |
| Chassis | AngularDamping | 0x34 | flottant | 0 .. 10 | 0.0 | 0 |
| Chassis | ChassisLengthForInertia | 0x20 | flottant | 0.1 .. 10 | 4.7483592 | 4.74836 |
| Chassis | ChassisWidthForInertia | 0x24 | flottant | 0.1 .. 10 | 1.6932813 | 1.86344 |
| Chassis | ChassisHeightForInertia | 0x28 | flottant | 0.1 .. 10 | 1.8634375 | 1.86344 |
| Chassis | InertiaScale | 0x2c | flottant | 0.1 .. 20 | 1.0 | 1 |
| Chassis | YVelocityDamping | 0xd8 | flottant | 0 .. 1 | 0.9499999 | 0.95 |
| Chassis/LimitAngVelInCollisions | PitchAngularVelocityLimit | 0xb8 | flottant | 0 .. 20 | 0.05 | 0.05 |
| Chassis/LimitAngVelInCollisions | RollAngularVelocityLimit | 0xbc | flottant | 0 .. 20 | 0.05 | 0.05 |
| Chassis/LimitAngVelInCollisions | YawAngularVelocityLimit | 0xc0 | flottant | 0 .. 20 | 20.0 | 20 |
| Chassis/LimitAngVelInCollisions | PitchAngularVelocityLimitCrashState | 0xac | flottant | 0 .. 20 | 15.0 | 15 |
| Chassis/LimitAngVelInCollisions | RollAngularVelocityLimitCrashState | 0xb0 | flottant | 0 .. 20 | 15.0 | 15 |
| Chassis/LimitAngVelInCollisions | YawAngularVelocityLimitCrashState | 0xb4 | flottant | 0 .. 20 | 15.0 | 15 |
| Chassis/LimitAngVelInCollisions | CarCarYawVelocityLimit | 0xc4 | flottant | 0 .. 10 | 0.2 | 0.2 |
| Chassis/GreasedWall | MaxSpeed | 0xc8 | flottant | 0 .. 5 | 2.5 | 2.5 |
| Chassis/GreasedWall | MinSteer | 0xcc | flottant | 0 .. 1 | 0.5 | 0.5 |
| Chassis/GreasedWall | MinThrottle | 0xd0 | flottant | 0 .. 1 | 0.5 | 0.5 |
| Chassis/GreasedWall | TorqueMagnitude | 0xd4 | flottant | 0 .. 1 | 0.3 | 0.3 |
| Chassis/CarCarCollisions | Restitution | 0x5c | flottant | 0 .. 1 | 0.2 | 0.2 |
| Chassis/CarCarCollisions | Friction | 0x58 | flottant | 0 .. 1 | 0.025 | 0.025 |
| Chassis/CarCarCollisions | Make remote cars lighter on collisions by this amount | 0x80 | flottant | 1 .. 20 |  | 1.5 |
| Chassis/CarCarCollisions | Make shunted cars lighter on collisions by this amount | 0x78 | flottant | 1 .. 100 |  | 20 |
| Chassis/CarCarCollisions | Inverse mass scale if demolition boss vs drone | 0x60 | flottant | 0 .. 1 |  | 0.1 |
| Chassis/CarCarCollisions | Inverse mass scale if standard vs drone | 0x64 | flottant | 0 .. 1 |  | 0.3 |
| Chassis/CarCarCollisions | Inverse mass scale if standard vs crashed drone | 0x68 | flottant | 0 .. 1 |  | 0.1 |
| Chassis/CarCarCollisions | Inverse mass scale if drone vs demolition boss | 0x6c | flottant | 1 .. 100 |  | 10 |
| Chassis/CarCarCollisions | Inverse mass scale if drone vs standard | 0x70 | flottant | 1 .. 100 |  | 3 |
| Chassis/CarCarCollisions | Inverse mass scale if crashed drone vs standard | 0x74 | flottant | 1 .. 100 |  | 10 |
| Chassis/CarCarCollisions | Make this car lighter on collisions by this amount if it is AI | 0x7c | flottant | 1 .. 100 |  | 1 |

#### `0x8ded40` @ `+0x1200` : VelocityAssist (0x10 octets)

| Groupe | Réglage | Déc. | Type | Min / max | `Default` | Médiane |
|---|---|---|---|---|---|---|
| VelocityAssist | MaxSideSpeedAtZeroScale | 0x0 | flottant | 0 .. 20 | 20.0 | 20 |
| VelocityAssist | MaxSideSpeedAtFullScale | 0x4 | flottant | 0 .. 20 | 40.0 | 50 |
| VelocityAssist | GasToLatSpeedControlScale | 0x8 | flottant | 0 .. 20 | 1.0 | 1 |
| VelocityAssist | GasLetOffToLatSpeedControlScale | 0xc | flottant | -20 .. 0 | -1.0 | -1 |

#### `0x8de980` @ `+0x1210` : AeroDynamics (0x90 octets)

| Groupe | Réglage | Déc. | Type | Min / max | `Default` | Médiane |
|---|---|---|---|---|---|---|
| AeroDynamics | SpeedToDownforceAccelerationCurve | 0x0 | courbe 10 pts | y 0..1 ; Speed MPH 0..180 ; Downforce acceleration MPS 0..100 |  |  |
| AeroDynamics | SpeedToLinearDragCurve | 0x48 | courbe 10 pts | y 0..1 ; Speed MPH 0..180 ; Drag acceleration MPH 0..100 |  |  |

#### `0x8dde80` @ `+0x12a0` : Collision (0xd8 octets)

| Groupe | Réglage | Déc. | Type | Min / max | `Default` | Médiane |
|---|---|---|---|---|---|---|
| Collision | FrictionSpeedLossPerSecond | 0x0 | courbe 10 pts | y 0..1 ; Speed MPH 0..180 ; deceleration MPH 0..100 |  |  |
| Collision | TimeToApplyYawCorrectionOnWorldCollisions | 0x48 | flottant | 0 .. 1 | 0.25 | 0.25 |
| Collision | TimeToApplyYawCorrectionOnCarCollisions | 0x4c | flottant | 0 .. 1 |  | 0.25 |
| Collision | UndersteerOnWorldCollisions | 0x50 | flottant | 0 .. 1 |  | 1 |
| Collision | UndersteerOnCarCollisions | 0x54 | flottant | 0 .. 1 |  | 1 |
| Collision | MinSpeedToApplySpeedLossAndYawCorrection | 0x58 | flottant | 0 .. 50 |  | 10 |
| Collision/CrashCriterion | Area of affect increases crash vulnerability by | 0x5c | flottant | 1 .. 10 | 1.5 | 1 |
| Collision/CrashCriterion | Below this speed Keyframed Bodies are considered to be Environment | 0x68 | flottant | 0 .. 20 |  | 0.2 |
| Collision/CrashCriterion | Speed Change On Collision For Crash - Forward - Keyframed bodies | 0x60 | flottant | 0 .. 200 |  | 30 |
| Collision/CrashCriterion | Speed Change On Collision For Crash - Lateral - Keyframed bodies | 0x64 | flottant | 0 .. 200 |  | 30 |
| Collision/CrashCriterion | Speed Change On Collision For Crash - Forward - Custom bodies | 0x6c | flottant | 0 .. 200 |  | 30 |
| Collision/CrashCriterion | Speed Change On Collision For Crash - Lateral - Custom bodies | 0x70 | flottant | 0 .. 200 |  | 30 |
| Collision/CrashCriterion | Speed Change On Collision For Crash - Forward - Environment | 0x74 | flottant | 0 .. 200 |  | 40 |
| Collision/CrashCriterion | Speed Change On Collision For Crash - Lateral - Environment | 0x78 | flottant | 0 .. 200 |  | 100 |
| Collision/Object Collisions | SpeedToMaxDecelerationCurve | 0x7c | courbe 10 pts | y 0..1 ; Speed MPH 0..180 ; deceleration MPH 0..100 |  |  |
| Collision/Object Collisions | LightObjectEffectForFullDeceleration | 0xc4 | flottant | 0.1 .. 100 |  | 20 |
| Collision/Object Collisions | MediumObjectEffectForFullDeceleration | 0xc8 | flottant | 0.1 .. 100 |  | 1 |
| Collision/Object Collisions | HeavyObjectEffectForFullDeceleration | 0xcc | flottant | 0.1 .. 100 |  | 1 |
| Collision/CollisionsWithNemesis | TimeToApplyIncreasedDampingOnNemesisCollision | 0xd0 | flottant | 0 .. 3 |  | 0.3 |
| Collision/CollisionsWithNemesis | DampingOnNemesisCollision | 0xd4 | flottant | 0.8 .. 1 |  | 0.98 |

#### `0x8dda10` @ `+0x1378` : Draft (0x4c octets)

| Groupe | Réglage | Déc. | Type | Min / max | `Default` | Médiane |
|---|---|---|---|---|---|---|
| Draft | SpeedToDraftAccelerationCurve | 0x0 | courbe 10 pts | y 0..1 ; Speed MPH 0..180 ; acceleration MPH 0..100 |  |  |
| Draft | TimeForFullDraftAcceleration | 0x48 | flottant | 0.01 .. 10 |  | 1 |

#### `0x8dd790` @ `+0x13c4` : AreaOfEffect (0x10 octets)

| Groupe | Réglage | Déc. | Type | Min / max | `Default` | Médiane |
|---|---|---|---|---|---|---|
| AreaOfEffect | ForcedDriftSpeedMaintain | 0x0 | flottant | 0 .. 1 |  | 0.25 |
| AreaOfEffect | SideAcceleration | 0x4 | flottant | 0 .. 10 |  | 5 |
| AreaOfEffect | ForceDriftTime | 0x8 | flottant | 0 .. 5 |  | 2 |
| AreaOfEffect | DriftYaw | 0xc | flottant | 0 .. 1 |  | 0.8 |

#### `0x8dd3a0` @ `+0x13d4` : HandlingModifiers (0x68 octets)

| Groupe | Réglage | Déc. | Type | Min / max | `Default` | Médiane |
|---|---|---|---|---|---|---|
| HandlingModifiers/SurfaceMaterials/_ | Friction | 0x0 | flottant | 0 .. 1 |  |  |
| HandlingModifiers/SurfaceMaterials/_ | Drag | 0x4 | flottant | 0 .. 50 |  |  |
| HandlingModifiers/SlowDown Boxes | DecelerationRate | 0x60 | flottant | 0 .. 10 |  | 0.15 |
| HandlingModifiers/Acceleration Boxes | AccelerationRate | 0x64 | flottant | 0 .. 10 |  | 1 |

#### `0x8dd220` @ `+0x143c` : HighSpeedEffects (0xc octets)

| Groupe | Réglage | Déc. | Type | Min / max | `Default` | Médiane |
|---|---|---|---|---|---|---|
| HighSpeedEffects | mHighSpeedMPH | 0x0 | flottant | 0 .. 160 |  | 130.5 |
| HighSpeedEffects | mTimeAtHighSpeedForFullScale | 0x4 | flottant | 0.05 .. 10 |  | 5 |
| HighSpeedEffects | mDecreaseScale | 0x8 | flottant | 0 .. 10 |  | 4 |

#### `0x8dd000` @ `+0x1448` : LowSpeed (0x48 octets)

| Groupe | Réglage | Déc. | Type | Min / max | `Default` | Médiane |
|---|---|---|---|---|---|---|
| LowSpeed | GasToFakeWheelSpin | 0x0 | courbe 10 pts | y 0..1 ; Speed MPH 0..180 ; Gas 0..1 |  |  |

#### `0x8dc800` @ `+0x1490` : BodyRoll

| Groupe | Réglage | Déc. | Type | Min / max | `Default` | Médiane |
|---|---|---|---|---|---|---|
| BodyRoll/Roll | SpringStrength | 0x0 | flottant | 0 .. 100 |  | 100 |
| BodyRoll/Roll | SpringDampening | 0x4 | flottant | 0 .. 1 |  | 0.1 |
| BodyRoll/Roll | InputScale | 0x8 | flottant | 0 .. 1 |  | 0.075 |
| BodyRoll/Roll | MaxVelocity | 0xc | flottant | 0 .. 100 |  | 10 |
| BodyRoll/Roll | MaxAngle | 0x10 | flottant | 0 .. 10 |  | 3 |
| BodyRoll/Roll | DriftSpringStrength | 0x14 | flottant | 0 .. 100 |  | 100 |
| BodyRoll/Roll | DriftSpringDampening | 0x18 | flottant | 0 .. 1 |  | 0.1 |
| BodyRoll/Roll | DriftInputScale | 0x1c | flottant | 0 .. 1 |  | 0.075 |
| BodyRoll/Roll | MaxVelocity | 0x20 | flottant | 0 .. 100 |  | 10 |
| BodyRoll/Roll | DriftMaxAngle | 0x24 | flottant | 0 .. 10 |  | 3 |
| BodyRoll/Pitch | SpringStrength | 0x28 | flottant | 0 .. 100 |  | 100 |
| BodyRoll/Pitch | SpringDampening | 0x2c | flottant | 0 .. 1 |  | 0.1 |
| BodyRoll/Pitch | InputScale | 0x30 | flottant | 0 .. 1 |  | 0.075 |
| BodyRoll/Pitch | MaxVelocity | 0x34 | flottant | 0 .. 100 |  | 10 |
| BodyRoll/Pitch | MaxAngle | 0x38 | flottant | 0 .. 10 |  | 3 |
| BodyRoll/Pitch | DriftSpringStrength | 0x3c | flottant | 0 .. 100 |  | 100 |
| BodyRoll/Pitch | DriftSpringDampening | 0x40 | flottant | 0 .. 1 |  | 0.1 |
| BodyRoll/Pitch | DriftInputScale | 0x44 | flottant | 0 .. 1 |  | 0.075 |
| BodyRoll/Pitch | MaxVelocity | 0x48 | flottant | 0 .. 100 |  | 10 |
| BodyRoll/Pitch | DriftMaxAngle | 0x4c | flottant | 0 .. 10 |  | 3 |

### B. Le kit véhicule de Havok **[obs sur les noms, inf sur l'usage]**
Les groupes `Standard/…` portent les noms des composants du kit véhicule de Havok : `Aerodynamics`, `Braking`, `Engine`,
`Steering`, `Suspension`, `Transmission`, `VelocityDamping`, `Wheels`, `InputRates` (dont un sous-groupe `Havok_Specific`),
`RigidBody`. Le moteur lie 13 classes `hkpVehicle*` (`hkpVehicleData`, `…DefaultSuspension`, `…DefaultTransmission`,
`…DefaultEngine`, `…DefaultBrake`, `…DefaultSteering`, `…DefaultAerodynamics`, `…DefaultVelocityDamper`,
`…RaycastWheelCollide`, `…AnalogDriverInput`, `…Instance`…), et **six noms de champs réfléchis de Havok** (`maxFrictionSolverMassRatio`,
`maxVelocityForPositionalFriction`, `downshiftRPM`, `clutchDelayTime`, `springLength`, `frictionEqualizer`) sont identiques,
à la casse près, à des noms du fichier. **[inf]** Le fichier est donc une sérialisation des données du kit véhicule, et la
conduite de base (suspension, roues, transmission) est celle de Havok, avec par-dessus la couche du jeu (config A et `Mods`).
Cela reste à **confirmer par l'atteignabilité** (tâche T12) : lier une classe ne prouve pas qu'on l'utilise.

Valeurs de ce fichier, pour mémoire **[obs]** : masse 1 200 kg, `MaxFrictionSolverMassRatio` 30, `Friction` 0,25,
`RestituationCoeff` 0,1, amortissements linéaire et angulaire (`LinearDampingStandard` 0, `AngularDampingStandard` 0,05),
suspension à courbes de 10 points, rapports de boîte, `DownshiftRPM` 3 500 et `UpshiftRPM` 6 500.

### Les modificateurs `Mods/Collisions` du fichier B **[obs sur les valeurs, ? sur la lecture]**

| Groupe | Réglages (valeur d'origine) |
|---|---|
| `CarToCar` | `CarCarTorqueModifier` 0,1 ; `CarCarFriction` 0,025 ; `CarCarMassRatioWhenShunting` **20** ; `YVelocityDampingWhenShunting` 0,95 |
| `CarToEnvironment` | frottement standard 0,02 ; en frottant un mur 0,15 ; restitution 0,2 ; frottement en état de crash 0,5 ; restitution en crash 0 ; hauteur de roue max et angle max (45°) pour supprimer un contact |
| `CarToKeyframedObject` | frottement 0,025 et 0,15 ; restitution 0,2 ; `HorizontaliseCollisionNormalYLimit` 0,7 |
| `CarToSmallObjects` | restitution 0,1 ; frottement 0 |
| `CarToWallLikeGeometry` | limites angulaires 0,2 / 0,2 / 2,0 (15 en crash) |
| `WheelRaycast` | `MinRaycastCosAngleToCollide` 0,5 |

Ces noms n'existent pas dans l'exe (sauf six limites angulaires, présentes dans le registre `0x8df100` **et** dans les deux
fichiers) : le code ne les lit donc pas par nom. Les valeurs ressemblent à celles que lisent les traitements de collision
(§3), mais **aucune liaison n'est établie** ; les rapprochements ci-dessous restent des hypothèses.

**[inf] Rapprochements supposés** : `CarCarMassRatioWhenShunting` = 20 ressemble au facteur de masse appliqué dans les contacts
véhicule contre véhicule ; `HorizontaliseCollisionNormalYLimit` (0,7) au seuil d'aplatissement de la normale ;
`MinRaycastCosAngleToCollide` au filtre de `cRejectRaycastChassisListener` (la chaîne
`MGF/CarWheelRaycasts/RejectWheelRaycastWithNonVerticalSurfacesCosLimit` va dans ce sens).

**[obs/inf]** Les facteurs de masse du registre `0x8df100` correspondent aux emplacements `0x1180…0x11a0` lus par la réponse de contact :
voir A.2 (le lien est désormais recoupé par la lecture du code de sélection).

### Le format `.params` (observé sur 1 302 fichiers, 0 ligne hors grammaire)
Texte : `!directory: /Chemin`, groupes `/Chemin/Du/Groupe:`, lignes `'nom' = valeur (min, max);` (valeur : nombre, booléen,
chaîne, tableau `[ … ]` ou vide ; plage facultative). C'est la sérialisation des **variables de réglage**
(`Oats::cSerialiseTweakVar`). Les préfixes `NNN;` fixent l'ordre. Éditable à la main : cela sert l'objectif « modifs ».

### Les familles de corps rigides (`generic/params/rigidbodies.params`) **[obs]**
Familles (`Heavy` 50 kg, `Medium` 10 kg, `Light` 2 kg, `Static`, `TruckBarrel_Bouncy`…) avec masse, frottement, restitution,
amortissements, influence des explosions ; trois niveaux de solidité (`Feeble` 10, `Medium` 50, `Tough` 100) ;
amortissements globaux (`Global Speed limit` 15, `Global damping` 0,15). **[inf]** Elles s'appliquent aux corps des packfiles
Havok au chargement (action `Physics/RigidBodies/Families/Apply`), ce qui explique les masses d'export de 1 kg.

## 5. Pourquoi c'est important pour le port
- **Le comportement des chocs est de la donnée + des règles locales**, pas du solveur : la table de types, les
  facteurs de masse et les seuils de normale peuvent être reproduits tels quels au-dessus de n'importe quel moteur
  de physique (voir `docs/12` et `docs/13`).
- Les chiffres à reprendre en priorité sont dans les `.params` ci-dessus, lisibles et modifiables sans outil.

## 6. Ce que je ne sais pas encore (T2)
- **[?]** Le **chemin de lecture** des variables de réglage : le setter du flottant ne compare pas à `min`/`max` (A.5), mais le sérialiseur appelé en lecture
  n'est pas tracé. Tant que ce n'est pas fait, ne pas écrêter les valeurs hors plage des fichiers (136 occurrences).
- **[?]** Le **septième mot** de l'enregistrement d'une courbe (2 ou 10), le **vide de `0x54` octets** à la fin du sous-bloc `Suspension` et les 4 octets laissés
  après `Steering` et `Chassis`.
- **[?]** D'où viennent les **valeurs par défaut** : le code n'en porte pas (A.4) ; constructeur de l'objet véhicule (non lu) ou fichier `Default` ? La colonne `Default`
  des tableaux est vide pour la plupart des groupes.
- **[?]** Les **noms des 12 matériaux** (`0x7d7050`, `0x52faa0`, `0x530dc0`) et leur lien avec les 13 types de la table 32×32.
- **[?]** Pourquoi les fichiers divergent du code (A.5) : cause supposée = version plus ancienne du schéma, non démontrée ; groupes absents des anciens fichiers (`AreaOfEffect`).
- **[?]** Lecture des `Mods` (arbre B), le chargeur qui les lit et leur place dans l'objet véhicule (`+0x1158…+0x11c0`) ; noms des couches (`cCollisionFilter`,
  `0x7d9d10` et voisines) ; `cRejectRaycastChassisListener` ; camions « keyframed » (`cKeyframedTruckCollisionCallbackInstance`).
- **[?]** Retrouver le nom d'origine du fichier de handling (`90cdaf0b`) ; `0x8c6760` et les types 11 à 18.

## Méthode
Les refs à l'adresse de la table (`tools/q.py refs`) ont montré les quatre méthodes lectrices et **une seule
fonction écrivante** (`0x7d9b20`), puis rejeu de cette fonction en Python (`analysis/collision-type-matrix.tsv`).
Un même recoupement sur la taille : la table est de **mots de 32 bits** (`(&DAT)[a*0x20+b]` avec `int`), pas d'octets
(ma première lecture, en octets, était fausse).

Pour les enregistreurs : `tools/vehicle/registry_extract.py` lit le code (désassemblage `objdump` du fichier sur disque, suivi des pointeurs de pile, des
registres SSE et de la pile x87), pas l'exécution ; il a été validé sur `0x8df100` (30 lignes identiques à l'extraction faite à la main) puis par les
mesures croisées avec les données (A.5). Ses sorties ne font foi que par `check_vehicle_registrars.py`.
