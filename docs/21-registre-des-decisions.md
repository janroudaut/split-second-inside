# 21 — Registre des décisions techniques (réponses aux questions des agents)

But du projet : une **réimplémentation fidèle et surtout documentée**. Les détails sont laissés à mon jugement, donc
chaque question technique reçoit ici une réponse, **sa preuve**, son niveau de certitude **[obs]** (mesuré, idéalement par un
check de `specs/checks/`), **[inf]** (inféré) ou **[?]** (inconnu), une **décision** et ce qui reste à vérifier.
Règle de décision : reproduire d'abord le comportement d'origine ; les extensions modernes sont des options désactivées
par défaut.

## Tableau récapitulatif

| # | Question | État | Réponse en une ligne |
|---|---|---|---|
| C1 | `Storage` synchrone via Worker ? | **décidé** | non : async seulement, plus un cache de streaming à interrogation non bloquante |
| C2 | Tester `ss-web` dans un navigateur ; `wasm-bindgen` ? | **en cours** | installé **dans le projet** (`ss/.tools/`, pas global) ; test dans le Chromium local à faire |
| C3 | Chaîne couleur à reproduire | **décidé, valeurs à finir** | HDR → tone mapper « filmic » → conversion de sortie choisie ; réglages lus dans les données |
| C4 | FOV vertical ou horizontal constant ? | **décidé** | largeur constante (calculée pour 16:9) ; FoV donné = angle vertical à 16:9 [obs] |
| C5 | Lien `ss-render` → `ssark` ? | **décidé** | non : une crate `ss-assets` s'intercale |
| C6 | Seuils et mapping des manettes | **résultat important** | le jeu lit les manettes par **DirectInput 8** ; XInput ne sert **qu'aux vibrations** |
| B1 | Que hashent les clés `0x…` ? | ouvert | — |
| B2 | Offsets ×4 et `u64` à mots échangés | **inféré (fort)** | héritage console : données conçues pour des machines gros-boutistes |
| B3 | Variante B de `r0108` | ouvert | — |
| B4 | `.bin` sans `r0108` | ouvert | hypothèse « flux de textures » à tester |
| B5 | Rôle des `SRDS` vides | **résolu [obs]** | le bytecode est dans les `.cxf` : 1 271 / 1 271 |
| B6 | Maillages en demi-flottants hors boîte | ouvert | hypothèse « mise à l'échelle par nœud » à tester |

---

## Votre remarque : « `vs_3_*` et `ps_3_*`, ça fait penser à la PlayStation »

**Réponse : oui, par l'époque, mais ces données-ci sont du D3D9 pur.**
- **[obs]** Les **1 271** fichiers `.cxf` contiennent tous des jetons de version D3D9 `vs_3_0` et `ps_3_0`, et aucun autre
  (`check_cxf_links.py`). Aucun bytecode console (PS3, Xbox 360) n'est présent.
- Le Shader Model 3 est le dénominateur commun de la génération PS3 / Xbox 360 / PC DX9 : c'est pourquoi la chaîne de contenu
  a pu être commune. Le moteur sépare **le schéma** (`RDHS`, indépendant de la plateforme) et **les valeurs** (`IRDS`) du
  **bytecode** (`CXF`, spécifique à la plateforme) : **[inf]** les versions consoles auraient eu le même schéma avec un autre
  bytecode dans le même conteneur.
- Autres traces d'un jeu **multiplateforme** **[obs]** : des champs `VoiceOverPS3` et `VoiceOverXenon` (259 occurrences, dans
  les données de dialogues), un fichier `playerlod_ps3.params` (nom d'un réglage), et dans l'exe des libellés `TEXT_WIN32_*`
  (touches, manette, clavier) qui marquent la branche PC.
- **[obs]** (agent B) Les modèles `r0108` mélangent des champs gros-boutistes (tailles de tampons, `u64` à mots échangés) à
  des champs petit-boutistes : **[inf]** les outils de conversion de contenu produisent des données pensées pour des machines
  gros-boutistes (PowerPC : Xbox 360, PS3) que la branche PC relit avec des échanges d'octets ciblés.

```mermaid
flowchart LR
    AUTH["Outils de création<br/>[?]"] --> SCH["Schéma de shader RDHS<br/>indépendant de la plateforme [obs]"]
    AUTH --> VAL["Valeurs de matériau IRDS<br/>champs par plateforme : VoiceOverPS3, VoiceOverXenon [obs]"]
    SCH --> PCB["Bytecode CXF PC<br/>D3D9 vs_3_0 / ps_3_0, 1271 fichiers [obs]"]
    SCH -.->|"[inf] même schéma"| CON["Bytecode console<br/>absent de ces données"]
    VAL --> LOAD["Chargeur : champs gros-boutistes relus avec échange [inf]"]
    PCB --> LOAD
```

---

## Questions de l'agent C (T8, squelette Rust)

### C1 — `Storage` synchrone via Worker ? **Décision : non**
- **Preuve [obs]** : le jeu d'origine charge par **jobs asynchrones** (`JobStream` : `cJobStreamer`, `cJobChain`, `cJobDataRead`…,
  11 classes) et par des chargeurs audio asynchrones (`cAsyncAudioLoader`) ; les niveaux sont découpés en secteurs
  streamés (`EnvironmentSS`, `docs/15`). Un modèle asynchrone est donc **fidèle** à l'architecture d'origine.
- **Décision** : `Storage` reste **asynchrone** ; le moteur gère un **cache de streaming** : on émet des demandes à l'avance,
  on récupère les résultats par interrogation **non bloquante** (`try_take`), sans jamais attendre dans la boucle de rendu.
  Pas de Worker ni de `SharedArrayBuffer` (donc pas d'en-têtes COOP/COEP), ce qui respecte la règle « pas de threads » de `docs/11`.
- **Certitude** : décision de conception ; la preuve d'architecture est **[obs]**.

### C2 — Test dans un navigateur et `wasm-bindgen` **Décision : installation locale, test headless**
- **Fait [obs]** : `wasm-bindgen-cli 0.2.129` est installé **dans le projet** (`ss/.tools/bin/`, ignoré par git), pas globalement,
  donc conforme au garde-fou « pas d'installation globale ».
- **Plan** : empaqueter `ss_web.wasm`, servir une page statique en local, la charger dans le Chromium 150 déjà présent
  (utilisé par `mermaid-check.sh`) en mode headless et **capturer l'écran** : c'est le seul moyen de vérifier qu'un triangle
  s'affiche. Le WebGPU peut manquer en headless ; le repli WebGL2 est à tester.
- **Reste à faire** : l'exécution du test (tâche T8b).

### C3 — Chaîne couleur **Décision : reproduire la chaîne du moteur, en HDR**
- **[obs]** Le moteur a un tone mapper `SSToneMapper` / `SSFilmicToneMapper` avec **luminance moyenne** (floutée en 4 passes),
  exposition automatique et courbe « filmic » (`Toe`, `Shoulder`). Ses réglages sont des données, **différents selon la zone**
  de post-traitement : par exemple `White Luminance` 0,887 / `Exposure Key` 0,379 / `Exposure Speed` 0,05 pour
  `Area Of Effect`, et 2,398 / 0,551 / 0,074 pour `Crash` ; communs : luminance moyenne min 0,2 et max 5, `Toe` 1,5,
  `Shoulder` 0,3.
- **[obs]** Après le tone mapper, la conversion de sortie se choisit parmi `PWL to sRGB`, `sRGB to sRGB`, `sRGB to TV`,
  `Linear to sRGB`, avec une rampe de gamma matérielle optionnelle (`Lighting/Gamma/Hardware Ramp`,
  `game_setup/enable_gamma_correction`, `force_gamma_as_16`) ; une variante de shader `DeferredNoGamma` existe.
- **[obs]** L'état de sampler `SRGBTEXTURE` n'apparaît **jamais** dans les 51 334 samplers décodés (`docs/17`) : la lecture
  sRGB des textures n'est pas décrite par les matériaux.
- **[?]** La conversion de sortie utilisée **par défaut**, et la formule exacte du tone mapper (dans le bytecode).
- **Décision** : rendu en **flottants 16 bits**, luminance moyenne, tone mapper aux paramètres d'origine, conversion de sortie
  **écrite dans le shader** (pas de dépendance à un format sRGB de surface), rampe de gamma émulée en option désactivée.
  Les formules seront tirées du bytecode `CXF` (désassemblage) : tâche de rendu (T14).

### C4 — FOV vertical ou horizontal constant ? **Décidé : largeur constante, FoV = angle vertical à 16:9** (chap. 4 de la revue)
- **[obs]** Les caméras ont des FoV en **degrés**, de 5 à 90 (`FoVStart` 45 / 60, `FoVEnd` 5 à 60…), pilotés par des
  comportements (`FoVOnSpeedBehavior`, `AutoAdjustPositionForFoVBehavior`, `Cameras/Data/<nom>/DefaultFoV`). L'exe
  n'importe **aucune** fonction de projection D3DX : le moteur construit sa propre matrice.
- **[inf]** Des FoV de 45 à 60° ont un sens comme angle **vertical** (≈ 76 à 91° horizontaux en 16:9) ; comme angle horizontal
  ils seraient très étroits. Convention D3D : vertical.
- **[obs]** Dans le chemin vue[0] (`0x4513e0` → `0x50aaf0`) la largeur de vue vaut `2·tan(fov/2)·16/9` **quel que soit le ratio** ; la hauteur en découle (`/ aspect`). Le FoV de la donnée est donc l'angle vertical d'un écran 16:9 et l'étendue horizontale reste fixe (4:3 : plus de hauteur, 21:9 : moins de hauteur). Détails, portée et inconnues : `docs/revue/04-rendu.md` §1 (`check_render_chain.py`).
- **Décision** : reproduire cette formule comme comportement de référence ; « Hor+ » (largeur × `aspect/(16/9)`) = **option désactivée par défaut**. Inconnu : le choix entre `FieldOfView4To3` et `FieldOfView16To9` à l'exécution.
- **Faux départ à retenir** : `pixelAspectRatio` (chaîne de l'exe) est un champ de la bibliothèque Flash (Scaleform), pas de la
  caméra 3D (erreur n° 59).

### C5 — Lien `ss-render` → `ssark` ? **Décision : non, via `ss-assets`**
- Le rendu ne doit pas connaître le format d'archive. Les lecteurs de formats (`ssark`, `hkx`, parseurs d'`IRDS`/`RDHS`/`r0108`)
  vivent dans une crate d'assets qui produit des **structures prêtes pour le GPU** ; `ss-render` consomme ces structures.
  La phrase correspondante de `docs/11` est corrigée.
- Cela sert la fidélité : les données se décodent exactement comme l'original, et le moteur de rendu reste remplaçable.

### C6 — Seuils et mapping des manettes **Résultat : DirectInput, pas XInput**
- **[obs]** L'exe importe `DirectInput8Create` et, de `XInput1_3.dll`, **une seule** fonction : l'ordinal 3, qui est
  `XInputSetState` (nom vérifié dans la `xinput1_3.dll` de Windows). Il **ne lit donc jamais** l'état via XInput : les manettes
  passent par **DirectInput 8** (message d'erreur `Unable to set Joystick data format`, libellés `TEXT_WIN32_JOYPAD`).
  XInput ne sert qu'aux **vibrations**.
- **[obs]** Les zones mortes standard de XInput (7 849, 8 689 et le seuil de gâchette 30) **n'apparaissent pas** comme constantes
  dans le code : le jeu a ses propres seuils, ou n'en a pas à ce niveau.
- **[obs]** La réponse de la direction est **pilotée par des données** : `LatSensitivity`, `MinLongSensitivity` /
  `MaxLongSensitivity`, courbes `TimeSteeringToSensitivity`, `SkidAngleToSteeringTorqueCurve`, groupe `InputRates` (docs/19). Les
  vibrations aussi : `generic/params/rumble.params` (seuils, quantités de base et proportionnelles, durées par type de
  collision).
- **Conséquence pour votre objectif (manettes Xbox récentes)** : une manette Xbox vue par DirectInput expose ses deux
  gâchettes sur **un seul axe combiné** ; reproduire fidèlement le comportement d'origine impose d'**émuler la couche
  DirectInput** par-dessus XInput (mêmes axes, mêmes plages, gâchettes fusionnées), et non de brancher XInput directement sur
  la logique de jeu. Les vibrations, elles, correspondent déjà à XInput (deux moteurs, grand et petit).
- **Décision** : couche `Input` qui expose le modèle DirectInput d'origine, alimentée par `gilrs` / XInput ; les options
  modernes (gâchettes séparées) sont désactivées par défaut.

```mermaid
flowchart LR
    subgraph ORIG["Jeu d'origine [obs]"]
        DI["DirectInput 8<br/>format joystick"] --> LOGIC["Logique de conduite<br/>courbes de sensibilité (données)"]
        LOGIC --> RUM["Vibrations<br/>XInputSetState, rumble.params"]
    end
    subgraph NEW["Notre couche [décision]"]
        PAD["Manette Xbox récente<br/>XInput / gilrs"] --> EMU["Émulation du modèle DirectInput<br/>axes, plages, gâchettes fusionnées"]
        EMU --> LOGIC2["Même logique de conduite"]
        LOGIC2 --> RUM2["Vibrations XInput"]
    end
```

- **[?]** Les plages et zones mortes réglées côté DirectInput (propriétés du périphérique) : à lire dans le module d'entrée
  (`0x40f000` à `0x410600`, création DirectInput en `0x410550`, vibrations en `0x40fc70`). Tâche T9.

---

## Questions de l'agent B (T6, formats de données)

### B5 — Rôle des `SRDS` toujours vides **Résolu [obs]**
Le bytecode n'est pas dans les `RDHS` : il est dans les **`.cxf`**. Les 1 271 `.cxf` portent en en-tête l'identifiant `0x…` d'un
bloc `RDHS` de **la même archive** (1 271 / 1 271, `check_cxf_links.py`), et tous contiennent du bytecode D3D9 SM3.

### B2 — Offsets de tirage ×4 et `u64` à mots échangés **Inféré (fort) : héritage console**
Voir « Votre remarque » ci-dessus : champs gros-boutistes dans un format par ailleurs petit-boutiste, noms de champs par
plateforme. **[inf]** Un offset exprimé en unités de 4 octets (mots de 32 bits) est cohérent avec cette hypothèse. Pour la
confirmer, il faudrait lire le chargeur de `r0108` dans l'exe (non tracé).

### B1, B3, B4, B6 — **Ouvert** (en cours d'étude)
| Question | Piste retenue | Test à écrire d'abord |
|---|---|---|
| B1 — hash des clés `0x…` | essayer d'autres fonctions de hash (CRC32, FNV, murmur) sur toutes les chaînes de l'exe et des données | intersection de l'ensemble des clés connues avec les hashes calculés |
| B3 — variante B de `r0108` | comparer les en-têtes des 961 fichiers, trouver les champs constants et variables | statistiques par octet de l'en-tête |
| B4 — 5 751 `.bin` sans `r0108` | flux de textures : la taille correspond-elle aux niveaux de mip d'une entrée `SXET` ? | comparer tailles de `.bin` et tailles de mips déclarées |
| B6 — maillages hors boîte | positions en demi-flottants normalisées par une échelle et un décalage du nœud | rapport des étendues et décalage des centres, constant ou non |
