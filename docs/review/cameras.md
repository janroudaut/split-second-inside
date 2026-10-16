# The cameras of Split/Second

Status of claims: `[obs]` measured by a check (`specs/checks/check_camera_dataset.py`), `[inf]` deduced, `[?]` unknown.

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
- `[inf]` A camera is a stack of behaviors; each `*BehaviorData` reads its parameters from a `Cameras/Data/<id>.params` section.

## The data: 2,791 sections, 49 signatures

`[obs]` Each section is identified by a Unix timestamp (2009-2010) followed by a hash. The behavior type is not written anywhere: it is deduced from the parameters (`[inf]`, rules in `tools/cameras/build_dataset.py`).

| Deduced type | Sections | Typical measurement (median) |
|---|---|---|
| Fixed camera | 657 | 16:9 FoV ≈ 50° (5.9–90) |
| Rail on spline | 384 + 10 | traversal 2.0 s (0.5–20) |
| Noise (continuous shake) | 345 + 79 | amplitude 0.012, frequency ≈ 3 |
| Subject | 360 | — |
| FoV ramp | 230 | 45° → 38° in 0.84 s |
| Depth of field | 118 | Near 0.067, Far 1000 |
| Timed shake | 107 | duration 2.0 s |
| Blur (ramp / motion) | 97 / 67 | — |
| Time warp | 74 | game duration 1.5 s |
| Vignette / fade | 79 / 65 | — |
| Drift | 43 | — |
| Roll | 22 | ≈ 14° |

`[?]` Matching each section to its exact `*BehaviorData` class is still to be done: the `Cameras/Data/%s/<Param>` strings exist for 86 classes out of 88, but the common readers (noise, FoV) are shared.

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

## What is not known yet

- `[obs]` FoV is the vertical angle at 16:9 (see `04-rendering.md`, decision C4).
- `[?]` Exact signature → class matching; stack order of the behaviors.
- `[?]` CrashMode figures: the named scenarios (Backward flip…) live in `out/resident/cameras/params`, not included in the dataset.
- `[?]` The earlier measurement (139 scenarios, median 1.7 s) is abandoned, see `docs/mistakes.md` no. 65.
