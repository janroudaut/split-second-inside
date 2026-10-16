# 11 — Prévoir une version navigateur (WebAssembly)

Nouvelle exigence de l'utilisateur : la couche graphique doit pouvoir être compilée en wasm pour jouer dans un
navigateur. Ce n'est pas un ajout de fin de parcours : cela contraint les choix **dès maintenant**.

## Décisions
| Sujet | Choix | Pourquoi / conséquence |
|---|---|---|
| Rendu | `wgpu` + `winit` | une seule API : Vulkan/DX12/Metal en natif, WebGPU (repli WebGL2) dans le navigateur. Pas de D3D9. Résolution arbitraire = surface redimensionnable (objectif « hautes résolutions »). |
| Shaders | à réécrire en WGSL | les 931 shaders d'origine sont du bytecode D3D9 SM3 (`vs_3_0`/`ps_3_0`), inutilisable tel quel. Il faudra désassembler puis porter. Prévoir une couche d'abstraction « matériau/shader » plutôt que des appels directs. |
| Textures | DXT → BC1/BC3, repli RGBA8 | WebGPU n'expose BC que via la fonctionnalité `texture-compression-bc` (absente sur beaucoup de mobiles) : décodeur CPU de repli. |
| Données | **jamais embarquées** | le jeu pèse 6,9 Go et appartient à l'utilisateur. Le navigateur lit ses fichiers locaux (sélecteur de dossier / File System Access API), sans rien téléverser. |
| Lecture d'archives | par plages | wasm32 = 4 Go max, `resident.ark` = 833 Mo : on lit la table, puis uniquement les plages des entrées utiles (`File.slice`). C'est pourquoi `ssark` expose `stored_range` + `decode`. |
| Physique | réécriture (ex. `rapier`) | Havok 5.5 est propriétaire et lié statiquement ; rapier compile en wasm mais le comportement différera de l'original. Gros chantier, à isoler derrière un trait. |
| Audio | Web Audio / `kira` | FMOD (banques `.fsb`/`.fev`) à décoder soi-même. |
| Manettes | Gamepad API via `gilrs` | le mapping « standard » du navigateur couvre les manettes Xbox récentes : même abstraction pour natif et web, ce qui sert l'objectif initial. |
| Threads | éviter | threads wasm = `SharedArrayBuffer` + en-têtes COOP/COEP côté serveur. Boucle de jeu mono-thread, async pour les E/S. |

## Découpage de crates proposé
- `ssark` — formats (pur, sans E/S) : **compile déjà pour `wasm32-unknown-unknown`** (vérifié).
- `ss-engine` — logique de jeu, sans fichiers ni fenêtre, parlant à des traits (`Storage`, `Input`, `Audio`).
- `ss-render` — `wgpu`, aucune dépendance de plateforme.
- `ss-native` / `ss-web` — implémentations des traits (fichiers + winit / `wasm-bindgen` + fetch/File API).
```mermaid
flowchart TD
  native["ss-native<br/>fichiers + winit"] --> engine
  web["ss-web<br/>wasm-bindgen + File API"] --> engine
  native --> render
  web --> render
  engine["ss-engine<br/>logique, traits Storage / Input / Audio"] --> ssark["ssark<br/>formats, sans E/S"]
  render["ss-render<br/>wgpu"] --> ssark
  classDef core fill:#e8f4ea,stroke:#3a7d44
  class engine,render,ssark core
```

Règle : aucun `std::fs`, `std::thread` ni `Instant::now` dans les crates cœur.

## Fait aujourd'hui
- `rustup target add wasm32-unknown-unknown`, `cargo check --lib --target wasm32-unknown-unknown` sur `ssark` : OK.
- `ssark::decode` / `stored_range` ajoutés (lecture par plage) ; `read_entry` les réutilise ; extraction native
  inchangée (21/21 sur `frontendpowerplays.ark`).
