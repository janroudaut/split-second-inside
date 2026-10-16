# 20 — Specs et checks avant le code

Demande de l'utilisateur : garder l'approche « specs / checks avant le code » pour **valider les hypothèses**, d'autant
plus en Rust, où l'on s'interdit `unsafe` parce que la cible est wasm. Cette page décrit la méthode, ce qu'elle a déjà
corrigé, et la règle sur `unsafe`. Les checks sont dans `specs/` (`specs/README.md`, lanceur `specs/run.sh`).

## La méthode

```mermaid
flowchart LR
    H["Hypothèse<br/>sur un format ou un comportement"] --> S["Spec : une phrase testable<br/>dans le docstring d'un check"]
    S --> C["Check exécutable<br/>mesure sur toutes les données"]
    C --> R{"résultat"}
    R -->|"FAIL"| F["Corriger l'hypothèse<br/>noter l'historique dans le docstring"]
    F --> S
    R -->|"PASS"| M["Marquer [obs] dans la doc<br/>puis seulement écrire ou garder le code"]
    M --> T["Test Rust sur un échantillon réel<br/>+ specs/run.sh avant toute fusion"]
```

Règles : un check mesure **toutes** les données concernées et affiche des effectifs ; on n'affaiblit pas un check qui
échoue pour le faire passer ; un fait sans check reste `[inf]`.

## Ce que les checks ont déjà permis (et corrigé)

| Cas | Ce que le check a montré |
|---|---|
| Grammaire des fichiers `.params` | La première hypothèse (valeur obligatoire, groupe commençant par `/`, nom entre apostrophes simples) échouait sur **17 009 lignes sur 492 992**. Quatre raffinements, tous trouvés par le check : valeur **vide**, en-tête de groupe en chemin de fichier, noms avec apostrophe **échappée**, indentation à 4 espaces et tabulations de fin. Le code d'un lecteur écrit sur la première grammaire aurait été faux. |
| En-tête `.ark` | Les six champs de l'en-tête sont identiques sur **42/42** archives : la documentation en diagramme peut les affirmer sans réserve. |
| Taille décompressée | Le check confirme que, dans les `.stream.ark`, la table ne donne **jamais** la taille décompressée (l'erreur n° 20, trouvée à la main, est désormais verrouillée). |
| Table de collision | Le rejeu de `0x7d9b20` est vérifié (symétrie, 30 paires, 17 types) et comparé au fichier d'analyse. |
| Rembobinage | « 11 sous-systèmes, un seul appelant, 4 slots » : mesuré, plus seulement lu à l'œil. |

## `unsafe` : interdit dans notre code

- **Règle** : `#![forbid(unsafe_code)]` à la racine de chaque crate (`ssark`, `hkx`, `ss-engine`, `ss-render`,
  `ss-native`, `ss-web`, y compris les binaires). Aucun `unsafe` n'existait ; il n'y en a toujours aucun.
- **Vérifié** par `check_no_unsafe.py` : attribut présent partout, aucun mot-clé `unsafe` dans les sources, et un **test
  négatif** (un bloc `unsafe` injecté dans une copie temporaire d'une crate fait échouer la compilation) : sans lui, un
  « Finished » rapide ne prouve pas que la règle est active.
- **Résultat à retenir** : `ss-web`, qui utilise les macros `wasm-bindgen`, **compile sous `forbid(unsafe_code)`** pour la
  cible wasm32.
- **Limite** : les dépendances (`wgpu`, `winit`, `wasm-bindgen`…) contiennent leur propre `unsafe`. La règle couvre notre
  code, pas la chaîne entière. Mesurer le `unsafe` des dépendances demanderait un outil (`cargo geiger`) que je n'installe
  pas sans ton accord (installation globale).
- **Lien avec wasm** : sans `unsafe`, on ne peut pas masquer un accès hors bornes ou un alignement douteux derrière un
  pointeur brut ; le lecteur de formats doit rester sûr par construction, et un fichier corrompu doit produire une
  erreur, pas un comportement indéfini dans le navigateur.

## Ce qui reste à couvrir par des checks
- Formats `IRDS`, `r0108`, `RDHS` (agent B) : une spec et un check par affirmation du `docs/17`.
- Chaque nouveau lecteur Rust : un test sur un échantillon réel **et** un check sur l'ensemble du corpus.
- `docs/19` : liens entre réglages `.params` et champs du véhicule, dès qu'ils seront établis.
