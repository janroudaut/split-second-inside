# 07 — Ghidra confirme le décodeur LZSS

Première analyse Ghidra complète : 46 008 procédures, 25 005 chaînes (≈ 10–25 min, avec le délai poussé à 1 h).

## Méthode pour retrouver le décodeur
Plutôt que remonter depuis la chaîne `%s.Static.ark` (qui mène à un gros chargeur de niveau de 7 Ko,
`FUN_007c6140`), j'ai cherché la **constante caractéristique de l'algorithme** : 4078 = `0xFEE`, soit les octets
`ee 0f 00 00` dans le code. Deux occurrences seulement → deux candidats → le premier, `FUN_005747c0` (0x5747c0), est
le décodeur.

## Ce que dit le pseudo-code (résumé)
- état de reprise sauvegardé dans l'objet (le décodeur est *incrémental*, il lit son flux par blocs de 0x400 octets) ;
- position d'écriture initiale `0xfee` ; anneau de 4096 octets (`& 0xfff`) ;
- octet de flags rechargé avec `| 0xff00` (sentinelle pour compter 8 bits), bit 1 = littéral ;
- jeton : `pos = b0 | (b1 & 0xf0) << 4`, copie de `(b1 & 0x0f) + 3` octets depuis l'anneau.

```mermaid
flowchart TD
  R["Lire un octet de flags<br/>flags = octet | 0xFF00"] --> B{"bit 0 de flags"}
  B -- "1 : littéral" --> Lit["copier 1 octet<br/>vers sortie et anneau[pos]"]
  B -- "0 : jeton b0 b1" --> Tok["src = b0 | (b1 & 0xF0) #lt;#lt; 4<br/>len = (b1 & 0x0F) + 3"]
  Tok --> Copy["copier len octets depuis anneau[src]<br/>(indices & 0xFFF)"]
  Lit --> N{"flags >>= 1<br/>sentinelle épuisée ?"}
  Copy --> N
  N -- non --> B
  N -- oui --> R
```

Tout cela correspond exactement à ce que j'avais déduit **uniquement à partir des données** (02-format-ark.md).
Le remplissage initial de l'anneau n'est pas fait dans cette fonction (l'objet est vraisemblablement mis à zéro
à la construction) : cohérent avec le `0x00` trouvé empiriquement.

## Leçons
- Rechercher une constante d'algorithme est plus rapide que remonter depuis des chaînes quand le chargeur est gros.
- Le pseudo-code Ghidra sert ici de **vérification indépendante** d'un format déduit par observation.
- Chaque appel REA renvoie ~3 Ko de métadonnées d'analyse autour du résultat : bruyant, mais utile pour la traçabilité.
