# 41 — A race for the sandbox: countdown, laps, respawn, rewind (task P6c)

Code in `ss/ss-sandbox/src/{race,rewind,sim,session,replay,input}.rs` and `Car::respawn` in `ss/ss-driving/src/car.rs`; tests `ss/ss-sandbox/tests/race.rs`, `ss/ss-driving/tests/drop_yaw.rs` and the unit tests of `race.rs`; check `specs/checks/check_race_state.py`. Marks: **[obs]** measured by a test or the check, **[inf]** chosen or deduced, **[?]** open. The race is logic only (no HUD drawing, no AI opponents); it is off in `Options::default()` (`race: false`, the free-drive slice of docs/39 keeps its replay pins) and on in the `ss-native` window (`race: true`).

## 1. Result in one paragraph

A downtown run now starts with a three second countdown (controls locked, the car stays under 2 mph), the go releases it, the start line is crossed 0 to 25 m ahead of the grid and starts lap 1, a full circuit through the half-lap gate counts a lap with its time, and three laps finish the race. Progress along the circuit, the last checkpoint and the place come from the AI track of `ss-level` (docs/34 section 5). Button **Y** (key **R**) replays the last three seconds through `ss_rewind` (restore, physics, record, as docs/26), button **Back** (key **T**) puts the car back on the last checkpoint through `Car::respawn` (`reset_mode`). The 28 degree yaw of a dropped Musclecar_12 is explained and is not a model bug (section 5). The per-tick TSV with presses is byte-identical across 30 / 60 / 144 / 240 Hz and uncapped.

```mermaid
flowchart TD
  B["Buttons (rising edge)"] --> G{"race locked or replaying?"}
  G -- "no, Back" --> R["Car::respawn at the last checkpoint"]
  G -- "no, Y" --> Q["rewind_frames(last, -3 s, Now, clamp 180)"] --> M["Manager::request_playback"]
  M --> U["Manager::update(1)"]
  R --> U
  C["Controls"] --> L{"locked, replaying or hand-back?"}
  L -- "yes" --> N["neutral controls"]
  L -- "no" --> D["driver controls"]
  U --> S["count frame; restore if replaying"]
  S --> P["world.step + Car::update"]
  N --> P
  D --> P
  P --> K{"replaying?"}
  K -- "no" --> REC["record frame (slot 0)"]
  K -- "yes" --> SKIP["no record; race frozen"]
  REC --> RACE["Race::update: countdown, line, progress, checkpoint"]
```

## 2. Race state (`race.rs`)

| Piece | Source | Rule | Mark |
|---|---|---|---|
| Lap line | `.checkpoints` (the only checkpoint of every file: `Location`, `Size`, `AILink`) | `Row0` is the travel direction (grid forward dot `Row0` above 0.98 on the 17 grids); the car crosses when its position goes from behind (`local x < 0`) to in front (`>= 0`) within `|y| <= Size.y`, `|z| <= Size.z` (half extents) | slot 1 of 17 grids lies 0 to 25 m behind the line: **[obs]** (test `every_shipped_track_loads...`); the half-extent reading **[inf]** |
| Circuit | `.logicinfo` `mCircuitLength`, `.linkorigins` | node distance = origin of its first outgoing link minus the line's (origin of the line's link + `mHitFraction` x link span), modulo the circuit | origin 0 is the line's link in downtown A: **[obs]**; the node nearest to the line is within 80 m of distance 0 on all 18 tracks: **[obs]** (worst 37 m); the span for the fraction (next link's origin minus this one's) **[inf]** |
| Progress, checkpoint | `.lip` nodes | nearest node (a 250 m window around the last progress, else all); within 60 m it becomes the checkpoint | **[inf]**, node resolution (30 to 40 m) |
| Direction of travel | successor node | unit vector to the end node of the first outgoing link | **[obs]** the three floats once read as a node `tangent` were the tail (y, z, w) of the node's orientation quaternion (docs/34 section 5); the real frame forward (`Node::forward`, the quaternion applied to (0, 0, 1)) agrees with the successor direction on 3,952 of 3,953 nodes and opposes it on none (`tests/race.rs`), kept as the fallback |
| Countdown | none in the data found | 180 ticks, controls neutral, digits 3 / 2 / 1, `go` flash 60 ticks | **[inf]** |
| Laps | none in the data found | 3, `Options::laps` | **[inf]** |
| Lap counting | | the first crossing from the grid starts lap 1; a crossing counts a lap only after the car has been within 10 % of the circuit's half way (`mid_lap`), so driving back and forth over the line gives nothing; the lap time is in ticks | **[inf]** |
| Place | | rank by laps done then progress; the only racer is the player (place 1 of 1) | **[inf]** |
| Time | | everything in 1/60 s ticks, seconds only in the HUD data | **[obs]** no display-rate dependence |

`Hud` (HUD data, no drawing): `countdown`, `go`, `lap` / `laps`, `lap_time`, `last_lap`, `best_lap`, `race_time`, `position` / `racers`, `finished`; `Hud::line()` is printed once a second with `--pad-debug`.

The unused `mFirstLapLength`, `mSecondLapLength`, `mLapLinkToCPLength` and `mStartingOffset` of `.logicinfo` stay unused **[?]**: `mStartingOffset` equals the origin of link 0 (1,007 m in downtown A) while the grid sits 10 m behind the line, so the first lap length of the file (4,063 m of a 5,038 m circuit) is not "grid to line"; what the original measures with it is open.

## 3. Rewind on the car (`rewind.rs`)

`CarRewind` registers one `VehicleRewind` subsystem under the `ss_rewind::Manager` and runs the substep in the order of docs/26: count, restore (if replaying), physics, record (if recording). The three phases are inlined instead of calling `Manager::substep` because they all borrow the world; the order is asserted by the check on the source and by the test below.

| Item | Value | Mark |
|---|---|---|
| Frame | `VehicleFrame` slot 0: rigid-body position and orientation (the body, not the model origin, so a restore returns the same bits), flag word 1 | **[inf]** that the original stores the body position |
| Request | `rewind_frames(last, -3.0, Reference::Now(last), 180)`: offset truncated to frames (`-3 x 62.499996 = -187`), `N = 187`, clamp 180 (event sequences; 360 is for takedowns) | **[obs]** formula and constants; the offset and mode of a player button are **[inf]** |
| Restore | position and orientation from the frame; on the first replayed frame the linear velocity is `(next - frame) x 60` and the angular velocity is cleared | **[obs]** docs/13 section 4 |
| After the restore | the physics step runs from the restored pose; the frame is not recorded while replaying; the history is kept | **[obs]** order, docs/13 section 5 |
| End | the replay stops on the last recorded frame, which is the state at the request | **[obs]** test |
| Hand-back | the controls stay neutral (stand-in for the AI driver) for 0.5 s, 2.0 s when the player's camera mode id is 5 (takedown); the sandbox's chase camera has id 0 | timers **[obs]**; AI driving in the interval **[inf]** |
| Race | frozen during the replay (clock, laps); the line detector forgets its previous side at the start and the end, so the teleport is never a crossing | **[inf]** |
| Camera, pose | the first replayed tick and a respawn are teleports of the interpolated pose and cut the chase camera; later replayed ticks push normally | **[inf]** |

Test `the_replay_restores_the_recorded_car_state_bit_for_bit`: 420 ticks of driving, the Y press, then on each of the 180 replayed ticks the car state read right after the restore (before the physics step) equals the recorded frame of the index the manager gave, bit for bit (compared through `Debug`, which prints the sign of zero), the indices are 180..359 in order, the last equals the state captured before the request, the race clock does not move, and the hand-back is armed at 0.5 s and runs out in 29 to 31 ticks.

## 4. Respawn

`Car::respawn(world, origin, rot)`: body transform at `origin + R * COM`, velocities cleared, `VehicleSim::place` (rays and wheel centres), `prev_motion` and impact bookkeeping cleared, `reset_mode()` (mode machine back to the normal state, timers cleared), phantom box refreshed. The sandbox calls it at the last checkpoint node, 0.5 m up (the authored slots of docs/36 are 0.46 to 0.54 m above the ground), facing the node's forward direction. **[obs]** right after the call the car is on the node (under 0.1 m); 4 s later it is stopped (0.4 mph), on four wheels, heading dot 1.000 with the direction of travel, 2.9 m down the road (the slope). The original's own respawn path (`0x8bd0a0`, `0x8c9270`) is not transcribed: only `reset_mode` is **[?]**.

## 5. The 28 degree yaw of a dropped Musclecar_12: not a model bug (P3f)

Trace of the drop from 0.9 m on a flat slab: no wheel touches the ground for 20 ticks; the angular velocity jumps at tick 17 (air time past `InAirStabilisation/006` = 0.1 s) to (0.0873, **3.1416**, 0) rad/s and the heading grows from 0 to 28.8 degrees before the wheels land (tick 21 to 31), then stays.

1. The drag of `0x8d3000` acts along the car's **forward axis** with the **total** speed (`aero::force`: curve of the speed, `-mass x a x col2`), so a car falling straight down is pushed back along z: -1.6e-5 m/s at tick 0, growing with the fall speed.
2. The in-air stabilisation (`0x8c2318`, `in_air::stabilise`) yaws towards the velocity: `atan2(n.col0, n.col2)` with `n` the unit velocity. For a vertical fall `n.col0 = 0` exactly and `n.col2` is only that z push, so the angle is `atan2(0, -tiny) = pi`; with the opposite sign it would be 0.
3. `pi x strength 1.0` rad/s about the up axis for the 0.3 s of the fall is the observed yaw.

Both pieces are bit-exact transcriptions replayed on the emulator (docs/review/06b), so the model reproduces what the code does; the original behaves the same on a vertical drop **[inf]**, which a game never produces on the road, where the velocity has a horizontal part. Test `drop_yaw.rs`: default 28.80 degrees, 0.002 degrees with `in_air.yaw_strength = 0`, 0.002 degrees with the drag curve zeroed; sideways drift under 5 cm in both (the wheel rays, contacts and inertia are symmetric). No code of `ss-vehicle` changed, no golden pin changed.

## 6. Determinism and controls

`replay::run_race` drives the `DisplayLoop` with scripted controls and button presses (levels from a tick on) and writes the 19 column TSV (the 15 of docs/39 plus phase, laps done, progress, replaying). Test `race_replay_with_buttons_is_identical_at_every_display_rate`: 700 ticks with a rewind press at tick 330 and a respawn press at 580 are byte-identical at 30 / 60 / 144 / 240 Hz and uncapped **[obs]**; the simulation reads no clock (the hand-back timer counts `FIXED_DT`). The free-drive TSV of docs/39 is unchanged.

| Input | Pad | Keyboard |
|---|---|---|
| Rewind (last 3 s) | Y | R |
| Respawn at the last checkpoint | Back | T |

Both act on the rising edge and are ignored during the countdown, after the finish and while a replay runs.

## 7. Open **[?]**

- The lap count, the countdown, the HUD layout and the place of the player are not in the data found; the values above are defaults.
- Opponents (AI drivers on the racing line) are simulated only when `Options::ai` is set (docs/44); by default place is always 1.
- The original's respawn (`0x8bd0a0`) and its checkpoint rule; the meaning of the other `.logicinfo` lengths.
- Rewind of the other ten subsystems; only the vehicle ring is wired. The AI driver that holds the car during the hand-back.
- Replay speed: docs/26 section 2 has `Manager::update` return 1 while replaying (one substep per frame instead of `ticks`), which at the original's 30 fps halves the replay speed relative to real time. The sandbox ignores that return value and replays one tick per 1/60 s tick, so a replay of 180 frames takes 3 s at every display rate (decision C9). A deliberate deviation **[inf]**.
- The respawn clears the rewind history (`Manager::restart`), so a replay never spans the jump.
- Replays run the physics from the restored pose; whether the original runs the vehicle update during a replay is **[inf]**.
- `Hud::line` is console text; the drawing needs the interface layer.

## 8. Mistakes

1. **Node tangent used as the direction of travel**: the first respawn faced 53 degrees off the road. The stored tangent disagrees with the node positions on 31 % of the nodes (its z is mirrored on downtown A, the sign is not consistent across levels). Fixed by taking the direction to the successor node; test pins the statistics. (Cause found later: the three floats read as the tangent were the tail (y, z, w) of the orientation quaternion, docs/34 section 5; the frame forward from the full quaternion agrees on 3,952 of 3,953 nodes.)
2. **Race-clock assertion off by one**: the test counted the first tick after the replay as part of it. Fixed in the test.
3. **Respawn test read `teleported` on the wrong tick**: the flag belongs to the tick that carried the press. Fixed in the test.
4. **Check written after the code** (specs-first rule): the check `check_race_state.py` was written once the Rust tests passed. The claims it measures were all run first as probes, none was weakened.

## 9. Checks

`check_race_state.py`: the rewind constants against the crate, the substep order in the source, the Rust figures (tracks, countdown, progress, respawn, replay, drop yaw), the 700-tick TSV shape, wasm32, no `unsafe` or I/O, the rows of the README, sidebar and annex.
