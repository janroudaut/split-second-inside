# Chapitre 13 — Les outils internes : variables de réglage, fichiers `.params`, menus de debug

**Question de départ.** Le jeu est livré avec des milliers de réglages (masse d'un véhicule, délai d'un combo, cadence maximale de
la simulation…) et avec des fichiers texte `.params` qui les décrivent. Comment le moteur les déclare-t-il, comment un fichier
atterrit-il dans une variable, et que reste-t-il, dans l'exécutable commercial, des outils que les développeurs utilisaient pour les
modifier en cours de partie : menus de debug, serveurs d'édition à chaud, options de triche ? Autrement dit : qu'est-ce qui est
**vivant** et qu'est-ce qui est du **code mort** ?

**Marques.** **[obs]** = mesuré par [`specs/checks/check_tools.py`](../../specs/checks/check_tools.py) (67 assertions, ≈ 7 s, toutes
passent) ; **[inf]** = déduit du désassemblage ou des noms, non verrouillé par un check ; **[?]** = inconnu. Les adresses sont celles
de l'exécutable sur disque ; aucune exécution du jeu n'a eu lieu (analyse statique uniquement). Les noms `Tweak…`, `NServer::…`,
`Oats::…`, `Catnip` viennent des informations de type (RTTI) et des chaînes de l'exe, pas d'une source d'origine.

---

## 1. Les réponses en dix lignes

| Question | Réponse | Certitude |
|---|---|---|
| Qu'est-ce qu'une « variable de réglage » ? | un **nœud** (8 ou 16 octets) qui porte le **pointeur** d'une variable C++ vivante, plus une plage (min, max) pour les nombres ; il est enregistré sous un **chemin à barres obliques** (`Physics/Run physics`) dans un registre global | [obs] |
| Combien de classes de nœuds ? | **9** enregistrées (entier, entier non signé, flottant, booléen, énumération, chaîne, liste de flottants, deux sortes de courbes), toutes filles de `TweakVar::TweakNode` | [obs] |
| Combien d'enregistrements ? | **5 415 sites d'appel** vers 14 points d'entrée d'enregistrement : **1 362 dans l'initialisation statique**, le reste dans des constructeurs d'objets ; 2 656 chemins littéraux distincts | [obs] sur les sites ; [inf] sur « un site = une variable » |
| L'écriture « en direct » | le setter écrit **directement dans la variable** par le pointeur du nœud, **sans comparaison avec la plage**, sans notification ; le jeu relit la variable à chaque image | [obs] (setters), [inf] (relecture générale) |
| Le format `.params` | texte CRLF : `!directory:`, en-têtes de groupe `/A/B:`, lignes `'nom' = valeur (min, max);` ; **le chemin d'une variable = groupe sans barre initiale + « / » + nom** | [obs] |
| Le lexeur | 18 noms de lexèmes (`TOK_EOF`…`TOK_STATE_NONE`) ; la table des noms n'est **lue par aucun code** | [obs] |
| La plage écrite dans les fichiers | égale à la plage donnée à l'enregistrement dans **97,1 %** des 3 544 lignes comparées | [obs] |
| Qui charge un `.params` ? | **143 fonctions** construisent un `NServer::Loader` ; ses six rappels transmettent des valeurs typées aux **systèmes de réglage** par préfixe de chemin | [obs] sur la structure, [inf] sur le rôle |
| Menus et options de debug | un vrai **menu de debug** (`InGameUI::cDebugMenu`) est construit **sans condition** et son `.gfx` est livré ; 37 options `game_setup/…` ; 41 actions `DebugCheat_…` | [obs] |
| Actif ou mort en version commerciale ? | l'**infrastructure** est vivante (le registre, les nœuds, les lectures de fichiers) ; les **sorties vers des outils externes** sont mortes (aucune classe `TweakInterface` réseau) ; les **menus** existent mais **l'accès à l'écran reste inconnu** | voir §8 |

---

## 2. Le registre : un annuaire de pointeurs

### 2.1 Les classes (RTTI)

```mermaid
classDiagram
    class TweakNode {
        +vtable 11 fentes
        +ptr vers la variable
    }
    TweakNode <|-- NumericTweakNode_MM : flottant
    TweakNode <|-- NumericTweakNode_HH : entier
    TweakNode <|-- NumericTweakNode_IH : entier non signé
    TweakNode <|-- BoolTweakNode
    TweakNode <|-- EnumTweakNode
    TweakNode <|-- StringTweakNode
    TweakNode <|-- FloatListTweakNode
    TweakNode <|-- DataCurveTweakNode
    TweakNode <|-- BinCurveTweakNode
    class TweakSystem {
        +prefixe de chemin
        +fentes typées
    }
    TweakSystem <|-- BlimeyTweakSystem : le registre
    TweakSystem <|-- cLightingTweakServer
    TweakSystem <|-- cReloadTweakSystem
    TweakSystem <|-- cCameraDataManager
```

**[obs]** (`registrars`, `class derives`) : neuf points d'enregistrement typés `0x487a20` (entier), `0x487a80` (non signé), `0x487ae0`
(flottant), `0x487b40` (booléen), `0x487b90` (énumération), `0x487c50` (chaîne), `0x487bf0` (liste de flottants), `0x488620` et
`0x488050` (courbes) allouent un nœud, y écrivent la table virtuelle de la classe RTTI correspondante (`0xbb2468` pour le
flottant, `0xbb252c` pour le booléen…) puis passent `(nom, nœud)` à `0x489a30`. Cinq autres points d'entrée enregistrent des
**groupes** ; leurs rôles sont **[inf]** (lecture du code et des chaînes `action`, `_r`/`_g`/`_b`) : `0x489300` (couleur : trois nœuds
flottants de plage 0 à 1), `0x489360` (« action », bouton sans valeur, chaîne `action` à `0xbb2608`), `0x489440` (nœud booléen
**[obs]** puis action), `0x488cf0` (métadonnées d'affichage : chemin, libellé, type de curseur), `0x488990` (enregistre un nœud déjà construit).

### 2.2 Anatomie d'un nœud **[obs]**

```text
 NumericTweakNode<float|int>   (16 octets, alloués par 0x530290)
 +0x00  vtable         0xbb2468 (float) | 0xbb2498 (int) | 0xbb24fc (uint)
 +0x04  pointeur       vers la variable vivante (argument 2 de l'enregistrement)
 +0x08  borne basse    (argument 3)  -- modifiable après coup (fente 5/7)
 +0x0c  borne haute    (argument 4)

 BoolTweakNode / StringTweakNode   (8 octets)
 +0x00  vtable         0xbb252c (bool) | 0xbb2408 (string)
 +0x04  pointeur       vers l'octet / la chaîne vivante
```

Les 8 premières fentes de la table virtuelle d'un nœud numérique sont [obs] : destructeur `0x4878a0`, **export** (fente 1),
deux fentes sans effet `0x8881c0` / `0x4f1ef0`, puis les quatre **setters** : *depuis un entier*, *plage depuis des entiers*,
*depuis un flottant*, *plage depuis des flottants* (`0x487530`, `0x4879e0`, `0x487540`, `0x487600` pour le flottant). L'export du
flottant (`0x4874f0`) lit la valeur **par le pointeur** et appelle la fente `+0x24` d'un visiteur avec `(min, max, valeur, -1)` : c'est
la fonction qu'un sérialiseur appelle pour écrire `valeur (min, max)`.

### 2.3 Le registre est lui-même un « système de réglage » **[obs]**

Le registre global est le pointeur `0xd6fca8`. Chaque point d'enregistrement commence par `cmp [0xd6fca8],0 ; call 0x487300` :
**création paresseuse** (`0x487300` alloue 0x20 octets et lance `0x4898a0`, qui range `this` dans `0xd6fca8`, construit un objet de 8 octets
de classe `TweakVar::BlimeyTweakSystem` et l'ajoute à la liste globale `0xd676c0` renvoyée par `0x41dd80`). L'insertion
(`0x489a30`) et la recherche par nom (`0x489b30`) sont encadrées par la même paire d'appels `0x406400` / `0x406420` **[inf]** : verrou
(les enregistrements peuvent arriver de plusieurs fils). `BlimeyTweakSystem` n'a **pas de préfixe** de chemin (`+4` = 0).

Ses méthodes (`0x489cc0`, `0x489d00`, `0x489d50`, `0x489da0`, `0x489df0`) ont toutes la même forme **[obs]** : registre créé si besoin,
**recherche par nom**, *retour silencieux si le nom n'existe pas*, sinon appel d'une fente typée du nœud (`+0xc`, `+0x10`, `+0x14`,
`+0x18`, `+0x1c`). Une faute de frappe dans un fichier de réglages est donc ignorée sans message **[inf]** (aucun chemin d'erreur
dans ces fonctions).

```mermaid
flowchart LR
    subgraph ENR["Enregistrement"]
        INIT["Initialiseurs C++ statiques<br/>table 0xb9b570..0xba0184, 4 869 entrées<br/>1 362 sites d'appel"] --> REG
        CTOR["Constructeurs d'objets<br/>(véhicule, game_setup, UI…)<br/>4 053 sites d'appel"] --> REG
        REG["points d'entrée typés<br/>0x487a20 0x487ae0 0x487b40 ..."] --> NODE["nœud : vtable, pointeur, plage"]
        NODE --> BLIM["BlimeyTweakSystem<br/>registre 0xd6fca8"]
    end
    subgraph USE["Écriture"]
        SRC["valeur typée venant d'un fichier,<br/>d'un menu ou d'un outil"] --> LKP["recherche par nom 0x489b30<br/>silencieuse si absent"]
        LKP --> SET["setter du nœud<br/>*(ptr) = valeur, sans comparaison"]
        SET --> VAR["variable C++ vivante"]
    end
    BLIM --> LKP
```

---

## 3. Combien, et de quel type : le recensement

### 3.1 Méthode
Un balayage d'octets repère chaque `E8 rel32` dont la cible est l'un des 14 points d'entrée (avec recouvrement) ; dans la région
d'initialisation statique `0xb662d0`–`0xb80000`, un désassemblage linéaire (capstone) retrouve **exactement** les mêmes comptes
(`linear disassembly` : aucun faux positif ni manque) **[obs]**. Les initialiseurs statiques sont des petites fonctions
(`push nom ; push pointeur ; call registre ; mov [handle], eax ; ret`) dont **chaque adresse est dans la table d'initialiseurs C++**
`0xb9b570..0xba0184` (4 869 entrées, la table que `__cinit` parcourt avant `WinMain`, chapitre 3) : les 1 362 enregistrements
statiques s'exécutent donc **sans condition** au démarrage : l'appartenance à la table est **[obs]** (`every static registration call lies in a function whose start is an
initializer-table entry`), le parcours complet de la table par `__cinit` est **[inf]**.

### 3.2 Les comptes **[obs]** (`census of call sites per registrar`)

| Type | Sites d'appel (tous) | dont initialisation statique |
|---|---|---|
| flottant | 3 086 | 633 |
| booléen | 1 501 | 502 |
| entier | 302 | 83 |
| entier non signé | 17 | 2 |
| énumération | 29 | 12 |
| chaîne | 118 | 26 |
| courbes (données, binaire) + liste de flottants | 93 | 0 |
| couleur | 94 | 23 |
| action | 85 + 10 (booléen+action) | 45 |
| métadonnées d'affichage | 36 | 26 |
| nœud déjà construit | 44 | 10 |
| **total** | **5 415** | **1 362** |

Les **4 053 autres sites** sont dans des constructeurs : par exemple le constructeur des options de lancement `0x412fc0` enregistre
37 noms `game_setup/…` comme **membres** d'un objet, et le registre de réglages du véhicule `0x8df100` contient 31 appels du point
d'entrée flottant et aucun autre type **[obs]** ; leur **correspondance** avec les 30 réglages + `Mass` du tableau de `docs/19` A.1 est [inf]
(comptes égaux, noms construits à l'exécution). Un site peut être exécuté plusieurs
fois (boucle) : « site » n'est pas « variable ».

**Noms littéraux.** Quand le nom est un `push imm32` juste avant l'appel, on le lit : **1 248** noms en statique, **1 409** en
dynamique, **2 656** distincts **[obs]** ; le reste est construit à l'exécution (préfixe de groupe + nom, `%s_%s`, suffixes).
Familles les plus fournies : `Audio/` 311, `Vehicles/` 208, `RaceSetup/` 204, `UI/` 151, `Physics/` 137, `Lighting/` 131,
`CameraDirector/` 131, `Rumble/` 112, `SSAI/` 109, `Particles/` 95. **328** noms portent un préfixe d'ordre `NN;` (`01;Filename`,
`1a; Primary Camera Style`) qui fixe l'ordre d'affichage dans les outils et reste **dans le nom** (§5.3).

### 3.3 Valeur de départ : fichier ou BSS ?
Pour les enregistrements statiques de booléens, flottants et entiers dont le pointeur est un `push imm32`, la variable est soit dans
la partie de `.data` **présente dans le fichier** (valeur de départ lisible), soit **au-delà** (`0xd65000` et plus = BSS, zéro au
chargement) **[obs]** (`static bool/float/int tweak variables`) :

| Type | Valeur de départ dans le fichier | BSS (zéro au chargement) |
|---|---|---|
| flottant | 512 | 118 |
| booléen | 197 (dont **188 vrais**) | 305 |
| entier | 72 | 11 |

Exemples utiles : `NetTemp/TickRateMax` = **10** dans le fichier (chapitre 3) ; `game_setup/enable_TrackTivity` = **1** ;
`NetTemp/FixTickRate`, `TrackTivity/Replay/Force Num Ticks from Replay Inputs` et **`Cheats/qa_menus`** sont en BSS donc **faux** au
départ **[obs]**. Attention : une valeur de départ n'est pas une valeur finale, d'autres initialiseurs ou des fichiers peuvent la
changer **[inf]**.

---

## 4. Écrire « en direct » : ce que le mot veut dire

**[obs]** Les setters sont minuscules :

```text
0x487540  float :  mov eax,[ecx+4] ; fld [esp+0x10] ; fstp [eax] ; ret 0x14
0x4877a0  int   :  mov eax,[ecx+4] ; mov ecx,[esp+0x10] ; mov [eax],ecx ; ret 0x14
0x487890  bool  :  mov eax,[ecx+4] ; mov cl,[esp+0x10]   ; mov [eax],cl  ; ret 0x14
```
(désassemblage, pas source d'origine). Quatre conséquences, toutes mesurées sur ce code :

1. **Pas de copie** : le jeu lit la variable globale ou le membre d'objet que le nœud désigne. La « mise à jour en direct » est
   uniquement le fait que le code du jeu **relit cette variable quand il en a besoin** (le chapitre 3 montre `NetTemp/TickRateMax`
   lu à chaque image par `0x558880`) **[obs]** pour ce cas, **[inf]** pour le cas général.
2. **Pas d'écrêtage** : les setters ne comparent jamais à la plage ; les plages `(min, max)` des fichiers et des nœuds sont des
   **métadonnées** (bornes de curseur dans les outils). C'est la raison pour laquelle `docs/19` A.5 trouve 136 valeurs de fichiers hors
   plage sans que le jeu les refuse **[obs]** pour les setters, **[inf]** pour l'explication.
3. **Pas de notification** : aucun rappel « valeur changée ». Un sous-système qui a besoin d'un recalcul (recharger des textures,
   par exemple) passe par un autre mécanisme, les *commandes de rechargement* (§7).
4. **Plages modifiables** : les fentes « plage » (`0x487600`, `0x4877e0`) réécrivent `+8` / `+0xc` **[obs]**. Les 8 noms sur 201
   dont la plage de fichier diffère de la plage d'enregistrement (§5.4) en sont l'indice **[inf]**.

> **Fidélité.** Reproduire le comportement d'origine, c'est reproduire un registre de **pointeurs typés sans validation**, pas un
> modèle de propriétés avec contraintes. Une validation (écrêtage) serait une option moderne désactivée par défaut.

---

## 5. Le format `.params` et sa grammaire

### 5.1 Ce que dit le fichier **[obs]**
`1 302` fichiers, `492 992` lignes, **0 ligne** hors grammaire (reprise de `check_params_format.py` dans `check_tools.py`) ; tous
en fins de ligne **CRLF** (1 302 / 1 302). Un exemple réel (`out/resident/_unnamed/5e72f83d.txt`) :

```text
/RaceSetup/Scoring/Combo:
	'Actions per level' = 1 (1, 20);
	'Combo timeout' = 0.0 (0.0, 20.0);
	'multiplier - level 1' = 0.0 (0.0, 10.0);
```

Grammaire déduite des 390 935 affectations lues :

```text
fichier     ::= { section }
section     ::= "!directory:" chemin LF  { groupe | LF }       (une ou plusieurs par fichier)
groupe      ::= [TAB] chemin ":" LF  { affectation }
affectation ::= (TAB | 4 espaces) nom "=" valeur [ "(" nombre "," nombre ")" ] ";"
nom         ::= "'" caractères (\' échappé) "'"  |  mot sans espace ni "="
valeur      ::= nombre | "true" | "false" | "'" chaîne "'" | mot | "[" { nombre } "]" | (vide)
```

Les sept espèces de valeurs, comptées sur toutes les affectations **[obs]** : flottants 243 981, booléens 84 052, chaînes entre
apostrophes 24 912, entiers 13 194, vide 10 248, **mots nus** 9 669 (énumérations : `None`, `Paint`, `Generic`,
`COMPLETIONIST`…, 845 mots distincts), tableaux 4 879. Hors apostrophes, les **seuls signes de ponctuation** dans les corps
d'affectation sont `( ) , [ ]` (254 545 fois les parenthèses et la virgule, 4 879 fois les crochets) : `!`, `:`, `=`, `;` sont
structurels.

### 5.2 Les lexèmes : 18 noms, une table morte **[obs]**
L'exe contient, à `0xd5e608`–`0xd5e64c`, une table de **18 pointeurs** vers les noms de lexèmes : `TOK_EOF`, `TOK_BANG`, `TOK_COMMA`,
`TOK_COLON`, `TOK_SEMICOLON`, `TOK_SQUARE_OPEN/CLOSE`, `TOK_ROUND_OPEN/CLOSE`, `TOK_EQUALS`, `TOK_DIRECTORY`, `TOK_STRING`,
`TOK_QUOTED_STRING`, `TOK_INT`, `TOK_FLOAT`, `TOK_TOO_LONG`, `TOK_ERROR`, `TOK_STATE_NONE` (dans cet ordre en mémoire). **Aucun
mot de 32 bits de l'exe ne pointe dans cette table** : elle n'est lue par aucun code (journalisation ou débogage du lexeur
compilé hors de la version commerciale **[inf]**). Les neuf lexèmes de ponctuation correspondent aux signes ci-dessus ; il n'y a **pas de
lexème booléen** : `true` / `false` sont des mots **[inf]**. Le littéral `!directory` n'existe pas dans l'exe (le lexeur reconnaît
`!` puis un mot **[inf]**).

### 5.3 Le chemin d'une variable **[obs]**
La règle « **chemin = groupe sans la barre initiale + « / » + nom, préfixe `NN;` conservé** » donne un nom enregistré pour
**5 485 lignes** de **164 fichiers**, soit **385 chemins distincts** sur les 2 656 chemins littéraux. Les groupes les plus concernés :
`RaceSetup` 201, `RaceSetupOverlay` 26, `CameraDirector` 26, `EnvironmentSS` 22, `PlayerLOD` 19, `UI` 15, `RaceSetupStatic` 14.
Deux enseignements :

- **Les ~2 270 autres chemins littéraux n'apparaissent dans aucun fichier livré** : ils ne sont modifiables que par un outil ou un
  menu (valeur de départ du code) **[obs]** pour l'absence dans les fichiers, **[inf]** pour « outils de développement ».
- **Une grande partie des lignes des fichiers ne correspond à aucun chemin littéral** (les plus gros groupes : `CameraDirector`
  71 720 lignes, `PostProcessDatabase` 68 808, `Vehicles` 62 744, `Cameras` 58 361, `Powerplays` 40 514). Leurs noms sont construits
  à l'exécution (réglages de véhicule, clés de post-traitement) ou lus par des gestionnaires de données (`cCameraDataManager`,
  `cCameraDirector` sont des `TweakSystem`, §7) **[inf]**. Le nombre « 385 » est donc une **borne basse** de la part des fichiers
  qui passe par des variables nommées.

### 5.4 Les plages **[obs]**
Pour les 201 noms à enregistrement statique entier ou flottant à bornes littérales et présents dans les fichiers, `(min, max)` du fichier
est égal à la plage donnée à l'enregistrement dans **3 443 des 3 544 lignes** (97,1 %) ; 8 noms diffèrent. Le fichier est bien la
sérialisation du nœud : `valeur (min, max)` = ce que l'export du nœud (§2.2) fournit au visiteur.

---

## 6. De la ligne du fichier à la variable : le chargeur

```mermaid
sequenceDiagram
    participant F as fichier .params
    participant L as NServer::Loader (0x41d180)
    participant S as liste des TweakSystem (0xd676c0)
    participant B as BlimeyTweakSystem (registre)
    participant N as nœud
    participant V as variable du jeu
    F->>L: lexèmes : chemin, valeur typée
    L->>S: pour chaque système : préfixe vide ou égal au début du chemin ?
    S->>B: fente typée (+0x1c, +0x28, +0x40…)
    B->>B: recherche par nom (silencieuse si absent)
    B->>N: setter typé (+0x10, +0x18…)
    N->>V: *(ptr) = valeur
```

**[obs]** `NServer::Loader` (table virtuelle `0xba48bc`, hérite de `NFile::Loader`) a ses fentes 6 à 11 (`0x41d2c0`, `0x41d460`,
`0x41d630`, `0x41d7d0`, `0x41d9b0`, `0x41db10`) bâties sur le même modèle : parcours de la liste des systèmes (`0x41dd80`), comparaison de
préfixe (`0x530a10`) puis appel d'une fente typée du système (`+0x1c`/`+0x14`, `+0x1c`/`+0x14`, `+0x28`/`+0x20`, `+0x28`/`+0x20`, `+0x40`,
`+0x2c`). **143 fonctions** construisent un `NServer::Loader` (graphe d'appels) : c'est l'entrée commune des consommateurs de
`.params` (chaînes `Resident|Generic/Params/RigidBodies.params`, `GameLogic/GameplayParameters.params`, etc. dans ces fonctions).
**[inf]** Les six fentes sont les rappels d'un analyseur : un par type de valeur (entier, flottant, booléen, chaîne, tableau…) ;
l'analyseur lui-même (le code qui lit `!directory`, `=`, `;`) n'a pas été localisé **[?]**.

### 6.1 La famille `Oats` : trois sérialiseurs
`Oats::cSerialise` a trois filles **[obs]** (RTTI) : `cSerialiseBIN`, `cSerialiseXML` et **`cSerialiseTweakVar`**. Le nombre de fonctions
du jeu (sous `0xb00000`) qui les construisent **[obs]** : **XML 37**, **BIN 6**, **TweakVar 5**. Les cinq du dernier sont `0x58fb60`
(gestionnaire de pages de debug : lit/écrit `DebugPages`, `Visible`, `CurrentPage`, `ActiveList`, c'est-à-dire **l'état des pages**),
`0x8b4a10`, `0xa08140`, `0xa0a820` et `0xa0aba0` (mélangeur dynamique audio : chemins `Audio/DynamicMixer`). Le sérialiseur de variables
de réglage ne sert donc, côté jeu, qu'à **conserver et restaurer des états d'outil** ; la masse des `.params` livrés passe par le
chargeur ci-dessus **[inf]** (les deux mécanismes partagent le format, mais le code qui les relie n'est pas tracé **[?]**).
L'usage du sérialiseur XML (37 fonctions) est **[?]** : les fichiers `.xml` de timelines de powerplays (`powerplays/timelines/….xml`, noms résolus) en sont un candidat **[inf]**.
Les suffixes `_r`, `_g`, `_b`, `_x`, `_y`, `_frange`, `_xrange`, `_grange` des chaînes `0xbb25b8..0xbb25e0` montrent que couleurs,
vecteurs et courbes enregistrent des **nœuds compagnons** sous `nom_suffixe` **[obs]** pour les chaînes, **[inf]** pour leur usage.

### 6.2 Les 32 « classes ajustables »
32 instanciations du patron `TweakVar::cTweakableClassHelper<T>` (31 classes `GameLogicNew::…` comme `cScoring`, `cLaps`, `cNemesis`,
`cNearMiss`, `cRanking`… plus `InGame::cInGameResources`) dérivent de `cTweakableBase` **[obs]**. **[inf]** Ce sont les « classes à réglages » dont les champs sont les
`RaceSetup/…` (204 chemins littéraux, dont 131 sous `RaceSetup/Scoring/`) : la logique de course est **pilotée par des données**.

---

## 7. Les systèmes de réglage « Catnip » et le rechargement à chaud

`NServer::TweakSystem` a **19 filles directes** dans la RTTI **[obs]** : le registre (`BlimeyTweakSystem`), les éditeurs « Catnip »
(`LiveUpdate::PhysicsEntitiesCatnip`, `PowerplayTimelineCatnip`, `SplitSecondPowerplays::cPowerplayCatnip`, `Triggers::cTriggerCatnip`),
`Lighting::cLightingTweakServer`, `LensFlare::cLensFlareTweakServer`, `Icleparts_Game::cIclepartsTweakSystem`, les serveurs audio
(`cAudioInterfaceTweakServer`, `cAudioTweakServer`, `LLAudio2::FMOD::cLiveUpdateManager`), `LiveUpdateReload::cReloadTweakSystem`,
`NippleRecorder::cNippleRecorder`, `AreaOfEffect::cAreaOfEffectDataBase` et les gestionnaires de caméras (`Tripod::cCameraDataManager`,
`cBehaviorDataManager`, `cCameraSplineDataManager`, `cCameraManager`, `Cameras::cCameraDirector`).

**Le préfixe de chemin** d'un système est un pointeur `.data` copié en `this+4` par son constructeur : `0xd41ee4` →
`Catnip/Lighting/` pour `cLightingTweakServer` (`0x851db0`), `0xd41e5c` → `Catnip/LensFlare/` pour `cLensFlareTweakServer`
(`0x84adf0`) **[obs]**. Le gestionnaire d'éclairage `0x851e00` compare le chemin reçu à ce préfixe (longueur calculée au démarrage par
`0xb86fe0`), puis lit le reste du chemin : c'est un **protocole de messages** `préfixe/champ` + valeur typée, avec fente de
destination dans le système. Les mêmes chemins `Catnip/Audio/Trigger/`, `Catnip/PowerplayTimelines/`, `Catnip/Physics/InteractiveObjects/`
existent comme chaînes **[obs]**.

**La liaison avec un outil externe n'existe pas dans l'exe commercial.** `NServer::TweakInterface` n'a qu'**une** classe dérivée,
`NullTweakInterface` **[obs]**, et les six méthodes du chargeur construisent une interface nulle sur la pile avant de distribuer *en
processus* aux systèmes **[inf]**. La RTTI ne contient que **quatre** classes `NServer` **[obs]** : `Loader`, `TweakInterface`, `NullTweakInterface`, `TweakSystem` (pas de classe de connexion). **[inf]** Les outils de l'époque (éditeur
de lumières, de lens flares, de timelines, de caméras) parlaient aux systèmes par une implémentation réseau de `TweakInterface`
présente dans l'outil et **absente de cette version** ; `NullTweakInterface` assure que le même code de distribution fonctionne
sans réseau.

**Rechargement à chaud.** `LiveUpdateReload::cReloadCommandTyped<T, R>` a trois spécialisations **[obs]** (`cSkydome`,
`cColorCubeManager`, `cEnvironmentPhysicsManager`) et les libellés `Reload Skydome`, `Reload Color Cubes`, `Reload Track Collision
Data`, `Reload Track Language Collision Data` existent comme chaînes référencées par des fonctions du jeu **[obs]**
(`Sectors/Visibility/Reload Map` est un nom de variable enregistré, sans référence directe). **[inf]** Ce sont les actions « recharger depuis le disque » des menus de debug ; elles complètent les variables
(§4 point 3) pour les données lourdes.

---

## 8. Menus et options de debug, famille par famille

| Famille | Contenu observé | Départ | Certitude |
|---|---|---|---|
| `Cheats/…` (4) | `qa_menus`, `CheatEvenInSubmission`, `ShowActiveCheats`, `Freecam_on_2nd_pad` | `qa_menus` faux (BSS) ; `Freecam_on_2nd_pad` vrai (fichier) | [obs] |
| `game_setup/…` (37 dans `0x412fc0`) | `use_dev_menus`, `skip_frontend`, `level`, `game_mode`, `num_players`, `player_vehicle`, `infinite_laps`, `disable_hud`, `tty_streams`, `ForceRussian`, `DemoMode`… | membres d'un objet ; `use_dev_menus` prérempli à **0** | [obs] |
| `QA/…` (13) et actions `QA_*` | `Enable Info Overlay`, `Fake Game Results`, `Increment Lap Count`, `Fill Boost`, `Show Trueskill Data`… | `Enable Info Overlay` vrai (fichier) | [obs] |
| `debug/…` (23) | injection de pannes réseau : `force_lobby_error`, `fail_next_N_quazal_joins`, `room_manager/blacklist_id`… | — | [obs] noms |
| `TrackTivity/Replay/…` (13) | enregistreur d'événements : `Use Keyframed recording`, `Min error distance…`, `Time size of the events buffer (in secs)`, `Force Num Ticks from Replay Inputs` | `enable_TrackTivity` = **1** | [obs] |
| `NetTemp/…` (2) | `FixTickRate`, `TickRateMax` (chapitre 3) | `TickRateMax` = 10 ; `FixTickRate` BSS | [obs] |
| `Profiler/…` (50), `Squeezer/…` (12) | afficheur de profilage à l'écran (`Profiler/Display/…`), compression automatique de la résolution | 6 booléens `Profiler/…` vrais sur 50 noms | [obs] noms |
| `DebugPages/…` (62) | pages d'écran de debug (`DynamicParts/Collision panel`, `Parts table`), mises en page (`Position x`, `Text alpha`…) | — | [obs] noms |
| `DebugCheat_…` (41 actions d'entrée) | caméra libre (`CameraFree*`), ralenti/accéléré, `ShowAIDriveTraces`, `RespotCar`, `AIFullPowerbar` | — | [obs] noms |
| `PCcheat;…` (10 libellés) | déblocage de véhicules « de marque » (`XD Branded Car`, `Euro Livery Pack`…) | — | [obs] noms |

### 8.1 Le menu de debug (`InGameUI::cDebugMenu`)
L'objet est construit par l'initialiseur de l'interface en jeu `0x79aa70` sans autre branche que l'échec d'allocation, à partir du
fichier `UI\InGame\DebugMenu.gfx` **[obs]** ; ce fichier (et `debughud.gfx`) est **livré** dans les archives (`out/resident/ui/…`,
hachage du chemin `0xc08070e0`). Le constructeur de page `0x7fc0d0` ajoute des entrées dont l'ensemble dépend de **`Cheats/qa_menus`**
(drapeau global `0xd8b058`) :

```mermaid
flowchart TB
    A["0x7fc0d0 : construit la page principale"] --> Q{"qa_menus ?"}
    Q -->|"faux : valeur de départ"| D["Select PowerPlay, PowerPlay Debug Rendering,<br/>Select Vehicle, Render Environment Collision,<br/>Select Light Rig, Reset Interactive Bodies"]
    Q -->|"vrai"| QQ["(rien de plus)"]
    D --> C["QA Cheats"]
    QQ --> C
    C --> E["Exit Debug Menu"]
    C -. "autres pages 0x7fc160 / 0x7fc5d0" .-> P["Power Cheat, Track Walker, Car to Car Collisions,<br/>Immune To Area Of Effect, Force Finish on Next Line Cross,<br/>Force All Humans To Finish, Select Trigger"]
```

**[obs]** Les 15 libellés sont référencés par les trois constructeurs de pages `0x7fc0d0`, `0x7fc160`, `0x7fc5d0` ; `qa_menus` n'est
**jamais écrit par du code** (quatre `cmp` dans `0x78acc0`, `0x78ad10`, `0x7fc0d0`, `0x7fc9b0`, et le `push` de l'enregistrement). Donc :
dans la version livrée, `qa_menus` est faux sauf si un outil, un menu ou un fichier le change, et aucun des 1 302 fichiers livrés ne
le contient. La même variable commande, dans `0x78ad10`, la bascule du chemin « sans pas » de la boucle de simulation
(chapitre 3, §5) **[obs]**.

**Ce qui n'est pas établi : l'ouverture du menu à l'écran** **[?]**. Le constructeur a un appelant statique et la page principale
n'en a pas (appel par table virtuelle), l'action d'entrée qui l'ouvre n'est pas identifiée parmi les `DebugCheat_…`, et le rôle de
`game_setup/use_dev_menus` (membre `+0x1078`) n'est lu par aucun accès que j'aie tracé.

---

## 9. Actif en version commerciale, ou code mort ?

| Élément | Verdict | Preuve |
|---|---|---|
| Registre `TweakVar`, nœuds, 1 362 enregistrements statiques | **actif** : exécutés avant `WinMain` | [obs] table d'initialiseurs |
| Variables lues par le jeu (cadence, physique, véhicule, post-traitement…) | **actif** | [obs] chapitres 3 et 4, `docs/19` |
| Lecture des `.params` par le chargeur et les gestionnaires | **actif** | [obs] 143 constructions du chargeur ; [inf] la chaîne complète |
| Valeurs de départ « développeur » vraies (`QA/Enable Info Overlay`, `Freecam_on_2nd_pad`, `Profiler/Display/…`) | **présentes** | [obs] octets du fichier ; leur effet n'est pas tracé [?] |
| Liaison réseau vers les outils (`TweakInterface`) | **absente** : une seule classe, la nulle | [obs] RTTI |
| Table des noms de lexèmes | **morte** : aucune référence | [obs] |
| Sérialiseur `cSerialiseTweakVar` | **actif mais marginal** : 5 fonctions (pages de debug, mélangeur dynamique) | [obs] |
| Sérialiseurs `cSerialiseBIN` (6 fonctions) et `cSerialiseXML` (37 fonctions) | **actifs** ; ce qu'ils lisent n'est pas établi | [obs] / [?] |
| Menu de debug (code et `.gfx`) | **présent et construit** ; accès à l'écran **inconnu** | [obs] / [?] |
| Options `game_setup/…`, `QA/…`, `debug/…` | **présentes**, valeurs de départ « off » en majorité ; mode d'activation inconnu (ligne de commande ? fichier ?) | [obs] noms ; [?] |
| Actions d'entrée `DebugCheat_…` | **chaînes présentes** ; liaison aux touches non vérifiée | [obs] noms |

Une remarque pour la fidélité : **le jeu livré est une version `RELEASE`** (identifiant de build, `fouilles.md` E3) **qui garde ses
outils**. Reproduire l'original, c'est reproduire ce *registre*, ses noms et ses valeurs de départ ; les outils de debug sont, eux, une
**option** (§10).

> **Fouille : le menu de développement dans le binaire de production.** *[obs]* Le jeu est lié en configuration RELEASE le
> 2010-05-05 (`check_dating.py`) et contient pourtant `Cheats/CheatEvenInSubmission`, un menu de debug construit sans condition et
> les actions `DebugCheat_…` (`check_tools.py`). *[ctx]* Sur console, les builds de certification (« submission ») demandaient de
> neutraliser les triches ; garder le code mais piloter son activation par une variable de réglage est une manière de le faire sans
> recompiler. Voir `fouilles.md`.

---

## 10. Conséquences pour la réimplémentation (fidélité d'abord)

| Choix | Comportement de référence | Option moderne (désactivée par défaut) |
|---|---|---|
| Modèle de réglage | registre global de **pointeurs typés** par chemin `A/B/C`, plage informative, setters sans validation | validation et écrêtage |
| Création | paresseuse ; enregistrement statique avant le jeu ; enregistrement dans les constructeurs d'objets | — |
| Nom inconnu à l'écriture | ignoré **sans message** | journal d'avertissement |
| Format `.params` | CRLF ; sept espèces de valeurs ; préfixes `NN;` conservés dans le nom ; `chemin = groupe + "/" + nom` | JSON/TOML en plus, jamais à la place |
| Valeurs de départ | celles de `.data` (188 booléens vrais, 305 faux par BSS…) puis fichiers | — |
| Outils | aucun lien réseau ; `NullTweakInterface` | serveur d'édition à chaud (idée : lien avec l'éditeur de niveaux) |
| Menu de debug | présent, accès inconnu ; `qa_menus` faux | menu activable par une touche ou une option |

---

## Ce que je ne sais pas encore

1. **L'analyseur du format** : le code qui lit `!directory`, `=`, `;` et appelle les six fentes du chargeur n'est pas localisé ; la
   table de lexèmes est morte, donc elle ne le désigne pas. La sémantique exacte des six fentes (entier, flottant…) est [inf].
2. **Le lien entre les `.params` livrés et les nœuds** pour les ~99 % de lignes dont le nom n'est pas un littéral (véhicules,
   caméras, post-traitement) : noms construits à l'exécution, ou gestionnaires de données propres ?
3. **Le chemin d'écriture** d'un fichier (sauvegarde) : l'export des nœuds est lisible, mais l'appelant qui produit
   `valeur (min, max);` n'est pas tracé ; `cSerialiseBIN` / `cSerialiseXML` n'ont pas d'appelant trouvé.
4. **L'ouverture du menu de debug** et le rôle exact de `game_setup/use_dev_menus`, `Cheats/CheatEvenInSubmission`, des actions
   `DebugCheat_…` et d'une éventuelle ligne de commande (rien d'autre que `/revoke` n'a été vu au chapitre 3).
5. **Les valeurs finales** (non seulement de départ) des variables de BSS : initialisées par d'autres fonctions ? Jamais comparées aux
   fichiers.
6. **Les 8 noms** dont la plage de fichier diffère de celle du code : quelle fonction réécrit la plage, et quand ?
7. **Le rôle des 4 053 sites dynamiques** pris un par un (groupes, noms construits) : seuls `0x8df100` (31) et `0x412fc0` (37 noms) sont lus.
8. **Les clés `Catnip/…` côté protocole** : forme exacte des messages, hors lumière (`0x851e00`).

## Checks qui verrouillent ce chapitre
[`specs/checks/check_tools.py`](../../specs/checks/check_tools.py) (67 assertions) : classes et points d'enregistrement typés, disposition
d'un nœud, registre paresseux, verrou, setters sans écrêtage, fentes typées du registre, table d'initialiseurs (4 869 entrées) et
régularité des enregistrements statiques, comptes par point d'entrée (balayage d'octets = désassemblage linéaire), noms littéraux
(1 248 / 1 409 / 2 656), les chiffres cités (groupes, valeurs, plages), correspondance `groupe/nom` ↔ nom enregistré (5 485 lignes, 385 noms), égalité des plages (3 443 / 3 544),
18 noms de lexèmes et table non référencée, grammaire des lignes, espèces de valeurs, ponctuation, famille `Oats`, appelants de
`cSerialiseTweakVar`, 19 filles de `TweakSystem`, interface nulle, préfixes `Catnip`, distribution du chargeur, `Cheats/qa_menus`
(BSS, lectures seules), menu de debug (libellés, construction inconditionnelle, `.gfx` livrés), valeurs de départ (fichier / BSS).

## Faux pas liés à ce chapitre
Consignés dans le rapport de la tâche T20 (numéros attribués par le superviseur dans `docs/erreurs.md`) : (1) la table de lexèmes comptée à 17
entrées au lieu de 18 ; (2) des « valeurs de départ » lues dans le fichier pour des adresses de BSS (au-delà de la partie de `.data`
présente sur disque) ; (3) l'affirmation « seul `cSerialiseTweakVar` est construit par le jeu » écrite avant d'avoir compté les appelants
de `cSerialiseBIN` (6) et `cSerialiseXML` (37) ; (4) un libellé de check qui inversait `min` et `max` de l'export des nœuds ; (5) un
test tautologique (`… or True`) laissé dans un premier jet ; (6) des phrases `[obs]` écrites avant le check qui les mesure (vingt phrases
du premier jet, rattachées ensuite à des assertions).
