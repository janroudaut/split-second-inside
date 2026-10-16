# 08 — Impasse : retrouver le lecteur de `r0108` / `IRDS` / `SXET` par leurs signatures

Idée : un lecteur de format teste forcément sa signature, donc l'octet-pattern doit apparaître comme immédiat
dans `.text` ou dans `.rdata`.

| Recherche (`search_bytes`) | Zone | Résultat |
|---|---|---|
| `ee 0f 00 00` (4078, LZSS) | `.text` | **2 occurrences** → décodeur trouvé (07) |
| `01 00 08 00` (en-tête `r0108`) | `.text` | 0 |
| `49 52 44 53` (`IRDS`) | `.text` + `.rdata` | 0 |
| `53 58 45 54` (`SXET`) | `.text` + `.rdata` | 0 |

## Lecture
Trois signatures sur trois absentes : le jeu **ne vérifie pas ces signatures comme constantes**. Hypothèses
(non vérifiées) : les blocs sont identifiés par un id/hachage lu dans le flux et dispatché par un registre de
types (réflexion/sérialisation maison, cohérent avec les `SSNI`/`0x…` en en-tête), ou la comparaison est faite
octet par octet / via un calcul.

## Prochaines pistes
1. Descendre le graphe d'appels depuis le chargeur de niveau `FUN_007c6140` jusqu'au désérialiseur.
2. Chercher les chaînes de noms de classes de ressources dans `.rdata` (RTTI MSVC) et remonter leurs références.
3. Chercher les appels au décodeur LZSS (`FUN_005747c0`) pour identifier les lecteurs de flux, puis les
   consommateurs des tampons décompressés.
