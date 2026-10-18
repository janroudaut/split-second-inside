# 44 — AI drivers in the sandbox

Task P13, rewritten for R4b. Code: `ss/ss-ai/src/{lane,locate,planner,racing,control,skill}.rs` (the transcribed chain), `ss/ss-sandbox/src/ai.rs` (cars, pilots, rubber
banding, standings), `ss/ss-sandbox/src/lane.rs` (`.lip` to `Lane`), the call sites in `ss/ss-sandbox/src/sim.rs`; tests `ss/ss-ai/tests/golden.rs`,
`ss/ss-sandbox/tests/lane.rs` (golden vectors) and `ss/ss-sandbox/tests/ai.rs` (races); golden generators `tools/ai/golden_{control,lane,follow,locate,planner}.py` over
`tools/ai/{lane_emu,planner_emu}.py` (data `specs/data/ai-golden-*.tsv`); checks `specs/checks/check_ai_{lane,planner,race}.py`. Marks: **[obs]** measured on the executable
bytes, the data or a test; **[inf]** chosen or deduced; **[?]** open. The AI is off by default (`Options::ai = None`); with it off the replay TSVs of the player-only path are
byte for byte what they were.

## 1. The chain of the exe, as wired

```mermaid
flowchart LR
    REC["car record 0x4bd900<br/>pos, basis, velocity, speed, skill, limit 100 mph"] --> PL
    NIS["track.nis flags, route reset 0x49d350<br/>word 0 of the section extra"] --> PL
    PL["route planner 0x52dcc0<br/>hypotheses, route queue (8 sections)"] --> CP["lane position"]
    CP --> DES["desired offset 0x528570"]
    DES --> F
    CP --> F["follower 0x522510<br/>25 predicted points, aim, speed"]
    F --> K["control chain 0x524ac0"]
    K --> V["steer, throttle, brake"]
    RB["rubber banding 0x5276b0<br/>skill from the player's place"] --> PL
    RB --> F
```

The AI runs once per frame, after the fixed steps (docs/review/08 section 3): `ss_sandbox::ai` runs it every second fixed step with dt = 1/30 **[inf]** and holds the controls
in between. Per car and frame: rubber banding (`ss_ai::skill`, reference human = the player's car, buffer 200 m), first fix of the planner (`Planner::init`, `0xa494a0`),
desired offset from the previous position, planner update, follower, control chain. The generator of the planner weights is one object shared by all cars (`car+0x58 = 0xd11b64`, **[obs]** `0x4bd900`).

## 2. What is transcribed, and how it is checked

| Piece | Addresses | Check |
|---|---|---|
| Lane geometry and navigator | `0xa1ba70`, `0xa1bd40`, `0xa1bfd0`, `0xa1d180`, `0x4f3430`, `0xa1df40`, `0xa1de40`, `0xa46740` | `golden_lane.py`, 750 rows + 200 advances |
| Car locator | search `0xa1aab0`, global search `0xa1a1a0`, metric `0xa1cd30`, seed `0xa1ac70` + quad test `0xa1be20`, desired offset `0x528570` | `golden_locate.py`: 300 each of dist, search, global, desired, bit for bit |
| Route planner | update `0x52dcc0`/`0xa486d0`, hypotheses `0x52e170`/`0x52e370`/`0xa48ba0`, position `0x52dd90`, jump `0xa49300`, post-hook `0xa491b0`, extension `0xa48af0`, fork `0xa489b0`/`0xa48f70`/`0xa485b0`, weight `0x52e5b0`, first fix `0xa494a0`, replan `0x52dc40` | `golden_planner.py`: 15 runs, 7,500 updates on 5 tracks (596 link changes, 37 extensions, 171 dead-reckoning rows, replan every step in the powerplay-flag runs), bit for bit |
| Follower | `0x522510` and callees; look-ahead `0x5227e0` with the start-lane globals `0x791a10` / `0x791be0` | `golden_follow.py`: 60 rows = 240 updates = 160 rebuilds |
| Control chain, skill | `0x524ac0`.., `0x5276b0`.. | docs/30 |

Findings that correct earlier readings **[obs]**: the locator of the racers is `0x52dd90` with the search `0xa1aab0` (candidates = links whose box overlaps a 10 m cube,
near class = within 1.5 m vertically), not `0xa47f10`/`0xa1a860` (the base class's update; `0xa1a860` is used for the positions of other cars by the obstacle code);
the "race-end check" `0x791a10`/`0x791be0` are the tweak `RaceSetupOverlay/AI/Distance to keep the lane at the start of the race` (0 until set) and `RaceSetup/Game Mode/Type`;
`car+0x160c` (speed limit) is `HighSpeedEffects/mHighSpeedMPH` = 100 mph; the table of other cars' routes (`car+0x12e0`..) is never filled (`car+0x15f0 = 0`), so the crowd term of the
weight is the constant 1.6; the weight is `1 + 2.5 (1 - angle/pi) + 1.6 + random * word0` (999 for a script-opened route, 0 for a closed one); the route queue holds 8 sections and is
extended when shorter than 100 m; node 0 of a `.lip` has an extra like the others.

Route state **[obs]**: the section extra word 0 is the route's weight/open flag. At the start of a race `0x49d350` sets it from the `.nis` flag of each named route
(1.0 open, 0.0 closed); powerplay events open and close routes by CRC (`0x49d260`, which also sets byte `+0xe`). `Ai::load_lane` applies the reset.

## 3. Sandbox wiring

- `ai.rs`: `Pilot` (planner, follower, driver, rubber banding), `Ai` (cars, shared generator, lane, standings), `AiOptions { count, file, skill, drive_player, rubber_band, close_groundless }`.
  Per-car turn speeds come from `ssai/percarinfo.params` (the car's name). Cars that finish keep driving; the AI starts when the countdown ends.
- Respawn **[inf]/[obs]**: the stuck monitor `0x52d3e0` (state 1, test `0x52d1f0`): the car has not moved 2 m (`0xd17f24` = 4 m^2) from its last sample for more than 2.0 s (`0xbc4434`)
  puts it back on the racing line 15 m further along its route; a car more than 25 m below the lane is also put back **[inf]**. The other states of the monitor (zero-weight section,
  wrong way) read fields (`car+0x1624/0x1628`) and a parameter object (`0xd6acd8`) that are not modelled.
- `close_groundless_branches` **[inf]**: sections of an optional branch (the section before it forks) with at least 3 links and 30 % of them without ground in the physics world are closed.
  The exe closes routes by script; the missing road of those branches (bridges and ramps of the powerplays) belongs to hkPPs bodies whose shapes `ss-driving` does not read (many have no shape).
  Without it half the cars of graveyard A fall into the gap of sections 19/20.
- Default off: with `Options::ai = None` the `replay`, `race-replay` and `native_replay` TSVs are byte for byte the baselines compared before and after the change.

## 4. Not done

- Obstacle avoidance and lane manager: `0x520f20` (collects the other cars into the follower's list at `+0x17e0`, stride 0x58, positions located with `0xa1a860`), `0x520a30`
  (lane assignment through the 10 x 15 grid `0x528cb0`, **[inf]**), `0x521c50` (post-process of the look-ahead, identity here), lane manager `0x529000`..`0x529530` at follower `+0x10b0`, fed by the
  neighbour records of the car input (`+0x12e0`..). Read, not transcribed: the cars do not avoid each other.
- Drift, hold-formation and turn-around actions; powerplay actions; the other states of the stuck monitor; the per-level `AI_<level>.params`.
- The speed multiplier curve of the skill (`veh+0x114`) has no consumer in `ss-driving`: it scales the destination speed here **[inf]**.
- Seeds of the shared generator are the constructor defaults **[inf]**.

## 5. Measured: AI cars alone, one lap, 8 cars

Skill 0.8, default difficulty file, rubber banding on, the player's car driven by the same pilot, `cargo test --release -p ss-sandbox --test ai probe -- --ignored` (`AI_LEVEL`, `AI_SUB`):

| Level (subtrack a) | Circuit | First / last finisher | Best lap | Finishers | Respawns |
|---|---|---|---|---|---|
| graveyard | 4,244 m | 108.8 / 114.0 s | 108.8 s | 8 | 0 |
| docks | 4,344 m | 114.3 / 119.6 s | 114.4 s | 8 | 0 |
| powerplant | 4,038 m | 121.0 / 128.9 s | 121.0 s | 8 | 44 |
| nem_downtown | 1,777 m | 51.6 / 53.9 s | 51.6 s | 8 | 0 |
| nem_graveyard | 1,740 m | 50.5 / 52.8 s | 50.5 s | 8 | 8 |
| nem_storm | 1,903 m | 53.0 / 55.6 s | 53.0 s | 8 | 0 |
| nem_training | 1,459 m | 43.1 / 57.8 s | 43.1 s | 8 | 3 |
| nem_warehouse | 1,693 m | 49.4 / 51.4 s | 49.4 s | 8 | 0 |
| end_sequence | 1,927 m | none | - | 0 | 868 |
| downtown | 5,038 m | 129.9 / 135.2 s | 129.9 s | 8 | 0 |
| airport_test_03 | 4,322 m | 125.8 / 141.1 s | 125.8 s | 8 | 15 |

The earlier stand-in figures (144.8 s on graveyard, powerplant stalling at 2.3 to 2.8 km) are superseded: the real follower holds 85 to 100 mph (target speeds are floored at 60 mph by the turn-speed code, limit 100 mph),
so laps are 25 % shorter. Powerplant now completes the lap; its 44 respawns come from the ground gaps of its optional branches (sections 22 to 27 of subtrack b, 15, 16, 22 to 25 of a) and
end_sequence has 60 of 103 links without ground in the physics world, so it cannot be raced. Graveyard A order of arrival 7,1,0,6,5,4,2,3 (grid slots), pinned by `check_ai_race.py` with docks A.

## 6. Open problems found on the way

- Fixed: `World::step` did not return with a car at rest on downtown (step 238) and airport_test_03 (within 20 steps). Cause: in `ss-physics` `epa` (`gjk.rs`), a degenerate hull-cylinder pair left the horizon of the polytope open, so the face count multiplied at every iteration (4 faces at iteration 0, 10^3 at 23, 7 x 10^5 at 45; each pass is quadratic in it). Bisect between `6837e96` (good) and `9329c02`: first bad commit in {`ca7a4c7`, `311c328`, `0b82d34`} (the intermediate commits do not build for the probe), that is the R3 integration step changing the poses that reach the pair; the EPA code itself dates from the crate's first commit. `EPA_MAX_FACES` (1024) now ends the expansion with the best face so far; a healthy run holds a few hundred. Regression test `rest_ticks_return` (60 ticks at rest on airport_test_03 under a 300 s watchdog), `check_physics_crate.py`. The replay TSVs (`replay`, `race-replay`) differ from the pre-R3 baselines from tick 26 / 16 (last digit of a quaternion component), before the first cap hit at step 238: that drift is the R3 integration step, not this change, and the baselines predate it. `native_replay` is written by `ss-native` and was not regenerated.
- The ground diagnostic (`ground_under_the_lane` test): 15 to 60 links per track have no ground in the physics world.

## 7. Mistakes (also in the R4b report)

1. Reading `0xa47f10`/`0xa1a860` as the racers' locator: the vtable scan shows the base class only; the racers use `0x52dd90`/`0xa1aab0`.
2. Assuming node 0 of a `.lip` has no extra (index 0 read as "none"): the fixup turns -1 into null, index 0 is a real extra; broke `desired` until fixed.
3. `0x448920` argument order (the parameter is measured from the second argument) and the direction of the `fcompi` against 15.0 in `0xa491b0`: found by the golden rows.
4. `git checkout <file>` on a shared file reverted my uncommitted edits to it (redone); `pkill -f` with a pattern that matched my own shell.
5. The reference mover of the first golden generator looped forever when the planner left its section: the reference now follows its own section.
