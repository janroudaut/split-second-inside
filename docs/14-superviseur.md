# 14 — Le superviseur : travailler sans relance humaine

Demande : « ajoute un agent superviseur pour pouvoir travailler seul sans que je te relance régulièrement, et
reprendre en cas d'erreur sans attendre mes retours ».

## Conception
Deux pièces, volontairement simples :
1. **`SUPERVISOR.md`** (racine du projet) : source de vérité = mission, garde-fous, protocole d'une passe, gestion
   d'erreur, condition d'arrêt, **backlog T1…T10** avec statut/essais/notes, journal du superviseur.
2. **Une relance planifiée** (cron de session, toutes les ~30 min) dont le prompt dit seulement : « lis
   `SUPERVISOR.md` et exécute son protocole ». Toute la logique vit dans le fichier, pas dans le cron : on peut
   changer le comportement en éditant le fichier, sans toucher à la planification.
Un script `tools/supervisor/health.sh` donne le bilan d'état en une commande (fichiers d'analyse, projet Ghidra,
mémoire, backlog), pour décider sans appels coûteux.

## Pourquoi pas un « vrai » agent séparé
Un sous-agent isolé perdrait le contexte (formats, adresses, erreurs passées) et coûterait un nouveau briefing à chaque
passe. Ici l'état persiste dans des fichiers lisibles (backlog, `docs/`, mémoire), donc n'importe quelle passe peut
reprendre, y compris après un redémarrage de Claude Code.

```mermaid
flowchart TD
  C(["Relance planifiée ~30 min"]) --> H["health.sh : état"]
  H --> T{"Tâche doing ?"}
  T -- oui --> W
  T -- non --> TD["première todo"] --> W
  W["Tranche courte<br/>q.py / TSV d'abord, REA ensuite"] --> R{Résultat ?}
  R -- utile --> D["docs/ + mémoire"] --> U["backlog + journal"] --> S([Arrêt de la passe])
  R -- erreur --> E["erreurs.md"] --> A{"≤ 2 essais<br/>≤ 3 approches ?"}
  A -- oui --> W
  A -- non --> B["blocked + QUESTIONS.md<br/>tâche suivante"] --> U
```

## Reprise sur erreur (sans attendre)
Journalisation systématique → changement de méthode (max 2 essais par approche, 3 approches) → statut `blocked` +
question dans `docs/QUESTIONS.md` → **passage à la tâche suivante**. Replis d'outils documentés (Python/TSV, projet
Ghidra sauvegardé sans ré-analyse, objdump).

## Limites à connaître
- La relance est **session-only** : elle n'existe que tant que cette session Claude tourne, et expire après 7 jours.
  Si Claude Code est fermé, il faut relancer une session (elle relira `SUPERVISOR.md`) et recréer la relance.
- Elle ne se déclenche que quand la session est **inactive** (pas pendant une requête en cours).
- Garde-fous inscrits dans le fichier (SecuROM, pas de publication, pas de modification du jeu ni de la config
  Claude, machine partagée). Le superviseur ne peut pas les assouplir seul : il écrit une question et continue.

## Filet de sécurité : dépôt git local
Demande de l'utilisateur : un dépôt git « en filet de sécu ». Il est **strictement local** (aucun remote, aucun push,
voir `SUPERVISOR.md`, garde-fou 3).
- **Suivi** (112 fichiers, 8,7 Mo au premier commit) : `docs/`, `specs/`, `tools/`, les crates `ssark/`, `hkx/`, `ss/`,
  `SUPERVISOR.md`, `FORMATS.md` et les exports texte de `analysis/`.
- **Ignoré** (`.gitignore`) : `out/` (6,6 Go de données extraites du jeu), `tools/dds_out/` (textures), les `target/`
  Rust (près de 3 Go), le projet Ghidra (régénérable en ≈ 8 min), les caches Python et `.claude/`.
- **`tools/supervisor/snapshot.sh "<message>"`** : `git add -A`, **refuse** de valider un fichier de plus de 5 Mo (signe
  qu'on allait committer des données du jeu : il désindexe et sort en erreur), sinon commit local avec les lignes
  d'attribution. À lancer en fin de passe.
- **`specs/checks/check_git_safety.py`** verrouille ces garanties : dépôt non vide, aucun remote, aucun fichier suivi de
  plus de 5 Mo, rien de suivi sous `out/`, `tools/dds_out/` ou le projet Ghidra.
- Un dépôt vide créé par `cargo new` dans `ssark/` gênait le suivi de ce dossier : je l'ai **déplacé** (pas supprimé)
  vers `analysis/ssark-nested-git.bak/` ; il ne contenait aucun commit.
- Limite : ce dépôt protège contre une fausse manœuvre dans le projet, **pas** contre la perte du disque (aucune copie
  hors machine, volontairement). Les données du jeu et la mémoire de Claude (`~/.claude/projects/…/memory`) ne sont pas dedans.
