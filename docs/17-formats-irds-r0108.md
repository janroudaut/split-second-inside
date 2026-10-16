# 17 — Formats `IRDS`, `RDHS` et `r0108`

Décodage **à partir des seules données extraites** (`out/`), sans exécutable ni Ghidra. Parseurs : `tools/formats/`
(`irds.py`, `rdhs.py`, `r0108.py`, `link_streams.py`, `relations.py`). Mesures brutes : `analysis/formats/mesures.txt`.

**Niveaux de certitude** : **[obs]** mesuré par un check exécutable de `specs/checks/` (tableau § 9) ; **[inf]** inféré ou mesuré seulement par un script hors check (`analysis/formats/mesures.txt`) ; **[?]** inconnu.

## 1. Résumé

| Format | Fichiers | Taux de parsing (mesuré) | Ce que c'est |
|---|---|---|---|
| `IRDS` | 3 899 | 3 899 / 3 899 analysés, tous octets consommés, invariants respectés **[obs]** | instances de matériau : valeurs des paramètres d'un shader |
| `RDHS` | 1 274 | 1 274 / 1 274, tous octets consommés, invariants respectés **[obs]** | schéma d'un programme de shader : paramètres, samplers, entrées de sommet |
| `r0108` | 12 346 | variante A 11 385 / 12 346 (92,2 %), variante B 961 non analysée **[obs]** | modèle 3D découpé en parties (index + sommets + boîtes) |

- Relations établies entre fichiers : IRDS → RDHS (100 %), IRDS → textures SXET (99,8 %), r0108 → IRDS (99,85 % à 100 %
  selon la famille), r0108 `.static` → `.bin` du `.stream` par une règle de nom (4 220 / 4 220 externes) **[obs]**.
- **Géométrie extraite** : 298 400 maillages (flux internes + flux externes des `.static`) ;
  la boîte de l'union des maillages égale la boîte de l'en-tête (écart < 0,5 % de la diagonale) pour 11 021 / 11 265
  modèles (97,8 %) **[obs]**. Pieds [1,0,0,P,0] : 7 100 / 7 139 ; [1,1] : 4 220 / 4 246 **[obs]**. Exemples visualisables : `analysis/formats/*.obj` et `*.png`.
- Ce qui reste **[?]** : voir § 8.

## 2. Méthode

1. Statistiques structurelles (magies, tailles, mots de tête, motifs répétés) : voir § 3 à 5.
2. Une hypothèse à la fois, chaque parseur strict (il lève une erreur si la structure diffère) ; les échecs ont guidé
   les corrections (§ 10).
3. Chaque lien entre fichiers est **mesuré** (jamais supposé 1-pour-1) : voir § 6.
4. Validation numérique indépendante : pour `r0108`, les boîtes englobantes écrites dans le fichier servent de vérité
   terrain pour les sommets décodés. Pour les noms, la relation de hash `h*31+c` (voir `docs/03`) est testée par
   recherche d'une constante commune (§ 6.3).

Corpus (`out/`, ext. déduite de la magie) **[obs]** :

| Type | Nb | Taille min / médiane / max (octets) | Total |
|---|---|---|---|
| irds | 3 899 | 20 / 2 106 / 777 656 | 16,8 Mo |
| rdhs | 1 274 | 260 / 6 894 / 420 754 | 21,9 Mo |
| r0108 | 12 346 | 180 / 24 200 / 9 544 342 | 1 479,7 Mo |

Répartition par famille d'archive **[inf]** : r0108 = 8 424 dans les `.static`, 2 635 powerplays, 923 resident, 364
archives de niveau ; irds = 2 635 powerplays, 924 resident, 340 niveaux, **0** dans les `.static`.
Nombres de fichiers **non appariés 1-pour-1 globalement** (3 899 irds contre 12 346 r0108) ; l'appariement par nom
n'existe que dans certaines familles (§ 6.3).

## 3. `IRDS` : instances de matériau

### 3.1 Disposition **[obs]**

```mermaid
flowchart TB
  H["IRDS · 8 · SSNI · nrec"] --> R["nrec enregistrements"]
  R --> E["ESNI"] --> S["PAMS (optionnel)"]
  subgraph REC["enregistrement"]
    K["clé u32"] --> N1["str unnamed"] --> N2["str 0x........ (nom du bloc RDHS)"]
    N2 --> G0["groupe 0 : n0, nvec0, n0 paramètres (VS)"]
    G0 --> G1["groupe 1 : n1, nvec1, n1 paramètres (PS)"]
    G1 --> G2["0, nsamp, nsamp samplers"]
  end
  R --- REC
```

- Chaînes : `u32 longueur` (NUL compris) + octets + **`longueur % 4` octets nuls** de remplissage (vérifié sur les
  42 947 enregistrements ; le remplissage n'est pas un alignement absolu).
- Paramètre : `str nom, u32 2, u32 id, u32 count, 4*count f32` ; `count` vaut 1 (131 742 fois) ou 2 (1 964 fois) ; la
  somme des `count` d'un groupe est égale au second mot du groupe (`nvec`) : 100 %.
- Ids : groupe 0 de 68 à 111 et au-delà, groupe 1 de 100 à 124 **[inf]** (registres de constantes VS / PS **[inf]**).
- Sampler : `str nom, u32 3, u32 slot, u32 hash de texture, u32 8, 8 × (état, valeur)` ; slots 10 à 15 ; états
  `{0,1,2,4,5,6,7,9}` toujours dans cet ordre ; valeur de l'état 7 : `0` ou le flottant −1,0 (65 cas) **[inf]**.
  Lecture **[inf]** : clés = `D3DSAMP` − 1 (0..2 adressage U/V/W, 4/5 filtres mag/min = 2 ou 3, 6 filtre mip, 7 biais
  de LOD, 9 anisotropie 1/4/8) ; le sens exact des valeurs d'adressage reste **[?]**.
- Queue `PAMS` (628 fichiers) : `version 1, n, nsub`, puis `n × (clé, nsub × clé)` ; les `n` clés d'entrée sont toujours
  des clés d'enregistrements du même fichier (628 / 628). Les `nsub` valeurs listent des clés de variantes par passe
  (0 = aucune) **[inf]**.
- 100 % des enregistrements ont la classe `unnamed` ; l'entier constant `8` de l'en-tête n'est pas interprété **[?]**.

### 3.2 Ce que désigne le nom `0x…` **[obs]**

Les 1 722 noms distincts sont **tous** des noms de blocs `RDHS` de la même archive (42 947 / 42 947 enregistrements).
L'enregistrement fournit les valeurs du schéma : son groupe 0 est identique au groupe B du bloc, son groupe 1 au
groupe D, ses samplers à S4 (42 947, 42 947 et 42 931 cas sur 42 947). Les ids `0x…` ne sont donc ni des hashes de
fichiers ni des ids de matériaux, mais des **noms de programmes de shader**.

## 4. `RDHS` : schéma d'un programme de shader

### 4.1 Disposition **[obs]**

```mermaid
flowchart TB
  A["RDHS · version 6 · nblocs"] --> B["bloc × nblocs"]
  B --> Z["DNE (terminateur)"]
  subgraph BLK["bloc"]
    N["str nom (0x, 1x, 2x, 3x, 4x)"] --> BR["BRDH"]
    BR --> P["4 groupes de paramètres A B C D : n, nvec, n × id, count, nom"]
    P --> S["4 listes de samplers S1..S4 : n, n × slot, nom"]
    S --> I["entrées de sommet : n, n × nom, fmt, usage, index"]
    I --> ER["ERDH"] --> SD["2 × SRDS 0 ERDS"]
  end
  B --- BLK
```

- 36 987 blocs (4 650 noms distincts). Le chiffre en tête du nom est la variante : `0` et `2` 13 542 fois chacun,
  `1`, `3`, `4` 3 301 fois chacun **[inf]** ; sens de la variante (passe ?) **[?]**.
- Les marqueurs d'octets sont des FourCC lus à l'envers : `BRDH`=HDRB, `ERDH`=HDRE, `SRDS`=SDRS, `ERDS`=SDRE,
  `RDHS`=SHDR, `SSNI`=INSS, `ESNI`=ENSS, `PAMS`=SMAP **[inf]**.
- Les sections `SRDS` sont **toujours vides** (0) dans les 1 274 fichiers ; leur rôle probable (bytecode) est **[?]**.
- Les groupes : ids observés A 68–100, B 68–112, C 100–108, D 100–124 ; S1 ne contient que le slot 3, S2 est toujours
  vide, S3 et S4 slots 10 à 14 / 10 à 15 **[obs]**. Rôles **[inf]** : A et C = paramètres liés par le moteur, B et D =
  paramètres propres au matériau (confirmé par la comparaison avec IRDS, § 3.2), S1 = texture de sommet.
- Entrées de sommet : `pos` (fmt 3, usage 0), `uv` (fmt 2, usage 5), `color` (usage 10), `indices`, `uv2_tangent` (usage 6),
  `uv2_binormal` (usage 7)… `usage` est un `D3DDECLUSAGE` **[inf]** ; `fmt` est un code maison **[?]**.

## 5. `r0108` : modèles

### 5.1 Variantes **[obs]**

Mot 0 = `0x00080001` (12 346 / 12 346). Mot 1 vaut `0x10` pour **11 385** fichiers (variante A, analysée) ; les **961**
autres (variante B : mot 1 = 100 à 988, mot 3 = `0x10`) contiennent aussi des noeuds `0x88888888`, des enregistrements de
passe et des descripteurs de tampon, mais leur en-tête diffère et n'est pas décodé **[?]**.

### 5.2 Disposition de la variante A **[obs]**

```mermaid
flowchart TB
  H["en-tête 0x10 : 0x00080001, 0x10"] --> D["ndecl + déclarations de sommets"]
  D --> NT["nnoeuds + offsets des noeuds"]
  NT --> RT["racine (multiple de 16) : 4 paires (n, ptr)"]
  RT --> ND["noeuds 0x50 : 0x88888888, min, max, sphère, liaison"]
  RT --> DR["tirages 16 o : (nb indices, offset)"]
  RT --> BU["tampons 28 o : offset, taille, stride, nb sommets"]
  RT --> BO["bornes 0x40 : sphère, min, max + enregistrements de passe"]
  BO --> EN["entrées 32 o : noeud, décl, clé de matériau"]
  ND -->|liaison| DR
  ND -->|liaison| BU
  BU --> ST["flux : tampon d'indices puis tampons de sommets"]
  EN -->|clé| IR["IRDS"]
```

- **Déclaration** : `stride, 0, n, n × (stream, offset, type, usage, index)` avec `type` D3DDECLTYPE (2 = FLOAT3,
  8 = UBYTE4N, 15 = FLOAT16_2, 16 = FLOAT16_4) et `usage` D3DDECLUSAGE (0 position, 5 texcoord, 6 tangent, 7 binormal) ;
  93 signatures distinctes ; la plus fréquente : stride 24, FLOAT3 + FLOAT16_2 + 2 × UBYTE4N (151 791 déclarations).
- **Racine** : 4 paires `(compte, ptr)`, `ptr` relatif à la racine. L'ordre varie d'un fichier à l'autre ; le code les
  classe par contenu : `ptr = 0x30` = bornes, enregistrements de 28 octets valides (`taille ≥ stride × nb` et `< + 16`)
  = tampons, enregistrements de 16 octets `[0, n, 0, off]` = tirages.
- **Noeud** (0x50 octets) : marqueur `0x88888888`, `min` (xyz, w = 1), `max`, centre + rayon, pointeur de liaison en +0x40.
  299 460 noeuds, 299 444 liés (check) **[obs]**.
- **Liaison** (16 octets) : `[0, ptr tirage, ptr tampon, 4]`. Elle désigne exactement le tirage et le tampon de sommets ;
  `tirage == indice du noeud` pour 299 261 des 299 444 noeuds liés (99,94 % ; 183 exceptions) **[obs]**.
- **Tirage** : `u64` stocké en deux mots (poids fort d'abord) ; `compte` = nombre d'indices u16 ; l'offset est exprimé
  ×4 : offset en octets dans le tampon d'indices = `offset / 4` **[inf]** (unité curieuse, **[?]** pourquoi).
- **Tampon** : `[0, offset, taille, stride, nb sommets, 0, 0]` ; le plus petit offset est la taille du tampon d'indices.
- **Bornes → enregistrements → entrées** : chaque élément de bornes pointe vers des enregistrements de passe
  `(ptr, 0, −1, compte, 0, 0, 0, clé de passe, 0)`, eux-mêmes vers des entrées `(…, ptr noeud, …, indice de décl,
  clé de matériau, …)`. La clé de matériau est la clé d'un enregistrement IRDS (§ 6). Clés de passe les plus fréquentes :
  `0xf7748979` (213 667 entrées), `0x800c69b3`, `0xd926c6b4`, `0xebff0f9c` ; 19 clés distinctes. Ce sont probablement
  des hashes de noms de passes **[inf]**, non retrouvés (aucun nom des exports `analysis/` ne donne ces hashes **[inf]**).
- **Flux** : tampon d'indices (u16, listes de triangles) puis tampons de sommets, aux offsets des tampons.
  - *Interne* : ajouté à la fin du fichier, précédé du pied `[1, 0, 0, P, 0]` (`P` = taille du flux) : 7 139 fichiers
    (dont 4 915 dans les `.static` et resident) **[inf]**.
  - *Externe* : le fichier se termine par `[1, 1]`, le flux est dans un `.bin` (§ 6.2) : 4 220 fichiers avec `.bin`.
- **Sommets** : position FLOAT3 (stride 24 etc.) ou FLOAT16_4 (3 premiers demi-flottants) à l'offset de la déclaration.
  Les autres attributs (uv, tangentes) sont reconnus par la déclaration mais **non décodés**.
- `X` (mot non nul juste avant la racine) = longueur du fichier statique − racine − 20 (flux interne, 7 043 / 7 082) ou
  − 8 (externe, 4 220 / 4 251) **[inf]**.

### 5.3 Couverture d'octets (variante A, 11 385 fichiers, 1 240 560 498 octets) **[inf]**

Couverture **structurelle** (un octet est « décodé » s'il appartient à un champ lu par le parseur ; sa signification
n'est pas pour autant connue : mots à zéro des noeuds et entrées, par exemple).

| Catégorie | Octets | Part |
|---|---|---|
| flux interne (index + sommets, non vérifiés octet par octet) | 1 154 280 942 | 93,05 % |
| décodé (en-tête, déclarations, racine, noeuds, tirages, tampons, bornes, passes, entrées, pieds) | 74 890 444 | 6,04 % |
| descripteurs de tampon reconnus (signature `0x02000020 0x01000000`, non décodés) | 9 581 984 | 0,77 % |
| plages de zéros ≥ 8 octets | 1 797 454 | 0,14 % |
| **inconnu** | **9 674** | **0,0008 %** |

8 998 fichiers (79,0 %) n'ont aucun octet inconnu ; les 11 385 en ont 64 ou moins.

### 5.4 Géométrie : validation **[obs]**

- Check `check_r0108_format.py` (flux internes et flux externes des `.static`) : 298 400 maillages décodés sur 298 516 tirages ;
  **297 145 (99,58 %)** ont ≥ 95 % de leurs sommets dans la boîte de leur noeud (+5 %) **[obs]**. Hors check : les ≈ 1 250
  maillages internes hors boîte sont surtout (84 %) de moins de 30 triangles, en demi-flottants ; cause **[?]**.
- Boîte de l'union des maillages contre boîte de l'en-tête (`tools/formats/validate_bbox.py`) : 11 265 modèles comparés,
  11 021 (97,8 %) à moins de 0,5 % de la diagonale (check) **[obs]** ; hors check : 11 254 à moins de 5 %, écart médian 0.
- Exemples (`analysis/formats/`) :
  - `downtown_001c0f98.obj/.png` : 12 parties, 13 199 sommets, 9 149 triangles ; boîte `[-27,00 -12,51 -152,12]`..
    `[25,83 9,34 67,56]` contre `[-27,01 -12,51 -152,12]`..`[25,83 9,34 67,57]` dans l'en-tête ; rendu : tablier de route
    sur piliers régulièrement espacés **[inf]**.
  - `docks_000ecb73.obj/.png` : 88 parties, 21 493 triangles, boîte identique à l'en-tête ; rendu : pylône à haute
    tension, palmiers, panneau publicitaire **[inf]**.
  - `docks_008973fe.obj/.png` : 70 parties, 13 205 triangles.
- Limite : le rendu est filaire, sans matériaux ; quelques triangles dégénérés (≈ 10 % dans `downtown_001c0f98`).

## 6. Relations entre fichiers

### 6.1 Références internes (mesurées par `tools/formats/relations.py`) **[obs]**

| Lien | Résultat |
|---|---|
| nom d'un enregistrement IRDS → bloc RDHS de la même archive | 42 947 / 42 947 |
| groupes 0 / 1 / samplers d'un IRDS = groupes B / D / S4 du bloc | 42 947 / 42 947 / 42 931 |
| hash de texture d'un sampler → entrée de table SXET (hash en `0x2c + 0x40·k`, suivi de `0x0000ffff`) | 51 240 / 51 334 (99,8 %), dont 27 249 dans la même archive |
| clé de matériau r0108 → clé d'enregistrement IRDS (archives `.static`) | 251 123 / 251 501, dans l'archive du niveau |
| idem (archives de niveau, powerplays, resident) | 30 840 / 30 840, 16 362 / 16 362, 8 317 / 8 323 |

### 6.2 Flux : règle de nom `.static` → `.stream` **[obs]**

Le nom d'une entrée est `h = h*31 + c` sur le chemin (`docs/03`). Pour les paires (r0108 statique, `.bin` valide par
géométrie) des 3 062 cas non ambigus d'une première passe heuristique, la relation
`stem_bin = stem_static × 31⁷ + 0x4c33f52e (mod 2³²)` est vraie **sans exception**, et `0x4c33f52e` est exactement le
hash de la chaîne `.stream` : le `.bin` s'appelle *chemin du modèle + « .stream »*. Appliquée à tous les r0108 externes
des `.static` : **4 165 / 4 165** ont leur `.bin` ; avec les 55 modèles externes de resident (même règle), 4 220 / 4 220 ont un
`.bin` dont la taille de charge (en-tête `0, taille, 0`) est cohérente avec les tampons (fin des tampons − 40 ≤ taille ≤ fin),
et 4 219 / 4 220 modèles ont ≥ 80 % de leurs tirages validés (169 385 maillages, tous ≥ 95 % dans leur boîte). Parmi les 10 010 `.bin` des niveaux et resident, 5 751 n'ont pas de r0108 :
ils n'ont pas l'en-tête `0, taille, 0` (autre type de flux, p. ex. textures) **[?]**.

### 6.3 Noms de fichiers par hash **[obs]**

| Famille | Relation (`B = A × 31^k + c`) | Appariés |
|---|---|---|
| niveaux et resident : rdhs → irds | k = 3, c = `0xfffd1f99` | 1 260 / 1 268 (les 11 niveaux : 100 %) |
| powerplays : irds → r0108 | k = 2, c = `0x56313` | 2 624 / 2 635 |
| resident : r0108 → irds | k = 5, c = `0x39d5cd34` | 915 / 923 |

Chaque IRDS d'un niveau a donc un RDHS de même chemin de base (à l'extension près), et chaque modèle r0108 d'un
powerplays un IRDS de même chemin. Les extensions d'origine ne sont pas retrouvées (**[?]**). Les 8 424 r0108 des `.static`
n'ont **pas** d'IRDS de même nom : ils référencent ceux de l'archive de niveau par clé de matériau (§ 6.1).

### 6.4 Graphe des relations **[obs]**

```mermaid
flowchart LR
  RDHS["RDHS (schéma de shader)"]
  IRDS["IRDS (valeurs du matériau)"]
  SXET["SXET (textures, table de hash)"]
  R["r0108 (modèle)"]
  BIN[".bin du .stream (flux)"]
  IRDS -->|"nom 0x... = nom de bloc (100 %)"| RDHS
  IRDS -->|"hash de texture (99,8 %)"| SXET
  R -->|"clé de matériau (99,85 %+)"| IRDS
  R -->|"nom + '.stream' (4 220 / 4 220)"| BIN
  RDHS -.->|"même chemin de base (niveaux)"| IRDS
```

### 6.5 Flux niveau → secteurs → ressources **[inf]**

```mermaid
flowchart TB
  LVL["niveau NOM"] --> ARK["NOM.ark : IRDS, RDHS, CXF, SXET"]
  LVL --> ST["NOM.static.ark : r0108 (modèles)"]
  LVL --> SM["NOM.stream.ark : .bin (index + sommets)"]
  ST -->|"clé de matériau"| ARK
  ST -->|"chemin + .stream"| SM
  ARK --> SH["programme de shader : RDHS + CXF"]
  SM --> SEC["secteurs EnvironmentSS (docs/15)"]
  ST --> SEC
```

Le rattachement aux classes `cSectorModel` / `cStreamModelResource` reste une inférence (nom des classes, `docs/15`).

## 7. Reproduire

```bash
python3 tools/formats/irds.py            # 3899/3899
python3 tools/formats/rdhs.py            # 1274/1274
python3 tools/formats/r0108.py           # variante A / B
python3 tools/formats/cover_all.py       # couverture d'octets
python3 tools/formats/validate_bbox.py   # boîtes
python3 tools/formats/relations.py       # relations
python3 tools/formats/link_streams.py analysis/formats/r0108_stream_links.json
python3 tools/formats/export_obj.py <fichier.r0108> <sortie.obj>
```

## 8. Non décodé

- Variante B de r0108 (961 fichiers) ; descripteurs `0x02000020…` (champs de la ligne : un mot semble en gros-boutiste) **[?]**.
- Attributs de sommet autres que la position (uv, normales, tangentes) : non extraits.
- Sens des clés de passe et des hashes de noms ; extensions d'origine ; valeurs d'adressage des samplers.
- Format des 5 751 `.bin` sans r0108 ; fichiers `.cxf` (leur nom est celui de 106 blocs RDHS, 1 271 fichiers).
- Unité des offsets de tirage (×4) et rôle des mots nuls des noeuds / entrées.

## 9. Checks exécutables (`specs/checks/`)

Chaque affirmation `[obs]` ci-dessus est mesurée par l'un de ces checks sur **tout** le corpus (durée totale ≈ 1 min 30) :

| Check | Affirmations mesurées | Effectifs |
|---|---|---|
| `check_irds_format.py` | 3 899 fichiers, tous parsés, aucun octet restant, constante 8, `nvec` = somme des `count`, 8 états par sampler, classe `unnamed`, SMAP | 3 899 fichiers, 42 947 enregistrements, 628 SMAP |
| `check_rdhs_format.py` | 1 274 fichiers, version 6, `nvec`, S1 = slot 3, S2 vide, slots 10..15, entrée `pos`, noms `<0-4>x…` | 36 987 blocs, 4 650 noms |
| `check_r0108_format.py` | magie, variantes A/B, boîtes, liaisons, pieds, règle de nom `.stream`, en-tête et taille des `.bin`, maillages dans leur boîte, boîte de l'union | 12 346 fichiers, 299 460 noeuds, 298 516 tirages |
| `check_formats_links.py` | IRDS → RDHS, groupes B/D/S4, textures SXET, clés de matériau, noms de fichiers par hash | 42 947 enregistrements, 51 334 samplers, 298 000+ références |

Historique des raffinements dans le docstring de chaque check (ex. l'hypothèse « tirage = indice du noeud toujours » a
échoué sur 183 noeuds et est devenue « ≥ 99,9 % »). Hors checks (donc **[inf]**) : couverture d'octets (`cover_all.py`),
statistiques de familles, ids, états de sampler, `X`, signatures de déclaration.

## 10. Erreurs

| Quoi | Cause | Correction |
|---|---|---|
| `python3 -I` sur mes scripts : `ModuleNotFoundError: common` | `-I` retire le dossier du script du chemin | `-I` réservé aux scripts qui lisent des données non fiables ; mes parseurs sont lancés sans |
| IRDS : « 11 octets nuls » après un nom, puis lecture fausse | le remplissage n'est pas fixe | remplissage = `longueur % 4` (vérifié, 100 %) |
| IRDS : groupes lus `(n, n)` : 500 fichiers en échec | le second mot est le nombre de vec4, pas un doublon | lecture `(n, nvec)`, invariant mesuré à 100 % |
| RDHS : 5 groupes + 2 listes de samplers, puis terminateur `END\0` inversé | mauvais décompte, mauvais sens de lecture | 4 groupes + 4 listes ; terminateur `DNE\0` : 0 → 1 274 fichiers |
| r0108 : taille de tampon lue en petit-boutiste, `u64` lu en gros-boutiste | champs mixtes, mots échangés | taille en gros-boutiste ; `u64` = deux mots, poids fort d'abord |
| r0108 : positions « à l'octet 10 » du sommet | limites de tampon fausses, tirages mal décodés | positions à l'offset de la déclaration (≥ 99 % dans la boîte) |
| r0108 : tampon de sommets choisi par stride puis par score de boîte | liaison explicite non trouvée | liaison du noeud (+0x40) ; le score devient une validation indépendante |
| r0108 : une seule entrée de « bornes » lue, 4 232 fichiers sans membre | l'élément peut être répété (compte > 1) | tous les éléments lus |
| SXET : table vide, constante `0xffff0000` | mauvais mot (c'est `0x0000ffff`) | corrigée : 99,8 % de références retrouvées |
| Lien `.static` → `.stream` par la taille : 1 103 cas ambigus | taille non discriminante | règle de nom `hash(chemin + '.stream')` : 100 % |
| Check r0108 : « tirage == indice du noeud » échoue (299 261 / 299 444) | hypothèse trop forte | affirmation corrigée à 99,94 % (183 exceptions), check non affaibli |
| `common.py` des parseurs en conflit avec `specs/checks/common.py` | même nom de module | parseurs : `fcommon.py` |
| Fichiers temporaires `rdhs/cxf/irds.txt` écrits dans `/home/jroudaut/tmp_dir` (hors zones autorisées) | commande de comparaison de listes | supprimés aussitôt (le `refl.txt` voisin n'est pas à moi, non touché) |
| Sortie JSON de `link_streams.py` redirigée dans `mesures.txt` (825 Ko) | argument `/dev/stdout` | log régénéré avec le JSON dans son propre fichier |

## 11. Questions

1. Que sont les clés de passe (`0xf7748979`…) et les clés/ids `0x…` : quel nom a-t-on hashé (le `h*31+c` d'un nom de passe
   ne retombe sur aucune chaîne des exports) ?
2. Pourquoi les offsets de tirage sont-ils ×4 et les `u64` à mots échangés (héritage d'un format console, gros-boutiste) ?
3. Quelle est la variante B de r0108 (en-tête, 24 octets par élément) ?
4. Que contiennent les 5 751 `.bin` sans r0108 ? Sont-ce les pixels des textures des SXET ?
5. Rôle des `SRDS` toujours vides : le bytecode est-il uniquement dans les `.cxf` ?
6. Pourquoi 1 255 petits maillages en demi-flottants sortent-ils de la boîte de leur noeud ?
