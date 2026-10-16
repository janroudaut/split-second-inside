# Ressources caméra pour Fast Track Studio

Fichiers prêts à être lus par un serveur MCP côté `alta` (rien n'est installé ni modifié là-bas) :

| Fichier | Contenu |
|---|---|
| `camera-knowledge.json` | 2 791 sections de caméra du jeu regroupées en 49 signatures de paramètres, étiquetées par type de mouvement (`rail`, `fixed-camera`, `noise`, `timed-shake`, `fov-ramp`, `time-warp`, `depth-of-field`, `roll`, `drift`…), avec min/médiane/max par paramètre ; section `director` : durées de plan, styles de caméra, usage du rembobinage |
| `style-guide.md` | règles de montage chiffrées, prêtes à injecter dans un prompt |

Régénération : `python3 tools/cameras/build_dataset.py` (check : `specs/checks/check_camera_dataset.py`). Les étiquettes sont déduites des noms de paramètres (`[inf]`), les chiffres sont mesurés (`[obs]`).

## Pistes d'intégration (à décider côté alta)

- Vocabulaire : le jeu a des durées de plan (médiane 1,8 s) et des mouvements (rail 0,5–20 s, rampe de FoV 45° → 38° en 0,84 s, roulis ≈ 14°, tremblement) qui peuvent nourrir `camera_move` (durée, amplitude) ou un outil de lecture du type `camera_reference(type)`.
- `CameraFraming::SHOTS` raisonne en focale ; le jeu en champ de vision (médiane 50°, plage 5°–90°). `[obs]` `FieldOfView16To9` est l’angle vertical à 16:9 (docs/revue/04-rendu.md, C4) ; à utiliser tel quel pour convertir (avec `SENSOR_HALF_H = 12`, 50° vertical ≈ 26 mm, 50° horizontal en 16:9 ≈ 46 mm).
- Les noms de styles du réalisateur (Powerplay Detonation, Tumble Cam, Drive By Cam, Barrier Collision…) sont du vocabulaire de plan de course, sans équivalent direct dans le cadrage « sans coordonnées » d'alta.
