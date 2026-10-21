# The cameras of Split/Second

> An animated, interactive version of this material: <a href="../extras/cameras.html" target="_self">how the game films destruction</a> (movements, the director's grammar, staging, style guide).

Status of claims: `[obs]` measured by a check (`specs/checks/check_camera_dataset.py` for the data, `specs/checks/check_camera_classes.py` for the classes of the executable), `[inf]` deduced, `[?]` unknown.

## Two layers

```mermaid
flowchart TD
    D[CameraDirector: shots per scenario] --> M[Cameras: modes and styles]
    M --> T[Tripod: stacked behaviors]
    T --> B[Blenders: blending between cameras]
    T --> E[Effects: DOF, blur, vignette, fade, shakes]
    P[(Cameras/Data/id.params)] --> T
```

- `[obs]` `Tripod` namespace: 131 classes, of which 53 behaviors and 53 matching `*BehaviorData`; blenders `CameraBlender`, `NonLinearBlender`, `OrbitalBlender`.
- `[obs]` `Cameras` namespace: 100 classes; modes (Player, Crash, TakeDown, PostRace, RubberNeck…), styles (TrackSide, Detonation, Roll, LowDownCrash…), subjects (Vehicle, Powerplay, Track, Helicopter…), 25 effect behaviors.
- `[inf]` A camera is a stack of behaviors; each `*Data` class reads its parameters from a `Cameras/Data/<id>.params` section.

## The data: 2,791 sections, 49 signatures

`[obs]` Each section is identified by a Unix timestamp (2009-2010) followed by a hash. The behavior type is not written in the section; it is recovered from the executable (next section). The rule-based labels of `tools/cameras/build_dataset.py` remain as a readable name and are `[inf]`.

| Deduced type | Sections | Typical measurement (median) |
|---|---|---|
| Fixed camera | 657 | 16:9 FoV ≈ 50° (5.9–90) |
| Rail on spline | 384 | traversal 2.0 s (0.5–20) |
| Look at a spline | 10 | — |
| Noise (continuous shake) | 345 + 79 | amplitude 0.012, frequency ≈ 3 |
| Subject (look-at, offsets, zooms) | 266 | — |
| FoV ramp | 230 | 45° → 38° in 0.84 s |
| Clip planes (Near / Far) | 118 | Near 0.067, Far 1000 |
| Depth of field | 87 + 7 | — |
| Timed shake | 107 | duration 2.0 s |
| Blur (ramp / motion) | 97 / 67 | — |
| Time warp | 74 | game duration 1.5 s |
| Vignette / fade | 79 / 65 | — |
| Drift | 43 | — |
| Roll | 22 | ≈ 14° |

`[obs]` The Near / Far sections are the clip planes (`cClipPlaneBehaviorData`), not a depth of field: the first version of the labels named them "depth of field" from the parameter names alone, and the style guide repeated it.

### Signature to class

`[obs]` Each `*Data` class of the `Tripod` and `Cameras` namespaces has three tweak-variable setters in its vtable (float, bool, string or integer). Each setter forwards to a function that compares the variable name with string literals; the literals reachable in two call levels are the parameters of the class (e.g. the vtable of `cFixedToSplineCameraData` at `0xc53804`: slot 2 is the thunk `0xa64580`, which calls the float setter `0xa75850` comparing `FieldOfView16To9`, `FieldOfView4To3`, `Range`, `PosOnSpline`…). Result for the 88 `*Data` classes with a vtable (`analysis/camera-classes.tsv`):

- 48 of the 49 signatures equal the parameter set of exactly one class (examples below). The 49th (`Amplitude`, `Frequency`, `NumberOfOctaves`, `Persistence`, 304 sections) equals that of two classes, `cShakeBehaviorData` and `cRandomZoomBehaviorData`; the names and the ranges written in the data are identical, so the parameters alone do not tell them apart `[?]`.
- 50 classes have at least one section; 38 have none in the 2,791 sections (`classes_without_data` in the JSON): the bases `cBehaviorData` and `cCameraData`, bloom, tone mapper, colour cube, the proximity noises, the pitch-on-subject behaviors, the chase/bonnet/bumper cameras and others. Having no section here does not show that the class is unused: the chase camera's data live in unnamed `vehicles/cameras/chasecameras/*.params` entries of `resident.ark` (docs/27 section 8).
- Three tokens (`Abscissa`, `Curve`, `Ordinate`), read by the shared curve reader `0x5792b0`, appear in the sets of the classes holding a curve and are not parameters; `true` and `false` are default-value literals.

| Sections | Class | Sections | Class |
|---|---|---|---|
| 483 | `cFixedToWorldCameraData` | 107 | `cShakeV2BehaviorData` |
| 289 | `cFollowSplineBehaviorData` | 98 | `cOffsetToSubjectBehaviorData` |
| 230 | `cZoomLinearBehaviorData` | 97 | `cBlurLinearBehaviorData` |
| 174 | `cFixedToSubjectCameraData` | 87 | `cDOFBehaviorData` |
| 118 | `cClipPlaneBehaviorData` | 76 | `cNoiseRotationTimeBasedBehaviorData` |

The 49 rows are in `analysis/camera-knowledge.json` (field `classes` of each signature). The noises are told apart by their classes: with `ZoomCorrected` the rotation noises (`cNoiseRotation…`), without it the position noises (`cNoisePosition…`); the "TimeBased" ones add `StartScale`, `EndScale`, `StartTime`, `EndTime`.

`[?]` The order of the behaviors in a stack and the load order of `cCameraDataManager` were not needed for the matching and were not read.

## The director's grammar

`[obs]` 108 `TakeDownSequences` / `PowerplaySequenceDirector` scenarios (deduplicated), 1,310 shots of which 333 active. A shot (`ShotN`) = primary camera style + name string, secondary style (probability 0 everywhere), cut, slow-motion and rewind criteria.

```mermaid
flowchart LR
    S[Scenario] --> P1[Shot1] --> P2[Shot2] --> Pn[ShotN, up to 20]
    P1 --> C[Cut: duration, still, off-screen, on-screen size]
    P1 --> SM[Slow motion: start, impact, after delay]
    P1 --> R[Rewind: offset ±6 s around the impact]
```

`[obs]` Duration before cut: median 1.8 s, from 0.5 to 6 s (n = 267). Most frequent primary styles: "Select By Name" (a named camera in the level), Powerplay Detonation, Tumble Cam.

### CrashMode

`[obs]` The named scenarios of the crash mode are not in the level files: they are in the resident file `out/resident/cameras/params/crashmode.params` (`crashmodenotimecontrol.params` is byte-identical, counted once). They use the same shot grammar one level deeper, `/CameraDirector/CameraModes/CrashMode/<scenario>/ShotN/…`:

- 28 scenarios (Backward flip, Forward flip, Head-on, Crushed, Simple, Remote, Drone takedown, and the families `Collision roll`, `Collision corner roll`, `Collision yaw and slide`, `Collision yaw then roll`, `Explosion roll`, `Explosion yaw and slide`, `Explosion yaw then roll`, three variants each), 4 shots each, 112 shots, 64 enabled.
- Time before cut (enabled shots with a cut by time): median 0.5 s, from 0.1 to 3.0 s (n = 64), against 1.8 s for the destruction sequences. Rewind is used in 25 shots.
- Primary styles of the enabled shots: Tumble Cam 15, Velocity Prediction 11, Barrier Collision 7, Low Down Crash Point 4, Drive By Cam 2; 24 have no style and no name (the shot is enabled but selects nothing `[?]`) and one has no style but a name (`DroppedCam`).
- Two groups have no shots: `Emergency Overide` (no line of sight for 0.3 s triggers the camera `SafetyCam1`, for at most 0.75 s; 1.0 s maximum for a camera-zone shot) and `Instant_Crush` (`CrushedSafetyCam`, break-up after 0.5 s, respot after 1.0 s). They are kept as scenario settings in the JSON (`crashmode.scenario_settings`).
- The other resident files are single groups without shots: `RubberNeck` (watching time 0.35 s, duration 0.65 s), `OnlineIntro` (sequence length 9 s), `PausedMode`, `ScreenTransitionTimes`.

## What is not known yet

- `[obs]` FoV is the vertical angle at 16:9 (see `04-rendering.md`, decision C4). ~~What chooses between `FieldOfView16To9` and `FieldOfView4To3`~~: nothing, at run time: the 4:3 value is stored in the camera and blended but never read (`04-rendering.md` §1.3, `check_camera_classes.py`).
- ~~Exact signature → class matching~~: done for 48 signatures out of 49, see above. `[?]` The 4-parameter noise (304 sections) is `cShake` or `cRandomZoom`; stack order of the behaviors.
- ~~CrashMode figures~~: added (`crashmode` in the JSON, section above).
- `[?]` The earlier measurement (139 scenarios, median 1.7 s) is abandoned, see `docs/mistakes.md` no. 65.
