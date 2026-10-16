# 09 — Le RTTI MSVC : cartographier le moteur sans symboles

## Pourquoi
Après l'impasse des signatures (08) et sur conseil d'un second avis : au lieu de remonter depuis le décodeur
(méthode virtuelle d'une classe générique de flux, donc des milliers d'appelants), **descendre depuis les classes**.
L'exe a le RTTI MSVC (noms `.?AV…@@`), ce qui donne les noms de classes ET leurs vtables.

## Algorithme (`tools/rtti.py`, Python sur l'exe sur disque — quelques secondes, contre des minutes par appel Ghidra)
x86 : le RTTI utilise des pointeurs absolus.
1. Nom de classe `.?AVfoo@@` à l'adresse N → TypeDescriptor à N − 8.
2. Dword dans `.rdata` = adresse du TypeDescriptor → c'est un CompleteObjectLocator (COL) à `réf − 12`.
3. Dword = adresse du COL → la vtable commence 4 octets plus loin.
Résultat : 3 149 noms RTTI, 4 552 vtables (dump complet : `analysis/rtti-all.txt`).

```mermaid
flowchart LR
  N["Nom .?AVfoo@@<br/>à l'adresse N"] -->|"N − 8"| TD[TypeDescriptor]
  TD -->|"dword pointant dessus, − 12"| COL[CompleteObjectLocator]
  COL -->|"dword pointant dessus, + 4"| VT["vtable<br/>(méthodes virtuelles)"]
```

## Ce que ça révèle (classes du moteur)
- Chargement d'archives : `ArkFactory` (vtable 0xba0338), `ArkLoader` (0xba03a4), `ArkFileFinder` (0xba03ec),
  `CachedLoader` (0xba08bc), `CachedLoaderFactory` (0xba04e0). 0xba0338 est exactement la valeur que le chargeur de
  `%s.Static.ark` écrit dans l'objet qu'il crée (vu au désassemblage) : le lien est confirmé.
- Gestionnaires de ressources : `cResourceManager<…>` pour `cCameraData`, `cBehaviorData`, `cCameraSplineData`
  (namespace `Tripod`), `cFrontendLoadedModel`, `cTextureBoxGroup` (namespace `Crayon`, le moteur de rendu).
- Autres sous-systèmes visibles : `Quazal` (réseau), `GFx*` (Scaleform), `FMOD::LLAudio2`, `hkp*` (Havok),
  `GameLogicNew`, `InGame`, `GeometryParticles`.

## Premier résultat côté `ArkLoader`
La méthode virtuelle `0x571390` est « ouvrir un membre d'archive » (chaîne d'erreur `open archive member`) :
cherche l'entrée par `FUN_005710c0` (retourne une structure avec offset à +4 et taille à +8), se positionne dans
le flux, puis initialise la décompression. Cohérent avec la table d'entrées de `02-format-ark.md`.

## Vérifications côté données (sans exe) faites en même temps
- **CXF = shaders** : 931 fichiers sur 931 contiennent des jetons de bytecode D3D9 `vs_3_0` et `ps_3_0`
  → à exclure du chemin « éditeur de niveaux ». `RDHS` : aucun jeton de shader.
- Les ids `0x%08x` des en-têtes `IRDS`/`RDHS`/`CXF` **ne sont ni le hash du fichier lui-même ni celui d'une autre
  entrée** des archives extraites (0 correspondance sur 600 fichiers par type) : ce ne sont pas des références vers
  d'autres ressources par hash de chemin. Hypothèse suivante : ids de types ou de noms internes.

## Piège : les noms que Ghidra invente
Dans les pseudo-codes, des appels apparaissent comme `GThread::OnExit(...)` et une chaîne de RTTI comme
`s___AVcWrongWayElement_Hud___00d1f7a4` utilisée comme variable. Ce sont des **artefacts** : Scaleform (`GThread`)
est lié statiquement et Ghidra rapproche à tort de petites fonctions utilitaires par signature ; l'accès
`s___AV…[0x1b]` est un champ de données voisin d'une chaîne, pas un test sur un nom de classe. Un nom affiché par
le décompilateur n'est pas une preuve : seul le RTTI (vtables) et les chaînes de messages d'erreur le sont.

`0x5715c0` (2e méthode d'`ArkLoader`) = fermeture/libération (décrémente le compteur global d'ouvertures
`DAT_00d751e8`), peu utile pour le format.
