# 04 — Contenu des ressources

Après extraction complète (15 466 entrées, 2 Go, 0 échec) : classement par les 4 premiers octets.

| Magie | Ext | Nb | Ce que c'est (état des connaissances) |
|---|---|---|---|
| `IRDS` | irds | ~3 560 | **instances de matériau** (valeurs des paramètres d'un shader) — **décodé** (`docs/17`) |
| `01 00 08 00` | r0108 | ~3 560 | **modèles** (nœuds, tirages, tampons de sommets) — **décodé à 92 %** (variante A, `docs/17`) |
| `RDHS` / `CXF\0` | rdhs / cxf | ~930 chacun | `rdhs` = **schéma d'un programme de shader**, **décodé** (`docs/17`) ; `cxf` = bytecode de shaders vs_3_0/ps_3_0 |
| `SXET` | sxet | 716 | conteneur de textures ; DDS standard embarqués |
| `GFX` | gfx | 136 | Scaleform (Flash) pour l'interface |
| `57 E0 E0 57 10 C0 C0 10` | w57 | 91 | **packfiles Havok 5.5** (identifié grâce à la magie connue) |
| texte/XML | txt/xml | ~2 370 | timelines « powerplays », params, dumps de variables de tweak |

```mermaid
pie showData title Entrées extraites par type (≈ 15 466)
  "IRDS" : 3560
  "r0108" : 3560
  "texte / XML" : 2370
  "RDHS" : 930
  "CXF (shaders)" : 930
  "SXET (textures)" : 716
  "GFX (Scaleform)" : 136
  "w57 (Havok)" : 91
```

## Textures
`tools/sxet_dds.py` repère les en-têtes `DDS ` dans les `SXET` et découpe en calculant la taille depuis
largeur/hauteur/mips/format (DXT1 = 8 o/bloc, DXT3/4/5 = 16). 2 592 DDS extraits.
Vérification visuelle : planche-contact de 10 textures (carrosserie dépliée, sols, éléments d'interface) → correct.
Limites : 248 DDS non compressés (sans FourCC) pas extraits ; DXT4 (alpha prémultiplié) non géré par Pillow,
j'ai patché le FourCC en DXT5 pour la prévisualisation seulement.

## Fausse piste
Des fichiers texte `!directory: /Vehicles/...` laissaient espérer des listings de fichiers. En réalité ce sont des
dumps de paramètres de tweak (`'Min Car Distance Factor' = 0.75 (0.0, 1.0)`), sans noms de fichiers.
