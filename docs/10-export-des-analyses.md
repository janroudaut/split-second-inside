# 10 — Ne plus relancer Ghidra à chaque fois

Demande de l'utilisateur : exporter les analyses pour éviter de relancer Ghidra (≈ 10–25 min à chaque ouverture).

## Ce qui existe côté REA
- `export_evidence_bundle` : exporte les **preuves** (résultats des appels déjà faits), pas la base d'analyse.
  Fait : `analysis/rea-evidence.json` (13 enregistrements, 60 Ko). Utile pour relire/citer, pas pour éviter la
  ré-analyse. L'import d'un snapshot à l'ouverture existe (`snapshot_path`) mais je n'ai trouvé aucune commande
  pour *produire* un snapshot.

## Ce que j'ai fait à la place : un projet Ghidra persistant + exports texte
`tools/ghidra/run_export.sh` lance `analyzeHeadless` une fois, **sauvegarde le projet** dans
`analysis/ghidra-project/` et exécute `ExportAnalysis.java` qui écrit :
- `analysis/functions.tsv` (adresse, nom, taille, nombre d'appels entrants),
- `analysis/strings.tsv` (adresse, valeur, fonctions qui la référencent),
- `analysis/calls.tsv` (arêtes du graphe d'appels).
`tools/ghidra/DecompileList.java` décompile à la demande une liste d'adresses depuis le projet sauvegardé
(`-process -noanalysis`), sans ré-analyser.
```mermaid
flowchart LR
  EXE[SplitSecond.exe] -->|"analyzeHeadless<br/>une seule fois, nice 10, 3 Go"| P[("analysis/ghidra-project/")]
  P -->|ExportAnalysis.java| TSV["functions.tsv<br/>strings.tsv<br/>calls.tsv"]
  P -->|"DecompileList.java<br/>-noanalysis"| DEC[Pseudo-code à la demande]
  TSV --> Q["tools/q.py<br/>requêtes en secondes"]
```

Lancé à basse priorité (`nice 10`) et plafonné à 3 Go (`MAXMEM=3G`), car la machine n'avait que 5 Go disponibles
avec la session REA déjà ouverte.
