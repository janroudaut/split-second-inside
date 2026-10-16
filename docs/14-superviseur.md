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
