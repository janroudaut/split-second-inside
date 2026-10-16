# Journal des erreurs

Chronologique. Format : *ce qui s'est passé → cause → correction*.

1. **Installation du skill bloquée** → copie vers `~/.claude/skills/` refusée par le classificateur du mode auto
   (source communautaire non vérifiée, dépôt amont en 404) → je me suis arrêté et j'ai expliqué au lieu de contourner.
2. **Brute-force LZ n°1 sans résultat** → hypothèse « distance relative » fausse → observation des jetons successifs,
   passage à des positions absolues (LZSS Okumura).
3. **`python3 -I` + import local** → `-I` retire le répertoire du script du chemin d'import (`ModuleNotFoundError`)
   → relancé sans `-I` (scripts à moi, pas des données non fiables).
4. **Remplissage de l'anneau LZSS à `0x20`** → invisible sur du XML, faux sur du binaire (`seclusion.ark` plein
   d'espaces) → `0x00`.
5. **Hash classiques sans résultat** → mauvaise famille → `h*31 + c` trouvé à la deuxième salve.
6. **Hypothèse « table de noms = entrée à l'offset minimum »** → fausse pour 8 archives sur 9, et les entrées vides
   (offset 0) faussaient le minimum → exclues ; il n'y a pas de table de noms dans ces archives.
7. **Fausse piste `!directory:`** → ce sont des dumps de variables de tweak, pas des listes de fichiers.
8. **Radare2 `/ ` + `axt` sur tout le binaire** → sortie énorme et inutilisable → remplacé par une recherche Python
   des `push imm32`.
9. **Incohérence SecuROM** → proposé un dump mémoire après avoir dit refuser de contourner la protection → retiré,
   voir `05-securom-et-limites.md`.
10. **`setup` sans filtre** → aurait configuré 3 agents → limité à `--client claude_code` après dry-run.
11. **`claude mcp add -e … rea`** → `-e` a absorbé le nom, et l'entrée avait déjà été retirée → rajoutée avec la bonne
    syntaxe.
12. **Timeouts Ghidra à 330 s** → auto-analyse trop longue pour le délai par défaut → `REA_GHIDRA_STARTUP_TIMEOUT_MS`
    à 1 h + redémarrage.
13. **Recherche des signatures de format dans l'exe** (`01 00 08 00`, `IRDS`, `SXET`) → 0 résultat sur 3 : le jeu ne
    les teste pas comme constantes ; piste abandonnée, voir `08-impasse-signatures.md`.
14. **Remonter depuis le décodeur LZSS** → méthode virtuelle d'une classe de flux générique (aucun appelant direct,
    une seule référence de données dans une vtable) : trop d'appelants potentiels → remplacé par le RTTI (09).
15. **`analyzeHeadless -max-memory 3G`** → option inexistante (`InvalidInputException: Bad argument`) → variable
    d'environnement `MAXMEM=3G`.
16. **`tools/rtti.py`** : regex compilée en `bytes` appliquée à un `str` (`TypeError`) → regex en `str`.
17. **`ExportAnalysis.java` ne compile pas** (2 erreurs successives) → `DefinedDataIterator` non importé, puis
    `definedStrings()` inexistante dans cette version → import + itération sur `getDefinedData(true)` filtrée par
    `hasStringValue()`. Le projet Ghidra avait pourtant été sauvegardé : relancé via `-process -noanalysis`, sans
    ré-analyse (script `tools/ghidra/run_script.sh`).
18. **Mauvaise lecture d'un statut** : j'ai annoncé plusieurs fois que l'analyse « tournait encore » alors qu'elle
    était finie depuis ~8 minutes ; mon `pgrep -af analyzeHeadless` se comptait lui-même (et comptait le Ghidra de la
    session REA). → motif `[a]nalyze…` et vérification du journal (`Analysis succeeded`) avant de conclure.
19. **Extraction incomplète présentée comme complète** : ma première extraction ne prenait que `data/*.ark` (9
    archives, 15 466 entrées) alors que l'installation en compte **42** (33 de plus dans `data/environments/levels/`,
    contenant la géométrie des niveaux). Je l'ai présentée comme « les 9 archives s'extraient en entier » et j'ai
    même rédigé une section d'architecture affirmant que les archives `.Static/.Stream` étaient absentes. Cause :
    glob non récursif, jamais recoupé avec un `find`. Découvert en ouvrant le dossier `environments/` pour vérifier
    une affirmation avant de la publier dans `docs/15`. → `find -name '*.ark'` systématique + bilan en nombre de
    fichiers ; section corrigée.
20. **Taille décompressée de la table non fiable dans les `.stream.ark`** : 202 entrées sur 376 (par ex.
    `nem_training.stream.ark`) échouaient. Cause : la table y recopie la **taille stockée** dans les deux champs de
    taille ; la vraie taille décompressée est le préfixe de 4 octets des données. Vérifié : les 376 entrées se
    décodent exactement avec le préfixe et consomment tout le flux. → `ssark::decode` utilise désormais le préfixe.
    Les anciennes archives ne sont pas affectées (préfixe = taille de la table).
21. **Dossiers de sortie en double** : deux boucles d'extraction ont nommé différemment les dossiers de niveaux
    (`nem_training…` vs `environments__levels__nem_training…`) ; les anciens contenaient des extractions
    incomplètes. → suppression des 33 anciens dossiers (uniquement sous `out/levels/`), renommage des complets.
    Au passage, j'avais aussi confondu « flag 0 = entrée vide » : c'est vrai dans les `powerplays` mais dans les
    `.static.ark` le flag 0 désigne des données stockées sans compression.
22. **Horodatage inventé** : j'ai écrit « 20:05 » dans le journal du superviseur sans consulter l'horloge ; l'heure réelle
    était ≈ 19:40 (l'utilisateur avait modifié `SUPERVISOR.md` à 19:45). → heure lue avec `date` à chaque entrée du
    journal, jamais estimée.
23. **`tools/q.py` plantait** sur `calls.tsv` : le fichier contient des adresses `EXTERNAL:0000007c` (appels vers des
    fonctions externes) que j'analysais comme de l'hexadécimal. → ces arêtes sont ignorées (`hx()` renvoie `None`).
24. **Sens inversé de deux méthodes** : dans `docs/13` j'avais nommé `0x7ccd40` « démarrer le rembobinage » et
    `0x7ccd80` « arrêter ». Indice négligé : le constructeur appelle `0x7ccd40`. Les chaînes du sous-système audio
    (`RewindTimeResumeRecording`, `RewindTimeResetForPlayingBack`) ont montré que c'est « reprendre l'enregistrement »
    et « passer en relecture ». Leçon : une étiquette déduite de flags n'est qu'une hypothèse ; chercher d'abord les
    chaînes de message du même objet, et regarder qui appelle la méthode, avant de nommer.
25. **Anneau d'historique mal dimensionné** : j'avais écrit « 1 024 images de 360 octets » (docs 13 et 15). Cause :
    lecture inversée des arguments de `_eh_vector_constructor_iterator_(ptr, taille, nombre)` (taille avant nombre).
    La relecture (`0x7ccdc0`) a montré le stride réel (0x400 octets par image, 360 images, 60 Hz). → corrigé dans
    les docs ; leçon : recouper une taille déduite d'un constructeur avec le code qui indexe la structure.
26. **Diagramme Mermaid invalide** : une étiquette de transition d'`stateDiagram-v2` contenait un second `:`
    (« sous-systèmes : ResetForPlayingBack »), ce qui casse l'analyse. Détecté par `tools/mermaid-check.sh` avant
    publication. → pas de `:` supplémentaire dans les étiquettes d'automates ; toujours valider.
27. **Récidive de l'erreur n° 22 (horodatage inventé)** : j'ai noté « 20:50 » dans le journal alors que `date`
    donnait 20:20, ~30 minutes plus tard que la réalité, juste après avoir écrit une leçon contre cela. Cause : je
    rédige l'entrée avant de lire l'horloge. → la ligne de journal est désormais produite par une commande qui lit
    `date` elle-même (`date '+%F %H:%M'` intégré à l'écriture), et non saisie à la main.

### Erreurs relevées par l'agent A (T4, `docs/16-havok-packfiles.md`), fusionnées ici
28. **Nombre de fichiers `.w57` faux (« 295 »)** : c'était un chiffre de mon propre comptage, fait quand `out/` contenait
    encore des dossiers de niveaux en double (erreur n° 21) ; le vrai nombre est **193** (`find out -name '*.w57'`), et
    les « 91 » de `docs/12` ne comptaient que le dossier `resident`. Recoupé indépendamment par le superviseur.
29. **`hkClassMember` : 24 octets, pas 20** (agent A) → structure corrigée dans le lecteur.
30. **Lecture hors tampon** d'un script d'exploration en fin de table de fixups (agent A) → bornes corrigées.
31. **Mauvaises colonnes dans les premières statistiques de frottement** (agent A) → recalculé.
32. **Lignes d'en-tête de `hkx-dump` mélangées à la sortie TSV** (agent A) → séparées.

### Erreurs relevées par l'agent C (T8, `docs/18-squelette-rust.md`), fusionnées ici
33. **Backends natifs de `wgpu` non activés** : le binaire paniquait au lancement alors que `cargo check` passait (un
    `check` ne prouve pas qu'un programme démarre). → features `vulkan`, `gles`, `dx12`, `metal` activées.
34. **`frame.present()` n'existe plus dans `wgpu` 30** → `queue.present`.
35. **Commandes qui dépassent ou tuent le shell** (agent C) : un `find /` a dépassé 120 s ; un `pkill` a tué son propre
    shell. Sans effet sur le projet. (Même famille que mon n° 18 : un motif `pkill`/`pgrep` qui se retrouve lui-même.)
36. **Pic mémoire de compilation non mesuré** (`/usr/bin/time` n'a rien affiché) : aucune compilation n'a posé de
    problème mais le risque pour la session Ghidra n'est pas chiffré ; `ss/target` pèse 2,8 Go.
37. **Dépendance `gilrs` déclarée sans être utilisée** → retirée ; elle reste prévue pour T9.
38. **Table lue au mauvais endroit (BSS)** : j'ai lu la table de types de collision `0xd830c0` dans le fichier de
    l'exe alors qu'elle se trouve **après la fin de `.data` stockée sur disque** (zone initialisée à zéro au chargement) :
    j'ai obtenu le contenu d'une autre section, d'abord lu en octets (faux), puis en mots (toujours du bruit).
    Indice manqué : l'adresse dépassait `.data` + sa taille brute. → vérifier qu'une adresse est dans la partie
    stockée (`.data` : 0xcf5000 + 0x70000) avant de la lire dans le fichier ; sinon chercher qui la **remplit**
    (ici `0x7d9b20`) et rejouer cette fonction.
39. **Octets au lieu de mots** : la table est indexée `(&DAT_00d830c0)[a*0x20+b]` avec un type `int` (4 octets) ; mon
    premier décodage en octets 32×32 était donc faux. → lire le type de l'élément dans le pseudo-code avant de décoder.
40. **Cas d'un `switch` lus comme des flottants** : Ghidra affiche les valeurs d'un `switch` comme des flottants
    dénormalisés (`1.4013e-45` = 1, `2.8026e-45` = 2, …) ; j'ai failli les prendre pour des constantes réelles.
41. **Recherche d'un fichier par son hash alors qu'il est extrait sous son nom** : `RigidBodies.params` n'était pas
    introuvable, il était sous `out/resident/generic/params/rigidbodies.params` (nom déjà résolu dans
    `ssark/names.tsv`) ; ma recherche `out/**/<hash>.*` ne pouvait donc pas le trouver. → chercher aussi par nom
    (`find out -iname`) dès qu'un nom est résolu.
42. **Grammaire des `.params` supposée trop étroite, quatre fois** : mon hypothèse initiale (valeur obligatoire, groupe en
    `/…`, nom entre apostrophes simples) était fausse sur 17 009 lignes sur 492 992 ; chaque raffinement (valeur vide, chemin
    de groupe sans `/`, apostrophe échappée, indentation et tabulations) est sorti d'un nouveau passage du check, pas de la
    lecture de quelques fichiers. Je documentais ce format sans l'avoir mesuré (`docs/19`, `FORMATS.md`), avec un
    exemple qui avait l'air représentatif. → `specs/checks/check_params_format.py`, et règle « pas de `[obs]` sans check ».
43. **Hypothèse « 4 espaces de tabulation » oubliée** : le premier passage du check avait la tabulation pour seule
    indentation ; un fichier (`defaulttweakcamera.params`) utilise 4 espaces. Même cause que n° 42 : un échantillon
    qui paraissait représentatif.
44. **Liens code ↔ données affirmés avant mesure** : `docs/19` §4 écrivait que `CarCarMassRatioWhenShunting` et
    `HorizontaliseCollisionNormalYLimit` « correspondent » à des champs du code. Marqués `[inf]`, mais la formulation
    laissait croire à un lien établi ; la mesure suivante (6 noms sur 25 seulement dans l'exe) a montré que le lien par le
    nom n'existe pas. → formulation corrigée (« ressemble à »), mesure verrouillée dans `check_params_exe_names.py`.

### Erreurs relevées par l'agent B (T6, `docs/17-formats-irds-r0108.md` §10), fusionnées ici
45. **`python3 -I` sur mes scripts : `ModuleNotFoundError: common`** → cause : `-I` retire le dossier du script du chemin ; correction : `-I` réservé aux scripts qui lisent des données non fiables ; mes parseurs sont lancés sans.
46. **IRDS : « 11 octets nuls » après un nom, puis lecture fausse** → cause : le remplissage n'est pas fixe ; correction : remplissage = `longueur % 4` (vérifié, 100 %).
47. **IRDS : groupes lus `(n, n)` : 500 fichiers en échec** → cause : le second mot est le nombre de vec4, pas un doublon ; correction : lecture `(n, nvec)`, invariant mesuré à 100 %.
48. **RDHS : 5 groupes + 2 listes de samplers, puis terminateur `END\0` inversé** → cause : mauvais décompte, mauvais sens de lecture ; correction : 4 groupes + 4 listes ; terminateur `DNE\0` : 0 → 1 274 fichiers.
49. **r0108 : taille de tampon lue en petit-boutiste, `u64` lu en gros-boutiste** → cause : champs mixtes, mots échangés ; correction : taille en gros-boutiste ; `u64` = deux mots, poids fort d'abord.
50. **r0108 : positions « à l'octet 10 » du sommet** → cause : limites de tampon fausses, tirages mal décodés ; correction : positions à l'offset de la déclaration (≥ 99 % dans la boîte).
51. **r0108 : tampon de sommets choisi par stride puis par score de boîte** → cause : liaison explicite non trouvée ; correction : liaison du noeud (+0x40) ; le score devient une validation indépendante.
52. **r0108 : une seule entrée de « bornes » lue, 4 232 fichiers sans membre** → cause : l'élément peut être répété (compte > 1) ; correction : tous les éléments lus.
53. **SXET : table vide, constante `0xffff0000`** → cause : mauvais mot (c'est `0x0000ffff`) ; correction : corrigée : 99,8 % de références retrouvées.
54. **Lien `.static` → `.stream` par la taille : 1 103 cas ambigus** → cause : taille non discriminante ; correction : règle de nom `hash(chemin + '.stream')` : 100 %.
55. **Check r0108 : « tirage == indice du noeud » échoue (299 261 / 299 444)** → cause : hypothèse trop forte ; correction : affirmation corrigée à 99,94 % (183 exceptions), check non affaibli.
56. **`common.py` des parseurs en conflit avec `specs/checks/common.py`** → cause : même nom de module ; correction : parseurs : `fcommon.py`.
57. **Fichiers temporaires `rdhs/cxf/irds.txt` écrits dans `/home/jroudaut/tmp_dir` (hors zones autorisées)** → cause : commande de comparaison de listes ; correction : supprimés aussitôt (le `refl.txt` voisin n'est pas à moi, non touché).
58. **Sortie JSON de `link_streams.py` redirigée dans `mesures.txt` (825 Ko)** → cause : argument `/dev/stdout` ; correction : log régénéré avec le JSON dans son propre fichier.
59. **Fonction décompilée sur la foi d'une chaîne de middleware** : j'ai décompilé `0x9ee8a0` parce qu'elle référençait
    `pixelAspectRatio`, en croyant tenir la caméra 3D ; c'était le constructeur de `System.capabilities` de Scaleform
    (champs Flash `hasAudio`, `screenDPI`…). ≈ 14 000 caractères inutiles. → avant de décompiler à partir d'une chaîne,
    regarder les chaînes voisines de la même fonction et sa région d'adresses (middleware ou code du jeu).
60. **Recherche de constantes XInput sans vérifier les imports** : j'ai cherché 7 849 et 8 689 dans l'exe pour trouver les
    zones mortes ; le bon réflexe était de lire d'abord la table d'imports (un seul import XInput, l'ordinal 3), ce qui a
    changé la question. → table d'imports d'abord, constantes ensuite.
61. **Noms du code rattachés au mauvais fichier de données** : j'ai écrit (`docs/19`) que `0x8df100` enregistrait des réglages du
    fichier de handling `90cdaf0b`, parce que j'avais lu ce fichier et que `CarToCar` y ressemblait ; en réalité les noms enregistrés
    sont dans `/Vehicles/Config/<nom>` (71 fichiers, dont `Default` = `974adf53`), une autre arborescence. Cause : j'ai cherché un
    fichier « qui ressemble » au lieu de **résoudre le chemin que le code construit** (`Vehicles/Handling/Configs/%s%s.params`,
    puis `Vehicles/Config/`). Le fichier `90cdaf0b` est, lui, une sérialisation des données du kit véhicule de Havok. →
    résolution par hash de chemin, check `check_vehicle_configs.py`, `docs/19` §4 réécrite.
62. **Comptage de « 0 occurrence » pris pour une absence réelle** : « les noms n'existent pas dans le fichier » (0 sur 10) venait
    d'une recherche dans le **mauvais** fichier ; le résultat négatif était exact mais ne disait pas ce que je croyais. →
    avant de conclure à une absence, vérifier que le fichier cherché est bien celui que le code charge.
63. **Frottement et restitution inversés** (`docs/19` §3) : j'avais écrit que l'octet ×128 du contact portait le frottement. Le registre
    `0x8df100` place `Friction` à `+0x58` et `Restitution` à `+0x5c` ; le code lit `0x1178` (flottant) et `0x117c` (octet ×128) : l'octet
    est la restitution. Cause : déduit de l'allure du code, sans les noms du registre. → corrigé ; `check_vehicle_registry.py` verrouille
    les décalages.
64. **Premier check de registre trop large** : `check_vehicle_registry.py` appariait par nom seul (« 3 033 occurrences », plage identique
    partout) alors que 980 de ces occurrences étaient dans d'autres groupes (`Friction` des roues…). L'assertion de groupe, présente dans
    le docstring mais pas dans le code, a révélé le problème. → appariement par (groupe, nom) : **2 053** occurrences, 980 collisions à part.
    Leçon : un docstring qui promet une propriété sans l'asserter est une hypothèse non testée.
65. **Chiffres de grammaire de plans non reproductibles** : une première mesure (139 scénarios, 1 431 plans, 408 actifs, médiane 1,70 s) venait d'un script jeté sans être gardé ; le script versionné `tools/cameras/build_dataset.py` donne 108 scénarios dédupliqués (1 310 plans, 333 actifs, médiane 1,8 s). Les anciens chiffres sont abandonnés, ceux du check font foi. Leçon : une mesure citée doit sortir d'un script commité. Dans la même passe, un `find /` a dépassé le périmètre de recherche (projet ou `~/projects` au plus) → règle `search-scope`.

### Erreurs relevées par T14 (chapitre 4, rendu)
66. **Verdict de FOV trop large** : la formule de `0x4513e0` (largeur fixe calculée pour 16:9) était prête à renverser la décision C4
    alors que `0x50b180` (`H = 2 tan(fov/2)`, `W = H × aspect`) et `0x50aac0` suivent la convention verticale classique, et que les
    données portent deux FoV (4:3 et 16:9). Cause : une fonction trouvée, portée non bornée. → conclusion limitée à la vue[0] mise à
    jour par `0x4513e0`, les deux autres usages du 16/9 codé en dur relevés (`0x4b2670`, `0xa59950`), la sélection 4:3/16:9 laissée `[?]`.
67. **Libellés de checks plus forts que leur code** (même leçon que le n° 64) : des lignes « fov 37,5/50/60 : angle vertical… »
    évaluaient ma propre fonction `extents()` (aucune mesure de l'exe) et une ligne « défaut 60°, 16/9 » n'assertait ni 60° ni 16/9. →
    relabellisé « illustration », immédiats vérifiés à l'appel (`0x794950`).
68. **Pseudo-code Ghidra pris pour le binaire** : j'ai écrit le check de `0x50aaf0` d'après le x87 du décompilateur (`fdiv`), alors que
    la fonction est en SSE (`divss`/`movss`), et la fenêtre de désassemblage était trop courte (0x59 octets pour 0xb5). Les deux échecs du
    check l'ont montré. → toujours désassembler (capstone) avant d'écrire un check d'instructions.
69. **Signe faux dans l'hypothèse `ExpLuminance`** : j'avais modélisé le texel précédent comme `ln(dernier)` ; le shader lit son inverse
    (`−ln(dernier)`, sortie = `1/L'`). Le check a échoué, l'hypothèse a été corrigée, pas le check.
70. **Débit de contexte et mémoire** : `batch_decompile` de trois grosses fonctions a renvoyé 65 000 caractères (fonctions de sérialisation
    sans rapport) ; `q.py` importé avec 8 Go déjà pris a échoué (`Cannot allocate memory`) ; un `cd` avec glob dans le répertoire du
    scratchpad a échoué (« too many arguments »). → décompiler de petites fonctions ciblées par lot de 5 au plus, chemins absolus sans glob.
71. **`Mass` oublié dans le plan du sous-bloc `Chassis`** (`docs/19` A.1 : « 30 réglages ») : le premier réglage de `0x8df100` (`Mass`, `+0x0`, 1 à 4 000)
    a son nom dans une donnée (`&DAT_00c23ce4`), pas dans une chaîne reconnue ; l'extraction à la main était partie des chaînes. Le nouvel extracteur,
    qui suit les appels et non les chaînes, en trouve 31 + le vecteur `COM`. → A.1 corrigée, `check_vehicle_registrars.py` compare les deux tables (30 + `Mass`).
72. **Taille de fonction devinée** : j'ai désassemblé `0x8df100` sur 1 500 octets au lieu de 2 920 (`functions.tsv`) ; les groupes `GreasedWall` et
    `CarCarCollisions` manquaient, sans erreur visible. Repéré en comparant à la table déjà publiée. → les tailles viennent de `functions.tsv`.
73. **Extracteur de réglages : offsets et plages faux, trouvés par recoupement** (trois causes) : (a) un registre de pointeur gardait sa valeur d'un réglage à
    l'autre (faux `+0x0`, repérés par le test « deux champs au même décalage ») ; (b) le registre de base peut être incrémenté sur place (`add edi,0x78`) ;
    (c) les plages de courbes étaient lues aux mauvais emplacements de pile tant que je ne suivais pas les `push`/`ret N` (décalage de 8 octets), puis un
    registre d'adresse périmé était pris pour le pointeur de l'enregistrement. Aucun de ces défauts n'était visible dans la sortie ; seuls le chevauchement
    des champs, l'égalité avec les trois lignes de données de chaque courbe et la comparaison avec A.1 les ont montrés. → ces trois mesures sont dans le check.
74. **Libellés de checks plus forts que leur code (encore, cf. n° 67)** : « sauf Suspension » alors que l'assertion tolérait deux autres vides de 4 octets ;
    « les plages ne sont pas des clamps » alors que je n'avais mesuré que des valeurs hors plage dans les fichiers ; « version plus ancienne du schéma » sans test.
    → libellés alignés mot à mot sur l'assertion ; la lecture du setter (`0x487540`, sans comparaison) est un check à part ; les causes restent `[inf]`/`[?]`.
75. **Coût de contexte des lectures REA** : `procedure_pseudo_code` renvoie le texte deux fois (brut et normalisé), ≈ 20 000 jetons par fonction de 2 500 octets ;
    trois lectures m'ont suffi pour comprendre le motif, les 17 fonctions sont ensuite passées par un extracteur sur le désassemblage. → pour des fonctions
    en série du même motif : lire une ou deux, puis scripter.
76. **Hypothèse « le pas physique reçoit la constante 1/60 brute » (T13)** : le premier check de `0x53a390` l'affirmait ; l'assembleur montre que ses arguments sont le dt *local* `[esp+0x30]` (1/60, multiplié par le réglage de debug si `0xd71200`), le temps cumulé `[esp+0x34]` et l'indice du sous-pas. Check corrigé dans ce sens (jamais affaibli) ; le chapitre dit « dt local ».
77. **Boucle lue sur le type décompilé** : dans le pseudo-code de `0x4b2670`, la borne de boucle apparaît comme `(int)param_2` (un flottant, 1/60) ; ce n'est qu'une variable de pile réutilisée. L'assembleur donne `N = retour de 0x7bdea0`, rangé de `esi` à `[esp+0x54]` avant l'appel et relu en `[esp+0x48]` après. Leçon : le type d'un paramètre décompilé ne dit rien de l'usage d'un emplacement de pile ; mesurer sur les instructions, et prouver l'identité des emplacements (`0x4af810` finit par `ret 0xc`).
78. **Plages de fonctions tronquées par `functions.tsv`** : l'initialisation statique `0xb662d0` y a une taille de 12 octets, trop courte pour contenir les 8 états et les variables de réglage (code jusqu'à ≈ `0xb78000`) ; mon check échouait pour cette seule raison. De même `q.py owner()` rend le début de la fonction *précédente* pour toute adresse, ce qui m'a fait attribuer à tort des appels de `0x75615b` à `0x755f9f`. Leçon : borner les listes d'instructions par l'adresse, jamais par la taille tabulée seule.
79. **Absences affirmées sur un graphe d'appels sans appels indirects** (même piège que le n° 62) : j'avais écrit « D3D9 n'est pas créé depuis le démarrage » parce qu'aucune arête directe n'y menait. La fente 0 de `Init::cSystem` (`0xa13880`, appelée par `0x401160` via la table `0xc4a618`) crée la fenêtre et l'objet Direct3D 9 : un appel virtuel que `calls.tsv` ne voit pas. Corrigé en affirmation positive (le check suit la table virtuelle). L'audio reste [?] : pas d'arête statique, ce qui n'est pas une preuve d'absence.
80. **Drapeau supposé constant** : `0xd1135c` (choix du chemin avec/sans pas) semblait « jamais écrit » d'après `q.py refs` ; en réalité deux des quatre occurrences de l'adresse sont dans `0x78ad10`, qui le bascule (si le drapeau de debug est levé). J'avais confondu deux listes de références affichées à la suite. Check réécrit : compte les quatre sites, vérifie le garde et l'unique écriture.
81. **Sortie volumineuse inutile** : décompiler par REA une adresse qui n'est pas un début de fonction (`0xa17ff0`, un saut `jmp`) a renvoyé ≈ 25 Ko de journal Ghidra, et j'ai listé tous les imports FMOD (≈ 100 lignes) pour y chercher `update`. Avant de décompiler, vérifier que l'adresse est dans `functions.tsv` ; filtrer les listes d'imports. Dans le check : une ancre d'ordre cherchée sur toute la fonction (`0x4d0310`) était mal placée, corrigée en bornant les ancres par plage d'adresses.
82. **Table de lexèmes comptée à 17 au lieu de 18** (T20) : `0xd5e608..0xd5e64c` prise pour 17 entrées ; le check échouait avec une 19e entrée vide. → 18 noms, de `TOK_EOF` à `TOK_STATE_NONE`.
83. **Valeurs de départ lues hors du fichier** (T20) : `.data` n'a que 0x70000 octets sur disque, le reste est du BSS ; `0xd8b058` lu « 01 » alors que c'étaient les octets de la section suivante. → le check compare à la taille brute de la section, au-delà = BSS (zéro).
84. **Affirmation « seul `cSerialiseTweakVar` est construit » écrite avant de compter** (T20) : appelants mesurés 5 (TweakVar), 6 (BIN), 37 (XML). Même piège que le n° 62. → trois comptes dans un check.
85. **Libellé de check inversant min et max** (T20) : l'export des nœuds passe (+8, +0xc, valeur, −1) ; le même jet contenait un test tautologique (`… or True`). Même famille que les n° 64, 67 et 74. → comparaison de la séquence exacte d'instructions.
86. **Balayage d'octets `E8` sans recouvrement** (T20) : `finditer` perdait des appels cachés derrière un faux positif (616 au lieu de 633). → anticipation `(?=…)` recoupée par désassemblage linéaire. À noter : `calls.tsv` et `q.py refs` ne voient pas les petits initialiseurs statiques (fonctions tronquées dans `functions.tsv`, `refs` ne couvre que `.text`).
87. **Préfixe `Catnip` cherché comme chaîne référencée** (T20) : c'est un pointeur `.data` (`0xd41ee4`) copié en `this+4`. → chaîne lue via le pointeur.
88. **`objdump` échoue avec « Cannot allocate memory » quand la machine est chargée (T20, mineur) → repli sur capstone.** (T20)
