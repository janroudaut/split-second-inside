# 18 — Squelette du workspace Rust (natif + WebAssembly, `wgpu`)

Tâche T8 (squelette) et plan T9 (manettes, résolutions, shaders). Code dans `ss/` (workspace autonome, pas de `Cargo.toml` à la racine du projet). Marques : **[obs]** observé/exécuté, **[inf]** déduit, **[?]** non vérifié.

## 1. Résultat en une phrase
**[obs]** Le workspace compile en natif et en `wasm32-unknown-unknown` ; un triangle WGSL s'affiche dans une fenêtre `winit` sous WSLg (GPU logiciel `llvmpipe`, Vulkan). **[?]** Rien n'a été exécuté dans un navigateur : `ss-web` est vérifié à la compilation seulement.

## 2. Structure

```mermaid
flowchart TD
  native["ss-native<br/>binaire winit, Storage fichiers"] --> engine
  native --> render
  web["ss-web<br/>cdylib wasm, canvas, Storage Blob"] --> engine
  web --> render
  engine["ss-engine<br/>traits Storage, Input, dead_zone"] --> ssark["ssark<br/>formats .ark, sans E/S"]
  render["ss-render<br/>wgpu + triangle.wgsl"]
  classDef core fill:#e8f4ea,stroke:#3a7d44
  class engine,render,ssark core
```

**[obs]** `ss-render` ne dépend pas de `ss-engine` (contrairement au schéma de `docs/11`, où il dépendait de `ssark`) : aucune raison de les lier tant que le rendu ne consomme pas de données du jeu. **[inf]** Ce lien viendra avec les maillages/textures.

| Crate | Contenu **[obs]** |
|---|---|
| `ss-engine` | `trait Storage` (`async read_range(nom, plage)`), `read_table` et `read_entry` (au-dessus de `ssark::parse_table`/`stored_range`/`decode`), `trait Input` + `InputState`/`Pad`, `dead_zone`. Aucune E/S. |
| `ss-render` | `Renderer::new(&Instance, Surface, w, h)`, `resize`, `render`. Le triangle et le fond sont dessinés par `triangle.wgsl` (sommets codés en dur, `vertex_index`). Ne crée pas la surface : l'appelant la fournit (fenêtre en natif, canvas sur le web). |
| `ss-native` | `FileStorage` (`std::fs`, seek + read_exact), boucle `winit` 0.30 (`ApplicationHandler`), argument = archive `.ark` dont on liste la table. `SS_FRAMES=N` quitte après N images (test). |
| `ss-web` | `#![cfg(target_arch = "wasm32")]` ; `start(canvas)`, `resize(w, h)` exportés par `wasm-bindgen` ; `BlobStorage` (`File.slice` + `arrayBuffer`). |

## 3. Flux natif et web

```mermaid
flowchart LR
  subgraph N["Natif"]
    A1["argument : chemin .ark"] --> A2["FileStorage<br/>seek + read"]
    A2 --> A3["ss_engine::read_table"]
    A3 --> A4["ssark::parse_table"]
    W1["winit : fenêtre"] --> W2["instance.create_surface(Arc Window)"]
  end
  subgraph B["Web"]
    B1["input file / File System Access"] --> B2["BlobStorage<br/>Blob.slice + arrayBuffer"]
    B2 --> A3
    C1["canvas HTML"] --> C2["create_surface(SurfaceTarget::Canvas)"]
  end
  W2 --> R["ss_render::Renderer::new"]
  C2 --> R
```

**[inf]** Le seul point où natif et web divergent est la fabrication de la `Surface` et du `Storage` ; tout le reste est partagé.
**[obs]** `Storage` est `async` parce que `Blob.arrayBuffer()` l'est. Côté natif, `pollster::block_on` suffit. **[?]** Alternative sync : `FileReaderSync` dans un Web Worker, non essayée.

## 4. Pipeline de rendu minimal

```mermaid
flowchart LR
  I["Instance"] --> AD["request_adapter<br/>compatible_surface"]
  AD --> DV["request_device<br/>limites downlevel_webgl2 + résolution de l'adaptateur"]
  AD --> CF["surface.get_default_config(w, h)<br/>format sans suffixe sRGB"]
  DV --> P["RenderPipeline<br/>triangle.wgsl : vs, fs"]
  CF --> CFG["surface.configure"]
  RS["resize(w, h)"] --> CFG
  CFG --> F["get_current_texture"]
  P --> PASS["render pass : clear + draw(0..3)"]
  F --> PASS --> PR["queue.present"]
```

**[obs]** `required_limits = downlevel_webgl2_defaults().using_resolution(adapter.limits())` : limites assez basses pour le repli WebGL2 mais plafond de texture de l'adaptateur, donc une surface au-delà de 2048 px reste possible. **[?]** Non testé sur WebGL2 réel.
**[inf]** `remove_srgb_suffix` est un choix arbitraire (écriture linéaire sans conversion implicite) ; la chaîne gamma du jeu d'origine n'est pas étudiée (question Q3).

## 5. Versions retenues

| Crate | Version (Cargo.lock) | Pourquoi |
|---|---|---|
| `wgpu` | 30.0.1 (`default-features = false`, `wgsl`, `webgpu`, `webgl` ; en natif + `vulkan`, `gles`, `dx12`, `metal`) | **[obs]** dernière version de crates.io au 2026-10-16 (`cargo search`). Les sélections de backends sont explicites pour ne pas tirer GL/Vulkan inutiles sur le web. |
| `winit` | 0.30.13 | **[obs]** dernière stable ; la 0.31 n'existe qu'en `beta.3`. **[inf]** À migrer quand elle sort ; `ApplicationHandler` est déjà le modèle de la 0.30. |
| `ssark` | chemin `../ssark` | imposé |
| `wasm-bindgen` / `web-sys` / `js-sys` / `wasm-bindgen-futures` | 0.2.129 / 0.3.106 / 0.3.106 / 0.4 | **[obs]** requis par `wgpu` sur wasm de toute façon. Features `web-sys` limitées à `Window, Document, HtmlCanvasElement, File, Blob, console`. |
| `pollster` | 1.0.1 | **[obs]** exécuter les futures de `wgpu` et de `Storage` en natif sans runtime. |
| `gilrs` | non ajouté | **[obs]** retiré du squelette : non utilisé. **[?]** Sous Linux, dépendance probable à `libudev` ; non vérifié. |

Édition 2024, résolveur 3. **[obs]** L'API de `wgpu` 30 a divergé de ce que je connaissais : `multiview_mask` dans `RenderPipelineDescriptor`, `depth_slice`, `CurrentSurfaceTexture` (enum, pas `Result`), `Queue::present`, `request_adapter` renvoie un `Result`.

## 6. Vérifications exécutées

Environnement : `CARGO_BUILD_JOBS=3`, `nice -n 10`, `CARGO_TARGET_DIR=ss/target`.

```text
$ cargo check --workspace
    Checking ss-native v0.1.0 ... Checking ss-web v0.1.0 ...
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 17.11s

$ cargo check --target wasm32-unknown-unknown -p ss-engine -p ss-render -p ss-web
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 47.17s

$ cargo build --target wasm32-unknown-unknown -p ss-web
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 42.58s
    -> target/wasm32-unknown-unknown/debug/ss_web.wasm : 87 260 787 octets (debug)

$ cargo test -p ss-engine
running 2 tests
test tests::table_et_entree_brute ... ok
test tests::zone_morte ... ok
test result: ok. 2 passed; 0 failed

$ grep -rnE "std::fs|std::thread|Instant::now|SystemTime" ss-engine/src ss-render/src
(aucune ligne, code de sortie 1)

$ SS_FRAMES=30 target/debug/ss-native ".../data/frontendpowerplays.ark"
frontendpowerplays.ark: 21 entrées
05fc2b18 flag=1 offset=56633 stocké=2813 taille=11653
...
GPU initialisé : AdapterInfo { name: "llvmpipe (LLVM 19.1.7, 256 bits)", ..., backend: Vulkan, ... }, surface 800x600
30 images rendues
```

- **[obs]** 21 entrées = le décompte déjà connu pour `frontendpowerplays.ark` (`docs/11`). L'archive du jeu n'a été que lue.
- **[obs]** Le lancement natif est **intermittent** sur cette machine, 3 comportements vus (voir « Erreurs ») : réussite (Vulkan/llvmpipe sous Wayland et `WGPU_BACKEND=gl`), `NoCompositor` Wayland par moments, et erreur de validation avec `WINIT_UNIX_BACKEND=x11`.
- **[obs]** Pas de rendu pixel vérifié : le succès signifie « 30 images soumises/présentées sans erreur », pas « le triangle est visible ». **[?]** Aucune capture d'écran.
- **[obs]** `ss_web.wasm` produit n'est **pas utilisable tel quel** dans un navigateur : il faut `wasm-bindgen` CLI. Commande manquante (non exécutée, installation globale interdite), version à aligner sur le crate : 
  `cargo install wasm-bindgen-cli --version 0.2.129` puis `wasm-bindgen --target web --out-dir pkg target/wasm32-unknown-unknown/release/ss_web.wasm`, puis une page qui importe `pkg/ss_web.js`, appelle `start(canvas)`. **[?]** Chaîne non testée.
- **Mémoire [?]** : le pic de RSS de `rustc` n'a pas été mesuré (`/usr/bin/time -v` n'a rien affiché). Disponible avant : ~5,4 Go ; aucune compilation n'a été interrompue ni n'a fait tomber la machine. `ss/target` pèse 2,7 Go sur disque (natif + wasm, debug).

## 7. Plan T9

### 7.1 Manettes Xbox (`gilrs`)
1. **[inf]** Trait `Input` (déjà posé) : `poll() -> InputState`. Natif et web fournissent chacun une implémentation `gilrs` ; le moteur ne voit que `Pad` (sticks `[-1,1]`, gâchettes `[0,1]`, masque de boutons `button::*`).
2. Mapping standard Xbox : sticks gauche/droit = `Axis::LeftStickX/Y`, `RightStickX/Y` ; gâchettes = `LeftZ`/`RightZ` ou boutons `LeftTrigger2`/`RightTrigger2` selon la plateforme (**[?]** à vérifier : XInput natif donne des axes, la Gamepad API « standard » donne des boutons analogiques) ; A/B/X/Y, LB/RB, Start/Back = boutons `South/East/West/North`, `LeftTrigger`/`RightTrigger`, `Start`/`Select`. Convention d'Y : inverser `Y` pour que le haut soit positif.
3. Zones mortes : `dead_zone` (radiale avec remise à l'échelle, seuil `DEAD_ZONE = 0.15`) est déjà écrite et testée. **[?]** Seuils d'origine (XInput recommande 7849/32767 gauche, 8689/32767 droit, 30/255 gâchettes) à comparer au comportement du jeu : l'exe importe XInput 1.3 (`docs/15`), l'appel `XInputGetState` et ses seuils peuvent être lus dans le binaire.
4. Branchement/débranchement à chaud : `gilrs::Event::Connected/Disconnected` → `InputState.pads` change de taille ; le moteur ne suppose jamais un nombre fixe.
5. Vibration : hors périmètre tant que le jeu ne s'en sert pas **[?]** (à vérifier dans l'exe).
6. Test : rejouer des suites d'événements synthétiques dans `ss-engine` ; test manuel avec une vraie manette en natif (Windows) et dans un navigateur (Gamepad API exige une première pression de bouton).

### 7.2 Résolutions arbitraires
1. **[obs]** La surface est reconfigurée à chaque `Resized` (`Renderer::resize`, 0 ignoré). Les dimensions ne sont jamais codées en dur dans le moteur.
2. Étapes : (a) tous les rendus hors-écran (profondeur, scène HDR, ombres, post-traitements) sont créés par une fabrique prenant `(largeur, hauteur, facteur d'échelle)` et recréés dans `resize` ; (b) la projection prend le ratio de la surface (FOV vertical constant, ou horizontal constant : choix à faire, voir Q4) ; (c) l'interface (Scaleform dans l'original, `docs/15`) est mise à l'échelle indépendamment de la 3D ; (d) limites : `Limits::max_texture_dimension_2d` de l'adaptateur (WebGL2 de repli : 2048 par défaut sans `using_resolution`).
3. **Effets dépendant de la taille [inf]** (classes `cSSBloomEffect`, `cPostProcessManager`, `cRenderTargetManager` ; **[?]** aucun shader lu) : le bloom et les flous fonctionnent d'ordinaire sur des cibles réduites (1/2, 1/4) et des décalages de texel `1/largeur` ; il faudra les exprimer en pixels de la cible, pas en constantes, sous peine d'un halo plus fin à haute résolution. SSAO/profondeur de champ, si présents, dépendent aussi du pixel. Les ombres dépendent de la caméra, pas de la résolution.
4. À faire dans un deuxième temps : MSAA (nombre d'échantillons vérifié par format), échelle de rendu interne, plein écran/redimensionnement via `winit` ; en web, canvas CSS vs pixels physiques (`devicePixelRatio`).

### 7.3 Réécrire les 931 shaders
**[obs]** Ce sont des `vs_3_0`/`ps_3_0` (bytecode D3D9) ; `docs/15` §7 : organisation « matériau, combinaison de shaders » (`cMaterialComboManager`). Étapes, sans les réécrire ici :
1. **Inventaire** : extraire les 931 blobs (`ssark`), dédupliquer par hash, les regrouper par famille (nom de technique/constantes si l'on en retrouve) et par fréquence d'usage dans les niveaux.
2. **Désassembler** : outil local (bibliothèque de lecture du jeton `D3DXAssembleShader` inverse ; écrire un petit désassembleur SM3 en Rust ou réutiliser un outil existant **[?]** à choisir ; le format SM3 est documenté publiquement).
3. **Comprendre les entrées** : table de constantes (CTAB dans le bytecode), registres `c#`, sémantiques de sommet (`POSITION`, `TEXCOORD`...), échantillonneurs. Cela donne la signature à reproduire en WGSL.
4. **Abstraction « matériau »** dans `ss-render` : un matériau = module WGSL + disposition des groupes de liaison (par frame, par matériau, par objet) + état de rendu (mélange, profondeur, culling). Une `MaterialCombo` choisit la variante (constantes de spécialisation `override` ou permutations de source) au lieu de 931 pipelines écrits à la main **[inf]**.
5. **Traduction** : par famille, d'abord les plus fréquentes (opaques éclairés, ciel, eau, particules, post-traitement), WGSL écrit à la main depuis le désassemblage ; générateur automatique SM3→WGSL seulement si les familles s'avèrent nombreuses et régulières **[?]**.
6. **Particularités SM3 vs WGSL** : pas de `tex2D` implicite à gradient dans le contrôle de flux non uniforme (WGSL impose l'uniformité pour `textureSample`) ; `clip`/`texkill` → `discard` ; plages `[0,1]` du half-texel D3D9 (décalage de 0,5 px) ; convention de profondeur D3D `[0,1]` identique à `wgpu` ; Y de l'écran inversé entre D3D9 et clip-space wgpu ; ordre des registres de matrices (row-major vs column-major).
7. **Vérification** : images de référence du jeu d'origine (captures sur Windows par l'utilisateur) comparées avec une métrique d'image ; un banc d'essai d'un matériau à la fois sur un objet connu.
8. **Textures** : DXT → BC1/3 si `texture-compression-bc`, sinon décodeur CPU (`docs/11`).

## 8. Erreurs

| Quoi | Cause | Correction |
|---|---|---|
| `cargo check` du natif réussissait mais le binaire paniquait au lancement : « No wgpu backend feature... enabled » | `default-features = false` au niveau workspace, aucun backend natif activé ; `check` ne l'attrape pas | `ss-native` ajoute `vulkan`, `gles`, `dx12`, `metal` |
| `frame.present()` n'existe plus | API `wgpu` 30 : présentation via la file | `self.queue.present(frame)` |
| Appel `find / -name ...` passé en arrière-plan après 120 s | recherche sur tout le disque (y compris `/mnt/c`), geste paresseux | chemin retrouvé avec `ls`/`find` ciblé dans le dossier d'installation |
| `pkill -f "find / -name"` a tué mon propre shell (code 144) | le motif correspondait à la ligne de commande de mon propre shell | relancé sans `pkill` ; build refait |
| `/usr/bin/time -v` n'a rien affiché ; pic mémoire non mesuré | sortie filtrée par `grep` ; binaire possiblement absent | non corrigé : mesure laissée en **[?]** |
| Lancement natif : trois résultats différents sur la même commande (réussite, `NoCompositor`, erreur Vulkan « Surface does not support the adapter's queue family » en backend x11) | WSLg instable par moments **[?]** ; llvmpipe via XCB sans support de présentation **[?]** | non corrigé : seule la réussite Wayland+Vulkan/GL est affirmée. Pas de repli automatique implémenté |
| `gilrs` ajouté au `Cargo.toml` de `ss-native` sans être utilisé | anticipation | retiré (YAGNI) ; sera ajouté en T9 |

## 9. Questions
- **Q1** Le navigateur : `Storage` async suffit-il, ou veut-on aussi un chemin synchrone via Worker (`FileReaderSync`) pour simplifier le chargement des archives ?
- **Q2** Qui vérifie `ss-web` dans un vrai navigateur (WebGPU, repli WebGL2) ? Il faut `wasm-bindgen` CLI et un serveur statique local ; autorisation d'installer l'outil dans le projet ?
- **Q3** Quelle chaîne couleur reproduire (sRGB/gamma, HDR + tone mapping, `cSSColourCube`) ? Le squelette écrit en linéaire sans conversion.
- **Q4** FOV vertical ou horizontal constant en ultra-wide ? Dépend du comportement du jeu d'origine **[?]**.
- **Q5** Faut-il garder la liaison `ss-render` → `ssark` mentionnée dans `docs/11` ou la laisser disparaître (état actuel) ?
- **Q6** Seuils et mapping exacts des manettes dans l'exe d'origine (lecture de `XInputGetState` et de `PlayerInput`) : à confier à la session d'analyse.
