# 19 — Les collisions du châssis : table de types et traitements (T2, en cours)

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
| Liaison au code | **par nom** : les 33 noms enregistrés par `0x8df100` existent dans les fichiers (25 dans `Default`, 33 dans l'ensemble) | **absente par nom** : 281 des 312 noms ordinaux (`NNN;Nom`) ne sont pas dans l'exe |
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
La fonction `0x8df100` enregistre 30 réglages scalaires (plus un vecteur, le centre de gravité, à `+0x10`) avec leur **décalage dans le sous-bloc** et leur **plage** ; la table complète est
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

## 6. Ce qui reste (T2)
- **[?]** Correspondance **décalage par décalage** entre la structure du véhicule (`+0x1158…+0x11c0`) et les réglages : la
  configuration A est liée par nom (33/33), il reste à relier chaque nom à son décalage (fonctions d'enregistrement).
- **[?]** Nommer les couches (filtre de collision `cCollisionFilter`, `0x7d9d10` et voisines) et les rattacher aux
  données de niveau.
- **[?]** `cRejectRaycastChassisListener` et les camions « keyframed » (`cKeyframedTruckCollisionCallbackInstance`).
- **[?]** Retrouver le nom d'origine du fichier de handling (`90cdaf0b`) ; `0x8c6760` et les types 11 à 18.

## Méthode
Les refs à l'adresse de la table (`tools/q.py refs`) ont montré les quatre méthodes lectrices et **une seule
fonction écrivante** (`0x7d9b20`), puis rejeu de cette fonction en Python (`analysis/collision-type-matrix.tsv`).
Un même recoupement sur la taille : la table est de **mots de 32 bits** (`(&DAT)[a*0x20+b]` avec `int`), pas d'octets
(ma première lecture, en octets, était fausse).
