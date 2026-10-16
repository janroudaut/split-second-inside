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

**Réponse (`0x8c6e10`) [obs]** : selon le type, règle le **frottement** (valeur ×128 stockée dans un octet du contact)
et la **restitution**, avec des valeurs lues dans la configuration du véhicule (`+0x1158` à `+0x117c`), différentes
selon l'état du véhicule (`0x1d`, mode `+0x186c` valant 2, 4 ou 5). Pour les contacts véhicule contre véhicule, elle
applique des **facteurs de mise à l'échelle des masses** choisis dans un tableau (`+0x1180` à `+0x119c`) indexé par les
catégories des deux véhicules (`iVar4`, `iVar2`). **[inf]** C'est le réglage « arcade » des chocs : un véhicule peut être
rendu plus ou moins lourd selon qu'il heurte un adversaire de telle ou telle catégorie.

**Filtre (`0x8c67f0`) [obs]** : rejette le contact (met un drapeau à 1) dans plusieurs cas, dont : un drapeau global de
débogage ; un véhicule dont un compteur de protection (`+0x189c`) est positif ; certains contacts de type 1 selon des
seuils (0,3 et 0,75) ; des contacts de type 2 selon la vitesse (`+0x17fc`) et des constantes de réglage.

## 4. Les réglages sont des données : fichiers `.params`

**[obs]** Les valeurs que lisent les trois traitements ne sont pas dans le code : elles viennent de fichiers de réglage
texte. Le fichier de handling des véhicules (`out/resident/_unnamed/90cdaf0b.txt`, 37 826 octets, 64 groupes, nom
d'origine non résolu) contient, sous `/Vehicles/Handling/Default/Mods/Collisions/`, exactement les réglages
de collision du châssis :

| Groupe | Réglages (valeur d'origine) |
|---|---|
| `CarToCar` | `CarCarTorqueModifier` 0,1 ; `CarCarFriction` 0,025 ; `CarCarMassRatioWhenShunting` **20** ; `YVelocityDampingWhenShunting` 0,95 |
| `CarToEnvironment` | frottement standard 0,02 ; frottement en frottant un mur 0,15 ; restitution 0,2 ; frottement en état de crash 0,5 ; restitution en crash 0 ; hauteur de roue max et angle max (45°) pour supprimer un contact |
| `CarToKeyframedObject` | frottement 0,025 et 0,15 ; restitution 0,2 ; **`HorizontaliseCollisionNormalYLimit` 0,7** |
| `CarToSmallObjects` | restitution 0,1 ; frottement 0 |
| `CarToWallLikeGeometry` | limites de vitesse angulaire en tangage, roulis et lacet : 0,2 / 0,2 / 2,0, et 15 en état de crash |
| `WheelRaycast` | `MinRaycastCosAngleToCollide` 0,5 |

Le même fichier contient les amortissements de collision (`VelocityDamping`, `InCrashState` : `CollisionSpinDamping` 10,
`CollisionThreshold` 12,57) et tout le modèle de conduite : aérodynamique, freins, moteur, direction, suspension,
transmission, roues, vitesses de réaction des entrées (`InputRates`).

```mermaid
flowchart LR
    subgraph DATA["Fichier de réglage /Vehicles/Handling/…/Mods/Collisions [obs]"]
        G1["CarToCar<br/>masse x20 en choc frontal, frottement 0,025"]
        G2["CarToEnvironment<br/>frottements, restitution 0,2"]
        G3["CarToKeyframedObject<br/>normale horizontalisée à 0,7"]
        G4["CarToWallLikeGeometry<br/>limites de rotation"]
        G5["WheelRaycast<br/>cosinus minimum 0,5"]
    end
    DATA -->|"chargés dans la configuration du véhicule<br/>décalages +0x1158 à +0x11c0 [inf]"| CFG["Configuration du véhicule"]
    CFG --> R["Réponse 0x8c6e10<br/>frottement, restitution, masses"]
    CFG --> EV["Événement 0x8c7570<br/>aplatissement de la normale"]
    CFG --> FI["Filtre 0x8c67f0<br/>et listener de raycast"]
```

**[inf] Liens supposés entre code et données** (aucun n'est établi ; la mesure de la section suivante montre que 19 des 25 noms
ne sont pas dans l'exe, donc ces rapprochements viennent des valeurs et du sens, pas d'un nom commun) :
- `CarCarMassRatioWhenShunting` = 20 ressemble au **facteur de masse** appliqué dans les contacts véhicule contre
  véhicule : un véhicule en « shunt » compte 20 fois plus de masse que l'autre.
- `HorizontaliseCollisionNormalYLimit` (0,7) ressemble au **seuil d'aplatissement de la normale** du traitement
  d'événement.
- Les frottements et restitutions de `CarToEnvironment` correspondent aux valeurs que la réponse écrit dans le
  contact (frottement multiplié par 128 dans un octet) ; la variante « crash » est choisie quand le véhicule est à
  l'état `0x1d`.
- `MinRaycastCosAngleToCollide` ressemble au filtre de `cRejectRaycastChassisListener` (une chaîne voisine de l'exe,
  `MGF/CarWheelRaycasts/RejectWheelRaycastWithNonVerticalSurfacesCosLimit`, va dans ce sens).

### Le format `.params` (observé sur plusieurs fichiers)
Texte : `!directory: /Chemin`, puis des groupes `/Chemin/Du/Groupe:` suivis de lignes
`'nom' = valeur (min, max);` (valeurs : nombre, booléen, ou tableau `[ … ]` ; `(min, max)` est la plage d'édition).
C'est la sérialisation des **variables de réglage** (`Oats::cSerialiseTweakVar`, voir `docs/15`). Les préfixes
numériques (`'000;…'`) fixent l'ordre d'affichage. Un fichier est donc éditable à la main, ce qui sert directement
l'objectif « modifs » du projet.

### Les familles de corps rigides (`generic/params/rigidbodies.params`) **[obs]**
Ce fichier (nom résolu) définit des **familles** de corps (`Heavy` 50 kg, `Medium` 10 kg, `Light` 2 kg, `Static`,
`TruckBarrel_Bouncy`…) avec masse, frottement, restitution, amortissements et influence des explosions, plus trois
niveaux de **solidité** (`Feeble` 10, `Medium` 50, `Tough` 100), et des réglages globaux d'amortissement
(`Global Speed limit` 15, `Global damping` 0,15). **[inf]** Les corps des packfiles Havok (`docs/16`) ont souvent une
masse d'export de 1 kg : ces familles s'y appliquent au chargement (une action `Physics/RigidBodies/Families/Apply`
existe dans les réglages), ce qui explique la valeur par défaut.

### Comment le moteur relie ces réglages au code (T2, état des mesures)

**[obs]** Sur les 25 réglages de `Mods/Collisions`, **6 seulement** existent à l'identique comme chaînes dans l'exe : les
limites de vitesse angulaire de `CarToWallLikeGeometry` (tangage, roulis, lacet, et leurs variantes `…CrashState`). Les 19
autres (`CarCarFriction`, `CarCarMassRatioWhenShunting`, `HorizontaliseCollisionNormalYLimit`, `CarEnvFrictionStandard`,
`MinRaycastCosAngleToCollide`…) n'y sont ni en ASCII ni en UTF-16, ni sous forme de hash `h*31` testé. Le code ne les
cherche donc pas par ce nom : ils sont liés par position, par un autre hash, ou sous un autre nom (check
`check_params_exe_names.py`).

**[obs]** La fonction `0x8df100` (2 920 octets, un seul appelant, `0x8da2e0`) enregistre une structure de réglages du véhicule
avec, entre autres, ces noms :
- **huit facteurs de masse entre catégories** : « Inverse mass scale if *crashed drone / drone / standard / demolition boss*
  vs … » (six combinaisons) et deux réglages « Make shunted cars lighter on collisions by this amount » / « Make remote
  cars lighter on collisions by this amount » ;
- un groupe `CarCarCollisions` (`TorqueMagnitude`, `MinThrottle`, `MinSteer`, `MaxSpeed`, `GreasedWall`,
  `CarCarYawVelocityLimit`), les limites angulaires citées plus haut, `LimitAngVelInCollisions`, `YVelocityDamping` ;
- des réglages d'inertie (`InertiaScale`, `ChassisHeight/Width/LengthForInertia`, `BodyHeightOffset`).

**[inf]** Les huit facteurs de masse correspondent aux huit emplacements `+0x1180…+0x119c` lus par la réponse de contact
(`0x8c6e10`), dans l'ordre des noms ; les catégories (0, 1, 2) sont donc *standard*, *drone* et *boss de démolition*, avec
une variante « drone crashé ». Les noms de ce registre (« mass scale… ») et ceux du fichier (`CarCarMassRatioWhenShunting`)
sont probablement deux vues du même réglage, mais **rien ne l'établit** : le lien est une hypothèse à tester en
comparant les valeurs.

**[?]** Comment les 19 réglages absents de l'exe parviennent à la structure du véhicule (liaison par position ? hash d'un chemin
complet ?). Piste : suivre l'appelant `0x8da2e0` et la fonction qui lit `Vehicles/Handling/Configs/…`.

## 5. Pourquoi c'est important pour le port
- **Le comportement des chocs est de la donnée + des règles locales**, pas du solveur : la table de types, les
  facteurs de masse et les seuils de normale peuvent être reproduits tels quels au-dessus de n'importe quel moteur
  de physique (voir `docs/12` et `docs/13`).
- Les chiffres à reprendre en priorité sont dans les `.params` ci-dessus, lisibles et modifiables sans outil.

## 6. Ce qui reste (T2)
- **[?]** Correspondance **décalage par décalage** entre la configuration du véhicule (`+0x1158…+0x11c0`) et les
  réglages du fichier : 6 noms sur 25 seulement sont dans l'exe (voir plus haut) ; le chargeur reste à trouver.
- **[?]** Nommer les couches (filtre de collision `cCollisionFilter`, `0x7d9d10` et voisines) et les rattacher aux
  données de niveau.
- **[?]** `cRejectRaycastChassisListener` et les camions « keyframed » (`cKeyframedTruckCollisionCallbackInstance`).
- **[?]** Retrouver le nom d'origine du fichier de handling (`90cdaf0b`) ; `0x8c6760` et les types 11 à 18.

## Méthode
Les refs à l'adresse de la table (`tools/q.py refs`) ont montré les quatre méthodes lectrices et **une seule
fonction écrivante** (`0x7d9b20`), puis rejeu de cette fonction en Python (`analysis/collision-type-matrix.tsv`).
Un même recoupement sur la taille : la table est de **mots de 32 bits** (`(&DAT)[a*0x20+b]` avec `int`), pas d'octets
(ma première lecture, en octets, était fausse).
