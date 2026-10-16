# Chapitre 4 — Le rendu : de l'angle de caméra au pixel

**La question.** Quand un joueur passe d'un écran 16:9 à un écran 21:9, que voit-il de plus : plus de largeur, ou moins de
hauteur ? Et entre le moteur de rendu et l'écran, quelle formule transforme la lumière « HDR » en couleurs affichables ?
Deux décisions du registre (`docs/21`, **C3** chaîne couleur et **C4** FOV) attendaient la réponse du code.

Le chapitre suit l'enquête dans cet ordre : la matrice de projection (§1), le format des shaders et comment on les lit sans
les lancer (§2), la chaîne HDR et le tone mapper (§3), le reste du moteur de rendu (§4). Les marques **[obs]** renvoient à
[`specs/checks/check_render_chain.py`](../../specs/checks/check_render_chain.py) (50 vérifications, ≈ 10 s) ; **[inf]** est une
inférence ; **[?]** un inconnu. Les extraits sont de la **sortie de décompilateur ou de désassembleur**, pas du code d'origine.

## Résumé : ce que le code a tranché

| Question | Réponse | Marque |
|---|---|---|
| FOV vertical ou horizontal ? | l'étendue **horizontale** du champ est **constante** (calculée pour du 16:9) ; l'angle de la donnée est l'angle **vertical à 16:9** | [obs] code, [inf] portée |
| Projection | matrice maison, D3D main gauche, plan proche/lointain lus dans la vue ; aucun appel D3DX | [obs] |
| Tone mapper | deux courbes (Reinhard étendu et une courbe « filmique » à puissance) en pixel shader, exposition par texture 1×1 | [obs] formules, [inf] noms |
| Conversion de sortie | `pow(x, 1/2,2)` écrit dans le shader ; **aucune** constante sRGB par morceaux dans 75 262 shaders | [obs] |
| Format des shaders | Direct3D 9 Shader Model 3, compilés par le compilateur HLSL 9.26.952.2844 | [obs] |

---

## 1. La matrice de projection

### 1.1 Fausse piste d'abord
La chaîne `pixelAspectRatio` ressemblait à la caméra 3D ; c'était Scaleform (erreur n° 59). La bonne entrée est
la **fonction qui convertit l'angle en degrés** (`× 0,017453292`) et celles qui appellent `fptan` (le jeu n'importe aucune
fonction de matrice de D3DX **[obs]**). Parmi les 35 fonctions contenant l'instruction `fptan`, quelques-unes écrivent des paires
« largeur, hauteur » : c'est la signature d'une vue.

### 1.2 Le chemin
```mermaid
flowchart LR
    DATA["Données caméra<br/>FoV en degrés<br/>(DefaultFoV, FieldOfView16To9…)"] -->|"× pi/180<br/>0xa62e10"| CAM["Caméra Tripod<br/>champ +0x44 en radians"]
    CAM -->|"0x4513e0<br/>à chaque image"| VIEW["Vue[0]<br/>W = 2 tan(fov/2) × 16/9<br/>H = W / aspect"]
    VIEW -->|"0x50c0d0"| MAT["0x50aaf0<br/>matrice de projection"]
    VIEW -.->|"0x50b420 + 0x579500 [inf]"| FRU["Frustum de culling<br/>(mêmes W et H)"]
    SCR["Largeur / hauteur<br/>du périphérique"] --> VIEW
    CAM2["Caméra de streaming<br/>0x4b2670"] -->|"0x50aac0<br/>W = H × 16/9"| STR["Test de frustum<br/>des secteurs"]
```

- **[obs]** Dans `0xa62e10` (mise à jour d'une caméra fixe), la donnée `+0x6c` est multipliée par `π/180` (constante `0xba4c8c`)
  et rangée à `+0x44` de la caméra : cet angle est donc en **radians** *pour ce type de caméra* ; les autres types n'ont pas
  été tous lus **[?]**.
- **[obs]** `0x4513e0` (appelée par `0x454df0`) lit `+0x44`, calcule `t = 2·tan(fov/2)` puis écrit dans la vue :
  `H = t × (16/9) / aspect` et `W = H × aspect = t × 16/9`. `aspect` est `largeur / hauteur` (deux entiers du périphérique).
  Le désassemblage vérifié :

```text
0x451666  fmul dword ptr [0xba0ec4]      ; fov * 0.5
0x451672  fptan ; fstp st(0) ; fadd st(0),st(0)   ; t = 2 tan(fov/2)
0x451678  fld  dword ptr [esp+0x14]      ; aspect
0x45167c  fdiv st(1), st(0)              ; t / aspect
0x451680  fmul dword ptr [0xbaa9dc]      ; * 16/9   (constante 1.7777778)
0x451688  fmulp st(2)                    ; W = H * aspect
0x45168c  fstp [esi]  ; fstp [esi+4]     ; vue.W, vue.H
```

- **[obs]** `0x50aaf0` construit la matrice (le décompilateur la montrait en x87, le binaire est en SSE) :
  `m00 = 2/W`, `m11 = 2/H`, `m22 = zf/(zf−zn)`, `m23 = 1`, `m32 = −zn·zf/(zf−zn)`, `m33 = 0`, avec `zn` en `vue+0x50` et `zf` en
  `vue+0x54`. C'est la forme **Direct3D main gauche, profondeur 0..1**, avec les étendues exprimées à distance 1.
- **[obs]** Valeurs par défaut du constructeur d'un jeu de vues (`0x794950`) : 60° (`0x3f860a92`) et 16/9 (`0x3fe38e39`) ;
  plan proche 1, plan lointain 10 000 pour les vues spéciales (`0x7a2ed0`) **[inf]** (lecture du décompilateur).

### 1.3 Ce que cela donne
Dans ce chemin, **W ne dépend pas du ratio d'écran**. Le FoV de la donnée est donc l'angle **vertical d'un écran 16:9** ; quand
le ratio change, c'est l'étendue horizontale qui reste fixe :

| Ratio | Angle vertical effectif (FoV donné = 50°) | Angle horizontal |
|---|---|---|
| 4:3 | 63,7° | 79,6° |
| 16:9 | **50,0°** | 79,6° |
| 21:9 | 39,1° | 79,6° |

*(Application de la formule vérifiée ; ce tableau n'est pas une mesure supplémentaire.)* Un ultra-large reçoit donc **moins de
hauteur**, pas plus de largeur : l'inverse d'un « Hor+ ».

**Une lecture qui réconcilie les données [inf].** Les caméras fixes portent deux valeurs, `FieldOfView16To9` (médiane 50,0°) et
`FieldOfView4To3` (médiane 37,5°). Avec cette formule, 37,5° sur un écran 4:3 donne un angle vertical de **48,7°**, presque les
50° du 16:9 : les deux valeurs seraient l'astuce des auteurs pour garder un angle vertical comparable alors que le code conserve
la largeur. Le check calcule cet écart (1,3°) ; **comment le jeu choisit entre les deux valeurs reste inconnu [?]**.

**Portée exacte de la conclusion.** Elle vaut pour la vue[0] mise à jour par `0x4513e0`. Je n'ai pas montré que
(a) rien ne la modifie ensuite (écran partagé : un « FOV Scale » existe dans les réglages), (b) toutes les vues de jeu
passent par là, (c) les caméras autres que « fixe » ont le même contrat d'unités.

**Deux autres usages du 16/9 codé en dur [obs]** : `0x4b2670` (boucle principale) bâtit deux frustums avec `0x50aac0(fov)` puis
`largeur = hauteur × 16/9` (le ratio réel n'est pas lu) pour le test de frustum des secteurs ; `0xa59950` (une caméra) calcule
`atan(tan(fov/2) × 16/9)` **[inf]**. Le « 16:9 de référence » est donc une constante du moteur, pas un réglage.

**Décision pour le port (mise à jour de C4).** Comportement de référence : reproduire la formule telle quelle (largeur fixe
calculée pour 16:9). Option **désactivée par défaut** : « Hor+ », qui multiplie `W` par `aspect / (16/9)`. L'ancienne décision
provisoire (« vertical constant ») est abandonnée pour la référence : elle ne correspond pas à ce chemin.

---

## 2. Les shaders : un format simple, lisible hors du jeu

**[obs]** Les matériaux (1 271 fichiers `.cxf`, `docs/17`) et les passes globales (deux conteneurs `.fxc` dans
`resident/global_shader_combos/`) contiennent du **bytecode Direct3D 9 SM3** brut. Le conteneur `.fxc` annonce `n` combinaisons et
en contient exactement `2n` bytecodes (n `vs_3_0`, n `ps_3_0`) : **394** combinaisons dans `global_shader_combos`, **294** dans
`global_light_shader_combos` ; chaque bytecode porte sa table de constantes (`CTAB`) avec noms et registres, ce qui permet de
retrouver le rôle de chaque passe sans le jeu. Tous ont été compilés par le même compilateur, « Microsoft (R) HLSL Shader
Compiler 9.26.952.2844 » **[obs]**.

Les outils sont deux petits modules : `tools/shaders/d3d9dis.py` (désassembleur et lecteur de `CTAB`) et `tools/shaders/sm3sim.py`
(interprète d'un pixel pour le sous-ensemble linéaire des shaders de post-traitement). L'interprète sert de **preuve** : un shader
est déclaré égal à sa formule seulement si l'interprétation sur des entrées aléatoires donne le même résultat (tolérance 10⁻⁴).

Familles de passes globales (nombre de pixel shaders par ensemble de constantes, `global_shader_combos`) **[obs]** :

| Famille | Exemples de noms de constantes | Rôle probable [inf] |
|---|---|---|
| éclairage différé | `deferred_*`, `sslighting_*` (288 des 294 de `global_light_shader_combos`) | accumulation de lumière sur le G-buffer |
| tone mapper et bloom | `SSToneMapper`, `SSFilmicToneMapper`, `SSBloomAdd`, `BloomBrightPassExp` | §3 |
| luminance | `LogLuminance`, `ExpLuminance`, `LuminanceDebug` | exposition automatique |
| anticrénelage | `MultiSampledAntiAliasing2X/4X`, `…ColorOnly2X`, `EdgeExtract` | résolution MSAA faite à la main |
| flou | `GaussianFilter`, `DownSample2x2/4x4`, `LowResEdgeBlur`, `dof_16bit`, `dof_24bit`, `MB_*`, `ScrVelBlur`, `SimpleMotionBlur` | profondeur de champ, flou de mouvement |
| superpositions | `LensFlare`, `LightShaftsAdd`, `Letterbox`, `vignette`, `colourgrad`, `SpriteShader` | effets d'écran |
| transparence | `AlphaBlendingCombiner`, `AlphaBlendingRePopulate(ZBuffer)`, `LowResComposite` | composition des particules basse résolution |

**[obs]** Des noms hérités de la version Xbox 360 subsistent (`deferred_lighting_Target1Tex360`, `MB_matMotion360`).

---

## 3. La chaîne HDR et le tone mapper

### 3.1 Le flux
```mermaid
flowchart TB
    SCENE["Image de scène HDR<br/>cibles EightScreenHDR / QuartScreenHDR / HalfScreenHDR [obs : noms]"] --> LOG["LogLuminance<br/>4 échantillons, Y = dot(rgb, 0,2125 / 0,7154 / 0,0721)<br/>ln(clamp(Y) + 1e-4) + 9,21034"]
    LOG --> DOWN["réduction (flou / downsample) [inf]"]
    DOWN --> EXP["ExpLuminance<br/>adaptation dans le domaine log<br/>texture 1x1"]
    EXP -->|"s11 = AveLum"| TM["SSToneMapper ou SSFilmicToneMapper<br/>+ SSBloomAdd (option)<br/>+ puissance 1/2,2 (option)"]
    SCENE --> BP["SSBloomBrightPassExp<br/>passe haute exposée"]
    EXP --> BP
    BP --> BLUR["flou (Blur Passes / Blur Amount) [inf]"]
    BLUR -->|"s12 = bloom"| TM
    SCENE --> TM
    TM --> OUT["Image affichable"]
    EXP -.->|"dernière valeur"| EXP
```

L'ordre exact des passes dans l'image est **[inf]** (déduit des textures que chaque shader lit, pas du code qui les enchaîne).

### 3.2 La luminance moyenne **[obs]**
- `LogLuminance` : moyenne de 4 échantillons, luminance `Y = 0,2125 R + 0,7154 G + 0,0721 B`, bornée à `[lo, hi]` (constantes), puis
  `ln(Y + 10⁻⁴) + 9,21034` (= `ln((Y + 10⁻⁴)/10⁻⁴)`, positif).
- `ExpLuminance` : reconvertit la moyenne (`e^(x − 9,21034)`), la mélange avec 0,5 par un facteur `m`, puis fait tendre
  **dans le domaine logarithmique** la luminance d'adaptation vers cette cible :
  `ln L' = ln L + v·(ln cible − ln L)` (`v` est la vitesse d'adaptation, `Exposure Speed` dans les données **[inf]**).
  La texture contient l'**inverse** `1 / clamp(L'·a + b)` (10 000 si la valeur est ≤ 10⁻⁴) ; `L` est relu comme l'inverse du texel
  précédent. Ce « texel précédent » explique les deux textures d'entrée `CurLum` et `LastLum`.

### 3.3 Le tone mapper : deux courbes, trois options **[obs]**
Entrées communes : `c100.x = A`, `c100.y = B` et `L` = le texel 1×1 de luminance. Le coefficient d'exposition est
`s = B·(A·L − 1) + 1`, soit `(1 − B) + B·A·L` : `B` mélange entre « pas d'exposition automatique » (s = 1) et « exposition
automatique » (s = A·L). La couleur est multipliée par `s`, la luminance `Y` est calculée, puis seule la **luminance** est
compressée en gardant la teinte (`rgb × Ld / Y`).

| Variante | Compression `Ld(Y)` | Constantes |
|---|---|---|
| `SSToneMapper` | `Y·(1 + Y/W) / (1 + Y)` (Reinhard étendu) | `c100.z = W` |
| `SSFilmicToneMapper` | `K · Y^g / (Y^g + w)` | `c100.z = g`, `c100.w = w`, `c101.x = K` |

Options (4 combinaisons par courbe, deux copies de chaque dans le conteneur : 16 shaders, tous vérifiés) :
- **bloom** : `b = bloom^c` (par canal, `c` = `SSBloomAdd_Curve`) puis `rgb ← rgb·(1 − sat(b)) + b` ;
- **gamma** : `rgb ← rgb^0,454545`, calculé par `exp2(log2(x)·0,454545)`.

```text
; SSToneMapper (extrait annoté, ps_3_0)
texld r1, c0.xxxx, s11        ; L : texel 1x1 (centre de la texture)
mad   r0.y, c100.x, r1.x, -1  ; A*L - 1
mad   r0.y, c100.y, r0.y, +1  ; s = B*(A*L-1) + 1
mul   r0.yzw, r0.y, scene.rgb ; exposition
dp3   r1.x, r0.yzw, c1        ; Y
mad   r0.x, Y, 1/W, 1         ; 1 + Y/W
...   ; * Y / (1 + Y) / Y  -> rgb * (1 + Y/W) / (1 + Y)
```

**Les noms « Reinhard » et « filmique » sont les miens [inf]** ; la seconde courbe est de la famille Michaelis-Menten (Naka-Rushton),
pas la courbe à épaule et pied d'Hable. La correspondance entre les réglages de données (`Toe` 1,5 ; `Shoulder` 0,3 ; `White
Luminance` ; `Exposure Key`, `docs/21` C3) et `A`, `B`, `W`, `g`, `w`, `K` n'est **pas tracée [?]** : le code qui remplit les
registres chaque image n'est pas lu. Lecture plausible **[inf]** : `White Luminance` ↔ `W` (le seul réglage qui se range comme
la blancheur de Reinhard), `Exposure Key` ↔ `A`.

### 3.4 La conversion de sortie (C3)
- **[obs]** Dans 75 262 bytecodes (tous les `.cxf` et les deux `.fxc`) il n'y a **aucune** constante de la courbe sRGB par morceaux
  (`12,92`, `1,055`, `0,055`, `0,0031308`). La seule conversion présente dans la chaîne est la **puissance 1/2,2** (12 occurrences) ;
  la puissance 2,2 n'apparaît que dans 10 shaders de visualisation de débogage.
- **[inf]** Les libellés de la décision C3 (`PWL to sRGB`, `sRGB to sRGB`…) renvoient donc à un autre mécanisme que ces shaders :
  rampe de gamma matérielle (`PWL` = « piecewise linear » : une table), ou état de rendu `SRGBWRITEENABLE` côté Direct3D, que je n'ai
  pas cherché. **« Pas de constante sRGB dans les shaders » ne prouve pas « pas de conversion sRGB »** (§5).
- **Décision pour le port.** Référence : reproduire exactement les formules ci-dessus, y compris le `pow(1/2,2)` quand la variante
  « gamma » est choisie. La variante sans gamma se combine avec une conversion externe (rampe) : option du port.

Il existe un **troisième** tone mapper, plus ancien : `ToneMapper_*` (`base_tone`, `base_saturation`, constantes de
l'ensemble `0x29ec2`), initialisé par `0xae1510` avec `LogLuminance`/`ExpLuminance`. Ses shaders sont dans les données mais **non
couverts par les checks** et leur usage par défaut est inconnu **[?]**.

---

## 4. Le reste du moteur de rendu **[obs : existence]**

Seule l'**existence** est mesurée (classes du RTTI et chaînes) ; les comportements sont **[?]** sauf mention.

- **Couche Crayon2** : `cRenderTargetManager`, `cMaterialComboManager` (combinaisons de shaders), `cLocalRenderEnv`, `cTextureManager`,
  `cDrawPrimitive`, `cRenderable`/`cRenderableGeom` (`docs/15` §7).
- **Post-traitement** (`SplitSecondPostProcess`) : `cPostProcessManager`, `cSSBloomEffect`, `cSSColourCube`, `cSSMotionBlur`,
  `cSSLensFlareEffect`, `cSSParticleFlareEffect`, `cSSLowResRender` ; et `PostProcess::cDepthOfFieldEffect`. Les réglages viennent de
  `PostProcessDatabase/*.params` (différents selon la zone, C3).
- **Ombres** : `Lighting::cShadowMap`, `cShadowMapCascade` (+ `Max`, `BC`, `Fixed`), cartes en cascade (chaînes `Lighting/CSM/…`).
- **Particules : 7 familles** (traits C++ distincts) : `Environment`, `Flare`, `Geometry`, `Light`, `Screen`, `Standard` (timeline) et
  `Vehicle`, chacune avec sa fabrique, son pool de contrôleurs et son gestionnaire de rembobinage (`Rewind…`, `docs/13`).
  La chaîne `StandardParticle_AspectRatio` indique que les particules standard reçoivent le ratio d'écran **[inf]**.
- **Secteurs et occlusion** : `EnvironmentSS::cSectorModel`, `cSubSector`, `cSeclusionZoneGrid`, `cSeclusionZoneContainer`,
  `cOcclusionQueryClient` (requêtes d'occlusion GPU **[inf]**) et `InGame::cSeclusionZonesAlongTrack`. Des réglages de débogage
  (`Sectors/Streaming/…`, `Sectors/Occlusion/Render HUD`, `Seclusion/Track/…`) montrent un **découpage par secteurs avec zones
  d'occultation attachées à la piste** (fichiers `….seclusion` par sous-piste, `Seclusion.ark`, dont `out/seclusion` contient 16 membres `.bin`, non mesurés par un check) ; l'algorithme
  de visibilité n'est pas décodé **[?]**.
- **Test de frustum** : un job `FrustumCullingJob` existe et utilise le même rectangle `W×H` que la projection (`0x50b420`
  → `0x579500`) **[inf]** (lecture du décompilateur).

> **Fouille : un compilateur de 2009 dans un jeu de 2010.** *[obs]* Tous les shaders globaux portent la signature
> « HLSL Shader Compiler 9.26.952.2844 », et des noms `…Tex360` rappellent la version Xbox 360. *[ctx?]* Cette version correspond,
> à ma connaissance, au SDK DirectX d'août 2009, soit neuf mois avant l'édition de liens de l'exécutable (`fouilles.md`, E1).

---

## 5. Ce que je ne sais pas encore
- **[?]** Qui, dans le jeu, choisit entre `FieldOfView4To3` et `FieldOfView16To9`, et que se passe-t-il à un ratio qui n'est ni
  l'un ni l'autre. Un test de ratio contre 1,778 et 1,333 (tolérance 0,01) précède le calcul dans `0x4513e0` mais son résultat est
  écrasé ensuite : code mort ou reste d'une sélection **[?]**.
- **[?]** Écran partagé : le calcul de `0x4513e0` utilise la taille du périphérique entier ; l'effet du « FOV Scale » des réglages
  d'écran partagé n'est pas lu. Autres types de caméras : unités et chemin non vérifiés.
- **[?]** Le format des cibles HDR (flottants 16 ou 32 bits, ou autre) : seuls les noms `EightScreenHDR`… sont mesurés.
- **[?]** Le code qui remplit `A`, `B`, `W`, `g`, `w`, `K` à chaque image et la correspondance avec `Toe`, `Shoulder`, `Exposure Key`.
  Quel tone mapper (Reinhard, « filmique », ancien `ToneMapper_*`) est utilisé par défaut.
- **[?]** La conversion de sortie par défaut (`SRGBWRITEENABLE`, rampe matérielle ou rien) ; les états de rendu de Direct3D 9 n'ont
  pas été relevés.
- **[?]** L'ordre exact des passes de l'image et le rôle précis des flous (nombre de passes et réglage `Blur Passes`).
- **[?]** Les algorithmes des secteurs, des zones d'occultation et des particules ; le format des 16 `.bin` de `Seclusion.ark`.
- **[?]** L'ordre de rendu (G-buffer, éclairage différé, transparence) : on connaît les shaders, pas leur enchaînement.

## 6. Checks qui verrouillent les chiffres de ce chapitre
[`specs/checks/check_render_chain.py`](../../specs/checks/check_render_chain.py) : constantes (0,5 ; 16/9 ; 1,0 ; π/180) ; désassemblage
de `0x4513e0`, `0x50aaf0`, `0x50b180`, `0x794950`, `0x4b2670`, `0xa62e10` ; comptes des deux conteneurs `.fxc` ; équivalence de **16**
shaders de tone mapper à leur formule (8 variantes) ; `LogLuminance` et `ExpLuminance` ; 75 262 bytecodes sans constante sRGB ; classes
RTTI (16) et 7 familles de particules ; compilateur unique ; écart d'angle vertical des médianes de données. Le reste du chapitre
(§3.1 ordre des passes, §4 rôles) est marqué **[inf]** ou **[?]** faute de check.

## 7. Erreurs commises en chemin
Voir `docs/erreurs.md`, n° 66 à 70. En résumé : verdict de FOV trop large tiré d'une seule fonction, libellés de checks plus forts que leur
code, pseudo-code x87 pris pour le binaire SSE, hypothèse de signe fausse dans `ExpLuminance` (corrigée sans affaiblir le check).
