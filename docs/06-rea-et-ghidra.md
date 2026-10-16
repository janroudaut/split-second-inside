# 06 — REA et Ghidra

## Installer le skill
Demande initiale : « reverse engineer anything ». Le dépôt `morluto/rea` renvoyait 404 sur le chemin du `SKILL.md`
et la copie directe vers `~/.claude/skills/` a été bloquée par le garde-fou du mode auto. Je n'ai pas contourné ;
l'utilisateur a ensuite demandé `npx rea-agents@latest setup` lui-même.

## Plan puis installation (sur approbation)
1. `npm view` + téléchargement de l'archive dans un dossier isolé : pas de script `preinstall/postinstall`
   (seulement `prepare` qui installe husky pour le dev du paquet).
2. `setup --dry-run` sans filtre : **détecte Claude Code, Gemini CLI et Hermes** → risque de configurer trois agents.
   Limité à `--client claude_code`.
3. Actions réelles : entrée MCP `rea` dans `~/.claude.json` (sauvegarde `.rea.backup`) + skill dans `~/.claude/skills/`.
4. Vérifs : `claude mcp list` (connecté), `mcp doctor` (207 outils, empreinte du catalogue identique).

## Ghidra
- Java 21 déjà présent. Ghidra 12.1.4 téléchargé depuis le dépôt officiel, SHA-256 comparé aux notes de version.
- Pas d'option `--provider` dans `setup` : Ghidra se déclare par la variable `GHIDRA_INSTALL_DIR` dans l'env du
  serveur MCP. Mon premier `claude mcp add -e KEY=val rea -- …` a échoué (le `-e` a absorbé le nom `rea`) **après**
  avoir retiré l'ancienne entrée → rajoutée aussitôt avec le nom en premier.

## Timeouts
Première ouverture de l'exe : `binary_overview` et `xrefs` ont expiré à 330 s (`provider_timeout`) pendant
l'auto-analyse Ghidra, et REA a tué le processus. Cause : `REA_GHIDRA_STARTUP_TIMEOUT_MS` vaut 330 000 par défaut.
Réglage à 3 600 000 (1 h) dans l'env du serveur MCP, puis redémarrage de Claude Code (la config MCP n'est lue qu'au
démarrage). Réouverture lancée ; première analyse attendue longue (10–30 min).
