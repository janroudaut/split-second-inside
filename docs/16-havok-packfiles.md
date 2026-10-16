# 16 — Les packfiles Havok 5.5 (`.w57` / `.hkx`)

Tâche T4 : un lecteur Rust autonome des packfiles binaires Havok, puis l'inventaire de ce que contiennent les fichiers du jeu.
Code : crate `hkx/` (lib sans E/S + binaire `hkx-dump`), scripts : `tools/hkx/`.

Légende : **[obs]** observé dans les fichiers (ou par exécution du lecteur), **[inf]** inféré, **[?]** inconnu / non vérifié.
Aucune affirmation sur le code de l'exécutable n'est faite ici : les outils REA n'ont pas été utilisés (session réservée).
Tout ce qui touche `cSSHavokBinaryPackfileReader` reste donc **[?]**.

## 1. Méthode

1. Dénombrement : `find out -name '*.w57' | wc -l` → **193** fichiers [obs] (et non ~295 comme supposé au départ, voir « Erreurs »).
2. Hexdump de plusieurs fichiers, comparaison avec la structure du `hkPackfileHeader` de Havok 5.x connue de mémoire ;
   **chaque champ a ensuite été revalidé par un script sur les 193 fichiers** (`tools/hkx/invariants.py`).
3. Lecteur Rust (`hkx/src/lib.rs`) : en-tête, sections, fixups, noms de classes, objets (via fixups virtuels).
4. Réflexion (`hkx/src/reflect.rs`) : décodage des objets `hkClass` embarqués dans `__types__`, puis décodage générique de tout
   objet de `__data__` à partir de sa classe. Les 193 fichiers se décodent intégralement (cf. §4).
5. Cohérence des valeurs : extraction de tous les `hkpRigidBody` (`hkx-dump --bodies`) et recoupement (masses, frottements, types de mouvement).

## 2. Format établi

### 2.1 Disposition du fichier

```mermaid
flowchart TB
    H["En-tête 0x40 octets<br/>magie, version, layout, contenu, version texte"]
    T["Table des sections<br/>3 x 0x30 octets"]
    S0["Section 0 __classnames__<br/>signature u32, 0x09, nom, 0x00"]
    S1["Section 1 __types__<br/>objets hkClass et hkClassEnum"]
    S2["Section 2 __data__<br/>objets du contenu"]
    F["Fin de chaque section<br/>fixups locaux, globaux, virtuels"]
    H --> T --> S0 --> S1 --> S2
    S1 -.-> F
    S2 -.-> F
```

**En-tête (0x40 octets, little-endian)** [obs, identique sur 193/193 pour tous les champs de structure] :

| Offset | Taille | Champ | Valeur observée |
|---|---|---|---|
| 0x00 | 8 | magie | `57 E0 E0 57 10 C0 C0 10` |
| 0x08 | 4 | `userTag` | 30 (80 fichiers), 1 (69), 5 (44) |
| 0x0C | 4 | version de fichier | 5 |
| 0x10 | 4×u8 | layout : taille de pointeur, little-endian, reusePadding, emptyBaseClassOpt | `4, 1, 0, 1` |
| 0x14 | 4 | nombre de sections | 3 |
| 0x18 | 4 | section du contenu | 2 |
| 0x1C | 4 | offset du contenu dans cette section | 0 |
| 0x20 | 4 | section des noms de classes | 0 |
| 0x24 | 4 | offset du nom de classe du contenu | variable (non utilisé : la racine est retrouvée par fixup virtuel) |
| 0x28 | 16 | version du contenu, texte | `Havok-5.5.0-r1` (193/193) |
| 0x38 | 8 | remplissage | `ff` × 8 |

Les noms des champs viennent de la connaissance de Havok **[inf]** ; les valeurs sont **[obs]**. Le layout est donc 32 bits little-endian :
le lecteur refuse tout autre layout (`Error::Unsupported`).

**En-tête de section (0x30 octets)** [obs] : nom ASCII sur 19 octets + octet `0xff`, puis 7 × u32 :
`absoluteDataStart` (offset de fichier), `localFixups`, `globalFixups`, `virtualFixups`, `exports`, `imports`, `end`.
Les six derniers sont des offsets **relatifs au début des données de la section**. Vérifié : `exports == imports == end` partout,
c'est-à-dire **aucun export ni import** ; les données occupent `[0, localFixups)`.

**Tables de fixups** (zone `[localFixups, exports)`), terminées/complétées par `0xffffffff` [obs, remplissage vérifié sur 193×3 sections] :

| Table | Entrée | Sens |
|---|---|---|
| locale | `(src, dst)` | le mot pointeur à `src` désigne `dst` dans la même section (205 659 entrées, toutes alignées sur 4) |
| globale | `(src, section_dst, dst)` | pointeur vers une autre section (134 743 entrées ; destinations : section 2 → 121 732, section 1 → 12 292 + 719) |
| virtuelle | `(objet, section_noms, offset_nom)` | le mot à `objet` est la vtable ; le type de l'objet est le nom à `offset_nom`. `section_noms` vaut toujours 0 [obs] |

La section 0 n'a aucun fixup ; seules les sections 1 et 2 en ont. Aucune globale ne cible la section 0 [obs].

**Section `__classnames__`** [obs] : suite d'entrées `u32 signature`, octet `0x09`, nom C terminé par `\0`. Les fixups virtuels
pointent sur **le premier octet du nom** (offset de l'entrée + 5). 41 noms dans le plus petit fichier, 117 classes distinctes sur le corpus.

**Objets** [obs] : la liste des objets d'une section = ses fixups virtuels triés. La taille d'un objet n'est pas stockée ; la borne
haute est la distance à l'objet suivant, la taille exacte est `hkClass.objectSize`.
Total : 102 058 objets (9 426 en `__types__`, 92 632 en `__data__`) ; le contenu est toujours l'objet à `(section 2, offset 0)`.

### 2.2 Réflexion `hkClass` (embarquée) [obs]

Chaque fichier embarque dans `__types__` les `hkClass` de toutes les classes qu'il utilise (8 119 `hkClass`, 1 307 `hkClassEnum`).
**Les 117 classes distinctes ont des définitions strictement identiques d'un fichier à l'autre** (comparaison textuelle des membres, 0 divergence).

Layout 32 bits observé (offsets en octets) :

| Structure | Champs |
|---|---|
| `hkClass` | `+0` nom*, `+4` parent*, `+8` objectSize u32, `+0xC` nb d'interfaces (0 sur l'échantillon vu), `+0x10` enums*, `+0x14` nb enums, `+0x18` membres*, `+0x1C` nb membres ; `+0x20` : non examiné [?] |
| `hkClassEnum` (16 o) | `+0` nom*, `+4` items*, `+8` nb items ; `+0xC` non examiné [?] |
| item d'enum (8 o) | `+0` valeur i32, `+4` nom* |
| `hkClassMember` (**24 o**) | `+0` nom*, `+4` classe*, `+8` enum*, `+0xC` type u8, `+0xD` sous-type u8, `+0xE` cArraySize u16, `+0x10` flags u16, `+0x12` offset u16, `+0x14` mot non exploité (0 sur l'échantillon vu) [?] |

Types de membre rencontrés (numérotation Havok 5.5, validée par le décodage de valeurs plausibles) : 1 bool, 2 char, 3/4 int8/uint8,
5/6 int16/uint16, 7/8 int32/uint32, 9/10 int64/uint64, 11 real, 12 vector4, 13 quaternion, 16 qstransform, 18 transform,
20 pointeur, 22 `hkArray` (12 o : pointeur, taille, capacité), 24 enum (sous-type = type de stockage), 25 struct inline,
26 `hkSimpleArray` (8 o), 28 variant, 29 cstring, 30 ulong. Les offsets de membres sont absolus dans l'objet, **ancêtres compris**.

### 2.3 Relations entre classes trouvées

```mermaid
classDiagram
    hkReferencedObject <|-- hkpShape
    hkpShape <|-- hkpBvShape
    hkpShape <|-- hkpBvTreeShape
    hkpShape <|-- hkpShapeCollection
    hkpShape <|-- hkpSphereRepShape
    hkpBvTreeShape <|-- hkMoppBvTreeShapeBase
    hkMoppBvTreeShapeBase <|-- hkpMoppBvTreeShape
    hkpShapeCollection <|-- hkpListShape
    hkpShapeCollection <|-- hkpExtendedMeshShape
    hkpExtendedMeshShape <|-- hkpStorageExtendedMeshShape
    hkpSphereRepShape <|-- hkpConvexShape
    hkpConvexShape <|-- hkpSphereShape
    hkpConvexShape <|-- hkpBoxShape
    hkpConvexShape <|-- hkpCylinderShape
    hkpConvexShape <|-- hkpConvexVerticesShape
    hkpConvexShape <|-- hkpConvexTransformShape
    hkpConvexShape <|-- hkpConvexTranslateShape
    hkReferencedObject <|-- hkpWorldObject
    hkpWorldObject <|-- hkpEntity
    hkpEntity <|-- hkpRigidBody
    hkpWorldObject <|-- hkpPhantom
    hkReferencedObject <|-- hkpMotion
    hkpMotion <|-- hkpKeyframedRigidMotion
    hkpKeyframedRigidMotion <|-- hkpMaxSizeMotion
    hkpRigidBody ..> hkpMaxSizeMotion : motion inline
    hkpRigidBody ..> hkpShape : collidable.shape
```

Hiérarchie lue dans la réflexion [obs]. Conteneurs et contenu :

```mermaid
flowchart LR
    R["hkRootLevelContainer<br/>149 fichiers"]
    P1["hkpPhysicsSystem<br/>racine directe, 44 fichiers"]
    PD["hkpPhysicsData<br/>102 objets"]
    PS["hkpPhysicsSystem<br/>1318 objets"]
    RB["hkpRigidBody<br/>7389"]
    SH["Formes hkp*"]
    UD["Classes maison *ExportUserData"]
    AN["hkaAnimationContainer<br/>hkaSkeleton, spline"]
    R -->|namedVariants| PD
    R -->|namedVariants| UD
    R -->|namedVariants| SH
    PD -->|systems| PS
    P1 -->|rigidBodies| RB
    PS -->|rigidBodies| RB
    RB -->|collidable.shape| SH
    UD -->|rigidBody ou system| RB
    UD -->|animContainer| AN
```

## 3. Résultats chiffrés (corpus complet)

Recoupé par `find` / `tools/hkx/inventory.py` / `tools/hkx/invariants.py` [obs].

- **193 fichiers, 193 parsés sans erreur** (100 %), **193 décodés intégralement** par la réflexion (les 92 632 objets de `__data__` : aucune erreur ;
  test `whole_corpus_parses_and_decodes`). Version de contenu unique : `Havok-5.5.0-r1`.
- Tailles : min 4 656 o, médiane 56 256 o, max 6 276 592 o, total 91 755 840 o (≈ 87,5 Mio).
- Répartition : `resident` 91, `docks` 15, `downtown` 13, `graveyard` 10, `powerplant` 10, `nem_downtown` 8, `nem_graveyard` 10, `nem_storm` 8,
  `nem_training` 8, `nem_warehouse` 7, `airport_test_03` 7, `end_sequence` 6 (somme = 193). Le « 91 packfiles » de `docs/12` correspond à `resident` seul.
- Racine : `hkRootLevelContainer` 149 fichiers, `hkpPhysicsSystem` 44 fichiers. Corrélation `userTag` : 5 ↔ racine `hkpPhysicsSystem` (44/44) ;
  1 et 30 ↔ `hkRootLevelContainer` (69 et 80) [obs] ; sens du tag [?].

Histogramme des classes de `__data__` (objets / fichiers contenant la classe) :

| Classe | Objets | Fichiers |
|---|---|---|
| hkaAnnotationTrack | 27 472 | 14 |
| hkaBone | 26 763 | 14 |
| hkpConvexTransformShape | 12 555 | 20 |
| **hkpRigidBody** | **7 389** | 138 |
| **hkpConvexVerticesShape** | **5 009** | 131 |
| hkpBvShape | 2 007 | 29 |
| hkpSphereShape | 1 577 | 63 |
| hkaAnimationBinding / hkaAnimationContainer / hkaSkeleton | 1 373 / 1 322 / 1 322 | 14 |
| hkaSplineSkeletalAnimation | 1 334 | 14 |
| hkpPhysicsSystem | 1 318 | 138 |
| hkpBoxShape | 1 129 | 45 |
| SingleBody_UD | 288 | 27 |
| HavokMaterialExport / cHavokMeshMaterial | 211 / 211 | 27 |
| hkpMoppBvTreeShape / hkpMoppCode | 210 / 210 | 55 |
| CompoundBody_UD | 112 | 16 |
| hkpPhysicsData | 102 | 102 |
| hkpStorageExtendedMeshShape (+ SubpartStorage) | 91 (+91) | 11 |
| hkpListShape | 66 | 10 |
| hkpExtendedMeshShape | 43 | 43 |
| hkaDeltaCompressedSkeletalAnimation | 39 | 6 |
| hkpCylinderShape | 18 | 18 |
| hkpConvexTranslateShape | 3 | 3 |

Liste complète : `python3 tools/hkx/inventory.py`. Les classes `hkpConstraintInstance`, `hkpAction`, `hkpPhantom` ont leur réflexion
mais **aucune instance** dans les données (0 objet) [obs] : le jeu n'exporte ni contraintes ni phantoms dans les packfiles.

Classes maison (réflexion présente dans les fichiers : `Havok*`, `SingleBody_UD`, `CompoundBody_UD`, `cHavokMeshMaterial`) [obs] :
données d'export d'un outil d'édition : `HavokExportUserData` (enum `eObjectType`), `SingleBody_UD` (famille, cassabilité,
`instanceName`, `bodyIds`, `bodyParentIds`), `CompoundBody_UD`, `HavokAreaOfEffectExportUserData` (impulsions, délai, durée),
`HavokTriggerPhantomExportUserData`, `HavokRespotBoxExportUserData`, `HavokAnimatedSystemExportUserData` (animation liée à un système, `fileName`,
`eventName`, données de volumes englobants), `HavokMaterialExport` (maillage, indices, sommets, matériau). Le rôle de jeu de chacune est [inf] d'après les noms.

### Valeurs décodées (étape 3)

Classes décodées jusqu'aux champs lisibles : `hkpRigidBody` (et ancêtres `hkpEntity`, `hkpWorldObject`, `hkpMotion`, `hkMotionState`),
`hkpConvexVerticesShape`, `hkpPhysicsSystem`, `hkRootLevelContainer`, squelettes/animations `hkaSkeleton`, `hkaSplineSkeletalAnimation`, classes maison.

Cohérence sur les **7 389 corps rigides** [obs] :

- Types de mouvement : `MOTION_BOX_INERTIA` 4 158, `MOTION_KEYFRAMED` 2 316, `MOTION_SPHERE_INERTIA` 871, `MOTION_FIXED` 44.
- **Invariant parfait** : tous les corps keyframed/fixes (2 360) ont une masse inverse nulle ; tous les dynamiques (5 029) une masse finie.
  Masse = 1 / `inertiaAndMassInv.w` : de 1 à 10 000 kg ; 1 kg pour 3 582 corps (valeur par défaut probable [inf]), puis 20 kg (201), 40 (172), 24 (172), 25 (107)…
- Matériau : frottement 0,5 (4 810) ou 1,0 (2 570), quelques 0,95 / 0,405 / 0,198 ; restitution 0,4 (7 383 sur 7 389) ; `responseType` = `RESPONSE_SIMPLE_CONTACT`.
- Formes des corps : `hkpConvexVerticesShape` 4 455, `hkpBvShape` 2 007, `hkpSphereShape` 560, `hkpMoppBvTreeShape` 210, `hkpBoxShape` 129, `hkpCylinderShape` 18,
  `hkpConvexTransformShape` 7, `hkpConvexTranslateShape` 3.
- Positions (translation de `motionState.transform`) : x ∈ [−1906 ; 1432], y ∈ [−260 ; 276], z ∈ [−1136 ; 1682], aucun NaN ; ordre de grandeur
  cohérent avec des niveaux de plusieurs kilomètres [inf]. Beaucoup de corps sont à l'origine (repère local au système) [obs].
- Enums décodés avec leurs noms (`MotionType`, `ResponseType`, `AtomType`, `weldingType` = `WELDING_TYPE_CLOCKWISE`…).
- `hkpConvexVerticesShape` : 5 009 formes, 79 037 sommets au total, médiane 11, max 175 par forme. Les 4 coques `Vs_*` du fichier `resident/455c60cb.w57`
  ont des `aabbHalfExtents` ≈ (1,18 ; 0,63 ; 2,54) m : gabarit d'une voiture (2,4 × 1,3 × 5 m) [inf].
- Les conteneurs nommés `Vs_Environment`, `Vs_Object`, `Vs_Vehicle`, `Core` apparaissent dans 47 fichiers (noms comptés) ; dans `resident/455c60cb.w57`,
  chacun référence une `hkpConvexVerticesShape` : une coque de collision par catégorie [inf, noms seuls].
- Animations (`end_sequence/20ebeb5c.w57`) : `hkaSplineSkeletalAnimation` de 10,0 s, 301 images, `frameDuration` 0,0333 s (30 Hz), 2 pistes, 2 blocs ;
  `referencePose` en 12 flottants (translation, quaternion, échelle) avec quaternion quasi unitaire [obs].
- Champs non significatifs : certains champs de runtime sont du bruit non initialisé (p. ex. `boundingVolumeData.min`, `savedQualityTypeIndex`) [obs] ; ils ne sont pas à interpréter.
- `hkpMoppCode.data` atteint 1 563 136 octets dans un fichier (`airport_test_03/11bfb809.w57`) [obs] : le plus gros contenu du corpus est du bytecode MOPP.

## 4. Test et portabilité

- `cargo test` (dans `hkx/`) : 4 tests sur de vrais fichiers de `out/` — en-tête/sections/comptes d'objets de `resident/_unnamed/42ad6018.w57`
  (40 corps, 28 convexes, 37 `hkClass`), décodage d'un `hkpRigidBody` (frottement 0,5, restitution 0,4, `MOTION_SPHERE_INERTIA`, masse 1 000), rejet d'entrées
  tronquées / magie fausse, et **parse + décodage de tous les `.w57` du corpus** (≈ 9 s en debug). Les tests échouent (panique) si `out/` est absent.
- `cargo check --lib --target wasm32-unknown-unknown` : OK (lib sans E/S, sans dépendance).
- Outils : `hkx-dump [--reflect | --decode CLASSE [--max N] | --verify | --bodies] fichiers…`, `tools/hkx/inventory.py`, `tools/hkx/invariants.py`, `tools/hkx/explore.py` (hexdump annoté de fixups, exploration).

## 5. Limites

- Décodage d'objets : pas de suivi automatique des pointeurs (affichés `->section:offset`). Un type de membre non géré serait rendu `Unsupported` ; `hkx-dump --verify` signale aussi ces cas et n'en trouve **aucun** sur les 193 fichiers [obs]. Le contenu des blobs reste non interprété.
- Le lecteur ne gère que version de fichier 5, pointeurs 32 bits, little-endian.
- Les blobs (`hkpMoppCode.data`, `hkaSplineSkeletalAnimation.data`, sommets de maillage) sont lus comme tableaux de valeurs ; leur sémantique n'est pas décodée.

## Erreurs

| Quoi | Cause | Correction |
|---|---|---|
| La consigne annonçait ~295 `.w57` | chiffre non recoupé | `find out -name '*.w57' | wc -l` = 193 ; somme par dossier = 193 ; `docs/12` (91) = dossier `resident` seul |
| Première réflexion illisible : après le 1er membre, noms vides et types 0 | `hkClassMember` supposé de 20 octets (3 pointeurs + 8 octets) | taille réelle 24 octets (mot final supplémentaire), constatée en lisant l'espacement des noms dans le hexdump ; tout se décode ensuite |
| `explore.py` plantait (`unpack_from` hors tampon) | lecture de la table de fixups jusqu'à la borne sans vérifier qu'une entrée entière (12 o) tient dans la zone remplie de `ff` | condition `p + 4n <= fin` (même garde côté Rust) |
| Premières statistiques de frottement/restitution fausses | mauvais indices de colonnes dans mon script d'agrégation (j'ai lu y et z) | colonnes recalculées d'après l'en-tête TSV ; chiffres de §3 issus de la 2e passe |
| 8 161 lignes au lieu de 7 389 corps | les lignes d'en-tête de `hkx-dump` étaient mélangées à la sortie TSV | filtre sur les lignes `out/` à ≥ 9 colonnes ; recoupé avec l'histogramme d'objets (7 389) |
| Un essai de lecture a visé un `.bin` (`ERREUR tronqué`) | `ls | head -1` avait choisi un fichier non `.w57` | sans conséquence ; les scripts filtrent sur `*.w57` |
| `decode_object` d'une classe sans réflexion donnait une structure vide silencieuse | `all_members` renvoie vide pour une classe inconnue | erreur explicite `classe X sans réflexion` ; permet à `--verify` de prouver la couverture |

## Questions

1. Sens du `userTag` (1, 5, 30) : corrélation avec la racine seulement. Se contente-t-il de distinguer des « types de contenu » côté `cSSHavokBinaryPackfileReader` ? [?]
2. Contenu du mot final de 4 octets de `hkClassMember` et du champ `hkClass+0x20` (valeurs par défaut `m_defaults` ?) : non examinés systématiquement [?].
3. `cSSHavokBinaryPackfileReader` ajoute-t-il des vérifications ou des traitements (relocation maison, versionnage) par rapport à ce lecteur ? À lire dans l'exe quand REA sera disponible [?].
4. Que signifie la masse 1 kg pour 3 582 corps dynamiques (valeur par défaut d'export, ou masse recalculée à l'exécution) ? [?]
5. Format interne du bytecode `hkpMoppCode` et des blocs `hkaSplineSkeletalAnimation.data` : nécessaire pour reproduire collision de terrain et animations ; non décodé [?].
6. Les noms de corps de forme `1265033353.-593453470,…` (corps `hkpBvShape` des niveaux) : couples d'identifiants ? Lien avec les `bodyIds` de `SingleBody_UD` [?].
7. Les 44 corps `MOTION_FIXED` et les 2 316 keyframed : qui les déplace à l'exécution (animation `HavokAnimatedSystemExportUserData`, Powerplays) ? [?]
8. Valeurs de l'enum `eObjectType` (type d'objet exporté) et mapping vers les classes de gameplay de la couche maison (docs/13) [?].
