# Camera style guide: measured benchmarks from Split/Second

Drawn from the measurements in `docs/review/cameras.md`. Each rule gives the figure from the original game, `[obs]`; departures of taste are flagged `[inf]`.

## Editing rhythm
- Cut fast: median duration of a destruction shot **1.8 s**, never more than 6 s `[obs]`.
- Pacing of a scenario: 3 to 20 shots; destruction sequences aim for 10 shots `[obs]`.
- Restart the action: rewind to a marker, offset up to ±6 s around the impact `[obs]`.

## Framing and optics
- Base FoV ≈ 50° (16:9); observed range 5° (tight telephoto) to 90° (wide angle) `[obs]`.
- FoV ramp: 45° to ≈ 38° in under a second for a "push-in" `[obs]`.
- Clip planes: near 0.07, far 1000 `[obs]` (the sections with `Near` / `Far` are the clip planes, `cClipPlaneBehaviorData`, not a depth of field).

## Movement
- Rail: 0.5 to 20 s traversal, median 2 s; 1–2 s for impact shots `[inf]`.
- Low continuous shake (amplitude ≈ 0.012); 2 s impact shake `[obs]`.
- Light roll (~14°) to convey violence without disorienting `[obs]`.

## Time and effects
- Time warp ≈ 1.5 s around the impact `[obs]`; slow motion triggered from the impact, the start, or after a delay.
- Edge effects (vignette, fade, blur): always dosed with a start/end ramp, never a fixed state `[inf]`.

## Shot vocabulary (for a previsualisation tool)
Style names: Powerplay Detonation, Tumble Cam, Velocity Prediction, Barrier Collision, Low Down Crash Point, Drive By Cam, Powerplay Scrolling, Select By Name.
