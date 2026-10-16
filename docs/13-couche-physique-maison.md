# 13 — Le système de rembobinage (`RewindTime`)

Premier morceau de la couche physique maison décortiqué. Il s'est révélé être bien plus qu'un détail de physique :
c'est un **système transversal** qui enregistre et rejoue l'état de toute la simulation.

## 1. Une interface commune, onze sous-systèmes

**[obs]** Une classe de base `RewindTime::cRewindTimeSubsystem` (vtable `0xc18860`, constructeur `0x7bd9c0`) définit
l'interface : un destructeur et **trois méthodes purement virtuelles**. Onze classes l'implémentent.

```mermaid
classDiagram
    class cRewindTimeSubsystem {
        <<interface>>
        ResetForRecording()
        ResumeRecording()
        ResetForPlayingBack(temps)
    }
    class Physics {
        cVehicleRewindTimeManager
        cSICORewindTimeManager
        cCOCORewindTimeManager
        cCOCTLRewindTimeManager
        cNonCriticalObjectRewindTimeManager
    }
    class Gameplay {
        cPlayerInputRewindTimeManager
        cPowerplayRewindTimeManager
        cNemesisRewindTimeManager
        cTimelineRewindTimeManager
    }
    class Presentation {
        cAudioRewindTimeManager
        cRewindTime MovingAssets
    }
    cRewindTimeSubsystem <|-- Physics
    cRewindTimeSubsystem <|-- Gameplay
    cRewindTimeSubsystem <|-- Presentation
```

Les noms des trois méthodes ne sont pas des suppositions : le sous-système audio les implémente en émettant des
messages dont le texte est dans l'exe **[obs]** :

| Slot | Nom (chaîne du moteur) | Effet constaté |
|---|---|---|
| 1 | `RewindTimeResetForRecording` | efface l'historique (compteurs à 0), puis appelle le slot 2 |
| 2 | `RewindTimeResumeRecording` | mode enregistrement : drapeau « enregistre » à 1, « relit » à 0 ; valeurs sentinelles `0xdeadbeef` |
| 3 | `RewindTimeResetForPlayingBack(temps)` | mode relecture : « enregistre » à 0, « relit » à 1 ; décalage = temps de fin d'enregistrement − temps demandé |

Le même motif se retrouve, avec des champs à d'autres décalages, dans `cVehicleRewindTimeManager` (décompilé en
premier), `cPlayerInputRewindTimeManager` et `cAudioRewindTimeManager` **[obs]**.

```mermaid
stateDiagram-v2
    [*] --> Enregistrement : constructeur → slot 1 puis slot 2
    Enregistrement --> Enregistrement : slot 1 ResetForRecording<br/>historique effacé
    Enregistrement --> Relecture : slot 3 ResetForPlayingBack(t)<br/>décalage = temps de fin − t
    Relecture --> Enregistrement : slot 2 ResumeRecording<br/>sentinelles 0xdeadbeef
```

## 2. Qui les construit : une seule fonction, `0x4ab900`

**[obs]** Elle crée en une fois les douze objets du système et range leurs pointeurs dans un objet « monde de
jeu » (décalages en hexadécimal). L'objet à `+0x1a8` (0x138 octets, sans table virtuelle) est vraisemblablement l'état
central du rembobinage **[inf]** ; les autres sont les onze sous-systèmes.

| Décalage | Constructeur | Classe | Taille | Condition |
|---|---|---|---|---|
| +0x1a8 | `0x7bd840` | état central du rembobinage [inf] | 0x138 | toujours |
| +0x1ac | `0x7ccbf0` | `Physics::cVehicleRewindTimeManager` | 0x44 | toujours |
| +0x1b0 | `0x7cc760` | `Physics::cSICORewindTimeManager` | 0x28 | toujours |
| +0x1b4 | `0x7cbe70` | `Physics::cCOCORewindTimeManager` | 0x28 | toujours |
| +0x1b8 | `0x7cb5b0` | `Physics::cCOCTLRewindTimeManager` | 0x20 | toujours |
| +0x1bc | `0x7ca6c0` | `Physics::cNonCriticalObjectRewindTimeManager` | 0x18 | toujours |
| +0x1c0 | `0x7c9ef0` | `SplitSecondPowerplays::cPowerplayRewindTimeManager` | 0x1434 | toujours |
| +0x1c4 | `0x554e30` | `SplitSecondTimeline::cTimelineRewindTimeManager` | 0x1024 | toujours |
| +0x1cc | `0x7c9be0` | `PlayerInput::cPlayerInputRewindTimeManager` | 0x20 | toujours |
| +0x1d0 | `0x7c9ad0` | `SplitSecondMovingAssets::cRewindTime` | 8 | toujours |
| +0x1d4 | `0x4bae90` | `InGame::Audio::cAudioRewindTimeManager` | 4 | toujours |
| +0x208 | `0x7c9780` | `SplitSecondNemesis::cNemesisRewindTimeManager` | 0x50 | seulement si le niveau a des Nemesis [inf] |

Tous appellent le constructeur de base `0x7bd9c0`. Les **particules** sont aussi rembobinées, par des assistants
génériques `cRewindGameControllerHelper` instanciés pour les familles Geometry, Light et Timeline **[obs]**.

```mermaid
flowchart TB
    W["Objet monde de jeu<br/>fonction 0x4ab900 [obs]"] --> C["+0x1a8 état central [inf]"]
    W --> P["Physique<br/>Vehicle, SICO, COCO,<br/>COCTL, NonCritical [obs]"]
    W --> G["Gameplay<br/>Powerplay, Timeline,<br/>PlayerInput, Nemesis [obs]"]
    W --> A["Présentation<br/>Audio, MovingAssets [obs]"]
    PART["Particules<br/>cRewindGameControllerHelper [obs]"] -.-> G
    B["cRewindTimeSubsystem<br/>constructeur 0x7bd9c0 [obs]"] -.->|"appelé par chaque sous-système"| P
    B -.-> G
    B -.-> A
```

## 3. Où est l'historique : deux anneaux dans le gestionnaire de véhicules

**[obs]** `cVehicleRewindTimeManager` (0x44 octets) possède deux anneaux circulaires (début, nombre d'éléments et
capacité sont des champs de l'objet). *Correction* : j'avais d'abord lu le constructeur à l'envers (« 1 024 images de
360 octets ») ; `_eh_vector_constructor_iterator_(ptr, taille, nombre)` prend la **taille avant le nombre**.

| Anneau | Champs (base / capacité / début / compte) | Contenu | Capacité |
|---|---|---|---|
| **Images** | `+0x14` / `+0x18` / `+0x1c` / `+0x20` | une image = **0x400 octets** | **360 images** = **6 s à 60 Hz** |
| **Événements** | `+0x34` / `+0x38` / `+0x3c` / `+0x40` | un enregistrement = **0x4c (76) octets** | 800 enregistrements |

Les constantes `59.999996` et `60.0` (`0x42700000`) dans le code de relecture confirment le pas de **60 Hz** **[obs]**.

### Une image (0x400 octets) = 32 emplacements de véhicule **[obs]**

```mermaid
flowchart TB
    subgraph IMG["Une image : 0x400 octets"]
        subgraph POS["0x000 à 0x1ff : 32 emplacements de 16 octets"]
            P1["x, y, z : 3 flottants (position)"]
            P2["flags : 1 mot 32 bits"]
        end
        subgraph ORI["0x200 à 0x3ff : 32 emplacements de 16 octets"]
            O1["quaternion x, y, z, w : 4 flottants"]
        end
    end
    POS --- ORI
```

Les `flags` d'un véhicule **[obs sur les champs, inf sur le sens]** : octet de poids faible = un état du véhicule
(`+0x67c` de l'objet véhicule), second octet = le résultat d'une autre fonction (`0x8c8440`), bit 16 = véhicule dont
le type vaut 3 (probablement un véhicule contrôlé par un joueur humain). La valeur d'état `0x1d` (29) a un
traitement particulier à la relecture. La **rotation est stockée en quaternion** : l'enregistrement convertit la
matrice 3×3 du véhicule (`0x177c`…) par la fonction `0x579a40`.

### Un événement (0x4c octets) **[obs]**
Le gestionnaire parcourt, pour chaque véhicule, une liste chaînée d'objets rattachés (suivant en `+0x90`) et copie
ceux dont l'octet `+0x8d` est non nul : 4 vecteurs de 3 flottants (alignés sur 16 octets), l'indice du véhicule, le
**temps courant**, et le drapeau. **[inf]** Ce sont les pièces détachées du véhicule (cf. `cHavokBreakOffPartsListener`).
À la relecture (`0x7ccb20`), les enregistrements dont le temps vaut le temps courant recréent l'objet correspondant
(`0x8bbfc0`) avec ces 4 vecteurs et lui donnent l'état « actif » (1).

## 4. Les algorithmes (les trois fonctions non virtuelles du gestionnaire de véhicules)

| Fonction | Rôle | Ce qu'elle fait **[obs]** |
|---|---|---|
| `0x7cd060` | **enregistrer une image** | avance l'anneau (écrase la plus ancienne si plein) ; pour chaque véhicule : position, drapeaux, matrice → quaternion ; puis journalise les pièces rattachées dans l'anneau d'événements |
| `0x7ccdc0` | **un pas de relecture** | lit l'image courante ; pour chaque véhicule remet position et orientation (une fonction pour les véhicules « humains », une autre pour les autres) ; à la première image de relecture, déduit la **vitesse** : `(position de l'image suivante − position) × 60` ; remet à zéro des accumulateurs ; avance le curseur de relecture |
| `0x7ccb20` | **rejouer les événements** | recrée les pièces détachées dont le temps correspond |

```mermaid
flowchart LR
    REC["Enregistrer une image<br/>0x7cd060"] -->|"position, flags, quaternion<br/>x 32 véhicules"| R1["Anneau d'images<br/>360 x 0x400"]
    REC -->|"pièces détachées<br/>4 vecteurs + temps"| R2["Anneau d'événements<br/>800 x 0x4c"]
    R1 --> PB["Pas de relecture<br/>0x7ccdc0"]
    PB -->|"remet position<br/>et orientation"| VEH["Véhicules"]
    PB -->|"vitesse = écart de position x 60 Hz"| VEH
    R2 --> EV["Rejouer les événements<br/>0x7ccb20"]
    EV -->|"recrée les pièces"| VEH
```

**[inf]** La relecture est donc **cinématique** : elle téléporte les corps à leur position enregistrée et leur donne la
vitesse d'une différence finie, au lieu de rejouer la physique. C'est essentiel pour le port : un rembobinage n'exige
pas un moteur de physique déterministe, seulement de pouvoir fixer position, orientation et vitesse d'un corps.

## 5. La place du rembobinage dans le pas de simulation

**[obs]** La fonction `0x4b2670` (environ 1 100 lignes de pseudo-code : la mise à jour du jeu) exécute, à chaque pas
fixe, l'ordre suivant. Le mode (`0` enregistrement, `1` relecture) est lu par `0x7bd7c0`.

```mermaid
flowchart TB
    S["Début d'un pas de simulation<br/>0x4b2670 [obs]"] --> M{"mode = relecture ?<br/>0x7bd7c0"}
    M -->|"oui"| PB["Restaurer l'état :<br/>véhicules 0x7ccdc0<br/>puis 0x7cca00, 0x7cc170, 0x7ca8b0<br/>et Nemesis 0x7c9760 si présents [obs sur l'ordre, inf sur les classes]"]
    M -->|"non"| STEP
    PB --> STEP["Avancer le monde :<br/>physique, jeu, caméras…"]
    STEP --> M2{"mode = enregistrement ?"}
    M2 -->|"oui"| RC["Enregistrer l'état :<br/>véhicules 0x7cd060<br/>puis 0x7cc810, 0x7cc490, un appel sur l'objet +0x1bc<br/>et Nemesis 0x7c9770 si présents"]
    M2 -->|"non"| E["Fin du pas"]
    RC --> E
```

Les rapprochements d'adresses avec les classes (`0x7cca00` = relecture de `SICO`, `0x7cc170` = `COCO`, `0x7ca8b0` =
`COCTL`) viennent de la **proximité des constructeurs et destructeurs** **[inf]**. Le même ordre « restaurer, simuler,
enregistrer » vaut donc pour toute la physique : l'état de la simulation est remis **avant** le pas de physique, jamais
après.

## 6. La machine à états centrale (objet `+0x1a8`, 0x138 octets)

**[obs]** Elle tient la table des **64 sous-systèmes** inscrits (64 pointeurs en début d'objet) et orchestre les
changements de mode. Champs établis :

| Décalage | Rôle |
|---|---|
| `+0x00` à `+0xff` | table de 64 pointeurs de sous-systèmes |
| `+0x100` | **mode** : 0 enregistrement, 1 relecture |
| `+0x104` | drapeau de bouclage (en fin de relecture : rejouer ou repasser en enregistrement) |
| `+0x108`, `+0x10c` | paramètre copié au changement de segment ; mis par `0x7bd7f0` |
| `+0x110` | **changement de mode demandé** (octet) |
| `+0x114` | mode demandé (0 ou 1) |
| `+0x118` | segment de départ choisi pour la relecture |
| `+0x11c`, `+0x120`, `+0x124`, `+0x128` | table de **segments** : base, capacité, début, nombre (enregistrements de 12 octets) |
| `+0x12c` | segment courant |
| `+0x130` | compteur d'images (incrémenté à chaque pas enregistré par `0x7bd820`) |
| `+0x134` | demande en attente (octet) |

```mermaid
stateDiagram-v2
    [*] --> Enregistrement
    Enregistrement --> Enregistrement : chaque pas<br/>0x7bd820 compte l'image
    Enregistrement --> DemandeRelecture : 0x7bde10(durée)<br/>choisit le segment de départ
    DemandeRelecture --> Relecture : 0x7bdea0 applique le changement<br/>sous-systèmes → ResetForPlayingBack
    Relecture --> Relecture : segment suivant<br/>0x7bdbc0
    Relecture --> Enregistrement : dernier segment atteint<br/>ResumeRecording sur les 64
    Enregistrement --> Enregistrement : 0x7bd930 redémarrer<br/>ResetForRecording sur les 64
```

**[obs]** `0x7bdea0` est la mise à jour de cette machine (appelée par le dispatcher) et **renvoie le temps à
utiliser pour le pas** : le temps courant en enregistrement, un autre temps ou `1` en relecture. `0x7bde10(durée)`
demande une relecture : il remonte la table de segments jusqu'à avoir couvert la durée demandée.

## 7. Qui déclenche le rembobinage : les caméras de « takedown »

**[obs]** Les chaînes du moteur (tableau de réglages et options de course) désignent l'usage réel : **le rembobinage
alimente les séquences de caméra de replay des takedowns**, c'est-à-dire la reprise d'une action de powerplay vue
sous plusieurs angles.

| Chaîne dans l'exe | Ce qu'elle indique |
|---|---|
| `RaceSetup/Cameras/Rewind time enabled`, `RaceSetup/Cameras/Takedown Cameras Enabled` | options de course qui activent le rembobinage et les caméras de takedown |
| `POWERPLAY: rewind time`, `POWERPLAY: camera takedowns` | réglages du powerplay |
| `RewindTimeMarker` | une classe de **marqueur temporel** posé sur un événement |
| `Rewind_Time_Criteria` avec `Use Rewind Time`, `Rewind Time From Current Time`, `Use Most Recent Rewind Time Marker`, `Time Offset From Major Event (Impact)` | critères de caméra : de combien rembobiner, à partir de quel marqueur, avec quel décalage par rapport à l'impact |
| `Slow_Motion_Criteria` : `Slow Motion From Major Event (Impact)`, `Time To Slow Motion Start/End` | ralenti réglé par rapport à l'impact |
| `Cut_Criteria` : `Cut After Specified Time`, `Cut When Car Is Stationary`, `Cut Based On Distance To Car` | critères de coupe de plan |
| `CameraDirector/CameraConditions/Use Slow Mo On Takedown`, `Use Pause On Takedown` | ralenti ou pause pendant un takedown |
| `Powerplay_Sequence1_Shot%d`, `Trying to find takedown sequence: '%s'`, `No active rewind time marker at this point.` | séquences de plans nommées, recherche d'un marqueur actif |
| `game_setup/ai_to_human_control_timer_when_returning_from_takedown` | délai de reprise de contrôle par le joueur au retour du takedown |
| `RewindTime/ManualToggleEnabled`, `RewindTime/DebugPlaybackMode` | **commande manuelle de développement** |

Classes RTTI voisines **[obs]** : `Cameras::cTakeDownCameraMode`, `Cameras::cGameEventSequenceCameraMode`,
`CameraDirector` / `PowerplaySequenceDirector` (réglages), `CameraDebugTools::cTakedownTriggerManager`.

**Lien avec le code décompilé [obs/inf]** : la fonction `0x7bdf30` (qui lit les actions d'entrée `0x32` et `0x33`)
n'est active que si un drapeau global est levé : c'est la commande **manuelle de debug**
(`RewindTime/ManualToggleEnabled`), pas le déclencheur du jeu. Le déclencheur du jeu passe par le code des caméras
de séquence : `0x7bde10` (demande de relecture) est appelée par `0xab2140` (séquences `outro_p`), `0xa9b4b0`,
`0x4c2130` et par la fonction qui cherche la séquence de takedown (`0xab2c60`, messages « active rewind time marker »).
Ces fonctions sont appelées indirectement : on ne les relie pas à leur appelant par le graphe d'appels.

```mermaid
sequenceDiagram
    participant PP as Powerplay
    participant TT as Evenements de course
    participant RT as Systeme RewindTime
    participant CD as Directeur de camera
    participant JR as Joueur
    Note over RT: enregistrement permanent, 360 images soit 6 s
    PP->>TT: takedown, impact sur un rival
    TT->>RT: pose un RewindTimeMarker sur l'evenement
    TT->>CD: demande une sequence de takedown
    CD->>CD: cherche une sequence et un marqueur actif
    CD->>RT: 0x7bde10 duree issue des criteres
    RT->>RT: relecture cinematique des 11 sous-systemes
    CD->>CD: plans successifs, ralenti ou pause selon l'impact
    CD->>RT: fin de sequence, retour a l'enregistrement
    RT->>JR: controle rendu apres un delai
```

**[inf]** Le déroulé ci-dessus est reconstitué à partir des noms et des chaînes ; l'ordre précis des appels (qui pose
le marqueur, qui ordonne la reprise du joueur) reste à confirmer dans le code des caméras. **[inf]** La limite de
6 secondes d'historique borne la durée d'un replay de takedown.

## 8. Ce qui reste à faire (T1)
- **[fait]** Déclencheur identifié (§7) : caméras de takedown ; les actions `0x32`/`0x33` sont la commande de debug.
- **[?]** Qui pose les `RewindTimeMarker`, et le détail du directeur de caméra (tâche T11).
- **[?]** Le contenu des anneaux des 10 autres sous-systèmes (je n'ai décompilé en détail que les véhicules).
- **[?]** Les champs de l'objet véhicule lus à l'enregistrement (`+0x175c` position, `+0x177c` rotation, `+0x67c`
  état, `+0x186c` mode) : à relier à une classe quand on l'aura identifiée.
- **[?]** Les fonctions de pose de position/vitesse appelées à la relecture (`0x8bf030`, `0x8bd600`, `0x8bba80`,
  `0x8bc700`, `0x8bc730`, `0x8bd0a0`) : ce sont les points d'entrée vers la physique (Havok), donc la jonction avec T5.

## 9. Faux pas corrigés (voir `erreurs.md`, n° 24 et 25)
- n° 24 : sens inversé de deux méthodes (`ResumeRecording` / `ResetForPlayingBack`), corrigé par les chaînes du moteur.
- n° 25 : anneau d'historique mal dimensionné (« 1 024 × 360 » au lieu de **360 × 1 024**).

## Méthode (reproductible)
`tools/q.py refs <vtable>` → `callers <ctor>` → `batch_decompile` par lots de 2 à 10 petites fonctions ; pour une
grande fonction (le dispatcher fait 38 Ko de pseudo-code), enregistrer le résultat dans `analysis/pseudo/` et ne lire
que les lignes utiles avec `grep -n` (ici : les appels aux fonctions du gestionnaire).
