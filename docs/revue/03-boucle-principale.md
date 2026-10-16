# Chapitre 3 — Démarrage et boucle principale

**Question de départ.** Quand on lance `SplitSecond.exe`, qu'est-ce qui s'exécute, dans quel ordre, et que se passe-t-il
exactement entre deux images : à quelle cadence tourne le jeu, avec quel pas de simulation, et où se place la physique
par rapport au rendu ?

**Marques.** **[obs]** = mesuré par un check de `specs/checks/check_main_loop.py` (63 assertions, toutes passent) ;
**[inf]** = déduit du pseudo-code ou des noms voisins, non verrouillé par un check ; **[?]** = inconnu.
Le pseudo-code est de la sortie de décompilateur (Ghidra), pas du code d'origine. Les adresses sont celles de l'exe sur disque.

---

## 1. Les réponses en dix lignes

| Question | Réponse | Certitude |
|---|---|---|
| Cadence d'affichage | **30 images/s plafonnées** : la boucle d'image dort jusqu'à 1/30 s (constante `0xba0c14`) | [obs] |
| Pas de simulation | **fixe, 1/60 s** (constante `0xba0d20`) : `dt = ticks × 1/60`, et chaque sous-pas reçoit 1/60 | [obs] |
| Sous-pas par image | **2 par tranche de 1/30 s** écoulée, plafonné par la variable de réglage `NetTemp/TickRateMax` (**10**) ; durée réelle d'image plafonnée à **0,2 s** | [obs] |
| Accumulateur | oui : un flottant global `0xd747f4`, jamais remis à zéro ailleurs que dans la boucle d'image | [obs] |
| Ordre dans une image | pompe de messages + entrées → mise à jour du jeu (N sous-pas, puis préparation des vues) → rendu | [obs] pour l'ordre des trois blocs |
| Place de la physique | **dans chaque sous-pas**, entre des pré-étapes et des post-étapes de véhicules ; le rembobinage restaure avant et enregistre après | [obs] pour l'ordre, [inf] pour le rôle de chaque appel |
| Rendu | **après** la mise à jour, dans le même fil, une fois par image (pas par sous-pas) | [obs] |
| Démarrage | CRT → constructeurs statiques → `WinMain` → fil « Init::Main » → fenêtre et Direct3D 9 → système de fichiers → machine à états de jeu → amorçage (`Bootup`) | [obs] |
| Fils d'exécution | le fil principal attend le fil `Init::Main` (`WaitForSingleObject`), qui exécute la boucle d'états | [obs] pour l'attente, [inf] pour « tout le jeu » |
| Audio, entrées, caméras | positions partielles ; l'audio n'est pas localisé | voir §8 |

---

## 2. Du système d'exploitation à la boucle d'états

```mermaid
flowchart TB
    CRT["Point d'entrée dans .secu puis CRT statique<br/>heap, mt, io, arguments, environnement"] --> CINIT["__cinit 0x759767<br/>constructeurs statiques 0xb662d0 :<br/>8 états de jeu, variables de réglage"]
    CINIT --> WM["WinMain 0xa172b0 hInstance 0x400000"]
    WM --> MUT["Mutex Global DISNEYATVPUREPC<br/>sinon message Game is already running"]
    MUT --> SYS["Init::cSystem 0xa12ce0<br/>vtable 0xc4a618, instance 0xd646b4"]
    SYS --> THR["Fil Init::Main 0xa18020<br/>pile 0x4000, entrée 0xa17ff0"]
    WM -. "attend ce fil" .-> THR
    THR --> M1["0x401040"]
    M1 --> S1["0x401160 : cSystem fente 0<br/>0xa13880 : fenêtre SplitSecond + objet Direct3D 9"]
    S1 --> S2["0x402860 : répertoire racine, fabrique de fichiers"]
    S2 --> S3["0x410bd0 : construction de l'état Bootup"]
    S3 --> S4["0x402ed0 : système de fichiers<br/>Resident.ark, Seclusion.ark, CachedLoader, lzss, Audio"]
    S4 --> LOOP["0x558760 : boucle d'états sur Bootup 0xd64e88"]
    LOOP --> OUT["0x4011c0 : arrêt"]
```

**[obs]** (checks `CRT startup order`, `WinMain order`, `Init::Main order`, `Init::cSystem vtable`). Détails utiles pour la fidélité :

- Une seule instance du jeu : le mutex `Global\DISNEYATVPUREPC` ; une seconde instance affiche « Game is already running. »
  (ou `TEXT_GAME_ALREADY_RUNNING` traduit) puis sort. L'argument `/revoke` (chaîne présente) fait sortir tout de suite avec -1 **[inf]**.
- Le répertoire courant est ramené au dossier de l'exe avant la création du système.
- `Init::cSystem` (RTTI : `Init::cSystem`, table `0xc4a618`) a **trois fentes virtuelles**, dont la fente 0 `0xa13880` crée la fenêtre
  (`CreateWindowExA`, classe `SplitSecond`) et l'objet `IDirect3D9` (`0x50d340` → `0x89f0d0` → `Direct3DCreate9`).
  Le **périphérique** D3D, lui, est créé plus tard, dans l'amorçage (`0x50e190` est atteignable depuis `0x4122b0`, le cœur du moteur, et pas depuis la fente 0).
- Les huit **états de jeu** sont des **objets statiques** construits avant `WinMain` ; l'état initial est celui à l'adresse
  `0xd64e88`, de table virtuelle `0xba2aa4` (`cBootupState`).

> **Encadré d'époque** [ctx]. L'exe est lié le 2010-05-05 avec MSVC 8.0 et un CRT statique (`fouilles.md`). Un fil dédié
> « Init::Main » avec le fil d'origine qui attend est une structure de jeu console portée sur PC : la boucle de fenêtre
> classique (`GetMessage`) n'existe pas, seule une pompe `PeekMessage` est appelée à chaque image (§4).

---

## 3. Les états de jeu

**[obs]** Huit états, tous de la hiérarchie `GameStates::cXxxState` → `cGameState` → `App::cUpdateRenderState` → `App::cState`.
Chacun a **sept fentes virtuelles**. La fente 2 de **tous** les états est le même petit saut `0x413530` → `jmp 0x558880` :
**la boucle d'image est commune à tous les états**.

| Fente | Rôle [inf] | Valeur pour `cInGameRunState` [obs] |
|---|---|---|
| 0 | destructeur / réinitialisation | `0x417780` |
| 1 | entrée dans l'état (*Enter*) | `0x4177a0` |
| 2 | une image (*Run*) | `0x413530` → `0x558880` |
| 3 | sortie de l'état (*Exit*) | `0x417eb0` |
| 4 | « puis-je quitter ? » ; la base `cState` rend vrai (`mov al,1 ; ret`, `0x5ef290`) | `0x417740` → saut vers `0x413540` |
| 5 | **Update**(ticks) | `0x417940` |
| 6 | **Render** | `0x417e70` |

La boucle d'états `0x558760` [obs : ordre des appels] : *Enter* (fente 1) ; puis répéter *Run* (`0x558810`, qui saute à la fente 2) suivi de `Sleep(1)` tant que *Run* rend la même valeur (`0x558810` appelle d'abord `0xa15020`, pompe système avec test d'arrêt) ; puis *Exit* (fente 3).
Si le drapeau d'arrêt `[0xd64e00]+0x200` est levé et que la fente 4 répond oui, le processus se termine par
`TerminateProcess(-10)`.

Transitions entre états **[inf]** : un état écrit dans les champs de son successeur et référence son objet statique dans
son *Update*. Le check mesure ces références (fonction `Update` de chaque état) :

```mermaid
flowchart LR
    B["Bootup"] --> I["Intro"]
    B --> FL["FrontendLoad"]
    I --> FL
    I --> LD["LoadDemo"]
    FL --> FR["FrontendRun"]
    FR --> IL["InGameLoad"]
    FR --> FL
    FR --> IM["InGameMovie"]
    LD --> IL
    IL --> IM
    IL --> IR["InGameRun"]
    IR --> FL
    IR --> IL
    IR --> IM
```

**[?]** Le mécanisme exact (retour de *Run* ? globaux `0xd660bc`, `0xd66af4` écrits par les états ?) n'est pas tranché ;
`InGameMovie` ne référence aucun successeur dans son *Update* (il en désigne peut-être par un autre chemin).

---

## 4. La boucle d'image `0x558880` : 30 images/s, 2 ticks de 1/60 s

Une image = un appel de `0x558880` (via la fente 2). Pseudo-algorithme, reconstruit du code machine et verrouillé par
cinq checks (`frame loop: …`) :

```text
dt  = temps_réel_depuis_l_appel_précédent            # 0x50cf60 : (QPC - précédent)/QPF, plafonné à 0,2 s
acc = acc + dt                                       # float global 0xd747f4
ticks = 0
si acc >= 1/30 :                                     # constante 0xba0c14
    répéter : ticks += 2 ; acc -= 1/30 ; retard += 1 jusqu'à acc < 1/30
sinon :
    retard = 0
    Sleep( (1/30 - acc) * 1000 ms )                  # tronqué
    acc -= 1/30 ; ticks = 2
si retard >= 5 : Sleep(5)
ticks = clamp(ticks, 1, TickRateMax)                 # NetTemp/TickRateMax, valeur statique 10
pompe_de_messages_et_entrées()                       # 0x410380, ecx = [0xd646c8]
Update(ticks)                                        # fente 5
Render()                                             # fente 6
```

```mermaid
flowchart TB
    A["Début d'image 0x558880"] --> T["dt réel = QPC, plafonné à 0,2 s"]
    T --> ACC["acc = acc + dt"]
    ACC --> C{"acc >= 1/30 ?"}
    C -->|"oui"| L["ticks += 2, acc -= 1/30<br/>tant que acc >= 1/30"]
    C -->|"non"| SL["Sleep jusqu'à 1/30<br/>ticks = 2"]
    L --> CL["ticks borné à 1..TickRateMax = 10"]
    SL --> CL
    CL --> P["pompe de messages 0x410380<br/>objet d'entrées 0xd646c8"]
    P --> U["Update ticks : fente 5"]
    U --> R["Render : fente 6"]
    R --> E["Retour à la boucle d'états<br/>Sleep 1 ms"]
```

Exemples (accumulateur à 0 au départ) :

| Durée réelle depuis l'image précédente | Ticks remis à `Update` | Remarque |
|---|---|---|
| 16,7 ms (machine rapide) | 2 | `Sleep` de ≈ 16,7 ms : plafond 30 images/s |
| 33,3 ms | 2 | régime nominal |
| 45 ms | 2 | reste ≈ 11,7 ms dans l'accumulateur |
| 90 ms | 4 | reste ≈ 23 ms |
| ≥ 0,2 s (plafond du temps réel) | 12 → **10** | le jeu **ralentit** au lieu de rattraper |

- **[obs]** Les ticks sont donc toujours **pairs** (2, 4, 6…) tant que le plafond de 10 n'est pas atteint : le jeu ne
  « voit » jamais un nombre impair de pas par image, sauf par plafonnement ou forçage.
- **[obs]** Rien d'autre que `0x558880` ne touche l'accumulateur ni le compteur de retard : changer d'état de jeu **ne
  les remet pas à zéro**.
- **[obs]** Le plafond `TickRateMax` est une variable de réglage (`NetTemp/TickRateMax`), de valeur statique **10**
  dans le fichier (`.data`).
- **Forçages du nombre de ticks** [obs] :
  `NetTemp/FixTickRate` (`0xd66b38`, `Update` : si > 0, remplace le nombre de ticks) ;
  `TrackTivity/Replay/Force Num Ticks from Replay Inputs` (`0xd71238`, `0x4b4f90` : le rejeu impose son nombre de ticks) ;
  un cas « 1 seul joueur local » avec drapeau (`[…]+0x9c == 1`) qui impose 1 tick **[inf sur la condition]**.

> **Encadré d'époque** [ctx]. Un affichage à 30 Hz avec une physique à 60 Hz est la signature d'un jeu pensé pour les
> consoles de 2010 ; ici la limite à 30 images/s est **codée dans la boucle**, pas déléguée à la synchronisation verticale.

---

## 5. La mise à jour `Update` : de `0x417940` au pas fixe `0x4b2670`

```mermaid
flowchart LR
    U["0x417940<br/>InGameRun.Update ticks"] --> W["0x4b4f90 ticks"]
    W --> D["dt = ticks × 1/60<br/>cvtsi2ss puis mulss 0xba0d20"]
    D --> Q{"chemin avec pas ?"}
    Q -->|"oui, par défaut"| S["0x4b2670 ticks, 1/60, dt<br/>le coureur de pas fixes"]
    Q -->|"non, gel de debug"| N["0x4b2120<br/>mêmes préparations de vues, sans pas"]
    S --> F["0x4bad60, 0x454c70 ..."]
    N --> F
```

**[obs]** `0x4b2670` n'a qu'un appelant, `0x4b4f90` ; celui-ci n'a qu'un appelant, `0x417940`, lui-même **sans appel direct**
(il n'existe que comme fente 5 d'une table virtuelle). La constante `1/60` est poussée à chaque appel de `0x4b2670` et
de `0x4b2120`.

Avant le pas, `0x4b4f90` exécute (ordre [obs]) : `0x7a9f40`, `0x78ad10` (bascule de debug, voir ci-dessous), `0x7a68e0`,
`0x537d00` (voisin de `AppGfx::cCommandManager` : file de commandes d'interface **[inf]**), applique les forçages de ticks,
accumule le temps de jeu `+0x1a740` **[inf]**.

**Branche « avec pas » ou « sans pas ».** **[obs]** Le drapeau `0xd1135c` vaut **1 dans le fichier** ; il n'est lu que dans
`0x4b4f90` et écrit par `0x78ad10`, qui n'agit que si le drapeau de debug `[0xd8b058]` est levé et qu'une action d'entrée est
déclenchée (bascule `sete cl` / `mov [0xd1135c],cl`). **[inf]** En jeu normal le chemin avec pas est donc toujours
emprunté ; `0x4b2120` sert au gel de debug (touches `DebugCheat_PauseStepByStep*`, lues par `0x4af810`). Les conditions
complètes de choix (`[this+0x10]`, `0x7990b0`, minuterie `0x791bf0`) ne sont pas toutes résolues : **[?]**.

---

## 6. Le coureur de pas fixes `0x4b2670`

Signature observée [obs] : `(ticks, 1/60, dt_total, ticks_d'origine)` sur la pile, objet de jeu dans `ecx`. L'ordre des phases est
[obs] ; les rôles écrits dans les noeuds sont [inf]. Forme :

```mermaid
flowchart TB
    subgraph PRE["Avant les sous-pas"]
        P1["0x53aaa0 1/60, 0x53a4f0<br/>début d'image côté monde physique"] --> P2["0x7bdf30 : machine du rembobinage<br/>peut demander une relecture"]
        P2 --> P3["N = 0x7bdea0 ticks<br/>le nombre de sous-pas"]
        P3 --> P4{"0x4af810 : gel de debug ?"}
        P4 -->|"oui"| P5["branche réduite : entrées, contrôleurs,<br/>pas de sous-pas ni de physique"]
        P4 -->|"non"| P6["préparatifs : 0x7bc2a0, 0x7bbb10, 0x7b2130,<br/>0x8c3e60, 0x7a69b0, 0x7aedb0, 0x7b0370"]
    end
    P6 --> LOOP
    subgraph LOOP["Pour i de 0 à N - 1"]
        direction TB
        L1["Sous-pas : voir §7"]
    end
    LOOP --> POST
    subgraph POST["Après les sous-pas"]
        Q1["0x7bdd90, 0x555350 et 0x5553b0 : rembobinage de la timeline"] --> Q2["0x4cc080, 0x7ca650, 0x4d0310"]
        Q2 --> Q3["0x5824a0 : gestionnaire de timeline de caméras [inf]"]
        Q3 --> Q4["vues des joueurs : 0x7c45d0 par joueur,<br/>0x4c83e0, 0x799090 ..."]
    end
```

- **[obs]** `N` est le retour de `0x7bdea0(ticks)` : `esi` après l'appel est rangé à `[esp+0x54]`, et la boucle compare son compteur à
  `[esp+0x48]` ; `0x4af810` se termine par `ret 0xc` (trois arguments nettoyés par l'appelée), ce qui fait que ces deux
  emplacements sont le même.
- **[inf]** `0x7bdea0` rend `ticks` en enregistrement et la durée d'un segment (ou 1) en relecture (`docs/13` §6) : pendant un
  rembobinage, le nombre de sous-pas ne vient plus de la boucle d'image.
- **[obs]** La boucle est : `test esi,esi ; jle fin` puis le corps à partir de `0x4b2dcc`, avec la queue
  `add edi,1 ; cmp edi,[esp+0x48] ; jl 0x4b2dd0`.
- **[obs]** Un observateur (`this+0x370`) est appelé une fois avant la boucle (fente `+0x10`) et à la fin de **chaque**
  sous-pas (fente `+0x14`).

---

## 7. L'ordre dans un sous-pas

L'ordre est **[obs]** (check `sub-step order`, ancres cherchées seulement dans `0x4b2dd0..0x4b31be`) ; la colonne « rôle » est
**[inf]** (décompilation, voisinage de classes RTTI).

| # | Appel | Rôle probable |
|---|---|---|
| 1 | `0x7bd820` | compteur d'images d'enregistrement du rembobinage (`docs/13` §6) |
| 2 | test `Phys frame every X frames` | freine la physique : si activé et compteur < X, saute le reste du sous-pas (réglages `Physics/SlowPhysics/…`) [obs sur la forme] |
| 3 | dt local | `1/60` ; multiplié par `Physics/Change Phys dt/dt Multiplier` si `Physics/Change Phys dt/On` [obs] |
| 4 | `0x53d0d0`, `0x7ad540` | drapeau à usage unique ; libération de mémoire (chaîne `Furniture Reclaim Mem`) [obs sur la chaîne] |
| 5 | `0x8c3b00` | boucle sur 32 emplacements (véhicules) |
| 6 | si relecture (`0x7bd7c0` = 1) : `0x7ccdc0`, `0x7cca00`, `0x7cc170`, `0x7ca8b0`, (`0x7c9760`) | **restauration** de l'état enregistré (`docs/13` §5) : véhicules, SICO, COCO, COCTL, Nemesis |
| 7 | `0x8c3de0` | boucle sur 32 emplacements, avec verrou |
| 8 | **`0x53a390(dt, temps, indice)`** | **pas du monde physique** [inf] |
| 9 | `0x8c3d60`, `0x8c3ce0` | boucles sur 32 emplacements : étapes de véhicule après la physique |
| 10 | `0x7be150(dt)` | 32 emplacements → `0x7d4680` : mise à jour par véhicule avec dt |
| 11 | `0x53a2e0` | traite les contacts accumulés pendant le pas (`0x540bc0` → `0x53e750`) |
| 12 | `0x7ad3b0`, `0x7abac0`, `0x7bbb50`, `0x8c4030`, `0x4bd520` | nettoyage des drapeaux, boucles par joueur, pool d'objets… |
| 13 | `0x53a580`, `0x53a010` | tir de rayon d'inspection (debug) et vidage |
| 14 | `0x7ad390(dt)`, `0x53a2f0`, `0x8c4340` | objet optionnel `+0xc`; vidage de la file de contacts ; grosse étape véhicule (1 420 octets) |
| 15 | `0x7be400(dt)` | `0x7be390` + 32 × `0x7d4740(dt)` : modèle de véhicule à base de `9,81·dt`, `sin`, vitesses (**la couche « arcade »** de `docs/19`) |
| 16 | si enregistrement (`0x7bd7c0` = 0) : `0x4afcd0`, `0x7cd060`, `0x7cc810`, `0x7cc490`, (`0x7c9770`) | **enregistrement** de l'état pour le rembobinage |
| 17 | `0x7ad990` | remise à zéro de deux champs |
| 18 | observateur `+0x370` fente `+0x14` | fin du sous-pas |

```mermaid
flowchart LR
    A["Restaurer<br/>si relecture"] --> B["Pré-étapes<br/>véhicules"]
    B --> C["PAS PHYSIQUE<br/>0x53a390 dt, temps, i"]
    C --> D["Post-étapes<br/>véhicules, contacts"]
    D --> E["Modèle arcade<br/>0x7be400"]
    E --> F["Enregistrer<br/>si enregistrement"]
```

**Pourquoi le pas physique est dit [inf].** `0x53a390` reçoit bien `(dt, temps, indice)` [obs : `push edi`, deux `fstp`]
et appelle `0x5405e0` (voisin de `cHavokToiResourceManager`), `0x629800` et `0x673e80/0x673ee0` (voisins de
`hkpPhysicsContext`, dans la zone Havok) ; les événements de contact sont traités **après** lui (`0x53a2e0`, `0x53a2f0`).
Mais la fonction contient aussi des tests de mode (`+0xc034`) et des actions d'entrée de debug : je n'ai pas isolé
l'appel qui est `hkpWorld::stepDeltaTime`.

**Ce qui reçoit quel pas.** [obs] La physique (`0x53a390`) et `0x7be150`/`0x7be400` reçoivent le dt **local** (`1/60`,
éventuellement mis à l'échelle par les réglages de debug), pas la constante brute ; le temps cumulé passé en deuxième
argument additionne ce dt local. [inf] Les curseurs `DebugCheat_PauseStepByStep{Slow,Fast}` agissent par `0x4af810`, qui
multiplie en place le dt et le total.

---

## 8. Après la mise à jour : le rendu, les entrées, l'audio

- **Rendu.** [obs] `Render` (fente 6) est appelé après `Update`, dans la même fonction, donc dans le même fil. `InGameRun.Render`
  (`0x417e70`) appelle une méthode de l'objet global `0xd65ff4` (début, `+0xc`), puis `0x4b1980` (ou `0x417de0`, selon deux
  drapeaux de l'état, `+0x18` et `+0x19` **[inf]**), puis saute à `+0x10` (fin) **[inf sur les rôles : début/fin d'image du moteur de rendu]**.
  Le rendu se produit donc **une fois par image, jamais par sous-pas** : la boucle de 2 sous-pas n'interpole rien [inf :
  aucune trace d'interpolation].
- **Entrées.** [obs] La pompe de messages Windows (`PeekMessageA`, `TranslateMessage`, `DispatchMessageA`) et la mise à jour de
  l'objet `0xd646c8` ont lieu **une fois par image, avant `Update`**. Les actions d'entrée sont lues par la fente `+4` de
  cet objet depuis `0x7bdf30` (une fois par image, déclencheur du rembobinage) et depuis `0x53a390` (par sous-pas, actions de
  debug) : les deux sous-pas d'une image voient donc le **même** état d'entrée [inf]. Le contenu exact de `0x410380`
  (interrogation des périphériques) n'est pas lu : **[?]**.
- **Audio.** [?] FMOD `update` n'est pas importé par nom (appel virtuel sur l'objet d'événements). Les méthodes de
  `LLAudio2::cAudioSystemImpl` qui touchent le global audio `0xd91c48` n'ont **aucune arête d'appel statique** depuis
  `Update`, `Render` ou la boucle d'image : cela ne prouve pas leur absence (`calls.tsv` n'a pas d'appels indirects).
  Hypothèse [inf] : mise à jour par un autre chemin, peut-être un fil dédié (voir chapitre audio, T15).
- **Caméras.** [inf] `0x5824a0`, après les sous-pas, est voisin de `cCameraTimelineManager` ; les vues des joueurs
  (`0x7c45d0`) sont construites en fin de `Update`, avant le rendu.

---

## 9. L'amorçage (état `Bootup`, fente 1 `0x412360`)

Le premier état prépare tous les sous-systèmes ; entre les étapes il appelle `0xa15020`, la pompe qui teste l'arrêt (la
fenêtre reste vivante pendant le chargement). Ordre **[obs]** :

| # | Appel | Contenu |
|---|---|---|
| 1 | `0x5330a0(0x100000, 0x1c00000)` | tailles 1 Mio et 28 Mio |
| 2 | `0x410e10`, `0xa15040`, `0x413520`, `0x412260` | préparations |
| 3 | `0x4122b0` → `0x78f180`, **`0x78f2f0`** | cœur du moteur : combinaisons de shaders (`global_shader_combos.fxc`), `ss_default`, réserves mémoire, **gestionnaire d'entrées `0x4033a0`** (création de DirectInput 8 par `0x410550`), horloge `0x4032e0`, flux **`ParticleStreamer`** et **`WorkerStreamer`** |
| 4 | `0xa21560`, `0x4113c0`, `0x410ec0` | |
| 5 | `0x410f60` → `0x784180` → … | **audio** : FMOD EventSystem créé (`SplitSecond APU`) |
| 6 | `0x4d7560`, `0x411120`, `0x78a500`, `0xa15750("Resident\|Dictionary")` | dictionnaire de textes |
| 7 | `0x4111e0`, `0x410c40`, `0x4119a0`, `0xa15060`, `0x412190` | fin ; l'état passe à « prêt » (`+0x18` = 2) **[inf]** |

Le **périphérique Direct3D** est créé dans cette phase, à l'intérieur de `0x4122b0` (`0x50e190` atteignable depuis lui), pas
dans `0x401160`. Ordre global mesuré : fenêtre et objet D3D9 → fichiers/archives (`Resident.ark`, `Seclusion.ark`) → état
`Bootup` : cœur du moteur (entrées, horloge, flux asynchrones, périphérique D3D ; ordre interne du périphérique par rapport
aux entrées non établi) → audio → dictionnaire.

---

## 10. Conséquences pour la réimplémentation (fidélité d'abord)

| Choix | Comportement de référence | Option moderne (désactivée par défaut) |
|---|---|---|
| Pas de simulation | 1/60 s, constant | aucun changement |
| Cadence | 30 images/s plafonnées, 2 sous-pas par image | rendu > 30 images/s avec interpolation entre deux sous-pas |
| Accumulateur | `acc += dt` par tranches de 1/30 s, plafond 0,2 s, au plus 10 ticks | aucun |
| Rendu et simulation | même fil, simulation puis rendu | rendu sur un autre fil |
| Entrées | une lecture par image, avant les sous-pas | lecture par sous-pas |
| Rembobinage | restaurer → pas → enregistrer, dans chaque sous-pas | aucun |

---

## Ce que je ne sais pas encore

1. **Quel appel est `hkpWorld::stepDeltaTime`** et ce que vaut le mode `+0xc034` du détenteur du monde physique (`0x53a390`).
2. **Où et comment l'audio est mis à jour** (FMOD `update`), et s'il y a un autre fil.
3. **Comment un état désigne son successeur** (valeur de retour de *Run*, globaux `0xd660bc`/`0xd66af4`) et si `InGameMovie` a un successeur.
4. **Les conditions complètes** du choix `0x4b2670` / `0x4b2120`, le drapeau `[this+0x10]`, et ce que signifie le prédicat `0x7990b0` (`+8` ∈ {2, 3}).
5. **Le contenu de `0x410380`** : où l'on interroge réellement DirectInput/XInput (le reste de l'exe n'importe qu'un seul appel XInput).
6. **Où est présenté l'écran** (`Present`) et si l'on attend la synchronisation verticale : la limite à 30 images/s est dans la boucle, la présentation n'est pas localisée.
7. **Le détail du post-traitement de `0x4b2670`** après les sous-pas (≈ 140 appels directs après la boucle) et l'ordre exact caméras / score / interface à l'intérieur.
8. **Le rôle de chacun des 18 appels du sous-pas** : seuls l'ordre et quelques fonctions sont mesurés.
9. **Les fentes 1 et 2 de `Init::cSystem`** (`0xa13120`, `0xa13200`) ne sont pas lues.

## Checks qui verrouillent ce chapitre
`specs/checks/check_main_loop.py` (63 assertions) : états et vtables, boucle d'image (constantes `1/30`, `1/60`, `1000`, `0,2`),
ticks, `TickRateMax`, appelants uniques, ordre des appels de `0x4b2670` borné par adresse, boucle de sous-pas, pas physique,
branche réduite, démarrage (CRT → `WinMain` → `Init::Main` → boucle d'états), fenêtre/D3D, amorçage, forçages de ticks,
accumulateur unique.

## Faux pas liés à ce chapitre
Voir `docs/erreurs.md`, n° 66 à 71.
