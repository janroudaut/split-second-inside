# 44 — AI drivers in the sandbox

Task P13. Code: `ss/ss-ai/src/follow.rs` (aim point and speed, **[inf]**), `ss/ss-sandbox/src/ai.rs` (cars, pilots, standings), the call sites in
`ss/ss-sandbox/src/sim.rs`, tests `ss/ss-ai/tests/golden.rs` and `ss/ss-sandbox/tests/ai.rs`, golden generator `tools/ai/golden_control.py`
(data `specs/data/ai-golden-control.tsv`), check `specs/checks/check_ai_race.py`. Marks: **[obs]** measured on the executable bytes, the data or a
test; **[inf]** chosen or deduced; **[?]** open. The AI is off by default (`Options::ai = None`); with it off the replay TSVs of the player-only path are
byte for byte what they were (the `replay`, `race-replay` and `native_replay` files compared before and after the change).

## 1. How the executable steers an AI car

```mermaid
flowchart LR
    D["difficulty file<br/>001default... (docs/30 s3)"] --> S["skill 0..1<br/>0x5276b0 / 0x527470"]
    S --> C["speed curve<br/>0x4bee50 -> veh+0x548"]
    T["AI track .lip / .linkorigins<br/>(docs/34 s5)"] --> N["cSSTrackNavigator<br/>0x527ee0"]
    N --> F["cFollowCloseRacingLine 0x522510<br/>20-entry predicted path"]
    S --> F
    F -->|"aim point, dest speed"| K["control chain 0x524ac0<br/>demand, PI steer, pedals"]
    K -->|"steer, throttle, brake"| R["input record -> 0x7cd550<br/>same as a local player"]
```

[obs] Everything below the follower is code with no hidden data and is transcribed (docs/30 section 5). What was added in P13:

| Piece | Status |
|---|---|
| Steering demand `0x5243e0`, pedals `0x524710`, PI steering `0x524870` | transcribed before, now compared **bit for bit** with the interpreter `tools/vehicle/emu.py` run on the exe bytes: 180 random rows (60 per function; the PI rows run three consecutive calls on a 10-entry history). All equal on the first run. The rate limit and the steer-plus-brake cap of `0x524ac0` are not in the vectors (covered by the analytic tests). |
| Follower `0x522510` and its slots | structure read, addresses in docs/30 section 5b: a 20-entry predicted path (40 bytes: position, delta, speed), aim point = position + skill factor x delta, destination speed = entry speed x skill curve, look-ahead from per-vehicle bounds and skill squared |
| Builders of the path (`0x520f20`, `0x5214d0`, `0x521b10`, `0x520590`) | **[?]** not read: they walk the navigator over the `.lip` link graph (lane widths, curvature); the link geometry words are undecoded. Measured here: the two vec4 of a link are the bounding box of the link (4,084 of 4,084 links contain both end nodes), not Bezier handles |
| Values of the three skill curves and of the two index tweaks | **[?]** registered with curve defaults by `0x51f780`; no extracted file sets them |
| Rubber banding, difficulty, DCB | already in `ss-ai` (docs/30 section 4); the sandbox uses a constant skill because the rules need a human reference car |
| Powerplay triggers | the AI side is only the cooldown arming and the `TriggerPowerplay` action list (docs/30 section 2); nothing in the driving path |

So the part of the chain that is code is exact; the aim point and speed target come from a stand-in.

## 2. The stand-in follower **[inf]**

`ss_ai::follow`: the track nodes of the first outgoing link of each node (a closed loop that returns to the node of the lap-line link) are joined by a
Catmull-Rom curve resampled every 3 m (raw nodes are 22 to 32 m apart; steering at the raw polyline gave a car that quantised its progress and left the road, see
Mistakes). The aim point is the curve at `progress + 12 + 0.45 v` metres. The destination speed is the least over the next 200 m of the cornering speed `sqrt(9 / curvature)`
raised by the braking distance (`14 m/s^2`), times the data speed curve of the skill (`DifficultySetting::speed_multiplier_at`, the curve the exe stores at `veh+0x548`, applied here to the
target because ss-driving has no consumer of `veh+0x114`) and converted to mph, the unit I assume for the control offsets 10 / -10 / -30 (`+0x15f8` is the vehicle speed, its unit **[?]**).
The constants are calibration knobs (`Params`), tuned on one probe, not data.

The line is the first-out-link chain: its length is within 11.9 % of the circuit on the 18 tracks (the worst is airport: the chain skips a branch). Branches and the
`.nis` route names (powerplay route changes) are ignored.

## 3. AI cars in the sandbox

`Options::ai = Some(AiOptions { count, file, skill, drive_player })` turns the race on and adds `count` cars (`ss-driving::Car`, the same `CarSpec` as the player) on the grid
slots other than the player's, in the **same physics world**, stepped in the fixed step after the player's car (`Sim::tick_with`). Each has its own `Race`
(lap counting through the same lap line), so places come from real positions: `Hud::position` is the rank in `Ai::standings` (finishers by finish tick, the others by laps and
progress) and `Hud::racers` counts the cars. `drive_player` lets the same pilot drive slot 1 (an AI-only race). The countdown holds every car.

A pilot that stays under 3 mph for 3 s is put 15 m further on the line (`Pilot::unstick`): the exe has a respawn action for AI cars (docs/30 section 2), its trigger is **[?]**.

The sign of the control chain was derived and measured: positive AI steering turns right (`cross` of the heading and the target in `0x524870`), which is the sign of the car's steer input
(`steer +0.5` gives a negative angular velocity about +y, test `positive_ai_steering_is_a_turn_to_the_right_like_the_cars_input`). The pilot runs every fixed step with `dt = 1/60`; the exe's AI cadence is **[?]**
(docs/30 section 6), and the steering rate limit uses its own constant 1/30 per call.

## 4. Measured: a race of AI cars alone

Graveyard A (4,244 m circuit), 8 cars on the 8 slots, every car an AI with the same car (`musclecar_12`), skill 0.8 unless noted, laps from the go (the standing start is in
the first lap). `cargo test --release -p ss-sandbox --test ai -- --ignored` (about two minutes), pinned by `check_ai_race.py`:

| Difficulty file | Skill | Laps | First finisher | Last finisher | Best lap |
|---|---|---|---|---|---|
| `001default` | 0.8 | 2 | 285.0 s | 287.1 s | 140.2 s |
| `002hardestppsc` | 0.8 | 1 | 136.2 s | 138.2 s | 136.2 s |
| `003hardest` | 0.8 | 1 | 136.2 s | 138.2 s | 136.2 s |
| `champ` | 0.8 | 1 | 144.8 s | 146.8 s | 144.8 s |
| `elimination` | 0.8 | 1 | 144.8 s | 146.8 s | 144.8 s |
| `001default` | 0.55 | 1 | 158.0 s | 160.1 s | 158.0 s |
| `001default` | 1.0 | 1 | 136.2 s | 138.2 s | 136.2 s |

All eight cars finish in every run, with no stuck respawn, in grid order (no overtaking: same car, same line, same speed rule). The five files give three results because
they differ in the speed curve only (the flat curves of the two hardest files give 1.0 at any skill, `champ` and `elimination` share the default curve). A lap at skill 0.55 / 0.8 / 1.0 takes
158.0 / 144.8 / 136.2 s: ratios 1.16 and 1.06 against 1.0, where the inverse of the data curve would give about 1.25 and 1.10 (the acceleration, not the target speed, limits part of the lap). The second lap (140.2 s) is shorter than the first by the standing start.

Other levels, probed once (not pinned) with the player's car driven by the pilot alone for 60 s: airport, graveyard, nem_downtown, nem_graveyard, nem_storm, nem_warehouse and powerplant keep moving along the line;
docks, downtown, end_sequence and nem_training stop at a point of the road (the node line meets a prop or a wall; the respawn 15 m ahead does not always clear it). With eight cars powerplant stalls between 2.3 and 2.8 km. These are limits of
the stand-in line, not of the data; graveyard A is the track of the pinned figures because it is the one where eight cars complete the lap.

## 5. What is known of the original, compared

| Fact | Source | Sandbox |
|---|---|---|
| 8 racers per event | 8 start slots in each of the 19 grids; 8 place multipliers in the difficulty block; 8 DCB place increments (docs/30) | default 7 AI + the player |
| Lap count | not in the data found **[?]** | 3 by default (`DEFAULT_LAPS`), 1 or 2 in the figures |
| Lap time of the AI | not available from the data **[?]**; the only reference would be a run of the original | 136 to 158 s on graveyard (4.2 km: 112 to 97 km/h on average) |
| AI speed is a function of skill, 0.6 to 1.0 in the default file, flat 1.0 in the hardest | `0x4bee50`, the files | reproduced (the shape of the table above) |
| Places by progress | docs/41 | reproduced with real cars |

## 6. Not done

- The predicted-path builders and the lane geometry (obstacle avoidance, lane changes, the route changer and shortcut from the `.nis` routes); the real aim point and speed would replace `follow.rs`.
- Rubber banding in the race: the skill rules need a human reference (`SSAI/Skill for AI human players`), the sandbox keeps a constant skill; wiring `ss_ai::skill::Tick` to the player's place is the next step.
- Powerplays, the drift action, the truck, demolition and boss contexts, the fake results.
- AI cars are not drawn (`visual.rs` is owned elsewhere): `Sim::ai.cars[i].car.origin(...)` and the body rotation give the pose. They are not part of the rewind history either.
- Car-versus-car contacts are whatever the physics layer does with a second chassis box; they were not examined.

## 7. Mistakes (also in the P13 report)

1. A `python` rewrite of the test file cut the probes that followed the first test: the lost run was recovered from the task output. Cause: slicing the file at the first test. Fix: append instead of rewriting.
2. A `cargo test ... | grep | head` pipeline held all output until the end: 26 minutes of an eight-car probe with nothing visible. Fix: redirect to a file and read it.
3. The first line was the raw node polyline: progress was quantised to the node index (22 to 32 m) and the aim point jumped. Fix: Catmull-Rom resampling every 3 m.
4. The two vec4 of a link were guessed to be curve handles before being measured; they are the bounding box of the link (test `the_two_points_of_a_link_are_a_box_around_its_end_nodes`).

## 8. R4: the exe's follower (lane geometry decoded, update transcribed)

**[obs]** The `.lip` is the lane geometry and is fully decoded (docs/34 section 5, `specs/checks/check_ai_lane.py`): nodes with a frame (quaternion), width and a racing-line fraction, links with four edge planes and edge lengths, sections. The "Bezier handles" idea of section 1 and mistake 4 of section 7 were wrong, and the "tangent" of the nodes was the tail of their quaternion.

**[obs]** `ss_ai::lane` (navigator geometry: `0xa1ba70`, `0xa1bd40`, `0xa1bfd0`, `0xa1d180`, `0x4f3430`, `0xa1df40`, `0xa1de40`, `0xa46740` with the section crossing) and `ss_ai::racing` (the follower update `0x522510`: samples every 10 m `0x5214d0`, B-spline segments `0x521b10`, evaluation `0x520590`, times `0x51ffc0`, turn speeds `0x51fca0`/`0x528070`, braking pass `0x520100`/`0x527fe0`, aim `0x51fee0`, speed `0x5204c0`, lateral offset `0x5227e0`) are replayed **bit for bit** against the interpreter running the exe's own code on the object graph of real `.lip` files (`tools/ai/lane_emu.py`, `golden_lane.py`, `golden_follow.py`; 150 x 5 accessor rows, 200 advances of which 46 cross a section, 60 follower rows = 240 updates = 159 rebuilds, 0 mismatches). The static parameters (`0xd726a0`, ctor `0x51f4e0`) are the defaults: DirectionFactorVsSkill 5..40 m, IdealSpeedMultiplierVsSkill 1.5..1.0, brake 15 m/s^2, target index 4, yield 30 m.

Facts that change section 1: the predicted path is 25 entries (not 20) evaluated on a B-spline of about 90 m of racing line; the "look-ahead" `this+0x18` is a lateral offset in metres from the racing line; `0x6ace90` returns the AI manager (its difficulty block holds the "max distance to the racing line" fractions), not vehicle bounds; the speed unit of `+0x15f8` is mph (factor 0.446944 in `0x527fe0`).

**[?] Not done in R4**: the stubs of the replay (obstacle collection `0x520f20`, `0x520a30`, avoidance `0x521c50`, the lane manager) and the route planner (the lap route is the first-next chain of sections); the car locator `0xa47f10`/`0xa1a860` (read: box candidates, quad test `0xa1be20` by ray casting toward +x, inside candidates ranked by distance to the centre segment, outside ones by `(lat-0.5)^2+(along-0.5)^2`) is not yet transcribed; `ctx+0x6c` (the desired lateral offset) is taken as 0; wiring the follower into `ss-sandbox/src/ai.rs`, the rubber banding on the player's place, the AI cadence, the respawn rule and the 11-level AI-only races of section 4 are **not done**: the stand-in numbers of sections 3 to 5 still stand.
