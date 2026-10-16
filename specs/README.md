# specs/ — hypothèses vérifiables avant le code

Règle de travail : **une affirmation sur un format, une structure ou un comportement n'est marquée `[obs]` que si un
check exécutable la mesure sur les données réelles.** On écrit le check d'abord, on le lance, et on n'écrit (ou on ne
garde) le code que si l'hypothèse tient. Un check qui échoue est une information : il corrige la spec.

| Check | Affirmation mesurée |
|---|---|
| `check_ark_header.py` | squelette d'en-tête identique et table cohérente sur les 42 archives (37 113 entrées) ; préfixe = taille de la table, sauf dans les `.stream.ark` |
| `check_ark_decode.py` | toutes les entrées de toutes les archives se décodent (via `ssark verify`) |
| `check_ark_hash.py` | hash de chemin `h*31 + c` : les 19 chemins de `frontendpowerplays.ark` retrouvent leurs entrées |
| `check_collision_matrix.py` | le rejeu de `0x7d9b20` donne la matrice de collision documentée (symétrique, 30 paires, 17 types) |
| `check_rewind_structure.py` | 11 sous-systèmes de rembobinage, un seul appelant (`0x4ab900`), 4 slots virtuels chacun |
| `check_render_chain.py` | projection (`0x4513e0`, `0x50aaf0`), conteneurs `.fxc` (394 + 294 combinaisons), 16 shaders de tone mapper = formule, luminance, 75 262 bytecodes sans constante sRGB, RTTI du rendu (50 vérifications) |
| `check_params_format.py` | grammaire des 1 302 fichiers `.params` (492 992 lignes, 0 écart) |
| `check_irds_format.py` | 3 899 fichiers IRDS, 42 947 enregistrements : structure et invariants (agent B) |
| `check_rdhs_format.py` | 1 274 fichiers RDHS, 36 987 blocs, 4 650 noms distincts (agent B) |
| `check_r0108_format.py` | variante A de r0108 (11 385 fichiers) : règle de nom `.stream`, nœuds, géométrie dans les boîtes (agent B) |
| `check_formats_links.py` | liens entre fichiers : IRDS→RDHS, textures→SXET, clés de matériau r0108→IRDS (agent B) |
| `check_vehicle_configs.py` | deux arborescences de réglages de véhicule : config du jeu liée par nom (71 fichiers), données du kit véhicule Havok (13 classes liées, 6/7 noms de membres identiques) |
| `check_vehicle_registry.py` | registre `0x8df100` : 2 053 occurrences dans le groupe enregistré, plages données = plages code, valeurs dans la plage ; 9 emplacements de masse consécutifs `+0x60…+0x80` |
| `check_main_loop.py` | démarrage (CRT → WinMain → Init::Main → états), boucle d'image `0x558880` (1/30 s, 2 ticks, `TickRateMax`), pas fixe 1/60, ordre du sous-pas de `0x4b2670`, amorçage `Bootup` (63 assertions) |
| `check_params_exe_names.py` | seuls 6 des 25 réglages `Mods/Collisions` existent comme chaînes dans l'exe (les 19 autres sont liés autrement) |
| `check_git_safety.py` | dépôt git local : aucun remote, aucun fichier suivi de plus de 5 Mo, rien de suivi sous `out/`, `tools/dds_out/`, projet Ghidra |
| `check_no_unsafe.py` | `#![forbid(unsafe_code)]` dans chaque crate, aucun `unsafe`, et un test négatif qui prouve que la règle mord |

Lancer tout : `specs/run.sh` (≈ 1 min 30 ; checks, builds wasm32, tests Rust). Sortie non nulle si quelque chose échoue.

## Écrire un check
1. Énoncer l'affirmation en une phrase dans le docstring (`SPEC <domaine>-<n>: ...`).
2. Utiliser `specs/checks/common.py` : `check(claim, ok, detail)` affiche PASS/FAIL avec les chiffres, `done()` fixe le code de sortie.
3. Mesurer sur **toutes** les données concernées, pas sur un échantillon choisi ; afficher les effectifs.
4. Ajouter une ligne au tableau ci-dessus. Si le check échoue, ne pas l'affaiblir pour qu'il passe : corriger l'hypothèse et
   garder l'historique dans le docstring.
