# Journal de bord — port de Split/Second

Journal tenu au fil de l'eau (réussites **et** erreurs). Le billet de synthèse sera dans `blog.md` à la fin.

| Fichier | Contenu |
|---|---|
| [01-premier-contact.md](01-premier-contact.md) | Inventaire de l'installation, premiers constats sur l'exe |
| [02-format-ark.md](02-format-ark.md) | Décodage du conteneur `.ark` et de sa compression |
| [03-noms-et-hashes.md](03-noms-et-hashes.md) | Retrouver la fonction de hash et les noms de fichiers |
| [04-contenu-des-ressources.md](04-contenu-des-ressources.md) | Types de fichiers, textures DDS, formats encore opaques |
| [05-securom-et-limites.md](05-securom-et-limites.md) | Protection SecuROM : ce que j'ai fait, et refusé de faire |
| [06-rea-et-ghidra.md](06-rea-et-ghidra.md) | Installation de REA + Ghidra, timeouts |
| [07-ghidra-confirme-lzss.md](07-ghidra-confirme-lzss.md) | Ghidra retrouve le décodeur et confirme le format déduit |
| [08-impasse-signatures.md](08-impasse-signatures.md) | Impasse : les signatures de formats ne sont pas des constantes dans l exe |
| [09-rtti-et-classes-ark.md](09-rtti-et-classes-ark.md) | RTTI MSVC : classes du moteur, ArkLoader, shaders CXF |
| [10-export-des-analyses.md](10-export-des-analyses.md) | Export des analyses pour ne plus relancer Ghidra |
| [11-architecture-wasm.md](11-architecture-wasm.md) | Contraintes et découpage pour une version navigateur (wasm) |
| [12-havok.md](12-havok.md) | Physique : ampleur de Havok 5.5, couche maison, stratégie |
| [13-couche-physique-maison.md](13-couche-physique-maison.md) | Premiers pas dans Physics:: (rembobinage du temps) |
| [14-superviseur.md](14-superviseur.md) | Superviseur autonome : fichier de pilotage + relance + reprise sur erreur |
| [15-architecture-du-jeu-original.md](15-architecture-du-jeu-original.md) | Architecture du jeu d'origine, avec diagrammes Mermaid |
| [16-havok-packfiles.md](16-havok-packfiles.md) | Lecteur Rust des packfiles Havok 5.5 (agent A) : 193 fichiers, 102 058 objets |
| [17-formats-irds-r0108.md](17-formats-irds-r0108.md) | Formats IRDS, RDHS, r0108 (agent B) : matériaux, shaders, modèles ; 4 checks |
| [18-squelette-rust.md](18-squelette-rust.md) | Squelette Rust natif + wasm (agent C) : wgpu 30, winit 0.30, plan manettes et résolutions |
| [19-collisions-vehicules.md](19-collisions-vehicules.md) | Collisions du châssis : table de types 32×32, filtre, réponse, événements |
| [20-specs-et-verifications.md](20-specs-et-verifications.md) | Méthode specs/checks avant le code, règle `unsafe`, ce que les checks ont corrigé |
| [21-registre-des-decisions.md](21-registre-des-decisions.md) | Registre des décisions : réponses aux questions des agents, preuves, certitude |
| [22-usage-des-middlewares.md](22-usage-des-middlewares.md) | Plan : fonctions liées vs utilisées (Havok, FMOD, D3D, XInput), code mort |
| [revue/00-plan.md](revue/00-plan.md) | **Revue d'architecture à la Sanglard** : charte, chapitres, état, ordre de travail |
| [revue/fouilles.md](revue/fouilles.md) | Fouilles : faits datables mesurés, règles des encadrés d'époque |
| [revue/03-boucle-principale.md](revue/03-boucle-principale.md) | Chapitre 3 : démarrage, états de jeu, boucle d'image 30 Hz, pas fixe 1/60 s, ordre du sous-pas |
| [revue/cameras.md](revue/cameras.md) | Caméras : Tripod/Cameras, données `Cameras/Data`, grammaire du réalisateur |
| [revue/camera-style-guide.md](revue/camera-style-guide.md) | Style guide de production tiré des mesures |
| [revue/04-rendu.md](revue/04-rendu.md) | Chap. 4 de la revue : projection (FOV), shaders SM3, tone mapper, chaîne HDR, particules, secteurs |
| [revue/13-outils-internes.md](revue/13-outils-internes.md) | Chapitre 13 : variables de réglage (TweakVar), format `.params`, chargeur, systèmes « Catnip », menus de debug, actif ou mort |
| [erreurs.md](erreurs.md) | Journal chronologique de tous les faux pas |
| [QUESTIONS.md](QUESTIONS.md) | Questions en attente pour l'utilisateur (non bloquantes pour le superviseur) |

Code : `../ssark/` (bibliothèque + CLI Rust), `../tools/` (scripts Python d'exploration), `../FORMATS.md` (état des formats).
