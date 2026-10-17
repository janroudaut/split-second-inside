# Camera resources for Fast Track Studio

Files ready to be read by an MCP server on the `alta` side (nothing is installed or modified there):

| File | Content |
|---|---|
| `camera-knowledge.json` | 2,791 camera sections from the game grouped into 49 parameter signatures, labelled by movement type (`rail`, `fixed-camera`, `noise`, `timed-shake`, `fov-ramp`, `time-warp`, `clip-planes`, `depth-of-field`, `roll`, `drift`…) and, for each, the class of the executable that reads it (`classes`, measured; 48 signatures have one class, the 4-parameter noise has two), with min/median/max per parameter; `classes_without_data`: classes with no section; `director`: shot durations, camera styles, use of rewind of the destruction sequences; `crashmode`: the same figures for the 28 crash scenarios (median cut 0.5 s, 64 enabled shots) and the two scenario-level settings |
| `style-guide.md` | quantified editing rules, ready to inject into a prompt |

Regeneration: `python3 tools/cameras/build_dataset.py` (checks: `specs/checks/check_camera_dataset.py`, `specs/checks/check_camera_classes.py`). The labels are deduced from parameter names (`[inf]`), the classes and the figures are measured (`[obs]`).

## Integration leads (to be decided on the alta side)

- Vocabulary: the game has shot durations (median 1.8 s) and movements (rail 0.5–20 s, FoV ramp 45° → 38° in 0.84 s, roll ≈ 14°, shake) that can feed `camera_move` (duration, amplitude) or a lookup tool such as `camera_reference(type)`.
- `CameraFraming::SHOTS` reasons in focal length; the game in field of view (median 50°, range 5°–90°). `[obs]` `FieldOfView16To9` is the vertical angle at 16:9 (docs/review/04-rendering.md, C4) and the only field of view the game uses (`FieldOfView4To3` is never read); use it as is to convert (with `SENSOR_HALF_H = 12`, 50° vertical ≈ 26 mm, 50° horizontal at 16:9 ≈ 46 mm).
- The director's style names (Powerplay Detonation, Tumble Cam, Drive By Cam, Barrier Collision…) are race-shot vocabulary, with no direct equivalent in alta's "coordinate-free" framing.
