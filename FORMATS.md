# Split/Second — formats de données (état)

## .ark
Voir `ssark/src/lib.rs`. **42 archives** (4,3 Go ; 9 dans `data/`, 33 dans `data/environments/levels/`). Tout se décode (0 échec, 37 113 fichiers extraits dans `out/`, 6,6 Go). Le préfixe de 4 octets fait foi pour la taille décompressée.
Noms : seule `frontendpowerplays.ark` embarque ses chemins ; 594 autres résolus par dictionnaire
(`tools/names.py`, `tools/names2.py` → `ssark/names.tsv`), le reste est `_unnamed/<hash>.<ext>`.

## Types de contenu (magie des 4 premiers octets)
| Magie | Ext | Nb | Notes |
|---|---|---|---|
| `IRDS` | irds | ~3560 | instances de matériau ; **décodé** : 3 899/3 899 fichiers (`docs/17`, `specs/checks/check_irds_format.py`) |
| `01 00 08 00` | r0108 | ~3560 | modèles (nœuds, tirages, tampons) ; **variante A décodée** : 11 385/12 346 ; variante B (961) non décodée (`docs/17`) |
| `RDHS` / `CXF\0` | rdhs / cxf | ~930 chacun | CXF jusqu'à 3,2 Mo, ids `0x…` en en-tête |
| `SXET` | sxet | 716 | conteneur de textures ; DDS standard embarqués (DXT1/4/5, `tools/sxet_dds.py`, 2592 DDS) |
| `GFX` | gfx | 136 | Scaleform (Flash) UI |
| texte / XML | txt/xml | ~2370 | timelines powerplays, params, dumps de tweak vars |

## Pistes
- Réf. par hash de chemin (`h*31+c`) : les noms de textures/meshes ne sont pas des chaînes dans les données.
- L'exe est protégé SecuROM (`.secu`) : analyse du code uniquement via dump mémoire fourni.

## Exe (analyse statique)
`.text` lisible sur disque (entropie ~6,5). Loader des arks : voir les push de `%s.Static.ark` (0x7c6c1b),
`%s.Stream.ark` (0x7c73fd), `%sPowerplays.ark` (0x7a5213). `w57` = packfiles Havok 5.5.

## Fichiers `.params` (réglages)
Texte : `!directory: /Chemin`, groupes `/Chemin/Du/Groupe:`, lignes `'nom' = valeur (min, max);`. Ce sont des variables
de réglage (`Oats::cSerialiseTweakVar`) : handling des véhicules (`out/resident/_unnamed/90cdaf0b.txt`), familles de corps
rigides (`generic/params/rigidbodies.params`), etc. Éditables à la main. Détail et exemples : `docs/19`.
