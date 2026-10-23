# 44 — AI drivers in the sandbox: a bit-exact chain from track data to steering, and what happens when eight cars share a grid

**The question.** Note [30](30-ai-crate.md) transcribes the AI's decision code. This note asks what happens when that code is put in the sandbox and eight cars start side by side on a real track: **does the chain of the executable, wired as the executable wires it, drive a lap, and where does it break?** The method is constrained by the absence of source. Every piece is transcribed from the binary and replayed bit for bit against an interpreter running the exe bytes (golden vectors); what the exe takes from the physics side, the sandbox has to choose, and every such choice is tagged **[inf]**. **[ctx?]** An AI that follows a racing line stored in the track data, with lateral offsets per skill level, is the usual design of arcade racers of that period.

> Provenance: written by Claude under human direction (task P13, rewritten for R4b, completed by W2). Tags: **[obs]** measured on the executable bytes, the data or a test; **[inf]** chosen or deduced; **[?]** open; **[ctx]** general historical knowledge never measured here (**[ctx?]** when uncertain).

**Code and tests.** Code: `ss/ss-ai/src/{lane,locate,planner,racing,obstacle,control,skill}.rs` (the transcribed chain), `ss/ss-sandbox/src/ai.rs` (cars, pilots, rubber
banding, standings), `ss/ss-sandbox/src/lane.rs` (`.lip` to `Lane`), the call sites in `ss/ss-sandbox/src/sim.rs`; tests `ss/ss-ai/tests/golden.rs`,
`ss/ss-sandbox/tests/{lane,obstacle}.rs` and `ss/ss-ai/tests/obstacle.rs` (golden vectors) and `ss/ss-sandbox/tests/ai.rs` (races); golden generators `tools/ai/golden_{control,lane,follow,locate,planner,obstacle}.py` over
`tools/ai/{lane_emu,planner_emu}.py` (data `specs/data/ai-golden-*.tsv`); checks `specs/checks/check_ai_{lane,planner,race,obstacle}.py`. The AI is off by default (`Options::ai = None`); with it off the replay TSVs of the player-only path are
byte for byte what they were (checked again after W2: `replay.tsv` and `race-replay.tsv` identical before and after the change).

## 1. The exe chains six pieces, once per frame, after the fixed steps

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

## 2. Every transcribed piece is replayed bit for bit against the exe

| Piece | Addresses | Check |
|---|---|---|
| Lane geometry and navigator | `0xa1ba70`, `0xa1bd40`, `0xa1bfd0`, `0xa1d180`, `0x4f3430`, `0xa1df40`, `0xa1de40`, `0xa46740` | `golden_lane.py`, 750 rows + 200 advances |
| Car locator | search `0xa1aab0`, global search `0xa1a1a0`, metric `0xa1cd30`, seed `0xa1ac70` + quad test `0xa1be20`, desired offset `0x528570` | `golden_locate.py`: 300 each of dist, search, global, desired, bit for bit |
| Route planner | update `0x52dcc0`/`0xa486d0`, hypotheses `0x52e170`/`0x52e370`/`0xa48ba0`, position `0x52dd90`, jump `0xa49300`, post-hook `0xa491b0`, extension `0xa48af0`, fork `0xa489b0`/`0xa48f70`/`0xa485b0`, weight `0x52e5b0`, first fix `0xa494a0`, replan `0x52dc40` | `golden_planner.py`: 15 runs, 7,500 updates on 5 tracks (596 link changes, 37 extensions, 171 dead-reckoning rows, replan every step in the powerplay-flag runs), bit for bit |
| Follower | `0x522510` and callees; look-ahead `0x5227e0` with the start-lane globals `0x791a10` / `0x791be0` | `golden_follow.py`: 60 rows = 240 updates = 160 rebuilds (obstacle code stubbed out, empty surroundings in Rust) |
| Obstacles (section 3b) | neighbour filter `0x4bd680`, records `0x529530`, swept box `0x578450`, grid `0x529000` / `0x528cb0` / `0x528d10` / `0x5292e0` / `0x528c80`, collection `0x520f20`, samples `0x520a30`, players ahead `0x520b50`, candidates `0x520cb0`, yield `0x521c50`, other cars' link `0xa1a860` | `golden_obstacle.py`: leaves on plain memory (400 sweeps, 120 grids, 80 candidate lists, 120 player selections), 160 `0xa1a860` rows and 80 follower scenarios of 4 updates with every obstacle function running, bit for bit |
| Control chain, skill | `0x524ac0`.., `0x5276b0`.. | docs/30 |

Findings that correct earlier readings **[obs]**: the locator of the racers is `0x52dd90` with the search `0xa1aab0` (candidates = links whose box overlaps a 10 m cube,
near class = within 1.5 m vertically), not `0xa47f10`/`0xa1a860` (the base class's update; `0xa1a860` is the link under the position of another car in the obstacle code, `Lane::locate_point`);
the "race-end check" `0x791a10`/`0x791be0` are the tweak `RaceSetupOverlay/AI/Distance to keep the lane at the start of the race` (0 until set) and `RaceSetup/Game Mode/Type`;
`car+0x160c` (speed limit) is `HighSpeedEffects/mHighSpeedMPH` = 100 mph; the table of other cars' routes (`car+0x12f0`.., count byte `+0x15f0`) is never filled (`car+0x15f0 = 0`; the neighbour list `car+0x60`.. with its count word `+0x12e0` is another thing, filled by `0x4bd680`, section 3b), so the crowd term of the
weight is the constant 1.6; the weight is `1 + 2.5 (1 - angle/pi) + 1.6 + random * word0` (999 for a script-opened route, 0 for a closed one); the route queue holds 8 sections and is
extended when shorter than 100 m; node 0 of a `.lip` has an extra like the others.

Route state **[obs]**: the section extra word 0 is the route's weight/open flag. At the start of a race `0x49d350` sets it from the `.nis` flag of each named route
(1.0 open, 0.0 closed); powerplay events open and close routes by CRC (`0x49d260`, which also sets byte `+0xe`). `Ai::load_lane` applies the reset.

## 3. Sandbox wiring: what the exe takes from elsewhere is chosen here

- `ai.rs`: `Pilot` (planner, follower, driver, rubber banding), `Ai` (cars, shared generator, lane, standings, the blackboard of the racers), `AiOptions { count, file, skill, drive_player, rubber_band, close_groundless, keep_lane_m }`.
  Per-car turn speeds come from `ssai/percarinfo.params` (the car's name). Cars that finish keep driving; the AI starts when the countdown ends.
- Respawn **[inf]/[obs]**: the stuck monitor `0x52d3e0` (state 1, test `0x52d1f0`): the car has not moved 2 m (`0xd17f24` = 4 m^2) from its last sample for more than 2.0 s (`0xbc4434`)
  puts it back on the racing line 15 m further along its route; a car more than 25 m below the lane is also put back **[inf]**. The other states of the monitor (zero-weight section,
  wrong way) read fields (`car+0x1624/0x1628`) and a parameter object (`0xd6acd8`) that are not modelled. With `Options::wrecks` and `Options::ai_wrecks` (docs/51 6.18, off by default, section 5f) an AI car whose crash machine left state `0x1d`
  is held and respotted by the rider machine of `cRespot` (`ss_sandbox::wrecks::AiWreck`), and this monitor does not fire while the car is wrecked or being put back: **[obs]** over four 120 s races
  (downtown, docks, graveyard, powerplant) the monitor fires 41 times without the machine and 18 with it, and 19 respots come from wrecks. The monitor stays for a car that is stuck without a wreck.
- `close_groundless_branches` **[inf]**: sections of an optional branch (the section before it forks) with at least 3 links and 30 % of them without ground in the physics world are closed.
  The exe closes routes by script; the missing road of those branches (bridges and ramps of the powerplays) belongs to hkPPs bodies whose shapes `ss-driving` does not read (many have no shape).
  Without it half the cars of graveyard A fall into the gap of sections 19/20.
- Default off: with `Options::ai = None` the `replay`, `race-replay` and `native_replay` TSVs are byte for byte the baselines compared before and after the change.

## 3b. Obstacles: the other cars become boxes, a 10 x 15 lane grid decides where to go

```mermaid
flowchart TB
    B["other bodies (position, rotation columns, local box)"] --> N["0x4bd680: within 100 m of the car -> car+0x60, count +0x12e0"]
    N --> R["0x529530: one oriented box per body<br/>(local box grown by half the own diagonal)"]
    R --> G["0x529000: grid of 10 rows x 15 columns ahead of the planner position<br/>cell = first box a 10 m segment meets (0x578450)"]
    G --> F["0x5292e0: columns free in every row"]
    F --> C{"none, or all?"}
    C -- yes --> X["no obstacle offset, list kept"]
    C -- no --> L["nearest free lane -> offset 0.5 * width * (lane - 0.5) at +0x17d0<br/>list +0x17e0: box, id, side (lane above the box's lane?)"]
    G --> S["0x520a30 per predicted sample: cell under (distance, lateral)"]
    S --> P["0x528d10: free lateral beside the box on the side of the list entry (default high)"]
    P --> M["sample moved there (0xa1de40)"]
    Y["0x521c50: players ahead by less than 25 m, bands of 2.5 m around their desired offset"] --> A["look-ahead = the free lateral nearest to the desired offset"]
```

**[obs]** (every line replayed bit for bit, section 2):

- `0x520f20` runs at each rebuild of the predicted path, before it. It first drops the list entries (`+0x17e0`, stride 0x58) whose body is no longer a neighbour, sets the
  obstacle offset `+0x17d0` to -1000, and returns, after `0x528c80` (clear the grid unless its last pass was full), when the car has no neighbour or is a human's. Otherwise
  the margin is half the diagonal of the own box in x and z (`car+0x1660..0x1678`, the chassis box `veh+0xf2c/0xf3c`), the records are built (`0x529530`: the shape's
  `getAabb` called with the static transform `0xd7a6d0` (BSS; taken as the identity **[inf]**), grown by the margin; the centre is the body origin plus the **unrotated** centre of the local box, the axes are the rotation columns),
  the grid is rebuilt, and the free columns computed. With no free column, or all fifteen, nothing else changes (list kept). Otherwise the free column nearest to the car's lateral
  coordinate gives the obstacle offset `0.5 * width * (lane - 0.5)` (the exe applies the factor 0.5 to the full lane width of the link at the car) and the list is rebuilt with, for each
  box, `high = lane > lateral of the box's centre` (the link under the centre is `0xa1a860` called with the point, 0, 1: boxes of the link holding the point, quad test `0xa1be20`).
- The grid: ten rows of 10 m along the route from the planner position (`0xa46740` per row), fifteen columns at the lateral coordinates `1/30 + k/15` (summed in `f32`), each cell the
  first record (list order) whose box the segment from the previous row's point to this row's point meets with a parameter in `[0, 1]`. The flag byte `+0x708` is "every cell holds a
  box"; with it set the free-lane routine answers all fifteen lanes.
- `0x520a30`, called by `0x5214d0` for each of the seven samples right after the offset of the sample is set: the cell under `(distance ahead, lateral)`; when it holds a box, the side
  is the list entry's flag (1 when the list has no entry for it), `0x528d10` scans the rows the box occupies for the free column right beside it (high side: scanning down from the highest column,
  the last free column met before the box, the highest over the rows, 0 when no row has one; low side: the mirror image, 1 when none), and the sample takes that lateral coordinate.
- `0x521c50`, at the end of the look-ahead: nothing for a human car, a lane narrower than 10 m at the car, or no player selected. `0x520b50` selects the players (blackboard entries `+0x70`
  = distance covered, `+0x54` = the desired offset published) other than the car whose progress is ahead of the car's by 0 to less than 25 m, three at most, nearest first; bands of
  2.5 m around their desired offsets are removed from the line, starting from the look-ahead, taking edges of bands as candidates (sorted by distance to the car's own desired offset,
  nearest first) within 0.9 of the lane on each side of the racing line. The exe indexes the players array by the position in the selection list (`players[j]`, `players[k]`), which is
  reproduced; the curvature test at the head of the function (an angle over 60 m against 0.5) cannot fail.
- The constants of the static object `0xd726a0` (constructor `0x51f4e0`): 3 players, 25 m, 10 m, 2.5 m, 0.5, 0.9 (`0xd72810..0xd72824`).

**[inf]** (the exe's inputs the sandbox has to choose):

- The body list of the exe (`0x4bd680`, from the vehicle list and the manager's event queue) is the physics side's; the sandbox gives every other car (the player's included), the car itself
  excluded: nothing in `0x4bd680` or `0x520f20` removes the car's own body, which would block its own row 0. The event queue (ids of kind 4) is empty here. A body's local box is the compound
  child of `Car::spawn` (`chase::chassis`), its position the body origin of the physics world.
- The players array is the blackboard of the racers by index (0 the player, then the AI cars), refreshed at the end of each AI frame as the manager does (`0xabcb30` slot +8); the car's
  index is `owner+0x1c`.
- The grid keeps body identifiers, not pointers: the exe keeps pointers into the dead stack frame of `0x520f20`, read later in the same update (valid memory). A grid left full by an early exit
  (`0x528c80` clears only a grid that was not full) would be read later from a stack that other cars' passes have overwritten; the sandbox reads the identifiers kept.
- `RaceSetupOverlay/AI/Distance to keep the lane at the start of the race` (section 2) is 200 m in 17 of the 21 overlay files of `resident.ark`, 140 m in two, 100 m in two, and is 0 without
  overlay. `AiOptions::keep_lane_m` is 200 m with `RaceSetup/Game Mode/Type` 0.

## 4. Not done

- Which bodies the exe's list holds at the start of a race **[?]**. The list has the layout `0x7a7730` fills (a count word at `+0x400`, up to 256 pointers, from the vehicle manager `0xd82554`), nothing found
  says whether the cars waiting on the grid are in it, nor that the car's own body is excluded. With every car in it (the sandbox), the side-by-side start produces the effects of section 5.
- Drift, hold-formation and turn-around actions; the other states of the stuck monitor; the per-level `AI_<level>.params`. The powerplay action is section 5c.
- The speed multiplier curve of the skill acts in the sandbox as the engine's `veh+0x548` for every AI car (F23, section 6b, **[obs]** in the exe). The older scaling of the destination speed by the
  same curve stays by default, so the sandbox applies the curve twice **[inf]**; the exe has no such scaling of the target speed **[obs]** (section 6c) and `AiOptions::exe_target_speed` removes it, which changes the pace of every car.
- Seeds of the shared generator are the constructor defaults **[inf]**; the powerplay starter draws from the same object (`0xd11b64`, docs/46 section 5.12).

## 5. Measured: eight AI cars finish every circuit, but the keep-lane rule trades pace for order

**Watch one.** The replay below is a real run of the sandbox (downtown, subtrack a, two laps, skill 0.8, rubber banding on, the seven AI cars and the player's car driven by the same pilot, 100 s from the countdown, sampled every 0.2 s): the grey line is the racing line of the level's lane graph, the numbers are the racers, hover a name in the list to follow it. It is data from `ss/ss-sandbox/tests/ai_trace.rs`, not an animation.

<div data-widget="airace" data-src="../assets/data/ai-trace-downtown.json"></div>

Skill 0.8, default difficulty file, rubber banding on, the player's car driven by the same pilot, `cargo test --release -p ss-sandbox --test ai probe -- --ignored` (`AI_LEVEL`, `AI_SUB`;
`AI_KEEP` = `keep_lane_m`, 200 by default). Three configurations, each run once (the sandbox is deterministic): **before W2** (no obstacle code: the table of R4b), **obstacles** (W2 with
`AI_KEEP=0`: the look-ahead is never held on the own lane at the start) and **obstacles + keep lane** (W2 as committed, 200 m). First / last finisher in seconds, and the respawns of the stuck monitor
summed over the eight cars:

| Level (subtrack a) | Circuit | Before W2 | Obstacles | Obstacles + keep lane |
|---|---|---|---|---|
| graveyard | 4,244 m | 108.8 / 114.0 s, 0 | 110.0 / 126.8 s, 4 | 110.1 / 121.7 s, 3 |
| docks | 4,344 m | 114.3 / 119.6 s, 0 | 116.8 / 126.8 s, 0 | 116.9 / 133.1 s, 1 |
| powerplant | 4,038 m | 121.0 / 128.9 s, 44 | 119.9 / 131.3 s, 35 | 108.2 / 137.0 s, 50 |
| nem_downtown | 1,777 m | 51.6 / 53.9 s, 0 | 51.2 / 67.1 s, 1 | 51.4 / 60.8 s, 0 |
| nem_graveyard | 1,740 m | 50.5 / 52.8 s, 8 | 50.4 / 58.7 s, 8 | 50.2 / 57.6 s, 8 |
| nem_storm | 1,903 m | 53.0 / 55.6 s, 0 | 53.0 / 61.5 s, 0 | 53.2 / 61.3 s, 0 |
| nem_training | 1,459 m | 43.1 / 57.8 s, 3 | 45.0 / 68.6 s, 5 | 45.2 / 60.8 s, 3 |
| nem_warehouse | 1,693 m | 49.4 / 51.4 s, 0 | 50.3 / 58.6 s, 0 | 49.8 / 58.0 s, 0 |
| downtown | 5,038 m | 129.9 / 135.2 s, 0 | 130.1 / 179.3 s, 5 | 130.1 / 145.7 s, 4 |
| airport_test_03 | 4,322 m | 125.8 / 141.1 s, 15 | 125.3 / 147.9 s, 16 | 133.4 / 147.6 s, 17 |

All eight cars finish on every circuit in every configuration (end_sequence cannot be raced: 60 of 103 links have no ground).

Effect **[obs]**: with the keep-lane rule the first finisher stays within 3 s of its time before W2 on eight circuits (-0.3 to +2.6 s), is 7.6 s slower on airport_test_03 and 12.8 s faster on powerplant
(see below); the last finisher loses 3.0 to 13.5 s (graveyard 114.0 to 121.7 s, docks 119.6 to 133.1 s, downtown 135.2 to 145.7 s). Without it the last finisher loses 2.4 to 44.1 s (downtown 179.3 s).
The arrival orders change (graveyard A: 0,1,7,3,6,5,4,2 instead of 7,1,0,6,5,4,2,3; docks A: 1,5,7,6,4,3,2,0). The pack no longer drives in parallel lines; on graveyard and downtown cars that never
needed the stuck monitor now do (3 and 4 respawns). The powerplant first finisher is 12.8 s faster with the keep-lane rule, with 50 respawns instead of 44: **[inf]** a respawn puts a car 15 m further along
its route, which can skip the ground gaps of the optional branches, so this time says nothing about the pace.

Cause of the new respawns: **[obs]** switching off only the sample move of `0x520a30` (a test build; the obstacle offset, the list and the yield stay) gives, on graveyard A, 0 respawns and
109.4 / 114.8 s with the order 7,1,0,6,5,4,3,2 (before W2: 7,1,0,6,5,4,2,3). With it on, three cars of the grid (the trace shows them at lateral 0.14 with steering at the stop) hit the wall at the start (8 s) and are put back by the monitor. **[inf]** The mechanism: they
start with a car ahead in their column and the other column filling the rest of the lane (the boxes are grown by half the own diagonal, 2.5 m, so a car blocks 6.8 m across), so `0x5292e0` answers
no free lane and the list is not refreshed; the side is then high by default, `0x528d10` finds no free cell on the high side and answers lateral 0, the edge, which is where the samples go. Whether the cars waiting on the grid are in the exe's body list is open (section 4).

Earlier stand-in figures (144.8 s on graveyard, powerplant stalling at 2.3 to 2.8 km) were superseded in R4b: the real follower holds 85 to 100 mph (target speeds are floored at 60 mph by the
turn-speed code, limit 100 mph). Powerplant completes the lap; its respawns come from the ground gaps of its optional branches (sections 22 to 27 of subtrack b, 15, 16, 22 to 25 of a). The
arrival orders of graveyard A and docks A are pinned by `check_ai_race.py`.

### 5b. Standing powerplay systems close the airport's gaps and open new ones elsewhere (task B2)

The 15 to 60 links without ground per track (section 6) are, for a part of them, the road of powerplays: the animated models and the keyframed bodies of the powerplays stand in the original before the powerplay starts (docs/46 section 6.1). `Sim::new_with_rest` puts them in the physics world before the AI is built (`AI_REST=all` every definition, `AI_REST=<name part>` those that match, in `tests/ai.rs`; `AI_REST=1` keeps only the bodies that carry the racing line, docs/46 section 6.2; the lane check `close_groundless_branches` then sees them). Same runs as above (skill 0.8, rubber banding on, `AI_KEEP` 200, one lap, 8 cars, subtrack a), without / with the systems of every definition; first and last finisher in seconds, respawns summed over the eight cars; links of the lane without ground (`ground_under_the_lane`) in the same order:

| Level (subtrack a) | Links without ground | Without | With every definition (`all`) |
|---|---|---|---|
| airport_test_03 | 46 of 473 / 45 | 133.4 / 147.6 s, 17 | 125.8 / 141.3 s, 12 |
| docks | 36 of 328 / 14 | 116.9 / 133.1 s, 1 | 142.1 / 161.8 s, 32 |
| powerplant | 13 of 316 / 0 | 108.2 / 137.0 s, 50 | 120.6 / 148.2 s, 22 |
| graveyard | 15 of 341 / 0 | 110.1 / 121.7 s, 3 | 143.1 / 187.3 s, 58 |
| downtown | 18 of 318 / 14 | 130.1 / 145.7 s, 4 | 141.0 / 158.1 s, 15 |
| nem_training, nem_graveyard, nem_downtown, nem_storm, nem_warehouse | 0 to 1 / unchanged | unchanged | unchanged |

**[obs]** The airport improves (the cars no longer fall at the span: with the terminal's systems alone the figures are the same 125.8 / 141.3 s and 12 respawns) and the powerplant halves its respawns; docks, graveyard and downtown get worse, because the collision proxies that close routes and end lanes stand as well (`Exitblockage` and `EntryRamp` on graveyard, `Collision_route_close_collision2`, `RCA1_LaneEndColl_I` and `ground_collision_I` on docks, `PP08_Sky_Fswap3_A|Coll_1` on downtown meet the lane at car height: `blocked_links` test). The rule is therefore not applied by default except to the airport's terminal (docs/46 section 6.1). **[inf]** The proxies are inactive until a script switches them in the original; what separates them from the deck's own proxies (`Stage1Col_I`, `Stage2Col_I`) is not in the data. `end_sequence` stays at 60 of 103 links without ground (its gaps are not carried by animated systems) and cannot be raced. The figures without the systems are unchanged by the ray fix of docs/46 section 6.1 (the table of section 5 reproduced to the digit on airport, docks, graveyard and downtown).

**Carriers only (task Q27).** The blocking proxies are the reason why every definition cannot stand. Keeping only the standing bodies that carry the open racing line over a gap of the level (docs/46 section 6.2: 3 bodies on the airport, 3 on docks A, 3 on powerplant A, 2 on graveyard A, none on the other subtracks) gives, in the same build as these lines, the level alone / the carriers: airport 128.6 / 155.6 s with 19 respawns against 126.2 / 138.3 s with 8 (the terminal as shipped: 125.9 / 141.4 s, 10), powerplant A 108.2 / 133.9 s with 40 respawns against 103.9 / 119.2 s with 2, docks A and graveyard A unchanged (116.8 / 129.1 s, 1; 110.1 / 121.9 s, 3, against 109.9 / 122.0 s, 3), downtown A identical (no carrier). **[obs]** The 40 respawns of powerplant A are the cars falling at the three road-swap stretches. The rule is **[inf]** and stays opt-in (`SS_REST=1`).

### 5c. The AI fires powerplays: none to three per lap, victims ahead of the driver (task E2)

The starter of the exe (docs/46 sections 5.12 and 5.13) runs on the eight cars of the lap above when `ss-sandbox::pp_race` is built (`Sim::new` with `AiOptions::drive_player`, `PpRace::tick` after every `Sim::tick`): a driver fires a powerplay when it stands in the trigger volume, the reference car (racer 0, the human of the rubber banding) is predicted to cross a danger zone, the chance of its entry drawn from the shared generator succeeds, and its bar pays the level. Same runs as section 5 (skill 0.8, rubber banding on, `001Default`, one lap, 170 s cap, release); the seeds are the generator's initial `(state, multiplier)`: the default `(0x075bcd15, 0x01df5e0d)`, `(123456, 31337)`, `(777777, 29876541)`, `(314159, 1103515245)`, `(1000, 1103515245)` and `(1, 1103515245)`; the figures are those after F23 (section 6b: the AI cars' engine speed factor changed every trajectory, so the draws, the places of the cars at the draws and hence the fires moved; the figures before F23 are listed under the table); the chance table is the level's overlay file chosen by the powerplay names it holds (41 entries for downtown, 43 for the airport, the terminal's among them; two airport files fit equally and the first is taken **[?]**). Fires with the time of the request; "slowed" lists the racers whose speed fell below half of its value at the fire within 10 s.

| Level | Seed | Fires (racer, time) | Slowed | Respawns (8 cars), finishers |
|---|---|---|---|---|
| downtown A | default | `PG05_MultiBus_2_P` (7, 81.0 s), `PG07_Taxis_Long_P` (6, 111.6 s) | none, none | 6, 8 |
| downtown A | 123456 | `PG05_MultiBus_2_P` (7, 81.0 s), `PG07_Taxis_Long_P` (7, 110.8 s), `PG07_Taxis_Long_P` (6, 115.5 s) | none, racer 7, racer 7 | 7, 8 |
| downtown A | 777777 | `PG07_Taxis_Long_P` (6, 114.9 s) | racer 7 | 4, 8 |
| downtown A | 314159 | none (6 draws refused) | | 4, 8 |
| downtown A | 1000 | `PG07_Taxis_Long_P` (7, 109.8 s), `PG07_Taxis_Long_P` (7, 114.6 s) | racer 0, none | 4, 8 |
| airport A, deck `rca00` | default | `PG07_Cars_P` (6, 103.2 s) | none | 9, 8 |
| airport A, deck `rca00` | 123456 | `PG07_Cars_P` (5, 104.2 s) | racer 0 | 10, 8 |
| airport A, deck `rca00` | 777777 | `PG07_Cars_P` (6, 103.3 s) | none | 10, 8 |
| airport A, deck `rca00` | 1 | `RCA02_ControlTower_P` (6, 65.0 s) | none | 9, 8 |

Before F23 (same runs, no engine speed factor on the AI cars): downtown default one fire (`PG05_MultiBus_2_P`, 7, 80.9 s, none slowed), 123456 two, 777777 none, 314159 three (`PG07_Taxis_Long_P` by 7 at 112.8 s slowing racer 0, `PG07_Taxis_Long_P` by 3 at 122.7 s slowing racers 0, 1 and 3, `PP13_footbridge_R_P` by 1 at 135.4 s); airport default one (`PG07_Cars_P`, 7, 100.1 s, racer 0 slowed). A powerplay's victims are whatever stands in its volume when it starts, so a car shifted by a few metres misses or meets it: the pinned test (`pp_ai`) therefore asserts the fires of each seed and, for the seeds 1000 (downtown) and 1 (airport), that a start slows a racer below half its speed, not that it is the reference car on every seed.

**[obs]** Every car finishes; the fires are the cars behind the reference or level with it (the rear rule keeps the victims ahead of the driver), none to three per lap; the other candidates are refused by the gate for lack of the reference among their victims or by the 20 s history (`PP_LOG=1` lists the refusals); the airport terminal's powerplay is never a candidate of any driver in these laps **[inf]** (its two triggers lie 110 m behind the grid, section 6.1 of docs/46). airport A, seed 123456: the reference car falls from 39 to 14 m/s within 3 s of the start and to 5 m/s at 10 s; downtown A, seed 1000: from 38 to 21 m/s at the first Taxis start (6 s after it), while the firing racer's own start is far from its victims in the default run (the Taxis start at 111.6 s, racer 6, slows nobody). The bars after a lap peak at 100 for the cars that drift or draft much and at 1 to 38 for the reference car (`peak_bar` of the probe). **[obs]** The same runs without the starter (`PP_NOAI=1`, deck attached after the AI is built, as the layer does) give 4 respawns on downtown and 10 on the airport (section 5b's 12 used `Sim::new_with_rest`, which checks the lane against the deck); with the starter the count moves by -1 to +2 (4 to 6 and 9 to 10). The powerplay draws consume the generator the route planner uses (docs/46 section 5.12), so every route choice after the first draw differs. The offscreen render of the third downtown fire (seed 314159 before F23, `SS_PP_SEED=314159,1103515245`, `PP13_footbridge_R_P` at tick 8302) is `scratchpad/E2/r3/montage_footbridge_r.png` (section 5.12 of docs/46); the airport powerplay's 12 models are not in the layer's archives, so its render shows no drawn debris.

Not done, in addition to section 4: the exe's order of the starter against the planner inside a frame (the starter runs after the physics step here), the scripted entries' check (`0x52c6d0`), the reference player of a race with more than one human, the AI's own bar in a race with a human (the bar of racer 0 is filled like the others' but never spent).

### 5d. Z37: the second lap of the original on downtown A is not reproduced by any option of the port

**The question.** The film of W35 (docs/38) timed the first AI car at the idle player's lap line: downtown A (season event 2, 2 laps) 136.4 s then 288.8 s after the go, i.e. a second lap of 152.4 s; airport (3 laps) 121.8, 245.5 and 371.0 s, i.e. laps of 121.8, 123.7 and 125.5 s. The port's first car took 134.9 s and 264.9 s on downtown (lap 2 of 130.0 s). Which factor of the exe's AI-only race is missing in the port?

**Method.** `ss/ss-sandbox/tests/z37_second_lap.rs` (`Z_LEVEL`, `Z_LAPS`, `Z_WRECKS`, `Z_PP`, `Z_EXE`, `Z_RB`, `Z_FILE`; `--ignored --nocapture`): 7 AI cars, idle human (racer 0 stays on the grid, reference of the rubber banding), subtrack a, skill 0.8, release; `Z_WRECKS` is `Options::wrecks` (crash machine and respot of every AI car, 2 s pauses of G35), `Z_PP` ticks `PpRace` (the AI starters of section 5c), `Z_FILE=3` is `champ.params`. Figures in `specs/data/z37/port_lap_times.txt` (laps per racer). First car, cumulative time of the last lap in seconds (then lap 1, and the three fastest second laps):

| Downtown A, 2 laps | First car, end | Lap 1 | Fastest second laps |
|---|---|---|---|
| original (W35) | 288.8 | 136.4 | 152.4 (first car) |
| default (W35 configuration) | 264.9 | 134.9 | 128.9, 129.8, 130.0 |
| + wrecks | 269.1 | 132.6 | 129.1, 129.5, 129.9 |
| + wrecks + powerplays | 269.1 | 132.6 | identical, 0 fires |
| `exe_target_speed` | 259.9 | 132.0 | 122.5, 123.4, 124.5 |
| `exe_target_speed` + wrecks + powerplays | 265.0 | 130.3 | 125.9, 127.4, 128.5 |
| rubber banding off | 255.0 | 129.7 | 125.3, 125.3, 126.7 |
| `champ.params` | 263.8 | 134.5 | 127.8, 128.1, 129.3 |
| `champ.params` + wrecks | 260.1 | 132.5 | 127.6, 127.7, 130.4 |

| Airport, 3 laps | First car, end | Lap 1 | Remarks |
|---|---|---|---|
| original (W35) | 371.0 | 121.8 | laps 121.8, 123.7, 125.5 |
| default | 387.9 | 124.9 | 6 of 7 finish in 420 s, 41 respawns |
| + wrecks | 389.2 | 131.9 | 2 of 7 finish in 420 s |
| `exe_target_speed` + wrecks | 379.8 | 140.7 | 1 of 7 finishes; one run: 156 respots |

**[obs]** No option of the port reproduces a second lap of 152 s: the second laps of the port stay at 122 to 136 s with every combination, and are as long as or shorter than the first (the first lap carries the standing start). The factors considered:

- **Powerplays: none fire.** With an idle human `PpRace` fires nothing (0 fires, figures identical to the run without it): the AI starter needs the reference car predicted to cross a danger zone (section 5c), and a car on the grid crosses none. The self-firing starter (`0x433950`) runs only in Time Trial (docs/46 section 5.11). The game-event starters (`Powerplay to play on race start / lap complete`: `PGE_Start_P`, `PGE_Lap_L_P`, `PGE_Lap_R_P` in the powerplay archives of airport, downtown, graveyard and powerplant) are decoded since I43 (docs/46 section 5.6): they fire for a local human only (the lap ones 2.5 s before the line, not on the last lap), and their timelines are start-line particles, lights, sounds and gate animations, with nothing that touches a car (the lap timelines are empty), so they cannot explain the second lap of 152 s **[obs]**.
- **Wrecks (G35): +4.2 s on the end of downtown, not 24 s.** The 12 respots of the 6 finishers add about 2 s each to some cars; the second laps stay at 129 to 130 s. A seventh car stays out for 365 to 397 s on downtown with wrecks (its first lap 364.8 s; 369 to 397 s in the other wrecks runs): a wreck loop of the port, not measured against the original **[?]**. On the airport wrecks make it worse (2 of 7 cars finish three laps in 420 s, 156 respots in the run with `exe_target_speed`) while the original's laps are even: the G35 respot has an AI-only defect on that track, investigated in section 5e (A38).
- **Difficulty file: not the cause.** The race setups name `Champ` for `Championship` (`gamelogic/gamemodes`, `RaceSetup/AI/Difficulty parameters file`; `001Default` for the quick race) and the port's season races still use `001Default` (docs/45); the files differ in the opponents' start and end distances (-150 to 150 against -250 to 50 m for the first), the powerplay chance multipliers by place and two distances of the race script (150 and 550 m against 100 and 500 m). Run with `champ.params`: 263.8 s, second laps 127.8 to 129.3 s: nothing changes.
- **Rubber banding and the exe's target speed shorten the port, they do not lengthen it.** Without rubber banding the first car ends at 255.0 s, with `exe_target_speed` at 259.9 s; the original is slower than the port in the second lap only, so a pace parameter shared by both laps cannot explain it.

**[inf]** The second lap of 152 s is not a pace of the cars the port models. Remaining readings: (a) the first pass of the first car leaves the idle player pushed and turned (docs/38: label DERAPAGE, the player pushed forward), so the second approach meets a different obstacle than the grid slot of lap 1 (the port keeps the human's car where it started; the keep-lane rule and the obstacle grid make a car slow behind a blocking body, sections 3b and 5); (b) a scripted event of the downtown route that exists only in the original's AI-only race (game events, a route closed by a started powerplay); (c) the film's reading itself, a pass at the line of a different car than the first (the pack spreads over 10 s on lap 1). No default is changed: no evidence supports any option. Reading (a) is testable in the port by pushing the human car at the first pass; not done.

### 5e. A38: the AI-only defect of the respot, and what it hid

**[obs]** Four defects of G35 explain the airport and downtown figures of section 5d (docs/51 section 6.19 has the evidence, `specs/data/a38/` the logs and tables, `check_a38_ai_respot.py` the exe claims): (1) the AI respot gate waited for the stand-in's view of the human, up to 50 s with an idle human on the grid (the exe's queries ask whether a moving human reaches the point in two seconds); (2) `Car::respawn` left the vehicle reset's crash triggers set, so a car that had flipped was respotted every 2.57 s (122 times in one graveyard run, 156 respots in the Z37 airport run); (3) the contact listener of the world belonged to the last AI car, so only the seventh car had the chassis callback and the human of a race with AI cars had none; (4) AI cars were put back at 70 mph, where the exe takes the node's word or 100 mph and the smaller of that and the curve of the lane's curvature (19 to 67 mph in the four 120 s races of `g35_wrecks.rs`). The seventh AI car of downtown (365 s for its first lap) is the one that had the callback.

**[obs]** Effect on the Z37 probe (7 AI cars, idle human, 420 s): fixes 1, 2 and 4 alone give the airport 4 finishers of 7 (2 before; 6 without wrecks) and 17 respots (16), downtown 6 of 7 and 6 respots (12), powerplant's last car at 241 s (270 s). Fix 3 gives every AI car the callback; the field is then slower than it was (airport 0 of 7 in 420 s, downtown 0 of 7, graveyard 1 of 7) because the cars wreck on the walls they used to scrape: 40 of the 43 crash classifications of the graveyard run are head-on corner hits at 41 to 86 mph. The follower asks for 111 to 126 mph in the bends where they happen. That is a defect of the AI or of the vehicle at 80 to 90 mph, not of the respot, and it is the next thing to measure: the second lap of 152 s of section 5d is not explained by any of this (on downtown the second laps of the six cars that finish are 128 to 137 s after fixes 1, 2 and 4, the raw lines of `specs/data/a38/respot_tables.txt`).

### 5f. A39: the AI cars wreck at the edges of their lane; a guard, one defect of the callback, and what is left

**The question.** After A38 every AI car has the chassis contact callback and the field of the Z37 probe is slow (airport 0 of 7 finish in 420 s, downtown 0, docks 4, graveyard 1, powerplant 5; 6, 7, 7, 7, 7 without the crash machine). **Why do AI cars leave their lane and wreck in the port, and what does the executable do differently?** Static reading (`analysis/analysis.sqlite`, `tools/q.py`), the probe `z37_second_lap.rs` (new lines: `S` carries the desired offset, look-ahead, skill, yaw rate and pedals; `T` carries the lateral coordinate, the follower's speed, the pedals and the contact flags; `Z_WALLS=1` rays from the lane edges and the racing point; `Z_DRIVE=1` lets the pilot drive the human's car), the example `ss/ss-driving/examples/corner_capacity.rs`. Tables and logs: `specs/data/a39/`; claims: `check_a39_ai_bends.py`.

**Guard [obs].** `Options::ai_wrecks` (default false; `Z_AIW=1` in the probe) keeps the crash machine and the rider machine on the human and off on the AI cars; every car keeps its contact callback and every fix of A38. The human's behaviour and the replay tests are unchanged (`replay`, `race`, `g35_wrecks`, `h36_collision`, `wreck`, `survival` pass). **The guard does not bring the finishers back to the no-wrecks figures, and cannot:** the A38 `[no wrecks]` rows ran without `Options::wrecks`, so no car had a callback; with the callback on the AI cars and no crash machine the field is still slow. A run of the guard in which only the human has the callback (a temporary switch, not committed) gives, to the lap, the `[no wrecks]` rows of A38 (airport 6 of 7, downtown 7, docks 7, graveyard 7, powerplant 7): **the whole loss comes from the AI cars' callback**, not from their crash machine.

| Finishers of 7 in 420 s (respots) | airport | downtown | docks | graveyard | powerplant |
|---|---|---|---|---|---|
| guard, commit `15d6f18` | 0 (0) | 0 (0) | 3 (0) | 2 (0) | 3 (0) |
| guard, commit `4901328` (after the material fix below) | 0 (0) | 3 (0) | 3 (0) | 3 (0) | 5 (0) |
| `ai_wrecks` on, `4901328` | 0 (41) | 4 (26) | 5 (29) | 2 (41) | 7 (16) |
| AI cars without the callback (A38 `[no wrecks]`) | 6 (0) | 7 (0) | 7 (0) | 7 (0) | 7 (0) |

**A defect found: the filter read the default material [obs].** The filter `0x8c67f0` calls `0x8c6550` for the material of the triangle it is judging; its wall rule (a contact whose direction is more than 0.03 off the car's up axis, for a car faster than 5 mph and not on the ground states 2, 4, 5) is skipped for the road materials 14 to 23. The listener of the port passed the default material (25), so every scenery contact of every car went through the wall plane test: in the downtown log, contacts with road-material walls (materials 17 and 21) were rejected. `ChassisListener` now looks the material up in `Level::materials` (the impacts of the continuous collision have no triangle key and keep the default). Effect: guard downtown 0 to 3 finishers, graveyard 2 to 3, powerplant 3 to 5, airport and docks unchanged; the Survival wreck of `wreck.rs` moves from 34 mph (state 23) to 81 mph (state 3) and the autopilot of the sandbox stops wrecking by itself in the Survival event of `modes_flow.rs` (three wrecks of the autopilot before, none now; the assertion counts the human's wreck only). The same change showed that the Survival respot teleported the car without telling the race, whose node search has a window of a few hundred metres (`Race::reseed` now).

**The loss is in what the vehicle does with the callback's events [obs].** The guard run was repeated with one part of the callback switched off at a time (`z37_callback_split.txt`; temporary environment switches in a working tree, not committed):

| Finishers of 7 in 420 s | airport | downtown | docks | graveyard | powerplant |
|---|---|---|---|---|---|
| callback complete (guard) | 0 | 3 | 3 | 3 | 5 |
| the vehicle ignores the events (`feed_contacts` skips `on_chassis_contact`), the listener still sets reject, friction and restitution | 4 | 7 | 7 | 7 | 7 |
| the listener does not reject | 0 | 7 | 7 | 7 | 7 |
| the listener does not set friction and restitution | 0 | 5 | 3 | 2 | 6 |
| no callback on the AI cars | 6 | 7 | 7 | 7 | 7 |

Either the vehicle's reaction to the events or the rejection of points restores four tracks of five; the airport needs the first. The trace of one car shows the reaction (`downtown_car0_wall_end.txt`, downtown car 0, t = 14.3 to 14.6 s): the car brushes the wall at lateral 0.12 for 0.15 s with three scenery events (kind 9) per tick and nothing happens; within one tick at t = 14.4 s the body's velocity is 40 degrees off its heading (skid 40.4 degrees, lateral speed 23.8 m/s, speed 38.7 to 37.1 m/s: the heading and the velocity turned against each other, little speed was lost), the steering component's alignment term `align` puts the wheels at the 30 degree lock with a steering input of 0.00, and the yaw branch of `crash_response` (`0x8d2720`, golden-verified) sets the yaw rate to the value of the wheel angle for the forward speed (`understeer * fwd / wheelbase * angle` = 5.66 rad/s, forward speed 28.4 m/s), decaying with the wheel angle over 0.15 s; the controller then saturates. **What turns the brush into a 40 degree skid in one tick was not found at A39 [?] (found at A40, section 5g: the continuous collision)**: the no-callback run brushes the same wall with a loss of 0.3 m/s and no skid. The places to compare with the executable are the inputs of the vehicle side (the contact record rebuilt in `Car::feed_contacts`, tagged **[inf]**: direction, velocities, which body is A) and the solver's treatment of the points the filter rejects.

**Where the AI cars wreck [obs].** 154 crash starts in the five `ai_wrecks` runs (`ai_crashes.txt`): the car's speed at the tick the rider machine changes has a median of 34 to 48 mph per track (not 80 to 90: A38 read the speed of the classification, the maximum is 87), 139 of 154 are at a lateral coordinate below 0.2 or above 0.8 and 64 outside 0 to 1, the brake is on in 2, the follower's speed is 150 in 108 (the 100 mph limit times the 1.5 of `IdealSpeedMultiplierVsSkill` at skill 0: the rubber banding holds the cars ahead of the idle human at skill 0), and the same places come back (graveyard (880, -520) 5 times, downtown (-40, -40) 6, powerplant (-1040, 320) 6). Example, downtown car 0 (`Z_EVERY=1 Z_CAR=0`): it sits at lateral 0.12 for four seconds on a straight, the follower's look-ahead equal to its own offset (-5.6 m, the edge of the band of skill 0: `width * m / 2` with `m = 0.75` at skill 0), until the event above at t = 14.4 s; the controller then holds the steering at 1.0 and the car crosses the lane (0.12 to 0.9 in 0.7 s). The same car in the no-callback run is at the same lateral coordinate at the same place and loses 0.3 m/s there.

**What does not separate the callback from no callback [obs].** The factors below are the same in the no-callback runs, which finish 6 to 7 of 7: they decide where a car meets a wall, not what the callback does to it. (a) `veh+0x1758`, `veh+8` and the selection tables: setting `+0x1758` on the AI cars (the manager sets it for AI records, section 6.19 of docs/51) changes no figure of the table; the pilot driving the human's car (`Z_DRIVE=1`) wrecks as often as an AI car of the same runs (airport 6 respots against 5.3 per AI car, graveyard 7 against 6.4, powerplant 2 against 3.1, docks and downtown 0 against 1.1 and 1.6). (b) Rubber banding: with `Z_RB=0` (skill 0.8 for all) airport has 47 respots and 41 of 47 crash starts are still at a lateral coordinate below 0.2 or above 0.8. (c) The racing line: it stays 1 m or more from every wall at all but 0 to 2 nodes of 302 to 457 (`lane_walls.txt`). (d) A uniform lowering of the turn speeds: x0.7 and x0.5 give airport 1 and 0 finishers, graveyard 3 and 3 (the floor of 60 mph of `0x51fca0` stays).

**Conditions that make a wall brush likely, and what remains open [obs / ?].** These explain where the brushes happen; the same brushes happen without the callback and cost nothing there. (1) The lane is wider than the corridor between the walls: at 71 to 135 of 302 to 457 nodes a wall stands within 1 m of a lane edge or inside the lane (`lane_walls.txt`); the follower keeps the offset the car has, clamped to a band of the racing line (`0x5227e0`, bit for bit), so a car that is displaced or that runs wide in a bend stays at the edge and scrapes. Holding the cars on the line (band x0) cuts the respots (graveyard 41 to 17, downtown 26 to 7, docks 29 to 15) but not the airport (33). (2) In a bend the follower asks more than the port's car holds: the turn speed at 30, 40 and 60 m of radius is 75, 100 and 100 mph (limit) for the 50 / 100 / 150 mph of `percarinfo.params`, while the port's `musclecar_12` at full lock holds about 60, 71 and 85 mph at those radii (interpolated between the measured points, 2.4 to 2.6 g; `corner_demand_capacity.txt`; `supercar_01` 3.1 to 3.4 g), and about 44 mph at 20 m where the floor of `0x51fca0` asks 60. The per-car tables ask 2.5 g at 20 m and 5 g at 40 m, which no rule of the AI chain explains **[inf]**; two things of the executable are not in the port: the vehicle's lateral grip at speed has never been compared with the executable's, and the Drift action `cDriftAction` (`0x51dde0` registrar, priority `0x51f2c0`, speed `0x51ed50`; the per-car `Drift` variables of `percarinfo.params` belong to it). Its switch `Drift Enabled` is the byte `0xd72640` (field `+0xe8` of the parameter object `0xd72558`), in the BSS (0), written only at `0x786c1d` from the byte `+0x49` of an entry of a scripted sequence (`0x786bd0`, stepped by `0x786d30`): whether a plain race sets it is **[?]**. (3) **[inf]** The AI of the original is also given the vehicle of each driver (`aidriversdatabase.params`, Musclecar, Supercar, Truck and Unique cars) and the per-car turn speeds of that vehicle; the port gives all seven AI cars the player's car.

**Decision.** No parameter is tuned to the original's figures. The guard stays until the reaction of the vehicle to a wall brush is compared with the executable. Next: (i) the inputs of `Car::feed_contacts` against the contact record of Havok at `0x8c7570` and the solver's use of the points that `0x8c67f0` rejects, to find what turns a brush at 38 m/s into a 40 degree skid in one tick (the `NOEV` and `NOREJ` runs above localise it to these two); (ii) the Drift action and the lateral grip (the conditions above), which a recorded or live run of the original would settle (not possible under the headless rule); (iii) the value of `0xd72640` in a plain race. **A40 (section 5g)** answers (i) and (iii): the jump of the brush is the continuous collision and the loss of the callback is the events of rejected points; a plain race leaves `0xd72640` at 0; the lateral grip of (ii) is untouched.

### 5g. A40: the wall brush that turns into a skid, and the events of rejected points

**The question.** A39 left two things open: what turns a brush of a wall at lateral 0.12 (three scenery points per tick, a loss of 0.3 m/s without the callback) into a velocity 40 degrees off the heading in one tick, and why the vehicle ignoring the events, or the listener not rejecting, restores four tracks of five. Method: the trace of the car and the world step by step (temporary prints in a working tree of HEAD `6475f97`, not committed; the extract is `specs/data/a40/brush_trace.txt`), the static order of the callback slots in the exe, and one switch at a time on the Z37 probe. Claims: `check_a40_brush_skid.py`.

**The jump is the continuous collision, not the solver and not the vehicle [obs].** Between two vehicle updates the velocity of downtown car 0 goes from (34.03, -2.77, -18.29) to (13.48, -2.36, -34.11): 25.9 m/s, the direction turns by 40.2 degrees, the speed falls from 38.6 to 36.7 m/s. The contact solver changed no body by more than 8 m/s in that step (the ticks of the brush before it change the car by 0.16 to 0.26 m/s), and the velocity left by the line of the continuous collision of the step (TOI, `ccd.rs`) is the velocity the vehicle reads. The impact: closing speed 15.84 m/s along (0.793, -0.022, 0.609), applied with the restitution 0.63 of the two bodies' materials (car 1.0, scenery 0.4; the impulse is `(1 + e)` times the closing speed). The vehicle then sees a car whose velocity is 40 degrees off its heading, and its steering align term, the crash response and the controller follow, as the A39 trace shows.

**The normal is the ghost of an internal vertex [obs].** The triangle of the impact shares the vertex (-1143.14, 9.17, 154.61) with the wall triangles that carry the three contact points of the step (face normal (0.479, 0.000, 0.878), distances -0.0009 to 0.008 m: the car is flush with the wall). Its own face normal is (0.056, -0.970, 0.235), 78 degrees from the impact normal; the normal is 24 degrees from the wall's. The swept box of the car, with its side within the early-out distance of the wall plane, reaches the vertex of the next triangle and the GJK normal of the pair is the direction from the box to that vertex, a normal that none of the faces around the vertex has. The same cast in the run where the vehicle ignores the events (the car's yaw rate there is 0.02 to 0.18 rad/s where the events' angular velocity clamp holds 0.00) finds the wall triangle first, at t = 0.053 with its face normal (0.480, 0.010, 0.877), and no cast of that step reports the ghost normal: the run passes the place without losing more than 0.4 m/s.

**Why only with the callback [obs].** The skin of a car in the normal state has friction 0 and restitution 0 against scenery (docs/19 section 7: the unregistered `cfg+0x1158..0x116c` words stay 0), so a car that touches a wall slides along it, flush; without the callback the bodies' own materials mix to friction 0.72 and restitution 0.63 and push the car off the wall. The accepted impacts whose normal is outside the cone of the faces around a shared vertex or edge, counted in every run of the probe: 15 to 31 per track with the callback (downtown 26, docks 15, graveyard 18, powerplant 22, airport 31) and 2 to 21 without (5, 5, 2, 16, 21; `specs/data/a40/ghost_toi.txt`).

**Fix 1: weld rejection of the impact [obs on the switch, inf on the rule].** `enableToiWeldRejection` is on in the exe's world cinfo (docs/review/05 section 4.1) and the crate had no such rule. `WorldConfig::toi_weld_rejection` (default on) drops a cast whose witness point on a mesh triangle is a vertex or an edge that another triangle shares unless its normal lies in the cone of the face normals around that feature (docs/25 section 10). The three tolerances (the witness is on a feature within 1 mm, two faces are one within 2.6 degrees, a normal is inside the cone within 0.05) are float noise, not fitted. Test `ss-physics/tests/toi_weld.rs`: a box sliding flush along a wall of two coplanar triangles gets the impact at the shared edge without the rule and none with it; a wall that ends keeps its impact.

**Fix 2: a rejected point has no event [obs on the order of the slots, inf on the consequence].** The manager calls the filter, then the response only for a point that was kept, and the event only when the point is confirmed; the reaction comes when it is removed (docs/19 section 7b). The listener of the port queued the event of every new point, rejected or not, and the reaction lowers the counters only for the points that leave the manifold: the contact counter `veh+0x1c` of the AI cars rose at every rejected point and never came down (graveyard: 24 to 549 at the end of the run, `counters.txt`; 0 after the change). The rejected contacts are the underside of the skin on non-road ground (428 of 429 in 120 s, `reject_kinds.txt`). The two A39 splits are one cause: the vehicle ignoring the events, and the listener not rejecting, both remove the counter's growth.

**Before and after [obs]** (Z37 probe, 7 AI cars, idle human, 420 s, `Z_LAPS=2 Z_WRECKS=1`; finishers of 7, the pilot respawns of the 7 cars in brackets; each row is one run, the field is chaotic: single rows differ by one or two cars between near configurations, the rows of the two ends do not):

| Guard (`ai_wrecks` off) | airport | downtown | docks | graveyard | powerplant |
|---|---|---|---|---|---|
| before (`6475f97`) | 1 (25) | 3 (16) | 3 (6) | 3 (49) | 5 (98) |
| + weld rejection | 1 (26) | 7 (4) | 5 (5) | 3 (33) | 2 (67) |
| + no event for a rejected point | 6 (36) | 7 (2) | 7 (1) | 7 (14) | 7 (90) |
| both (this commit) | 7 (11) | 7 (2) | 7 (0) | 7 (3) | 7 (46) |
| callback on the human only, before | 7 (34) | 7 (6) | 7 (4) | 7 (3) | 7 (76) |

| Finishers of 7 (respots), `ai_wrecks` on | airport | downtown | docks | graveyard | powerplant |
|---|---|---|---|---|---|
| before | 1 (35) | 4 (26) | 5 (29) | 2 (41) | 7 (16) |
| both | 7 (27) | 7 (15) | 7 (1) | 7 (3) | 7 (10) |

The one-tick skid onsets (the angle between velocity and heading of a car above 10 m/s jumping by more than 20 degrees to more than 25) fall from 105, 50, 65, 66, 75 (downtown, docks, graveyard, powerplant, airport) to 35, 2, 3, 21, 64. The AI cars with the callback now finish as many as the AI cars without it on the five tracks.

**Tests that moved, knowingly.** `g35_wrecks::the_crash_machine_changes_nothing_until_a_car_is_wrecked` compares the human's pose with the crash machine off and on for 1800 ticks; with 7 AI cars the two runs differ in the AI cars from the first ticks (their callback is on in one run) and the human's pose then differs from tick 1563 on downtown with no contact of its own (the nearest AI car is 38 m away); the test now drives the human alone (identical up to 2452 on downtown, 2700 docks, 2238 graveyard). `pp_ai::ai_drivers_fire_powerplays_in_a_race_of_ai_cars_alone` pins the airport run seeded (1, 1103515245): it fires `RCA02_ControlTower_P` (racer 6, 65.0 s) instead of `PG05_MultiBus_1_P` (racer 6, 61.0 s) because the AI trajectories moved before the draw; the other three runs are unchanged (the airport and downtown default runs, downtown seed 1000). `check_ai_race.py` pins the AI-only lap figures of docks A: 116.8 / 129.1 s become 116.7 / 128.9 s, order 1,2,6,5,4,0,3,7 instead of 1,2,6,5,7,4,3,0 (1 respawn); the other levels are unchanged.

**What is left.**
- Airport: 7 of 7 but 11 pilot respawns, 64 skid onsets and 39 impacts above 10 m/s of closing speed (5 above 20) in 153; the same track with the callback on the human only gives 20 respawns and 66 onsets with the weld rejection (34 and 91 before the change): the lane and the pilot, not the callback.
- Powerplant: 44 to 98 pilot respawns in every configuration, with or without the callback. **Answered at B40 (section 5i): the missing road of the three road-swap stretches.**
- The impact of the continuous collision does not go through the listener (reject, friction, restitution) and the sweep ignores the per-triangle filter info (docs/25 section 12, item 7). The switches that apply them (`splits.txt`, last three rows) do not move the field more than its chaos does, so they are not applied.
- The AI cars run the player's vehicle. The vehicle database gives each car an `AIPhysicsFile` (`AIMusclecar_01`, `AITruck_04`, ...) and the files differ from the human's in 103 to 125 of 352 keys, among them the crash criterion (`Speed Change On Collision For Crash - Forward - Environment` 40 against 30 mph), `UndersteerOnCarCollisions` 0.2 against 1.0 and the engine curve (`ai_physics.txt`); the data is in the resident archive, but which driver races which car in an event is the season's data, not read here. Not done at A40; **done at B40 (section 5h).**
- The Drift action: its switch is `0xd72640`, written only at `0x786c1d` inside the stepper `0x786bd0` of a test-run harness (the class is named `cTestResults`, `0x786490`, and the stepper pushes the car list `Musclecar_01 ... Musclecar_07`, `0x786ba7`), which `0x786ea0` runs only when the setting `SSAI/Evolution/Enabled` (the byte `0xd7e3a8`, registered at `0xb7a960`, set by `0x786300`) is on; no params file of the resident archive names that setting. **[obs]** A plain race leaves `0xd72640` at 0 and the priority `0x51f2c0` returns its constant (`0x51f2cf`) at once; **[inf]** the Drift action is not part of a plain race, and is not transcribed.
- The skin is one box (docs/36 section 11); the exe's skin shapes are hulls (`Vs_Environment`, `Vs_Vehicle`, `Vs_Object`, `Core` of `resident/455c60cb.w57`, half extents about 1.18 x 0.63 x 2.54 m), the port's box is 1.70 x 1.86 x 4.74 m for `musclecar_12`: the wall rule's plane (0.36 m above the car origin) sees its floor contacts at the box bottom (0.25 m), which the hull's would not necessarily be.

### 5h. B40: which vehicle each AI car drives, and the default of `ai_wrecks`

**The question.** The port ran the player's car on all seven AI slots, while the vehicle database gives every vehicle an `AIPhysicsFile` that differs from the human's in 103 to 125 of 352 keys (section 5g, `specs/data/a40/ai_physics.txt`; the crash threshold `Speed Change On Collision For Crash - Forward - Environment` is 40 in `musclecar_01` and 30 in `aimusclecar_01`, `UndersteerOnCarCollisions` 0.2 and 1.0). Which vehicle does the executable put on a slot?

**The assignment [obs]** (`AssignAIVehicles`, `0x517e90`; claims in `check_b40_ai_vehicles.py`). The function compares the setup's file name (`[setup + 0x988]`) with `ChampRace.params` and `FinalChampRace.params`. For those two it calls `0x517790`, which takes the rivals of `aidriversdatabase.params` (`ChampionshipDrivers`, picker `0x5170a0`); for every other race (quick race, Elimination) it calls `0x517280` on the `GenericDrivers`. Both pick up to eight drivers by **the `PlayerSkillLevel` of the driver's vehicle** (`0x516d90` reads `+0x19c` of the vehicle record, where `0x7faca0` stores that attribute of `vehicledatabase.xml`); `DriverSkill` of the driver is read by neither. With `target` the larger of the player's vehicle level and the episode's `Min Vehicle Skill` (`[setup + 0x9ac]`, the second table of `seasondcbinfo.params`, 0.2 for episodes 1 to 3, 0.4, 0.6 and 0.8 for the next triples):

- rivals: `-0.19 < level - target < 0.01`;
- generic drivers: `|level - target| < 0.15`; those whose level lies in `[ideal - 0.15, ideal]`, `ideal = 0.25 * dcb + 0.01 + target` (`VehicleSelection/Multiply factor ... = 0.25` and `Additive factor ... = 0.01`, registered by `0xb662d0`), are drawn first;
- the draw is eight rounds of `index(n)` of the engine's generator (multiplier `0x1df5e0d`, `ss_ai::planner::Rng`) over what is left, the pick removed; the databases are read in the order of the driver numbers. Seeds: the rivals start from `0x075bcd15`; the generic picker from `0x29a` when a setup byte is set, else from the clock (`GetTickCount`, `0xb9b168`) or the session's: **the original's generic draw is not reproducible**, the port takes the fixed `0x29a` **[inf]**.
- the drivers fill the AI slots in order; a slot left without a driver keeps its default name and vehicle.

**Open [?]:** `dcb` is the profile's race DCB in the port **[inf]**: the exe takes `7d7b50(game mode name)` (a getter that selects one of four DCB slots of the object `0xd64e20` by the mode's name) when the setup's first field is 2 and a constant (0, 0.25 or 0.5) by the difficulty index otherwise; which branch a season race takes was not traced. The index-to-constant table is at `0x518bb4`.

**Port.** `ss_ai::drivers::pick` (3 unit tests), `ss_sandbox::ai_vehicles` (`roster`, `ai_spec`: the car spec from the vehicle's `AIPhysicsFile` and its `.rdata`), `AiOptions::cars` (the vehicle ids of the slots; each car also takes the turn speeds of its `percarinfo` row, `Pilot::turn`), `mode::options` fills it for the races and Eliminations of the season (`Kind::Race`, `Kind::Elimination`). The 39 vehicles of the database all have an AI physics file in the resident archive. Rosters of `Musclecar_12` with the floors 0.2 to 0.8 are in `specs/data/b40/rosters.txt` (floor 0.2: `Musclecar_03 Musclecar_01 Truck_03 ...`; floor 0.8: `Supercar_01 Supercar_08 Musclecar_06 ...`; rivals `Unique_17 ...` down to `Unique_05 ...`). Test: `tests/b40_ai_vehicles.rs`. The offscreen renderer draws no AI car (only the human's car and the trucks), so the models of the AI cars are not rendered or checked here. `Options::default()` and `AiOptions::default()` leave `cars` empty (the clone of the player's car), which keeps every earlier pin.

**Pace [obs].** Z37 probe (7 AI cars, idle human, `Z_WRECKS=1`, `ai_wrecks` off, 600 s on the airport for 3 laps and 420 s elsewhere for 2), mean of three runs (seeds 0, 1000 and 777777 for the planners' generator and the pick; the generator moves the figures by a few seconds, the roster by tens). First AI car at the lap lines, in seconds; W35 is the original's first AI car at the idle player's line (docs/38):

| Track | W35 original | Player's car cloned | Roster (`cars`) |
|---|---|---|---|
| airport, 3 laps | 121.8 / 245.5 / 371.0 | 111.4 / 252.9 / 369.7 | 131.6 / 263.4 / 383.3 (6.3 of 7 finish in 600 s) |
| downtown A, 2 laps | 136.4 / 288.8 | 133.9 / 266.9 | 146.5 / 286.7 |
| docks, 2 laps | not measured | 117.1 / 229.7 | 133.0 / 257.7 |
| graveyard, 2 laps | not measured | 112.9 / 220.1 | 125.0 / 241.5 |
| powerplant A, 2 laps (carriers standing, 5i) | not measured | 110.7 / 219.7 | 118.8 / 233.9 |

**[obs]** The roster slows the first car's end by 4 to 12 percent on every track, and downtown lands on the original's end of the second lap (286.7 against 288.8 s; the clones were 7.6 percent short); the airport's third line (383.3 against 371.0 s) is 3 percent late where the clones were 0.3 percent short, its first lap (131.6 against 121.8 s) 8 percent late where the clones were 8.5 percent short. **[inf]** The vehicles are the first difference between the port and the film that moves the AI the right way on downtown; nothing in the data separates the airport's two figures, whose first-car lap lines the pack's spread (section 5d) already moves by ten seconds.

**`ai_wrecks` default [obs].** Same runs, `ai_wrecks` on against off, with the roster (finishers in the cap, first car at the lap lines, respots of the 7 cars per race, mean of three):

| Track | off | on | Original (W35) |
|---|---|---|---|
| airport, 3 laps | 383.3 s, 6.3 finish, 0 respots | 409.4 s, 7 finish, 44.7 respots | 371.0 s |
| downtown A | 286.7 s, 0 | 278.0 s, 13.3 respots | 288.8 s |
| docks | 257.7 s, 0 | 258.8 s, 40.3 respots | |
| graveyard | 241.5 s, 0 | 246.7 s, 27.3 respots | |
| powerplant A (carriers) | 233.9 s, 0 | 234.9 s, 10.3 respots | |

**Decision.** `Options::ai_wrecks` stays off, in `Options::default()` and in `mode::options`: on the two tracks that have a measured original it ends further from it (airport 26 s further, downtown 8.7 s further), and it adds 10 to 45 respots per race of seven cars (1.5 to 6 per car), 40 on docks where the guard off has none. The AI files' crash threshold (30 mph against the human's 40) and `UndersteerOnCarCollisions` (1.0 against 0.2) make the cars with the crash machine wreck more often than the original's AI is known to; the wall brushes of section 5g are fixed, so the remaining wrecks are corners taken at the follower's speed (section 5f, item (2)), not measured against the original. The 19 to 67 mph respot speeds of A38 were not re-measured: the count alone excludes the setting. Time Trial has no AI car (`count: 0`), so the setting does not touch it; Elimination takes the same decision as the plain race.

### 5i. B40: the powerplant's respawns are the missing road, not the stuck monitor

**The question.** Powerplant showed 44 to 98 pilot respawns in every configuration. Is it the pilot's stuck handling or the track?

**[obs]** A print at the respawn (temporary, in a copy of HEAD) over a 2-lap run gives 46 respawns of which 38 are the `fell` rule (the car is more than `FALL_M = 25` m under the lane, a stand-in of the port), all around `(-1050 .. -1030, -44, 360 .. 440)` on links 232, 233, 248 and 249: the road-swap stretches of docs/46 section 6.2; the other 8 are the not-moved test (4 on link 230 near `(-850, 2, -130)`, 2 on link 17, the rest after a fall), which the carriers leave (1.7 to 8 respawns remain, section below) and which was not examined **[?]**. `RESPAWN_AHEAD = 15` m puts the car back over the same gap, so it falls two or three times per pass (the log shows car 0 at ticks 3744, 3880 and 4054 on links 232 and 233). With `ai_wrecks` on the figures are the same (43 respawns, of which 42 falls, and 10 respots): the rider machine does not catch them because the exe's fall test of the respot (`0x439d80`) is `y < -200` (`ss_modes::wreck::FALL_Y`), not 25 m under the lane.

**The exe's monitor [obs]** (`0x52d3e0`, `check_b40_ai_vehicles.py`) has five states and three tests: not moved 2 m (squared distance under 4.0, `0xd17f24`) for 2.0 s (`0xbc4434`), a zero-weight section (`0x52d280`), a wrong way (`0x52d350`, `|car+0x1628 - car+0x1624|` against a parameter object). It does not run while the context's state word (`[context + 4]->+0xc->+0x1c`) is 0 or 1, and it takes a sample as moved when the destination speed (`[context + 0x20] + 0x14`) is 0. The port's `Pilot` has the first test and a gate-free sample; the two other tests and the two gates read fields that are not modelled, and the stand-in `fell` rule has no counterpart in the exe. None of them is the cause here: nothing in the exe's monitor could produce 38 respawns of cars that are moving.

**Cause and change.** In the original the `Rdswp1` to `Rdswp3` models stand before the powerplay (docs/46 section 6.2) and the cars drive on them; the sandbox world has no such bodies unless `Sim::attach_rest` is called. With the carriers (`Z_REST=1` in the probe) the pilot respawns of the 7 cars of the roster fall from 44.0 to 1.7 (cloned cars: 50.0 to 8.0), the finishers stay 7 of 7 and the first car gains 13 s (247.1 to 233.9 s, `ai_wrecks` off; `specs/data/b40/pace_matrix.txt`). The native host (`ss-native::sandbox::default_rest`) now stands the carriers of the powerplant by default, as it stands the airport's terminal; `SS_REST` still overrides. The library's `Sim::new` stays without them (the probe and the pinned tests are unchanged). No stuck logic was added: the monitor stays the port's stand-in with the exe's first test.

## 6. Open problems found on the way

- Fixed: `World::step` did not return with a car at rest on downtown (step 238) and airport_test_03 (within 20 steps). Cause: in `ss-physics` `epa` (`gjk.rs`), a degenerate hull-cylinder pair left the horizon of the polytope open, so the face count multiplied at every iteration (4 faces at iteration 0, 10^3 at 23, 7 x 10^5 at 45; each pass is quadratic in it). Bisect between `6837e96` (good) and `9329c02`: first bad commit in {`ca7a4c7`, `311c328`, `0b82d34`} (the intermediate commits do not build for the probe), that is the R3 integration step changing the poses that reach the pair; the EPA code itself dates from the crate's first commit. `EPA_MAX_FACES` (1024) now ends the expansion with the best face so far; a healthy run holds a few hundred. Regression test `rest_ticks_return` (60 ticks at rest on airport_test_03 under a 300 s watchdog), `check_physics_crate.py`. The replay TSVs (`replay`, `race-replay`) differ from the pre-R3 baselines from tick 26 / 16 (last digit of a quaternion component), before the first cap hit at step 238: that drift is the R3 integration step, not this change, and the baselines predate it. `native_replay` is written by `ss-native` and was not regenerated.
- The ground diagnostic (`ground_under_the_lane` test): 15 to 60 links per track have no ground in the physics world; the standing powerplay systems close part of them (section 5b).

## 6b. F23: the engine speed factor of the AI cars

- **[obs]** `0x4bee50` stores `curve(skill)` at `veh+0x548` for a car that is not a local human's, and `veh+0x548` divides the wheel speed given to the engine's acceleration curve (docs/30 section 4, docs/38 A22). `ss-ai` carries `DifficultySetting::engine_speed_factor`; `ss-sandbox::ai::Ai::update` writes it into `car.sim.f.v548` of every AI car before the car's step, from the pilot's current skill (0.6 to 1.0 in the default file). The player's car, driven by the pilot or by the user, keeps 1.0. Nothing changes without `--ai`.
- **[obs]** Golden rows: `tools/vehicle/golden_aifactor.py` replays `0x579220` (400 rows: 2 to 16 samples, scale, arguments below, inside and above the range) and the tail of `0x4bee50` from `0x4bef56` to the store (600 rows: skill from -inf to inf, human flag, `+0x169e`, component replacement) in `tools/vehicle/emu.py`; `ss/ss-ai/tests/speed_factor.rs` compares every output bit for bit.
- **[obs]** Replays of the default path: `race-replay.tsv` (700 ticks, 19 columns) and a 720-tick `--replay` of the truck on airport_test_03 are byte-identical before and after.
- **[obs]** AI-only races (`probe`, skill 0.8, `001Default`, rubber banding on, one lap, 8 cars, release), first / last finisher and mean lap of the finishers, in seconds; "factor" is this change, "factor without target scaling" is the change with the destination-speed scaling removed:

| Level (subtrack a) | Before | Factor | Factor without target scaling |
|---|---|---|---|
| graveyard | 110.1 / 121.7, mean 116.3, 3 respawns | 110.1 / 121.9, mean 116.3, 3 | 100.0 / 130.1, mean 110.4, 8 |
| docks | 116.9 / 133.1, mean 125.9, 1 | 116.8 / 129.1, mean 124.5, 1 | 97.8 / 110.5, mean 104.1, 0 |
| nem_downtown | 51.4 / 60.8, mean 56.0, 0 | 51.4 / 59.9, mean 55.6, 0 | 47.7 / 66.0, mean 52.7, 1 |
| nem_training | 45.2 / 60.8, mean 50.8, 3 | 46.2 / 61.0, mean 51.1, 2 | 44.0 / 62.3, mean 53.3, 6 |

- **[obs]** With the target scaling kept, the factor moves the first finisher by at most 1.0 s and the mean lap by at most 1.4 s, and reorders the pack (the finishing order differs on all four circuits). Without it every car is faster on the open tracks (docks mean 104.1 s against 125.9 s) and the stuck monitor fires more (graveyard 8 respawns, nem_training 6): the target scaling is what holds the sandbox's pace today. The factor alone therefore does not show the harder low-speed acceleration at 0.6 as a pace change; a pace comparison needs the exe's own target speed, which section 6c decodes. No AI-only timing of the original exists to arbitrate.
- **[?]** The component replacement of `0x4bf008` (slot `0xd02928`, flag `+4`) has no source in the sandbox; the network condition behind `0xab8b50` is not modelled (every sandbox AI car is a non-human).
- Check `specs/checks/check_f23_ai_speed_factor.py`.

## 6c. S28: the destination speed of the exe is the follower's, and the sandbox scaled it a second time

**The question.** The sandbox set the destination speed of an AI car to the follower's speed times the speed-multiplier curve of the skill (`0x579220`), while the engine speed factor of section 6b already applies that curve to the car. What does the exe compute as the speed it aims at, and what turns it into pedals?

**[obs] From the follower to the pedals, nothing scales the speed.**

```mermaid
flowchart LR
    CUR["current action<br/>(arbitration 0xabdd50)"] --> F["FollowClose update 0x522510"]
    F --> S["slot 12 0x5204c0<br/>entry 4 speed x IdealSpeedMultiplierVsSkill(skill)"]
    S --> R["target record +0x14"]
    R --> P["pedals 0x524710<br/>min(+0x14, limit +0x160c) against speed +0x15f8"]
    P --> O["throttle +0x18, brake +0x10"]
    B["difficulty block +0x104<br/>speed-multiplier curve"] --> V["veh+0x548, engine only"]
```

- **[obs]** `0x524ac0` (the default control path, docs/30 section 5) reads the target record with `0x519b50` and passes it to `0x524710`; `0x524710` takes `record+0x14`, keeps the smaller of it and the limit `car+0x160c`, subtracts the signed speed `car+0x15f8` and maps the error to throttle and brake with the three `PIController` offsets. The instruction scan of `0x5243e0`, `0x524870` and `0x524ac0` finds no read of `record+0x14`, of `car+0x15f8` or of `car+0x160c`: `0x524710` is the only consumer.
- **[obs]** `record+0x14` is written by `0x522510` at `0x52265c`, from virtual slot 12 of the action (and with 0 at `0x522573` while the navigator position is not valid); `0x51fe30` (slot 11) fills the follower's own record at `this+0x14` (half the box width), not the target record. For `cFollowCloseRacingLine` slot 12 is `0x5204c0`: the speed of entry `0xd72808` (4) of the predicted path times `IdealSpeedMultiplierVsSkill(skill)` (the curve at `0xd7278c`; 1.5 at skill 0, 1.0 from 0.75 up in the constructor defaults). Entry speeds are the turn speeds of the path geometry (`0x51fca0`, per-car radius speeds, floor 60 mph, limit 100 mph) and the braking pass (docs/30 section 5b).
- **[obs]** The speed-multiplier curve of the difficulty block (`block+0x104`) is evaluated at two places only, `0x4be250` and `0x4bee50`, and both store the result at `veh+0x548` (section 6b): `0x4bee50` in its loop (`0x4bf021`), then `0x4be250`, called at `0x4bf13b`, which stores it again unless the game mode word (`0x791be0`, `RaceSetup/Game Mode/Type`) is 3. In mode 3 a car that is not a human's gets the tweak `MGF/nemdrones/speedmultiplier` (`0xd11b54`), and with `MGF/nemdrones/Enable drone match speed with nearest truck` (`0xd11b5c`) set the store is a speed derived from the other cars over `0x8bc130` of the vehicle **[?]**. Both tweaks belong to the Nemesis drones, act on the engine factor and not on the target, and are inert in a plain race. The other callers of `0x579220` pass static curves of other objects (`0xd7255c`, `0xd725d0`, `0xd72718`, `0xd7278c` in the SSAI follower code, other addresses elsewhere). The exe therefore applies the skill to the speed of a car through the ideal-speed curve (target) and through the engine factor (engine), never through a third scaling of the target. The sandbox's `target * speed_multiplier(skill)` of earlier passes had no counterpart **[obs]**; it applied the engine curve twice (once on the engine, once on the target) and was a stand-in **[inf]**.
- **[obs]** Which action is current: the driving context's update (`0x528720`) calls `0xa469d0`, which tail-jumps to `0xabda70`/`0xabdde0` of the action manager at `context+8`. `0xabdd50` asks every action for its priority (vtable slot 6) and keeps the first one strictly above every earlier one (the start value is -1). The priorities: FollowClose `0x52be00` = 0.1; HoldFormation `0x52a3b0` = 1.0 when the debug global `0xd728a0` or the record byte `+0x1684` is set, else 0; Drift `0x51f2c0` = 0 when the global `0xd72640` is clear or the record byte `+0x16a2` is set, else it depends on the drift-line code (0.9 when it applies); TurnAround `0x52a6e0` = 0.5 when the heading is against the lane direction at the car (negative dot), else 0; Respawn `0x52b090` = 1.0 once the stuck monitor's timer passes its threshold for the monitor state (2.0 s, 7.5 s or a parameter-object value), else 0. `0xd72640` is written by one instruction (`0x786c1d`, byte `+0x49` of a per-event record) **[?]** its value in a plain race. With it clear, FollowClose (0.1) is current unless the car is turned around, held in formation or being respawned, and its speed is the one of `0x5204c0`; the Drift, HoldFormation and TurnAround updates have their own speeds (`0x51ed50`, `0x52a430`) and are not transcribed.

- **[obs]** Other speed terms looked at for the target, none on this path. The limit `car+0x160c` is written by three instructions in the record fillers (`0x4bdc11` from the vehicle report `+0xf54`, `0x4be36b` from the entry's `+0xc`, `0x4bee16` as a fallback when it is 0) and by two counter updates of an unrelated object (`0x824d4f`, `0x824fb9`); the report's `+0xf54` is set by the report builder `0x8c29d0` (the other stores at `0x464d8b` and `0x58cb2a` zero a field and index a ring of another object). No lane data enters it: there is no per-section limit. `MultplayerCatchup` feeds the drag and the car-to-car contact friction only (docs/38 B3). The `DrivingAI/TrackNavigator/Min speed` and `Max speed` globals (`0xd58874`, `0xd5887c`) have one reader, the base-class slot 13 `0xa46f50` (a speed from the turn angle), which the 240 updates of the follower golden never reach; `AI/LDC/Sampling/Target Speed Increment` (`0xd588dc`) has no reader. The rubber banding of docs/30 section 4 acts through the skill, hence through the ideal-speed curve and the engine factor above.

**[obs] Port and golden rows.** `ss-ai/src/actions.rs` transcribes `0xabdd50` and the three priorities that do not need the navigator. `tools/ai/golden_target.py` replays in `tools/vehicle/emu.py`, on the exe bytes, (a) 120 `chain` rows: `0x5204c0` (skill, entry 4 speed) and then the whole of `0x524ac0` on the record it fills (human and override variants, error history, previous steering), and (b) 120 `select` rows: `0xabdd50` over 1 to 5 actions of the three classes, with their real priority functions, the debug global and the three record bytes. `ss/ss-ai/tests/target_speed.rs` compares every output bit for bit (`Follower::dest_speed` followed by `Driver::drive`; `actions::select`); both pass with 0 mismatches. `AiOptions::exe_target_speed` (off by default) feeds `Target::speed` to the control chain unscaled.

**[obs] Measured.** AI-only races as in section 6b (`probe`, skill 0.8, `001Default`, rubber banding on, one lap, 8 cars, release, subtrack a; `AI_EXE_TARGET=1` selects the option); first / last finisher, mean lap, respawns, arrival order (racer index, 0 = the car of slot 1):

| Level | Scaling kept (default) | `exe_target_speed` |
|---|---|---|
| graveyard | 110.1 / 121.9 s, mean 116.3, 3, 0,1,5,7,3,6,4,2 | 100.0 / 130.1 s, mean 110.4, 8, 3,0,5,1,6,4,2,7 |
| docks | 116.8 / 129.1 s, mean 124.5, 1, 1,2,6,5,7,4,3,0 | 97.8 / 110.5 s, mean 104.1, 0, 0,1,2,3,5,4,6,7 |
| nem_downtown | 51.4 / 59.9 s, mean 55.6, 0, 0,1,7,3,5,6,2,4 | 47.7 / 66.0 s, mean 52.7, 1, 0,1,3,7,5,2,6,4 |
| nem_training | 46.2 / 61.0 s, mean 51.1, 2, 1,6,3,4,7,5,2,0 | 44.0 / 62.3 s, mean 53.3, 6, 2,6,7,0,3,4,5,1 |
| downtown | 130.2 / 156.8 s, mean 140.1, 5, 0,7,6,3,2,4,5,1 | 114.9 / 144.8 s, mean 127.5, 6, 0,3,7,2,6,4,1,5 |
| airport_test_03 | 128.6 / 155.6 s, mean 140.2, 19, 1,2,6,4,0,7,5,3 | 114.2 / 140.5 s, mean 124.8, 20, 3,5,7,0,4,1,6,2 |

- **[obs]** Without the second scaling the mean lap falls by 5 % (graveyard), 16 % (docks), 5 % (nem_downtown), 9 % (downtown) and 11 % (airport) and rises by 4 % on nem_training; the arrival order changes on all six circuits; respawns change by +5, -1, +1, +4, +1 and +1. The first finisher on docks covers 4,344 m in 97.8 s (99.4 mph on average against a limit of 100 mph): on the open circuits the cars sit at the cap.
- **[inf]** The pace of the original AI cannot be arbitrated: no AI-only timing of the original exists, and the vehicle side at the cap (grip, the stuck monitor, the unmodelled Respawn and TurnAround actions) is not measured against the original at 100 mph. The decoding supports removing the scaling; the pace does not yet prove it, so the default stays on the earlier behaviour and every pinned figure (`check_ai_race.py`, `check_e2_powerplay_ai.py`, `check_f23_ai_speed_factor.py`, the `ai` and `pp_ai` tests) is unchanged. Switching the default would change all six lap figures above and re-pin those checks.
- **[?]** The value of `0xd72640` in a plain race, the Drift line, the HoldFormation, TurnAround and Respawn updates, and the limit of 100 mph for every AI car (docs/44 section 2).
- Check `specs/checks/check_s28_ai_target_speed.py`.

## 7. Mistakes (also in the R4b report)

1. Reading `0xa47f10`/`0xa1a860` as the racers' locator: the vtable scan shows the base class only; the racers use `0x52dd90`/`0xa1aab0`.
2. Assuming node 0 of a `.lip` has no extra (index 0 read as "none"): the fixup turns -1 into null, index 0 is a real extra; broke `desired` until fixed.
3. `0x448920` argument order (the parameter is measured from the second argument) and the direction of the `fcompi` against 15.0 in `0xa491b0`: found by the golden rows.
4. `git checkout <file>` on a shared file reverted my uncommitted edits to it (redone); `pkill -f` with a pattern that matched my own shell.
5. The reference mover of the first golden generator looped forever when the planner left its section: the reference now follows its own section.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Is the racers' locator `0xa47f10` / `0xa1a860`? | no: `0x52dd90` with the search `0xa1aab0`; `0xa1a860` is the link under another car's position | **[obs]** |
| What is `car+0x160c`? | `HighSpeedEffects/mHighSpeedMPH` = 100 mph | **[obs]** |
| Is the crowd term of the route weight live? | no: the other-cars table is never filled, so the term is the constant 1.6 | **[obs]** |
| Are the transcribed pieces exact? | lane, locator, planner (7,500 updates), follower (240 updates), obstacles and the control chain match the interpreter bit for bit | **[obs]** |
| Do eight cars finish a lap? | yes on every circuit in every configuration; `end_sequence` cannot be raced (60 of 103 links without ground) | **[obs]** |
| What does the keep-lane rule cost? | the first finisher stays within 3 s of its pre-W2 time on eight circuits; the last finisher loses 3.0 to 13.5 s | **[obs]** |
| Does the AI fire powerplays? | yes, none to three per lap, each by a car behind or level with the reference | **[obs]** |
| Does the sandbox use the exe's body list? | no: it supplies every other car; what the exe holds at the start is open | **[inf]** / **[?]** |

**What is not known yet.** Which bodies the exe's list holds at the start of a race, and so whether the side-by-side start would behave as it does here; the drift, hold-formation and turn-around actions; the stuck monitor's other states; the per-level `AI_<level>.params`; the consumer of the skill speed curve; the exe's order of the powerplay starter against the planner inside a frame; the reference player of a race with several humans.
