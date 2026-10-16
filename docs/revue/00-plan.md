# Revue d'architecture de Split/Second : plan

Livrable final du projet, demandé par l'utilisateur : **une analyse « à la Fabien Sanglard », très complète**, d'un moteur de jeu
de 2010 lu *de l'intérieur*, sans le code source. Objectif du projet : une **réimplémentation fidèle et surtout documentée** ;
cette revue en est la documentation de fond. Le billet de blog (`docs/blog.md`) n'en sera que le résumé.

## Ce que « à la Sanglard » veut dire ici
- **Une enquête, pas un catalogue.** Chaque chapitre part d'une question concrète (« comment le jeu rembobine-t-il le temps ? »),
  suit les indices, et arrive à un mécanisme compris.
- **Du détail vérifiable.** Adresses, tailles, constantes, extraits courts de pseudo-code décompilé (marqués comme sortie de
  décompilateur, pas comme source d'origine), tableaux de mesures sur tout le corpus.
- **Beaucoup de schémas** : Mermaid pour les flux, états et dépendances ; diagrammes ASCII « paquet » pour les formats
  binaires ; tableaux pour les chiffres.
- **De la franchise.** Chaque chapitre dit ce qui n'est pas su et renvoie vers les erreurs commises en chemin
  (`docs/erreurs.md`), qui font partie de l'histoire.

## Règles de rédaction
1. **Marques de certitude** sur chaque affirmation : **[obs]** mesuré (idéalement par un check de `specs/checks/`), **[inf]** inféré,
   **[?]** inconnu. Une affirmation sans mesure n'est jamais `[obs]`.
2. **Le fil de lecture est technique** : par sous-système, du plus structurant au plus spécialisé. L'**époque** (2008-2010) n'est
   **pas** le fil du récit.
3. **Les encadrés d'époque** (approche « archéologique ») : hors fil, 5 à 8 lignes, un fait daté mesuré plus au plus une phrase
   de contexte `[ctx]`. Règles et matière première dans [`fouilles.md`](fouilles.md).
4. Les extraits de code sont **courts**, annotés, avec leur adresse ; les noms de fonctions sont ceux que Ghidra invente
   (`FUN_…`) sauf quand le RTTI ou une chaîne de message en donne un vrai.
5. Chaque chapitre se termine par **« Ce que je ne sais pas encore »** et par la liste des checks qui verrouillent ses chiffres.
6. Langue : français ; identifiants de code en anglais ; commentaires de code en anglais.

## Gabarit d'un chapitre

```mermaid
flowchart LR
    Q["La question"] --> S["Ce qu'on sait<br/>avec marques de certitude"]
    S --> H["Comment on le sait<br/>méthode, mesures, checks"]
    H --> M["Le mécanisme<br/>schémas, extraits annotés"]
    M --> L["Ce qu'on ne sait pas encore"]
    M -.-> E["Encadré d'époque<br/>hors fil, facultatif"]
```

## Chapitres, état et sources

Légende : **prêt** = matière établie, il reste à rédiger ; **partiel** = matière incomplète ; **à enquêter** = analyse à faire.

| N° | Chapitre | Contenu visé | Matière existante | Tâche | État |
|---|---|---|---|---|---|
| 0 | Avant-propos | méthode (analyse statique, checks), limites (protection, pas de lancement), conventions | `docs/05`, `docs/20`, `specs/` | — | prêt |
| 1 | Vue d'ensemble | l'exécutable, les middlewares, les plateformes, les couches | `docs/15`, `docs/21`, `docs/22` | T12 | partiel |
| 2 | Données et archives | les 42 archives, LZSS, hash de chemin, noms, formats de contenu | `docs/02`, `03`, `04`, `17` | T7 | prêt |
| 3 | Démarrage et boucle principale | point d'entrée, initialisations, pas fixe à 60 Hz, sous-pas, ordre des mises à jour | `docs/13` (boucle de simulation) | **T13** | à enquêter |
| 4 | Rendu | moteur Crayon2, secteurs et occlusion, matériaux (RDHS/IRDS/CXF), post-traitement, tone mapper, FOV, particules | `docs/17`, `docs/21` (C3, C4) | **T14** | partiel |
| 5 | Physique : Havok et sa couche | Havok 5.5 lié, packfiles, couche maison | `docs/12`, `13`, `16`, `19` | T3, T5 | partiel |
| 6 | Conduite et collisions | modèle de véhicule, réglages `.params`, table de collision | `docs/19` | T2 | partiel |
| 7 | Powerplays, Nemesis et rembobinage | timelines, adversaires, caméras de takedown | `docs/13`, `docs/15` | T1, T11 | partiel |
| 8 | Intelligence artificielle | `SSAI`, pilotes, contextes de conduite | RTTI (`docs/15`) | **T16** | à enquêter |
| 9 | Audio | FMOD, `LLAudio2`, mélangeur dynamique, machine à états | RTTI (`docs/15`) | **T15** | à enquêter |
| 10 | Interface | Scaleform, commandes typées `Gfx…_T`, front-end | `docs/15` | **T17** | à enquêter |
| 11 | Réseau | Quazal, salons, compétitions | RTTI (`docs/15`) | **T18** | à enquêter |
| 12 | Mémoire, tâches et flux | allocateurs, `JobStream`, streaming des secteurs | `docs/09` (chargeur d'archives) | **T19** | à enquêter |
| 13 | Outils internes | variables de réglage, `.params`, mise à jour en direct | `docs/19`, `FORMATS.md` | **T20** | partiel |
| 14 | Les middlewares : liés, utilisés, remplacés | code mort, surcharges, contournements | `docs/22` | T12 | à enquêter |
| 15 | Plateformes et héritage console | données par plateforme, champs gros-boutistes, SM3 | `docs/21` | — | partiel |
| 16 | Ce que le port a appris | Rust sans `unsafe`, wasm, specs avant le code | `docs/11`, `18`, `20`, `21` | T8, T9 | partiel |
| 17 | Annexes | journal des erreurs, checks, glossaire, index des adresses | `docs/erreurs.md`, `specs/README.md` | — | prêt |

## Ordre de travail
1. **T13 (boucle principale)** d'abord : c'est le fil qui relie tout le reste, et la boucle de simulation est déjà entrevue
   (`docs/13`, §5).
2. **T14 (rendu)** ensuite : c'est le chapitre le plus attendu et celui où la fidélité visuelle se joue.
3. Les chapitres « à enquêter » restants (IA, audio, interface, réseau, mémoire) se traitent **par la même méthode que la
   physique** : RTTI, vtables, chaînes de message, puis décompilation ciblée par lots.
4. La rédaction des chapitres « prêt » peut se faire **en parallèle** (agents de fond, sans Ghidra), comme pour T4, T6 et T8.

## Contrôle qualité avant de déclarer un chapitre terminé
- toutes les affirmations `[obs]` sont adossées à un check qui passe (`specs/run.sh`) ;
- les diagrammes passent `tools/mermaid-check.sh` ;
- les faits d'époque sont séparés du fil et marqués `[ctx]` ;
- la section « Ce que je ne sais pas encore » existe et est honnête ;
- le chapitre est dans `docs/_sidebar.md` et dans `docs/README.md`.
