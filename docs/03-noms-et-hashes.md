# 03 — Hashes et noms de fichiers

## La table de noms
`frontendpowerplays.ark` : l'entrée placée juste après la table est une liste de chemins (un par ligne) ; elle
décompresse bien. Les 19 noms sont lisibles (`ui/frontend/powerplays/timelines/fe_*_t.xml`…).

## La fonction de hash
J'ai testé une batterie de hash classiques (CRC32 et variantes, FNV-1/1a, djb2, sdbm, one-at-a-time, murmur2,
multiplicatifs) contre les 20 hashes connus, sur plusieurs normalisations (casse, `/` vs `\`, préfixe).
- Première salve (CRC/FNV/djb2…) : **aucun résultat**.
- Deuxième salve avec familles `h*m + c` et seeds : **`h = h*31 + c` (u32, seed 0)** → 19 noms sur 19.
  C'est le `String.hashCode()` de Java, sur le chemin tel quel.

## Les autres `.ark` n'ont pas de table de noms
Hypothèse fausse de ma part : j'ai d'abord cru que « l'entrée à l'offset minimum » était toujours la liste de noms.
Sur les 8 autres archives ce n'était pas le cas (c'était un fichier de données quelconque, et en plus les entrées
vides avaient offset 0 → il a fallu les exclure). Résultat : 15 199 hashes sans nom.

## Résolution par dictionnaire (`tools/names.py`, `tools/names2.py`)
- Chaînes ASCII extraites de tous les fichiers décompressés + de l'exe → 490 chemins retrouvés.
- Combinaison « dossiers connus × noms de fichiers trouvés » → +104. **594 / 15 199 au total.**
- Pourquoi si peu : les noms de textures/meshes n'apparaissent pas en clair dans les données, ils sont référencés
  par hash. Les chercher davantage par dictionnaire a un rendement faible ; la vraie source est le code de l'exe
  (qui hache des chemins construits à l'exécution).

```mermaid
pie showData title Hashes résolus en noms (15 199)
  "Table de noms + chaînes extraites" : 490
  "Dossiers connus × noms trouvés" : 104
  "Encore anonymes" : 14605
```

Table résultante : `ssark/names.tsv` (hash → chemin).
