# SUPERVISEUR — pilotage autonome du projet Split/Second

Ce fichier est la **source de vérité** pour travailler sans relance humaine. Une relance planifiée (cron de session)
rouvre ce fichier ; chaque passe lit l'état, avance, met à jour l'état, puis s'arrête.

## Mission
**Objectif (précisé par l'utilisateur) : une réimplémentation FIDÈLE et surtout DOCUMENTÉE** — comportement identique à l'original ; les détails de mise en œuvre sont laissés à mon jugement. Règle : face à un choix, reproduire d'abord ce que faisait le jeu d'origine (mesuré dans l'exe ou les données) ; chaque choix est consigné avec sa preuve et son niveau de certitude dans `docs/` (registre de décisions) ; les améliorations modernes (ultra-wide, manettes récentes, hautes résolutions…) sont des **options désactivées par défaut**, jamais un changement du comportement de référence.
Reconstruire le moteur de Split/Second en Rust, usage **strictement personnel** (voir `docs/12-havok.md`) :
formats de données, physique (couche maison + Havok), rendu wgpu compilable en wasm, manettes Xbox, hautes
résolutions, éditeur de niveaux. Objectif final de documentation : `docs/blog.md`.

## Garde-fous (jamais, même en autonomie)
1. **SecuROM** : ne pas retirer la protection, ne pas dumper un processus du jeu, ne pas lancer le jeu pour en
   extraire du code. Analyse statique du fichier sur disque uniquement.
2. **Ne pas modifier** le dossier d'installation du jeu (lecture seule). Ne rien supprimer hors `out/`, `analysis/`,
   dossiers temporaires du projet.
3. **Rien de publié** : pas de `git push`, **aucun remote** (le dépôt git est un filet de sécurité strictement local), pas de téléversement, pas d'artefact public. Les données du jeu et le code
   issu de Havok restent locaux.
4. **Pas de nouvelle installation globale** ni de modification de `~/.claude.json`, `settings.json`, du cron ou des
   MCP sans demande explicite de l'utilisateur (Ghidra + REA sont déjà en place).
5. **Machine partagée** : Ghidra headless ≤ `MAXMEM=3G`, `nice`, une seule instance ; ne pas annuler une requête
   REA en cours (cela détruit la session Ghidra).
6. Rien d'irréversible ni d'externe sans accord : en cas de doute, écrire la question dans `docs/QUESTIONS.md` et
   **passer à la tâche suivante** (ne jamais bloquer en attendant une réponse).
7. **Autres dépôts locaux de l'utilisateur (ex. `/home/jroudaut/projects/alta`) : lecture seule uniquement** (lire, `ls`, `grep`, `git status/log/diff`) ; aucune écriture, aucun commit, aucun build ni test là-bas. Les livrables restent dans ce projet ; une intégration se décrit dans la doc.

## Protocole d'une passe
1. `tools/supervisor/health.sh` → lire l'état (processus, fichiers d'analyse, dernière activité).
2. Choisir la **première tâche `doing`**, sinon la première `todo` du backlog ci-dessous.
3. Travailler par **tranches courtes** (une question précise à la fois) ; privilégier `tools/q.py` et les TSV
   (`analysis/`) avant d'appeler REA (chaque appel REA ≈ 3 Ko de métadonnées) ; décompiler en lots (`batch_decompile`).
4. À chaque résultat utile : mettre à jour `docs/` (fichier de l'étape + `mistakes.md` si faux pas) et la mémoire projet.
   Docs visuelles : un diagramme Mermaid dès qu'il dit mieux que le texte (flux, états, hiérarchies, dispositions
   mémoire, répartitions). Nouveau fichier → ligne dans `docs/README.md` **et** dans `docs/_sidebar.md`.
   Vérifier les blocs : `tools/mermaid-check.sh docs/<fichier>.md` (≈ 4 s par bloc ; sans argument : tous les docs).
5. **Commits fréquents et atomiques** (demande utilisateur : timeline Gource) : un commit par modification logique pendant le travail (`tools/supervisor/snapshot.sh "docs: …" chemin…`, préfixes `docs:`, `specs:`, `tools:`, `analysis:`, `supervisor:`), pas seulement en fin de passe. Mettre à jour le backlog (statut, tentatives, notes d'une ligne), puis **`tools/supervisor/snapshot.sh "<message court>"`** (commit local ; le script refuse tout fichier de plus de 5 Mo), puis s'arrêter proprement.

## Gestion d'erreur (reprise sans attendre l'utilisateur)
- Toute erreur est **journalisée** dans `docs/mistakes.md` (quoi / cause / correction), même corrigée.
- Une approche qui échoue → **changer de méthode** (pas de répétition à l'identique). Max **2 tentatives** par
  approche, **3 approches** par tâche ; ensuite statut `blocked` + raison dans le backlog + question dans
  `docs/QUESTIONS.md`, et passer à la tâche suivante.
- Outil indisponible (REA/Ghidra) : repli sur Python (`tools/q.py`, `tools/rtti.py`), sur `objdump`, ou sur le projet
  Ghidra sauvegardé (`tools/ghidra/run_script.sh`, **sans ré-analyse**). Session REA perdue : `open_binary` de nouveau
  (analyse ≈ 8–25 min, délai déjà réglé à 1 h) ou rester sur les TSV.
- Dépassement de délai : lancer en arrière-plan (`nohup`/tâche de fond) et reprendre à la notification.
- Aucune passe ne doit se terminer sans avoir écrit son état dans ce fichier.

## Condition d'arrêt
Backlog entièrement `done` ou `blocked` : rédiger `docs/blog.md` (billet de synthèse, erreurs comprises), faire le
bilan dans `docs/QUESTIONS.md`, puis **supprimer la relance** (`CronDelete`).

## Backlog (ordre de priorité) — statuts : todo / doing / done / blocked
| # | Tâche | Statut | Essais | Notes |
|---|---|---|---|---|
| T1 | Rewind du temps (docs/13) : structure, anneaux, relecture cinématique, boucle, machine d'états, **déclencheur = caméras de takedown** | done | 3 | reste secondaire : anneaux des 10 autres sous-systèmes ; fonctions de pose position/vitesse 0x8bf030, 0x8bd600, 0x8bba80, 0x8bc700, 0x8bc730 = jonction avec T5 |
| T2 | Véhicules : [fait] callback de collision, table 32×32, deux arborescences de réglages (A liée par nom, 71 fichiers ; B = kit véhicule Havok), chargeur `0x8da2e0`, **plan du sous-bloc Chassis (30 réglages, décalages, plages) et facteurs de masse par catégorie (0 standard, 1 drone, 2 boss ; valeurs réelles)** (docs/19 A.1–A.2, `check_vehicle_registry.py`) ; [fait aussi] les 17 enregistreurs (227 lignes, `check_vehicle_registrars.py`, docs/19 A.3–A.6) ; [reste] lecture des `Mods` (B), noms des couches, `cRejectRaycastChassisListener`, camions keyframed | doing | 5 | frottement/restitution corrigés (erreur n° 63) ; kit véhicule Havok à confirmer (T12/T5) |
| T3 | Reste de `Physics::` : filtres, triggers, break-off, activation, TOI, pools | done | 1 | |
| T4 | Lecteur `.hkx` Havok 5.5 en Rust (crate `hkx/`, docs/16) : 193 fichiers, 102 058 objets, 0 erreur, `cargo test` 4/4, wasm OK (recoupé) | done | 1 | reste : suivi des pointeurs, blobs MOPP et animations spline, comparaison avec `cSSHavokBinaryPackfileReader` de l'exe (REA) ; sens de `userTag` ; 3 582 corps à masse 1 kg (valeur d'export par défaut ?) |
| T5 | Havok utilisé par le jeu : monde, corps rigides, broadphase, solveur (partir des appels de T1–T3) | done | 1 | seulement ce que le jeu appelle |
| T6 | Formats `IRDS` / `RDHS` / `r0108` (agent B, docs/17, 4 checks) : IRDS 3 899/3 899, RDHS 1 274/1 274, r0108 variante A 11 385/12 346 (recoupé : `specs/run.sh` 16/16 PASS) | done | 1 | reste : variante B (961), uv/normales/tangentes, `.bin` orphelins, rôle des `.cxf`, clés de passe ; lecture dans l'exe (`cResourceManager<T>`) non tracée ; géométrie exportable en OBJ (3 exemples) |
| T7 | Noms de fichiers : exploiter `analysis/strings.tsv` + chemins construits à l'exécution | done | 1 | 594/15 199 résolus |
| T8 | Squelette workspace Rust `ss/` (ss-engine, ss-render wgpu 30, ss-native winit 0.30, ss-web) : `cargo check` natif et wasm, 2 tests, règle « pas d'E/S » vérifiée (recoupé) | done | 1 | limites : lancement natif intermittent sous WSLg et aucun pixel vérifié ; ss-web non testé dans un navigateur (wasm-bindgen CLI absent) ; ss-render sans lien avec ss-engine ; questions dans docs/QUESTIONS.md |
| T9 | Plan manettes Xbox (gilrs) + résolutions arbitraires : [plan fait dans docs/18] ; [reste] implémentation `gilrs` de `Input`, seuils d'origine (PlayerInput dans l'exe), cibles de rendu redimensionnables | done | 1 | dépend de T8 (fait) |
| T11 | Caméras de takedown : `RewindTimeMarker` (qui le pose), `Cameras::cTakeDownCameraMode`, `cGameEventSequenceCameraMode`, directeur de séquences, reprise de contrôle (`ai_to_human…`) | done | 1 | fonctions 0xab2140, 0xab2c60, 0xa9b4b0, 0xa98820, 0xa9b7e0 ; strings.tsv |
| T12 | Usage des middlewares : fonctions liées vs utilisées (Havok, FMOD, D3D/D3DX, DirectInput/XInput, Scaleform, Quazal), code mort ; plan et limites dans docs/22 ; nécessite d'étendre `ExportAnalysis.java` (plages d'adresses, références de données) | done | 1 | amorces mesurées : XInput = 1 import (ordinal 3 = XInputSetState), D3DX = 7 imports ; borne basse et haute, jamais un chiffre unique |
| T13 | Chap. 3 de la revue : démarrage, boucle principale, pas fixe à 60 Hz, sous-pas, ordre des mises à jour (point de départ : `0x4b2670`, `docs/13` §5) | done | 1 | fil conducteur de la revue |
| T14 | Chap. 4 : rendu (Crayon2), post-traitement, tone mapper (formules dans le bytecode CXF), construction de la projection (FOV vertical ou horizontal ?), particules, secteurs | done | 1 | décisions C3 et C4 de docs/21 |
| T15 | Chap. 9 : audio (FMOD, `LLAudio2`, `DynamicMixer`, `AudioStateMachine`) | done | 1 | |
| T16 | Chap. 8 : IA (`SSAI`, `AIBase`, pilotes Nemesis) | done | 1 | |
| T17 | Chap. 10 : interface (Scaleform, commandes `Gfx…_T`, front-end) | done | 1 | |
| T18 | Chap. 11 : réseau (Quazal, `Net`) | done | 1 | |
| T19 | Chap. 12 : mémoire, `JobStream`, streaming des secteurs | done | 1 | |
| T20 | Chap. 13 : outils internes (TweakVar, `.params`, mise à jour en direct) | done | 1 | |
| T21 | Caméras : documenter les mouvements de caméra (vocabulaire Tripod/Cameras, données `Cameras/Data`, grammaire de plans du `CameraDirector`), **style guide** de production, jeu de données JSON, **artefact** | done | 1 | demande utilisateur : livrables maintenant ; matière en mémoire (`camera-knowledge-idea`) |
| T22 | Ressources caméra pour Fast Track Studio (`resources/alta-camera/` : JSON, style guide, README) ; **pas de serveur MCP de ce côté** (consigne utilisateur) | done | 1 | alta lu en lecture seule |
| T10 | **Revue complète « à la Sanglard »** (docs/review/, plan 00-plan.md, encadrés d'époque hors fil) puis `docs/blog.md` (résumé) ; supprimer la relance en fin | todo | 0 | après T1–T9 et T11–T20 ; rédaction des chapitres « prêts » parallélisable |

## Conventions de code (demande de l'utilisateur, rétroactives)
- **Commentaires de code en anglais** (commentaires, docstrings, `//!`, `///`). Les documents `docs/` restent en français ;
  les messages affichés par les programmes ne sont pas des commentaires.
- **Format de fichier ⇒ diagramme ASCII « paquet »** dans le commentaire du module qui le lit : une ligne par mot de
  4 octets, décalages à gauche, champs nommés, tailles et champs non lus signalés. Dans un `//!` Rust, mettre le
  diagramme dans un bloc ```` ```text ```` (sinon rustdoc le compile). Ne documenter que ce que le code lit ou ce qui a
  été vérifié sur les données, et le dire.
- **Specs / checks avant le code (demande de l'utilisateur)** : une affirmation sur un format ou un comportement n'est
  marquée `[obs]` que si un check de `specs/checks/` la mesure sur toutes les données concernées ; on écrit le check, on le
  lance, puis seulement le code. Un check qui échoue corrige l'hypothèse, on ne l'affaiblit pas. `specs/run.sh` doit passer
  avant de fusionner le travail d'un agent et à la fin de toute passe qui a touché au code.
- **Pas de `unsafe`** dans nos crates Rust (cible wasm) : `#![forbid(unsafe_code)]` à chaque racine, vérifié par
  `specs/checks/check_no_unsafe.py` (test négatif inclus). Un besoin d'`unsafe` est une question pour l'utilisateur
  (`docs/QUESTIONS.md`), jamais une exception silencieuse.
- Les règles de commentaires de `~/.claude/CLAUDE.md` restent valables hors diagrammes (pas de commentaire qui narre le
  code, pas d'historique).

## Mode parallèle (agents)
Le goulot est la session Ghidra (une seule, ≤ 3 Go) : **T1, T2, T3, T5 restent en série** et sont faites par le
superviseur. Les chantiers sans exe ni Ghidra peuvent tourner en parallèle dans des agents de fond.

| Agent | Tâche | Périmètre d'écriture exclusif |
|---|---|---|
| A | T4 — lecteur `.hkx` Havok 5.5 en Rust (TERMINÉ) | `hkx/` (crate autonome, sans workspace racine), `tools/hkx/`, `docs/16-havok-packfiles.md` |
| B | T6 — formats `r0108` / `IRDS` / `RDHS` (TERMINÉ) | `tools/formats/`, `analysis/formats/`, `docs/17-irds-r0108-formats.md` |
| C | T8 — squelette Rust natif + wasm (TERMINÉ) (`ss-engine`, `ss-render` wgpu, `ss-native`, `ss-web`) | `ss/` (son propre workspace, dépend de `../ssark`), `docs/18-rust-skeleton.md` |

Règles communes :
- **Interdit aux agents** : éditer `SUPERVISOR.md`, `docs/README.md`, `docs/_sidebar.md`, `docs/mistakes.md`,
  `docs/QUESTIONS.md`, la mémoire, le cron, les MCP ; appeler REA/Ghidra (session unique, réservée au superviseur).
  Ils consignent erreurs et questions **dans leur propre doc** (sections « Erreurs » et « Questions ») ; le superviseur
  fusionne (backlog, `mistakes.md`, index, sidebar) quand l'agent a terminé.
- Mêmes garde-fous que ci-dessus (SecuROM, rien de publié, jeu en lecture seule).
- Machine partagée : `nice`, `cargo -j 3`, pas plus de 2 Go de mémoire par agent (la session Ghidra ne doit pas être
  tuée par un manque de mémoire).

## Journal du superviseur (une ligne par passe : date — tâche — résultat — suite)
- 2026-10-16 19:25 — mise en place — fichier + health.sh + relance — T1
- 2026-10-16 ~19:40 — correction : 33 archives de niveaux manquantes extraites, bug de taille des .stream.ark corrigé (erreurs n° 19–21), docs/15 architecture ajouté — T1
- 2026-10-16 ~19:55 — T1 — système RewindTime cartographié (interface 3 méthodes, 11 sous-systèmes, historique 1024×360), erreur n° 24 (sens inversé) corrigée, docs 13 et 15 réécrits — T1 : décompiler les méthodes de sauvegarde/restitution de cVehicleRewindTimeManager
- 2026-10-16 ~20:13 — parallélisation — agents A (T4), B (T6), C (T8) lancés en fond, périmètres exclusifs ; superviseur reste sur T1 (Ghidra) — fusionner leurs docs à leur retour
- 2026-10-16 20:20 — T1 — anneaux (360×0x400, 800×0x4c), relecture cinématique (vitesse = écart×60 Hz), ordre restaurer→simuler→enregistrer, machine d'états centrale (+0x100 mode…) ; erreurs n° 25–26 ; docs/13 réécrit, diagrammes validés — suite : déclencheur (0x7bdf30/0x4c2130/0xa9b4b0/0xab2140) puis T2 ; agents A/B/C toujours en cours (fusion à leur retour)
- 2026-10-16 20:22 — T1 terminée — déclencheur du rembobinage = caméras de takedown (chaînes du moteur : RewindTimeMarker, critères Rewind/SlowMo/Cut, options RaceSetup) ; actions 0x32/0x33 = commande de debug ; docs/13 §7 + diagramme de séquence validé ; T11 ajoutée — suite : T2 (véhicules) ; agents A/B/C encore en cours
- 2026-10-16 20:27 — T4 terminée (agent A) — rapport recoupé : 193 .w57, cargo test 4/4, wasm OK, docs/16 + mermaid OK ; erreurs fusionnées (n° 28–32), README/sidebar à jour ; docs/12 corrigé (91 → 193) — T2 en cours (collisions châssis), agents B et C encore actifs
- 2026-10-16 20:28 — T8 terminée (agent C) — rapport recoupé : check natif+wasm OK, 2 tests, règle E/S OK, docs/18 + mermaid OK ; erreurs n° 33–37 et 6 questions fusionnées ; T9 : plan fait — T2 (collisions châssis) en cours ; agent B (T6) encore actif
- 2026-10-16 20:29 — T2 — callback de collision du châssis décortiqué (4 méthodes), table de types 32×32 reconstituée en rejouant 0x7d9b20 (analysis/collision-type-matrix.tsv, 30 paires, 17 types), docs/19 ; erreurs n° 38–40 — suite : couches de cCollisionFilter, config véhicule ↔ .params ; agent B (T6) encore actif
- 2026-10-16 20:54 — T2 — réglages de collision retrouvés en données (.params : handling véhicules, rigidbodies), format .params documenté, docs/19 §4 ; erreur n° 41 — suite : fonction qui charge Mods/Collisions dans la config véhicule (+0x1158…), couches ; agent B (T6) toujours sans rapport
- 2026-10-16 21:18 — conventions — commentaires de code en anglais (traduits, rétroactif) + diagrammes ASCII « paquet » pour les formats (ssark, hkx, reflect, sxet_dds) ; specs/ créé (7 checks + run.sh, tout PASS en 1 min 32) ; forbid(unsafe_code) sur 8 racines ; docs/20 ; erreurs n° 42–43 — suite : T2 (chargeur de Mods/Collisions) ; agent B (T6) reçoit les nouvelles règles
- 2026-10-16 21:21 — dépôt git local créé (2 commits, 112 fichiers, jamais de remote) + snapshot.sh + check_git_safety ; agent B (T6) : 1er rapport reçu, IRDS 3899/3899 et RDHS 1274/1274 recoupés par moi, contrôle r0108 en cours ; B relancé avec les règles specs/anglais, second rapport attendu avant fusion de docs/17
- 2026-10-16 21:24 — T2 — réglages de collision : 6/25 noms dans l'exe (check_params_exe_names), registre 0x8df100 (facteurs de masse par catégorie, noms exacts), docs/19 §5 ; erreur n° 44 (formulation trop forte) — suite : appelant 0x8da2e0 et chargeur des Configs ; agent B (T6) toujours actif (checks en cours), docs/17 non fusionné
- 2026-10-16 21:28 — T6 terminée (agent B) — rapport recoupé par `specs/run.sh` (16/16 PASS dont ses 4 checks, 2 min 53) et par mes propres runs des parseurs ; docs/17 + index/sidebar, 14 erreurs (n° 45–58) et 6 questions fusionnées ; docs 04/15 et FORMATS.md corrigés — tous les agents sont terminés ; suite : T2 (chargeur 0x8da2e0), puis T3/T5/T7/T9/T11

- 2026-10-16 21:45 — questions des agents : registre de décisions docs/21 (12 questions : 5 décidées/résolues avec preuve, 1 résultat majeur « DirectInput, XInput = vibrations seulement », 6 en cours) ; check_cxf_links (1271/1271) ; wasm-bindgen installé localement ; erreurs n° 59–60 ; but du projet = réimplémentation fidèle et surtout documentée ; T12 (middlewares lié/utilisé + remplacements) planifié ; revue « à la Sanglard » demandée (plan à venir)
- 2026-10-16 21:48 — revue « à la Sanglard » planifiée (docs/review/00-plan.md, 18 chapitres, ordre de travail T13 puis T14) ; approche archéologique en encadrés hors fil (docs/review/digs.md, 14 faits datables mesurés, check_dating.py) ; T13–T20 ajoutées au backlog ; faits d'époque : exe lié le 2010-05-05 (MSVC 8.0), zlib 1.2.3, Havok 5.0/5.1/5.5, CRT statique, DirectInput, SM3
- 2026-10-16 21:55 — T2 — correction majeure : deux arborescences de réglages de véhicule (A liée par nom, 71 fichiers ; B = données du kit véhicule Havok) ; chargeur 0x8da2e0 → 18 enregistreurs ; kit véhicule Havok lié (13 classes, 6/7 noms identiques) ; docs/19 §4 réécrite, docs/12 et 22 complétées ; check_vehicle_configs (7/7) ; erreurs n° 61–62 — suite : relier noms enregistrés et décalages (enregistreurs 0x8e5130… 0x8dc800), puis T13
- 2026-10-16 21:58 — T2 — plan du sous-bloc Chassis tiré de 0x8df100 (30 réglages, décalages, plages ; analysis/vehicle-chassis-registry.tsv) ; plages données = plages code sur 2 053 occurrences ; facteurs de masse = emplacements 0x1180…0x11a0, catégories 0/1/2 + état crashé (5), valeurs réelles (boss ×0,1 vs drone ×10, etc.) ; correction frottement/restitution ; check_vehicle_registry (6/6 après correction d'un appariement trop large) ; erreurs n° 63–64 — suite : les 17 autres enregistreurs, puis T13
- 2026-10-16 22:22 — demande utilisateur : (1) idée « caméras / style guide / MCP pour Fast Track Studio » mise en **mémoire seulement** (T21, T22 en `différé`, matière mesurée conservée) ; (2) **plus aucune interaction avec les autres dépôts locaux** (garde-fou n° 7) ; transparence : j'avais lu en lecture seule 4 fichiers du dépôt alta avant la consigne, rien modifié — T2 reste la tâche en cours
- 2026-10-16 22:23 — règle mise à jour : autres dépôts locaux en **lecture seule** autorisée (garde-fou n° 7) ; T21/T22 réactivées (livrables caméra : documentation, style guide, JSON, MCP, artefact) ; trouvé : données de caméra = sections `Cameras/Data/<id>.params` (id = horodatage Unix 2009-2010) + grammaire de plans `CameraDirector` (CrashMode, TakeDownSequences, PowerplaySequenceDirector)
- 2026-10-16 22:25 — point de reprise avant /compact : chantier caméra T21/T22 en cours, état détaillé et prochaines étapes dans la mémoire `camera-knowledge-idea` ; `tools/cameras/params.py` écrit ; grammaire de plans mesurée (139 scénarios, 408 plans actifs, médiane de coupe 1,70 s) ; T2 en pause (registre Chassis fait, 17 enregistreurs restants) ; T13 à venir


- 2026-10-16 22:55 — T21/T22 faits : `tools/cameras/build_dataset.py` → `analysis/camera-knowledge.json` (2 791 sections, 49 signatures, 108 scénarios/1 310 plans), check `check_camera_dataset.py`, `docs/review/{cameras,camera-style-guide}.md`, `resources/alta-camera/`, artefact privé https://claude.ai/artifact/Vjspku9UrAQDabCfY7CDY9. Serveur MCP supprimé sur demande. Reste : appariement section→classe `*Data`, CrashMode, FoV vertical/horizontal. Règle : aucune recherche hors projet/`~/projects`.
- 2026-10-16 23:20 — T14 faite (agent) : `docs/review/04-rendering.md`, `check_render_chain.py` (50 vérifications), `tools/shaders/{d3d9dis,sm3sim}.py` ; C4 décidée : FoV de la donnée = angle vertical à 16:9 (largeur de vue 2·tan(fov/2)·16/9). Reste : choix 4:3/16:9 à l'exécution, écran partagé, sortie sRGB, ordre des passes. T13 et T2 en cours (agents).
- 2026-10-16 23:40 — T13 faite (agent) : `docs/review/03-main-loop.md`, `check_main_loop.py` (63 assertions) ; affichage plafonné à 30 i/s, pas de simulation fixe 1/60 s (2 ticks par 1/30 s, max `NetTemp/TickRateMax`), Update puis Render par image. À faire : renuméroter les erreurs T13 (66–71 en doublon avec T14/T2) quand T2 aura fini.
- 2026-10-16 23:55 — T2 (suite) faite (agent) : 17 enregistreurs (174 flottants, 49 courbes, 3 vecteurs, 1 booléen), A.1 corrigée (31 flottants, `Mass`), 136 valeurs de fichiers hors plage du code (plages = métadonnées ?). Erreurs T13 renumérotées 76–81 (collision de numérotation entre agents parallèles : à l'avenir, un agent écrit ses erreurs dans son rapport et je les insère). Reste T2 : `Mods` (B), couches.
- 2026-10-17 00:20 — T20 faite (agent) : `docs/review/13-internal-tools.md`, `check_tools.py` (67 assertions) ; 5 415 sites d'enregistrement de variables, 1 302 fichiers `.params` conformes, `NullTweakInterface` seule implémentation (pas de lien réseau), menu de debug construit sans condition, `Cheats/qa_menus` en BSS. Reste : analyseur `.params` non localisé, lien noms construits ↔ nœuds. Erreurs n° 82–88 insérées.
- 2026-10-17 01:10 — T15 (audio, `check_audio.py` 72 checks) et T16 (IA, `check_ai.py` 80 assertions) faites (agents) ; erreurs n° 89–101 insérées. Documentation entière traduite en anglais (voix impersonnelle, pas de première personne) ; fichiers renommés en anglais (docs/revue → docs/review, erreurs.md → mistakes.md). Reste : traduire SUPERVISOR.md ; mettre à jour docs/review/03-main-loop.md §8 question 2 avec la réponse audio (T15).
- 2026-10-17 02:10 — T17 (interface, 66 assertions), T18 (réseau, 44), T19 (mémoire/streaming, 102), T11 (powerplays et rembobinage, 52) faites (agents) ; erreurs n° 102–120 insérées ; corrections : chapitre 3 (0x537d00), docs/15 (Quazal 414), docs/13 §7 (RewindTimeMarker). Chapitres revue rédigés : 3, 4, 7, 8, 9, 10, 11, 12, 13. Restent : T12 (middlewares, ch. 1/14), T3, T5, T7, T9, puis T10 (revue complète + blog) ; SUPERVISOR.md à traduire en anglais.
- 2026-10-17 05:10 — T3 (chapitre 5 physique, 115 assertions), T5 (Havok utilisé : kit véhicule lié mais jamais construit, bornes A/B/C), T7 (2 594 chemins résolus sur 26 665 hashes, 10 assertions) faites ; erreurs n° 121–135 ; camemberts middleware dans docs/22. Restent : T12 (middlewares, ch. 1/14), T9 (manettes/résolutions), chapitres 1, 2, 6, 14–17 + avant-propos, T10 (revue complète + blog) ; SUPERVISOR.md à traduire ; T2 reste doing (Mods, couches) — à corriger : le kit véhicule Havok n'est pas le modèle de conduite (docs/19 §4.B).
- 2026-10-17 07:30 — T12 (middlewares: ch. 1 et 14, docs/22 réécrit, 53 assertions), T9 (entrées : pipeline DirectInput d'origine, 45 lignes par défaut ; redimensionnement + règle FOV C4 ; `gilrs` bloqué par libudev absente, voir QUESTIONS), chapitres 0, 2, 6, 15, 16, 17 faits (agents) ; erreurs n° 136–165 ; check_middleware_pies supprimé (supplanté). Revue : tous les chapitres écrits (0 à 17). Restent : T10 (relecture d'ensemble + blog.md + supprimer le cron), T2 (Mods arbre B, couches), traduire SUPERVISOR.md, réconcilier chiffres périmés (docs/03, docs/04, docs/21 B2/digs E11 big-endian, check_vehicle_configs docstring).