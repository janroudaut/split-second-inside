# 02 — Le format `.ark`

## Structure de l'archive (déduite à l'œil sur `frontendpowerplays.ark`, 106 Ko)
- En-tête : `0x00010000`, fin de table, **nombre d'entrées**, `0x10`.
- Table d'entrées à `0x18`, 20 octets chacune : `flag, offset, taille_stockée, taille_décompressée, hash`.
- Triées par hash croissant (indice qui a servi plus tard).
- `flag = 1` : compressé ; `flag = 0` : entrée vide (offset 0, taille 0) — très fréquent dans les gros `.ark`.

```mermaid
flowchart LR
  A[".ark"] --> H["En-tête (0x18 o)<br/>nombre d'entrées"]
  H --> T["Table : 20 o par entrée<br/>flag · offset · taille stockée · taille décomp. · hash"]
  T --> F{flag}
  F -- "1" --> L["u32 taille réelle<br/>+ flux LZSS"] --> D[Données]
  F -- "0, offset 0" --> V[Entrée vide]
  F -- "0, offset ≠ 0" --> S["Stockée sans compression<br/>(.static.ark)"] --> D
```

## La compression
Données = `u32 taille_décompressée` + flux. Indice visuel : un octet `0xFF` suivi de 8 caractères ASCII, puis un
octet de flags, etc. → LZSS à octet de flags (bit à 1 = littéral, LSB d'abord).
Les entrées commencent toutes par `ff 3c` : `<` d'un `<?xml`/`<Root`.

### Trouver le jeton de copie (le vrai travail)
1. **Brute-force naïf** (longueur/distance dans un mot 16 bits, tous placements) : aucun résultat sensé. Mauvaise
   hypothèse : j'ai supposé une distance *relative*.
2. En lisant une série de jetons consécutifs `[223f][344f]…` j'ai remarqué que l'octet 0 croît de 0x12 = 18 à chaque
   jeton avec l'octet 1 constant : même longueur (18) copiée à des positions *absolues* successives.
3. → Variante **Okumura** : anneau de 4096 octets, jeton `(b0 | (b1 & 0xF0) << 4, (b1 & 0x0F) + 3)`, écriture à 4078.
4. Test : `FileVersion="1.0000000"` + `TimeLine_ID=""` sur la plus petite entrée → bon. 21/21 entrées à la bonne taille.

### Piège : le remplissage initial de l'anneau
Les XML ne lisent jamais la zone initiale de l'anneau, donc `0x20` (Okumura classique) ou `0x00` donnent le même
résultat. Sur `seclusion.ark` (binaire) la sortie était pleine d'espaces → le remplissage est `0x00`. Corrigé.

Implémentation : `ssark/src/lib.rs` (`lzss`, `read_entry`).

## Compléments (découverts en étendant l'extraction aux 42 archives)
- **Flag 0** : selon l'archive, entrée **vide** (offset 0, taille 0 : cas fréquent des `*powerplays.ark`) ou données
  **stockées sans compression** (cas des `.static.ark`). `ssark::decode` recopie simplement la plage stockée.
- **Taille décompressée** : le préfixe de 4 octets des données compressées fait foi. Dans les `.stream.ark`, les deux
  champs de taille de la table valent la taille **stockée** ; se fier à la table y donne des échecs de décodage
  (voir erreur n° 20).
- **Familles d'archives** : globales (`data/`), powerplays par niveau, niveau `NOM.ark`, `NOM.static.ark`,
  `NOM.stream.ark` (voir `docs/15`, section 3).
