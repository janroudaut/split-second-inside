# Fouilles : les faits datables du jeu

Dossier de travail de la revue (`docs/revue/00-plan.md`). L'approche « archéologique » demandée sert à **situer** le jeu dans
son époque, **par anecdotes** : ces faits alimentent des **encadrés**, jamais le fil du récit (règle ci-dessous).

## Règle d'emploi des encadrés d'époque
- Un encadré est **hors fil** : placé en marge ou en fin de section, jamais au milieu d'une démonstration, et le texte
  principal se comprend sans lui.
- Il tient en **5 à 8 lignes** et contient **un fait daté mesuré** dans les fichiers du jeu **[obs]**, plus au plus **une phrase
  de contexte historique** **[ctx]** (savoir général, non mesuré ici ; **[ctx?]** quand je ne suis pas sûr).
- Chaque fait mesuré renvoie à un check (`specs/checks/check_dating.py` quand c'est possible).
- Pas de nostalgie, pas de jugement de valeur sur les choix de l'époque : on décrit ce que le code montre.

Modèle :

> **Fouille : titre court.** Fait mesuré *[obs]* avec sa valeur. Une phrase de contexte *[ctx]*. Renvoi vers la preuve.

## Faits datables mesurés **[obs]**

| Id | Fait | Valeur | Preuve |
|---|---|---|---|
| E1 | Date d'édition de liens de l'exécutable | **2010-05-05 09:37:42 UTC** | `check_dating.py` |
| E2 | Éditeur de liens | **MSVC 8.0 = Visual Studio 2005**, utilisé en 2010 | `check_dating.py` |
| E3 | Unité compilée avec un identifiant de build | `Apr 30 2010`, `18:18:39`, configuration `RELEASE` ; format `%s %s (%s, %s)` ; chaîne `Build ID: %d` | `check_dating.py` |
| E4 | Bibliothèque de compression | **zlib 1.2.3** (1995-2005) | `check_dating.py` |
| E5 | Formats Havok connus | contenus **5.0.0, 5.1.0 et 5.5.0** (révision 1) ; les 193 fichiers du jeu sont en 5.5.0 | `check_dating.py`, `docs/16` |
| E6 | Bibliothèque C | **liée statiquement** (aucun import `msvcr*.dll`) | `check_dating.py` |
| E7 | Pile du fil principal | **5 Mo** réservés (`0x500000`), tas 1 Mo | en-tête PE |
| E8 | Shaders | **1 271** bytecodes D3D9 Shader Model 3 (`vs_3_0`, `ps_3_0`), aucun SM2 | `check_cxf_links.py` |
| E9 | Lecture des manettes | **DirectInput 8** ; XInput = une seule fonction importée (`XInputSetState`, ordinal 3) | `docs/21` (C6) |
| E10 | Données par plateforme | `VoiceOverPS3`, `VoiceOverXenon` (259 fois) ; libellés `TEXT_WIN32_*` pour la branche PC | `docs/21` |
| E11 | Champs gros-boutistes dans les modèles `r0108` | tailles de tampons, `u64` à mots échangés | `docs/17` |
| E12 | Protection | section `.secu`, composants `paul.dll` et `rld.dll` (messages d'activation en ligne, lecture de `lang.ini` pour les localiser) | `docs/05` |
| E13 | Intégration à Windows | `dishp.dll` : enregistrement dans le **Games Explorer** (clé `GameUX`) ; `FirewallInstallHelper.dll` : outil Microsoft d'exception de pare-feu | chaînes des DLL |
| E14 | DirectX | dossier `directx/` (redistribuable) et `d3dx9_42.dll` | arborescence, imports |

### Dates des fichiers livrés (modification) **[obs]**

```mermaid
timeline
    title Fichiers du jeu, de la date de modification la plus ancienne à la plus récente
    2009-05-01 : dishp.dll
    2010-02-04 : FirewallInstallHelper.dll
    2010-03-19 : binkw32.dll, paul.dll
    2010-04-02 : fmodex.dll, fmod_event.dll
    2010-04-27 : lang.ini
    2010-04-30 : unité de build compilée à 18h18
    2010-05-04 : resident.ark
    2010-05-05 : exécutable lié
    2010-05-19 : SplitSecond.exe (fichier final), rld.dll
```

**[inf]** Les deux semaines entre l'édition de liens (5 mai) et la date du fichier final (19 mai) correspondent
vraisemblablement à l'ajout de la protection (section `.secu`, point d'entrée dans cette section) : le point d'entrée du fichier
livré n'est pas celui du code du jeu.

## Pistes d'encadrés (fait mesuré + contexte)

| Piste | Fait mesuré | Contexte **[ctx]** (à vérifier avant publication) |
|---|---|---|
| SM3, langue commune de la génération | E8 | le Shader Model 3 est la cible commune des GPU de PS3, Xbox 360 et PC DX9 de l'époque |
| Lire une manette Xbox sans XInput | E9 | XInput est conçu pour la manette 360 ; DirectInput expose ses gâchettes sur un seul axe **[ctx?]** |
| Visual Studio 2005 en 2010 | E2, E6 | un moteur d'une génération précédente d'outils, bibliothèque C liée en dur : binaire autonome, mais mises à jour de la CRT impossibles |
| Un lecteur Havok qui parle trois versions | E5 | Havok 5.5 date d'environ 2008 ; le jeu relit encore des fichiers 5.0 et 5.1, hérités d'un moteur plus ancien **[ctx?]** |
| Des données pensées pour des machines gros-boutistes | E10, E11 | PS3 et Xbox 360 sont des PowerPC, gros-boutistes ; le PC est petit-boutiste |
| La protection a ses propres messages | E12 | les protections de l'époque parlaient à un serveur d'activation : « trop d'activations sur des PC différents »… |
| Le Games Explorer de Windows | E13 | fonction introduite avec Windows Vista **[ctx?]** |
| Une pile de 5 Mo | E7 | la valeur par défaut des éditeurs de liens est de 1 Mo : choix délibéré d'un moteur à grosse récursion ou à gros tampons locaux **[ctx?]** |

## À investiguer pour de futurs encadrés
- Que contient `USERNAME` dans la chaîne de build : valeur littérale ou nom de variable d'environnement ? **[?]**
- `lang.ini` (281 Ko) sert aux messages de la protection (`paul.dll` le lit) et `ssversion.ini` porte `REGION` et `LANG` **[obs sur la lecture, ?
  sur le contenu]** : à lire, **sans entrer dans les détails de contournement**, qui restent hors périmètre.
- Le jeu embarque-t-il un identifiant de version de ses données (`Build ID` lu dans `root|__buildid__`) ? **[?]**
