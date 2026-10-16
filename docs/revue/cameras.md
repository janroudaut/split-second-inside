# Les caméras de Split/Second

Statut des affirmations : `[obs]` mesuré par un check (`specs/checks/check_camera_dataset.py`), `[inf]` déduit, `[?]` inconnu.

## Deux couches

```mermaid
flowchart TD
    D[CameraDirector : plans par scénario] --> M[Cameras : modes et styles]
    M --> T[Tripod : comportements empilés]
    T --> B[Blenders : mélange entre caméras]
    T --> E[Effets : DOF, flou, vignette, fondu, tremblements]
    P[(Cameras/Data/id.params)] --> T
```

- `[obs]` Namespace `Tripod` : 131 classes, dont 53 comportements et 53 `*BehaviorData` associés ; mélangeurs `CameraBlender`, `NonLinearBlender`, `OrbitalBlender`.
- `[obs]` Namespace `Cameras` : 100 classes ; modes (Player, Crash, TakeDown, PostRace, RubberNeck…), styles (TrackSide, Detonation, Roll, LowDownCrash…), sujets (Vehicle, Powerplay, Track, Helicopter…), 25 comportements d'effets.
- `[inf]` Une caméra est une pile de comportements ; chaque `*BehaviorData` lit ses paramètres dans une section `Cameras/Data/<id>.params`.

## Les données : 2 791 sections, 49 signatures

`[obs]` Chaque section est identifiée par un horodatage Unix (2009-2010) suivi d'un hash. Le type de comportement n'est pas écrit : il se déduit des paramètres (`[inf]`, règles dans `tools/cameras/build_dataset.py`).

| Type déduit | Sections | Mesure typique (médiane) |
|---|---|---|
| Caméra fixe | 657 | FoV 16:9 ≈ 50° (5,9–90) |
| Rail sur spline | 384 + 10 | traversée 2,0 s (0,5–20) |
| Bruit (tremblement continu) | 345 + 79 | amplitude 0,012, fréquence ≈ 3 |
| Sujet | 360 | — |
| Rampe de FoV | 230 | 45° → 38° en 0,84 s |
| Profondeur de champ | 118 | Near 0,067, Far 1000 |
| Tremblement temporisé | 107 | durée 2,0 s |
| Flou (rampe / mouvement) | 97 / 67 | — |
| Distorsion du temps | 74 | durée de jeu 1,5 s |
| Vignette / fondu | 79 / 65 | — |
| Dérive | 43 | — |
| Roulis | 22 | ≈ 14° |

`[?]` L'appariement section → classe `*BehaviorData` exacte reste à faire : les chaînes `Cameras/Data/%s/<Param>` existent pour 86 classes sur 88 mais les lecteurs communs (bruit, FoV) sont partagés.

## La grammaire du réalisateur

`[obs]` 108 scénarios `TakeDownSequences` / `PowerplaySequenceDirector` (dédupliqués), 1 310 plans dont 333 actifs. Un plan (`ShotN`) = style de caméra primaire + chaîne de nom, style secondaire (probabilité 0 partout), critères de coupe, de ralenti et de rembobinage.

```mermaid
flowchart LR
    S[Scénario] --> P1[Shot1] --> P2[Shot2] --> Pn[ShotN, jusqu'à 20]
    P1 --> C[Cut : durée, immobile, hors écran, taille à l'écran]
    P1 --> SM[Ralenti : début, impact, après délai]
    P1 --> R[Rembobinage : décalage ±6 s autour de l'impact]
```

`[obs]` Durée avant coupe : médiane 1,8 s, de 0,5 à 6 s (n = 267). Styles primaires les plus fréquents : « Select By Name » (caméra nommée du niveau), Powerplay Detonation, Tumble Cam.

## Ce que je ne sais pas encore

- `[obs]` Le FoV est l’angle vertical à 16:9 (voir `04-rendu.md`, décision C4).
- `[?]` Appariement exact signature → classe ; ordre de pile des comportements.
- `[?]` Chiffres CrashMode : les scénarios nommés (Backward flip…) vivent dans `out/resident/cameras/params`, non inclus dans le dataset.
- `[?]` L'ancienne mesure (139 scénarios, médiane 1,7 s) est abandonnée, voir `docs/erreurs.md` n° 65.
