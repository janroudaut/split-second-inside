# 22 — Ce qui est lié, ce qui est utilisé : les middlewares et le code mort (plan)

Demande de l'utilisateur : voir, *in fine*, à quel point les ressources tierces (Havok, FMOD, D3D, XInput…) sont
**utilisées** par rapport à ce qui a été **lié** dans l'exécutable, c'est-à-dire identifier le code mort. Ce document fixe
la méthode et ses limites **avant** de produire des chiffres (tâche T12 du backlog). Aucun résultat n'est encore
annoncé ici, sauf deux mesures d'amorce ci-dessous.

## Deux situations différentes

| Famille | Mode de liaison | Ce qu'on peut compter |
|---|---|---|
| **Bibliothèques dynamiques** : `d3d9`, `d3dx9_42`, `dinput8`, `xinput1_3`, `fmodex`, `fmod_event`, `binkw32`, `winmm`, `ws2_32`… | importées par nom ou par ordinal | fonctions **importées** et **réellement appelées** par rapport aux fonctions **exportées** par la DLL (la DLL est dans le dossier du jeu ou dans Windows) |
| **Bibliothèques statiques** : Havok 5.5, Scaleform GFx, Quazal, zlib, CRT | objets copiés dans l'exe | fonctions **liées** par rapport aux fonctions **atteignables** depuis le jeu |

## Mesures d'amorce **[obs]**
- **XInput** : l'exe n'importe qu'**une seule** fonction de `XInput1_3.dll`, l'ordinal 3, qui est `XInputSetState` (nom vérifié
  dans la `xinput1_3.dll` de Windows). Il n'appelle donc **jamais** `XInputGetState` : les manettes sont lues par
  **DirectInput 8** (`DirectInput8Create`) et XInput ne sert qu'aux vibrations (`docs/21`).
- **D3DX** : parmi les fonctions de `d3dx9_42.dll`, l'exe n'en importe que 7 (chargement de textures, compilation de
  shaders, copie de surface) : aucune fonction de matrice ou de projection n'est utilisée, le moteur calcule les siennes.

- **Havok, kit véhicule** : 13 classes `hkpVehicle*` sont liées et le fichier de réglages communs reprend les noms de leurs membres
  (`check_vehicle_configs.py`) : **probablement utilisé**, à confirmer par l'atteignabilité (`docs/19`).

## Méthode proposée (chaque étape produira un check dans `specs/checks/`)

```mermaid
flowchart TB
    A["1. Racines d'atteignabilité<br/>point d'entrée, callbacks TLS,<br/>fonctions enregistrées auprès du système"] --> B
    B["2. Graphe d'atteignabilité<br/>appels directs + références de données<br/>(vtables, tables de fonctions, jump tables)"] --> C
    C["3. Appartenance à une bibliothèque<br/>RTTI hk*, GFx*, Quazal, chemins source,<br/>regroupement par plages d'adresses"] --> D
    D["4. Classement de chaque fonction<br/>atteinte / adresse prise seulement / aucune référence"] --> E
    E["5. Tableaux par bibliothèque<br/>fonctions, octets, pourcentages"]
    F["Imports : utilisés (référencés depuis du code atteint)<br/>et exports de la DLL"] --> E
```

Les trois classes de l'étape 4, de la plus sûre à la moins sûre :
1. **atteinte** : un chemin d'appels ou de références mène de la racine à la fonction ;
2. **adresse prise seulement** : l'adresse est stockée quelque part (table de fonctions, vtable) mais aucun appelant atteint
   n'a été trouvé : candidate au code mort, **pas une preuve** (un appel indirect inconnu peut l'utiliser) ;
3. **aucune référence** : ni appel, ni adresse stockée, ni jump table : candidat **fort** au code mort.

## Limites à annoncer d'avance
- L'analyse est **statique** : un appel indirect dont la cible n'est pas résolue peut rendre atteinte une fonction classée
  « morte ». On donne donc une **borne basse et une borne haute**, jamais un chiffre unique présenté comme exact.
- Les fonctions déplacées par l'éditeur de liens, les thunks et les corps non contigus demandent les plages d'adresses
  exactes de Ghidra (l'export actuel ne donne que l'adresse d'entrée et la taille) : il faudra étendre `ExportAnalysis.java`.
- Le « code mort » d'une bibliothèque n'est pas toujours évitable : une classe liée parce qu'une autre en a besoin n'est pas
  du gaspillage. Le résultat est descriptif (ce qui est lié mais non utilisé), pas un jugement.

## Ce que le résultat apportera au port
- **Périmètre réel de Havok** à réimplémenter (T5) : seules les fonctions atteintes comptent, pas les 288 classes `hk*` liées.
- **Périmètre FMOD / D3D / entrée** : les appels réellement émis par le jeu, donc l'interface exacte que le moteur de
  remplacement doit offrir.
