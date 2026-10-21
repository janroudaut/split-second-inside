# 30 — The `ss-ai` crate: rubber banding as data, and a control chain that is a drop-in player input

**The question.** AI opponents must stay in a race with a human at any skill level. The original does this with a manager, five driver kinds, a difficulty file and a control chain, all floating-point code, and the only specification is the executable. Chapter 8 ([`review/08-ai.md`](review/08-ai.md)) described the structure and left the computation as **[?]**: **what does the update and decision code actually compute, and can it be rewritten as pure logic that matches the original number for number?**

> Provenance: written by Claude under human direction. Tags: **[obs]** measured by [`specs/checks/check_ai_crate.py`](../specs/checks/check_ai_crate.py) (64 assertions on the executable bytes and the extracted data) or by a Rust test; **[inf]** deduced from the code; **[?]** unread; **[ctx]** general historical knowledge never measured here (**[ctx?]** when uncertain). Disassembly (objdump) was used for every transcription; Ghidra pseudo-code only located the functions (its x87 output is unreliable, see `mistakes.md`).

**What the crate is.** Pure logic of the AI of Split/Second (`ss/ss-ai`): the manager update order, the construction of the five driver kinds, the
difficulty data model, the rubber banding that sets each opponent's skill, the "DCB" initial skill, and the control chain that
turns a track target into steering, throttle and brake. No I/O: the platform layer hands the `.params` text to the crate. No
dependency on the vehicle or physics crates: the vehicle side is an abstract trait. `wasm32-unknown-unknown` builds. This chapter records what the
update and decision code of the executable does, with addresses.

**The constraint.** **[ctx]** Keeping the field close together by adjusting opponents' speed to the player's position ("rubber banding") is a long-standing arcade-racing technique. **[obs]** Here it is not hidden in the physics: the skill value ends up as a speed factor in the vehicle component (section 4), a fourth channel next to steering, throttle and brake. **[inf]** That is what lets the AI be a pure crate with an abstract vehicle trait.

## 1. Layout: one module per group of decoded functions

| File | Content |
|---|---|
| `src/difficulty_gen.rs` | generated: the difficulty block (`DifficultySetting`, one field per registered variable at its exe offset, defaults replayed from the constructor, `set(name, value)`) |
| `src/tweaks_gen.rs` | generated: 46 tweak globals of the SSAI range (path, address, `.data` initial value) |
| `src/percar_gen.rs` | generated: the six per-car variables with their ranges |
| `src/difficulty.rs`, `src/percar.rs`, `src/drivers.rs`, `src/dcb.rs` | loaders for the five difficulty files, the 62 cars and 47 overrides, the 120 drivers, `RaceSetupStatic` DCB |
| `src/skill.rs` | rubber banding: `0x5276b0`, `0x527140`, `0x527470` |
| `src/control.rs` | control chain `0x524ac0` and the abstract `VehicleControl` |
| `src/manager.rs`, `src/queue.rs`, `src/player.rs` | update order, powerplay cooldown arming, 512-entry queue, driver kinds, contexts, actions (per flag), statistics |
| `src/lane.rs`, `src/locate.rs` | the AI track as the navigator sees it (`.lip` nodes, links, sections, positions) and the car locator (`0xa1aab0`, `0xa1a1a0`, `0xa1cd30`, `0xa1ac70`, desired offset `0x528570`); bit for bit against the interpreter (docs/44) |
| `src/planner.rs` | `SSAI::cRoutePlanner`: hypotheses, route queue, fork choice by weight, first fix (`0x52dcc0` and callees); bit for bit against the interpreter (docs/44) |
| `src/racing.rs` | the follower `0x522510`: predicted path of 25 entries, aim point, destination speed, look-ahead; bit for bit against the interpreter (section 5b) |
| `src/params.rs`, `src/curve.rs` | `.params` reader (quoted names, `\'`, order prefixes `NNN;`, lists, ranges); the shared piecewise-linear curve |

The generator is [`tools/ai/gen_ai_params.py`](../tools/ai/gen_ai_params.py) (`--check` compares with the committed files); it
uses `tools/ai/layout.py` (registrar), `defaults.py` (constructor), `globals.py` (static-init registrations).

## 2. The manager updates five slots in a fixed order, and the race clock starts at game state 6

```mermaid
flowchart TB
    W["wrapper 0x5193f0<br/>clock +0x28 += dt"] --> U["Update 0xabcb30"]
    U --> P{"paused? slot +0x30"}
    P -- yes --> E["return"]
    P -- no --> PRE["pre-update 0x518d60<br/>timer +0x20 += dt, race script 0x51cd30,<br/>3 cooldowns -= dt, actors slot +0x40"]
    PRE --> A["for each actor: slot +0xc (cAIPlayer 0x51a8b0)"]
    A --> POST["post-update 0x518e10<br/>actors slot +0x44, first pending route arms one cooldown"]
    POST --> B["blackboards, slot +0x8"]
```

[obs] The order of the five virtual calls of `0xabcb30` (slots +0x30, +0x28, +0xc in a loop, +0x2c, +0x8) and the three phases of
the SSAI hooks. [obs] The wrapper adds `dt` to `+0x28` even when paused; `+0x20` (timer) advances only when not paused.
[obs] `0x518c70(2)` (game state 6) latches `+0x24 = +0x20` and raises the flag `+0x2c`: **the race clock**. Rubber banding runs
only after that point; the per-driver tick uses `elapsed = +0x20 - +0x24`.

[obs] **Cooldown arming** (`0x518e10`): the first actor with a pending route record arms one timer, the others are dropped. The
timer is `lerp(cooldown_skill0, cooldown_skill1, clamp(script skill, 0, 1))` where the pairs are block `+0xa0/a4` (powerplay),
`+0xa8/ac` (shortcut), `+0xb0/b4` (route changer) stored in `mgr+0xa1c`, `+0xa20`, `+0xa24`. [inf] The route flags are bit 2 of
the entry flags (`entry+0xb0`) for the route changer, bit 3 for the shortcut, none for the powerplay; the names of the six
variables agree.

[obs] Event queue (`0x519190`): 512 identifiers at `mgr+0x210`, counter `mgr+0xa10`, additions ignored once full, with a global
flag (`0xd72528`) raised once. [obs] Producer `0x4bd520`: two event lists walked from the last entry to the first, id pushed when the
record kind is 4. [?] The consumer, the meaning of the lists and of kind 4.

[obs] **Driver construction** (`0x519d00`, jump table `0x519ec8`): kind 0 builds the player driving context (`0x526a70`) then the
powerplay context (`0x526380`); kind 1 the truck context (`0x526050`); kind 2 demolition (`0x525f60`); kind 3 boss (`0x525c00`) then
powerplay; kind 4 the tutorial drone (`0x525b00`). Each context builds its actions in slot 1 (`player::actions`):

| Context (slot 1) | Flag `0xd16f9c` set (default) | Flag cleared |
|---|---|---|
| player, boss (`0x525c20`) | FollowCloseRacingLine, Drift, Respawn, TurnAround, HoldFormation | FollowRacingLine, Respawn, TurnAround, HoldFormation |
| demolition (`0x525f80`) | DroneFollowRacingLane | FollowRacingLine |
| truck (`0x526070`) | TruckFollowRacingLine, NemesisBlockVehicle | same |
| tutorial drone (`0x525b30`) | TutorialDroneFollowRacingLine | same |
| powerplay (`0x5263a0`) | TriggerPowerplay, GainPowerBar, TriggerNemesis | same |
| base `cDrivingContext` (`0x5281d0`), never built alone | FollowClose, Drift, Respawn, TurnAround, BlockVehicle, HoldFormation | FollowRacingLine, Respawn, TurnAround, BlockVehicle, HoldFormation |

The flag is `SSAI/Driving/Use Forza-like Follow Racing Line Action` (`.data` 1, set by no extracted file). [obs] It is read in the SSAI zone
only by `0x51a8b0` and the three builders above. Chapter 8 listed six actions for the player; the code builds five (four with the flag
cleared), and the "Forza-like" variant is `cFollowCloseRacingLine` + `cDriftAction`, so RTTI does carry it. `cBlockVehicleAction` is still
reached only through the base context (never built). [obs] The 17 `AIStat_*` names are exe strings; the driver script adds
`IdealDistanceFromPlayer`, `InitialDistance`, `FinalDistance`.

## 3. One difficulty file is loaded, and the hardest files carry 13 variables that bind to nothing

[obs] One file is loaded (`0x5191d0`): `001Default.params` when no name is set, otherwise `<name>.params`; the exe never layers
two. Variables absent from the file keep the constructor value (`0x522990`); names unknown to the registrar are skipped.

[obs] The registrar `0x522e20` binds 58 names (55 of them present in the files), 3 loops (8 place multipliers from block `+0x28`,
16 per-place distances from `+0x174` and `+0x194`), the 10-point curve at `+0x104` (`0x488620`), and one static global
(`InternalParameters/Maximum width percentage...`, `0xd17a0c`, 0.75). The block base is `mgr+0x50` (`0x5196c0`).

Findings that change chapter 8:

| Finding | Evidence | Consequence |
|---|---|---|
| The two "hardest" files carry 13 variables that no registration binds (`Extra compensation when Skill == 0`, `Look Ahead Multiplier...`, `Speed Multiplier when Skill == 0`, 10 chance variables) and none of those names occurs in the exe | check, `real_data.rs` | an older schema: only 63 of the 76 variables load; the file lacks the RaceScript distances and `Fail Safe`, so the constructor values apply (see below) |
| `Distance for the AI just behind the player to use the maximum skill` and `Distance for any AI behind the player to force the maximum skill` are both registered at `+0xd4`; nothing registers `+0xe4` | check | `any_behind_max` (read by `0x527470` as `mgr+0x134`) is always its constructor value **700**, whatever the file says (900 in `001default`); the file's last write to `+0xd4` wins for `just_behind_max` |
| Three registered variables occur in no file: end fraction `+0xb8` (0.9), `Distance to the end of the race to start reducing the max skill offset` `+0xbc` (800), `...to have no skill increase` `+0xc0` (300) | check | constants in practice; they set the ramp of the late-race cut (§4) |
| Constructor defaults: neighbour distances 250 / 350 / 250 / 350 / 500 / 700 / 500 / 700, `time_to_set_skill1` 10 s, `max_distance_powerplay` 75 m, curve flat at 1.0, `Fail Safe` true, place multipliers 1.0 0.9 0.75 0.55 0.4 0.25 0.1 0 | replayed from `0x522990` | the `hardest` files run with these |
| `crash_chance` and `popular_route_chance` are stored skill 1 first (`+0xe8`, `+0xec`; `+0xf0`, `+0xf4`) | registrar | field order is not skill order |

The shipped files (Rust tests on `out/resident`): `001default`, `champ`, `elimination` bind all 82 variables; `elimination`
differs from the default by `any_ahead_min` 550 (default 500); `champ` sets place multipliers 1.2 and 1.1 for places 1 and 2;
`003hardest` has a flat curve, all per-place distances at 10 000 and `time_to_set_skill1` 6 s. The default curve is
0.6 0.65 0.7 0.75 0.8 0.8 0.85 0.9 0.95 1.0 over skill 0 to 1 (`AbscissaMax` 1, `OrdinateScale` 1).

Per-car and drivers (Rust tests): 62 cars, all with maximum speeds `r20 <= r40 <= r60`; the 47 override files merge into 20 of the 62
cars (group path `/SSAI/PerCarInfo/<car>/{Drift,Driving}`, no new car); 120 drivers (28 championship + 92 generic), skills in
{0.2, 0.4, 0.6, 0.8}, 39 distinct vehicles, 19 achievement levels each all zero. [?] No consumer of `DriverSkill` was found.
Not present in the extraction: the per-level `AI/AI_<level>.params` read by `0x5190c0` [?].

## 4. Skill is a smooth pull to a per-place slot plus hard rules around the human

Skill is a float in `[0, 1]` stored in the player (`+0x24`). [obs] `0x4bee50` computes, per car, `speed factor = curve(skill)`
(`0x579220`, the data curve above) and stores it in the vehicle component at `+0x548` (`0x4bf00f`); the vehicle step 14 copies
`veh+0x548` to `veh+0x114` (`0x8c1a64..0x8c1a79`). The factor stays 1.0 when `0x78e270(i) != -1` or `0xab8b50()` is true (a car owned
by a local human or a condition of the network layer [?]); the skill itself is read as 1.0 for cars with `+0x169e` set, and a component
(`0xd02928` slot, flag `+4`) can replace the factor by its own `+0x18` (`0x4bf021`). **This is a fourth channel besides steering,
throttle and brake**: a speed factor between 0.6 and 1.0 in the default file, flat 1.0 in the hardest. [obs] `veh+0x548` is the divisor of the wheel-speed argument of the engine's acceleration curve (`ss-vehicle` `engine.rs`, `speed_scale`).
F23 ports the store of `0x4bee50` as `DifficultySetting::engine_speed_factor` (human 1.0; otherwise the speed-multiplier curve at the skill clamped to `[0, 1]`,
the skill read as 1.0 when `veh+0x169e` is set, the component replacement as an optional input that the sandbox leaves empty [?]); the sandbox applies it to its
AI cars every tick. It matches the exe bit for bit on 600 golden rows (`specs/data/vehicle-golden-ai-speed-factor.tsv`), and the curve evaluator `0x579220` on 400
(`vehicle-golden-ai-curve.tsv`), docs/44 section 6b.

**Initial skill** (`0x51c990` -> `0x78d0e0`): the sum, in `addss` order, of the profile term, the event term, the vehicle term and the
track-circuit term (logged as "DCB Player Profile", "DCB Modifier Event", "DCB Modifier Vehicle", "Track Circuit DCB Modifier"). The
profile term is the difficulty choice (`0x78cca0`: 0 Easy, 2 Hard, 3 Demo, else Medium): the `.data` fallbacks are 0.2 / 0.5 / 0.8 / 0.7,
the shipped `RaceSetupStatic.params` sets **Easy 0.55, Medium 0.8, Hard 1.1** (Demo stays 0.7). The debug tweaks
`game_setup/dcb_difficulty_force` and `dcb_value_force` replace the profile (`0x78ccd0`; the second gives `dcb_value * 0.1`). The track
term gains 0.1 on `FinalChampRace.params` (`0xd17064`). Every AI of a race starts from the same value. [?] Sources of the event and
vehicle terms, the season-mode profile (`0x7d7b50`) and the application of the per-place increments (Race +0.03 for 1st to -0.075 for 8th,
Helicopter and Survival +0.06 to -0.15, `Max Player DCB allowed` 0.55) are not read.

**Per-frame tick** (`0x5276b0`, once per AI, after the race clock starts):

```text
t         = clamp(((laps_done + lap_fraction) / lap_count) / end_fraction, 0, 1)         end_fraction = block+0xb8
dist      = progress - progress_of_reference_human                                        (0x526f20)
ideal     = (final - initial) * t + initial                                               Drivers group, metres
delta     = ideal - dist                                                                  > 0: the AI is behind its slot
skill     = clamp(neighbour_rules(skill_gain(delta, remaining, buffer, t) + base_skill), 0, 1)
remaining = lap_length * lap_count - progress
before the clock reaches time_to_set_skill1: skill = 1;   no reference human: skill = 1 (SSAI/Skill for AI human players)
```

[obs] `skill_gain` (`0x527140`): `x = clamp(delta / buffer, -1, 1)`; amplitudes interpolate with `t` from the initial to the final pair of
`RaceSetup/DCB/AI Skill` (0.3 / 0.3 to 0.1 / 0.2 in the `.data`; 14 event overlays use 5 variants): the negative side uses the "min" pair, the
positive side the "max" pair, and the positive amplitude is cut to 0 within `+0xc0` of the finish and ramps linearly up to `+0xbc`.
Result: `x > 0 ? pos * x : neg * x`. `buffer` is `GameplayParameters/AI Skills/Skill update buffer distance` (200 in
`gameplayparameters.params`, 20 in the exe).

[obs] `neighbour_rules` (`0x527470`, only when `Fail Safe` is on): with the nearest human's place `p` and the AI's place `q`:

| Case | Distance `d` | Effect on skill `v` |
|---|---|---|
| `p == q - 1` (human just ahead) | `d = human - ai` | `d < just_behind_start`: unchanged; `d >= just_behind_max`: 1; else lerp toward 1 |
| `p == q + 1` (human just behind) | `d = ai - human` | `d < just_ahead_start`: unchanged; `d >= just_ahead_min`: 0; else lerp toward 0 |
| other, AI ahead | `d = ai - human > 0` | same with `any_ahead_start` / `any_ahead_min` toward 0 |
| other, AI behind | `d = human - ai >= 0` | same with `any_behind_start` / `any_behind_max` toward 1 |

[inf] Rubber banding therefore has two layers: a smooth pull toward a per-place slot (initial to final gap per AI) and hard distance
rules around the human; the slot gaps are in metres, the effect on speed goes through the 10-point curve. Worked example, default curve:
AI 1 (slot -250 m at the start) 200 m behind its slot at `t ~ 0`, buffer 200, base skill 0.55: gain +0.3, skill 0.85, speed factor
`0.9 + 0.65 * 0.05 = 0.9325`.

[?] Not read: the fake-results shuffle (`0x51c250`, `0x51c3b0`, `0x51cc40`, `0x527240` with the seeds `0x75bcd15`, `0x1df5e0d` and the LCG
`0x576540`; tweaks `SSAI/RaceScript/12,13`), `0x51c6a0` (skill of finished/human cars), the test-mode path `0x5272f0`.

## 5. The default control path is a PI steer and a pedal band, and its output is a player input record

[obs] `cAIPlayer` slot 3 (`0x51a8b0`) calls `0x524ac0` (on `player+0x40`) when the flag `0xd16f9c` is set (`jne`) and `0x525530` (on `player+0x28`) otherwise. The flag's `.data` value is 1
and none of the extracted files under 2 MB mentions it (nor `PIController`, nor `DrivingControlProcessor`), so **`0x524ac0` is the default path** (chapter 8 read it as the alternative). `0x525530` (with the
`0xa47220` per-car tables) is not implemented.

`control::Driver::drive` transcribes `0x524ac0` (steps in call order):

1. `steering_demand` (`0x5243e0`): angle between the heading `(+0x38, +0x40)` and the direction to the target (`target.+4/+0xc` minus the
   position `+8/+0x10`), from `acos` of the dot product clamped to `[0, 1]` (a target behind counts as 90 degrees); below 0.1 rad the angle
   is squared and scaled by 10; times 2/pi; clamped to `[0, 1]`.
2. `pedals` (`0x524710`): `target = min(dest_speed, speed_limit)`; signed speed (0 below 0.01, negative when `+0x1648 <= 0`);
   `e = target - speed`. At the limit or `e >= 10`: throttle 1, brake 0. `e >= -10`: throttle `(e + 10) / 20`. `e > -30`: brake
   `1 - (e + 30) / 20`. Else brake 1. A record with `+0xba` set supplies throttle `+0xbc` and brake `+0xc0` directly.
3. `pi_steer` (`0x524870`): error = demand signed by the side of the target (cross product); output
   `yaw_rate * dt * 5 + KI * mean + KP * err + KD * (err - history[5])`, clamped to `[-1, 1]`, dead zone 0.01; history of 10 errors (FIFO,
   zero at construction). **Defaults [obs]: KP 10, KI 0, KD 0** (KI and KD are BSS, set by no data), angular factor 5.
4. Unless the record overrides the pedals or the car is a human's (`+0x169e`): steering rate limit `10 * (1/30)` per call
   (`Max steering velocity` 10, the step is the constant `0xba0c14`, not the frame dt), then `|steer| + |brake|` capped at 1.2 by scaling both.
5. Output: brake `+0x10`, throttle `+0x18`, steering `+0x1c`, byte `+0xcd` (= input `+0x169c`). Then `0x524580`, the steering-constants
   evolution tool (off).

[obs] **The link to the vehicle.** The output record of the AI is a drop-in player-input record: `cAIInputStream` (vtable `0xc5ffcc`) slot 2
(`0xabb4c0`) forwards its pointer (`this+8`) to `0x7cd550`, which copies 0xC0 bytes (offsets up to the word at `+0xbe`) into the player's
input output, exactly as the local stream would. The AI-only fields (`+0xcd`, `+0xd0..+0xf4`: statistics for the HUD and `4d2730`) lie
beyond the copy. [inf] `+0x1c` is steering (`AIStat_Steer` reads it), `+0x18` rises when below the target speed (throttle), `+0x10` when
above (brake). The abstract interface is `control::VehicleControl` (steer, throttle, brake); mapping a record to the vehicle input state
(`veh+0x500`) is the vehicle crate's task.

[obs] The input record is filled per car by `0x4bd900` (vehicle state) and `0x4be000` (nearest human, place), and for all cars by
`0x4be250` (called last by `0x4bee50`): speed `+0x15f8`, skill `+0x1618` (human cars forced to 1.0, others clamped to `[0, 1]`), progress
`+0x1608`, lap `+0x1698`, lap fraction `+0x1604`, lap length `+0x15fc`, reference index `+0x15f4`, place `+0x163c`, yaw rate `+0x1634`
(angular velocity dot up), speed limit `+0x160c`, flags `+0x169c`, `+0x169d`, `+0x169e`.

## 5b. The follower builds a 25-entry predicted path and aims along it (transcribed in R4, wired in R4b)

[obs] `cFollowCloseRacingLine` (vtable `0xbc17b4`, RTTI `0xd17294`) overrides these slots; addresses from the vtable bytes, checked by `check_ai_race.py`:
slot 3 `0x522510` (update), 11 `0x51fe30` (default output record), 12 `0x5204c0` (destination speed), 16 `0x51fee0` (aim point), 17 `0x5227e0`
(look-ahead distance), 18 `0x520b50`, 10 `0x527ee0` (builds the `cSSTrackNavigator`, shared by the nine `SSAI` followers). The earlier reading of this section
(a 20-entry table, "look-ahead from the vehicle bounds") was corrected by R4: the table has 25 entries, the "look-ahead" is a lateral offset in metres from
the racing line, `0x6ace90` returns the AI manager (its difficulty block holds the maximum distance to the racing line as a fraction of the width) and the
speed unit of `+0x15f8` is mph.

```mermaid
flowchart TB
    L["look-ahead (slot 17) 0x5227e0<br/>desired offset 0x528570, band by skill"] --> U
    U["update 0x522510"] --> V{"navigator position valid?<br/>0xa46960 / 0xa462c0"}
    V -- no --> D["target = constants 0xd1f990.., speed 0"]
    V -- yes --> R{"car moved > sqrt(18) m from the stored point,<br/>or behind it"}
    R -- yes --> T["rebuild: 10 racing-line samples 10 m apart (0x5214d0),<br/>B-spline segments (0x521b10), 25 entries 3 m apart (0x520590),<br/>times and turn speeds (0x51ffc0), braking pass (0x520100)"]
    R -- no --> G
    T --> G["aim point: slot 16 0x51fee0<br/>speed: slot 12 0x5204c0"]
    G --> O["output record: +4/+8/+0xc point, +0x14 speed"]
```

[obs] The table has 25 entries of 40 bytes at `this+0x20`: position (`+0x20..+0x28`), direction delta (`+0x30..+0x38`), speed (`+0x40`), time (`+0x44`).
`0x51fee0` returns `entry[i].position + k * entry[i].delta` with `k = DirectionFactorVsSkill(skill)` (5 .. 40 m) and `i` = 4 (`0xd72808`); the entry
`0xd7280c` = 15 is returned raw when the position is outside `[0, 1]` and the car is not a human's. `0x5204c0` returns `entry[4].speed * IdealSpeedMultiplierVsSkill(skill)` (1.5 .. 1.0).
The turn speed of a segment interpolates the per-car "Max Speed for Turn Radius of 20 / 40 / 60 meters" and is kept in [60 mph, car+0x160c]; the braking pass brakes at
15 m/s^2 (`0xd72814`). `0x5227e0` stores at `this+0x18` the lateral offset: the context's desired offset (`0x528570`: the car's own signed offset, clamped to the lane) minus
the car's offset plus the car's offset clamped to `+-width * m / 2` where `m` is the difficulty block's fraction at the skill (`skill^2` blend).
Everything is replayed against the interpreter (`tools/ai/golden_follow.py`, 60 rows = 240 updates = 160 rebuilds on 5 tracks, 0 mismatches).

[obs, R4b] What the context supplies: the planner position (`ctx+0x28`, docs/44 section 2), `ctx+0x6c` = `0x528570`, the two globals `0x791a10` /
`0x791be0` (`RaceSetupOverlay/AI/Distance to keep the lane at the start of the race`, default 0 until set, and `RaceSetup/Game Mode/Type`; the test `distance >
car+0x1608` with a mode of 0 or 1 makes the look-ahead the desired offset itself; the earlier "race-end check" name was wrong). [obs, W2] The obstacle code (`0x520f20`, `0x520a30`,
`0x528cb0`, `0x521c50`, lane manager `0x529000`.. at follower `+0x10b0`) is transcribed in `ss/ss-ai/src/obstacle.rs` and `racing.rs` (docs/44 section 3b); the stubs of `golden_follow.py` stand for
empty surroundings: no neighbour, no player ahead, `0x521c50` the identity and the obstacle offset the "none" value.

## 6. Not done (documented TODO)

| Item | Question |
|---|---|
| Obstacle avoidance and lane manager | transcribed in W2 (docs/44 section 3b); open: which bodies the exe's list holds at the start of a race, the event queue of kind 4 |
| Respawn trigger | the stuck monitor `0x52d3e0` has five states (idle, not moved, zero-weight section, wrong way, ...): only "not moved 2 m for more than 2 s" is modelled (docs/44) |
| Drift action | `cDriftAction` and `cHoldFormationAction`, `cTurnAroundAction` are not transcribed |
| Path `0x525530` | needs the `0xa47220(speed, index)` per-car curves |
| Race script remainder | fake results, `0x51c6a0`, test modes |
| Event queue | consumer; meaning of the two lists and kind 4 |
| Cadence | [inf] once per frame of two fixed steps, dt = 1/30 (chapter 8 section 3; the control step uses the constant 1/30, the pedal and PI steps the dt of the record) |
| Application of DCB increments, season profile | `0x7af690`, `0x7d7b50` |
| Nemesis trucks, helicopter | only the construction lists are modelled |
| `DriverSkill`, achievement levels | no consumer found |

## 7. Checks and tests

- `specs/checks/check_ai_crate.py` (64 assertions): generated files equal the generator; 55 + 24 + 3 variables of the difficulty files against
  the registrar, loops, duplicate and missing registrations, 13 unknown names absent from the exe, constructor replay; operand and constant
  checks of `0x527140`, `0x527470`, `0x5276b0`, `0x518d60`, `0x518e10`, `0x5193f0`, `0xabcb30`, `0x519190`, `0x519d00`, `0x524ac0`,
  `0x5243e0`, `0x524710`, `0x524870`, `0x7cd550`, `0x51c990`, `0x78d0e0`, `0x78cca0`; Rust sources cite the addresses; forbid(unsafe), no I/O,
  `cargo test`, wasm32 check.
- `ss/ss-ai/tests/golden.rs` (3 tests) and `tools/ai/golden_control.py`: steering demand, pedals and PI steering against the interpreter run on the exe bytes, 180 rows, bit for bit; `specs/checks/check_ai_race.py` (follower code shape, golden, races, docs/44).
- `ss/ss-ai/tests/logic.rs` (26 tests): analytic expectations for the gain, ramps, neighbour rules, tick, steering demand, pedals, PI sign and
  history, rate limit and sum cap, update order, pause, race start, cooldowns, queue, producer, driver kinds, initial skill.
- `ss/ss-ai/tests/real_data.rs` (9 tests, skipped without `out/resident`): the five difficulty files, the registrar quirks, variant
  differences, 62 cars, 47 overrides, 120 drivers, DCB values and increments, the 200 m buffer.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| What is the default control path? | `0x524ac0`, taken when the flag `0xd16f9c` is set (`.data` 1, set by no extracted file); chapter 8 had read it as the alternative | **[obs]** |
| How does the AI reach the vehicle? | the AI output is a drop-in player-input record copied by `0x7cd550` (0xC0 bytes) | **[obs]** |
| What are the PI defaults? | KP 10, KI 0, KD 0, angular factor 5 | **[obs]** |
| How many variables do the difficulty files load? | 82 in `001default`, `champ`, `elimination`; 63 of 76 in the two hardest files | **[obs]** |
| What starts from the DCB? | Easy 0.55, Medium 0.8, Hard 1.1 (Demo 0.7), same value for every AI of a race | **[obs]** |
| Does rubber banding act on steering? | no: on a speed factor (`veh+0x548` to `veh+0x114`), through a 10-point curve | **[obs]** |
| Does the Rust code match the exe? | steering demand, pedals, PI steering and the follower replay bit for bit against the interpreter (180 rows; 60 rows = 240 updates = 160 rebuilds on 5 tracks, 0 mismatches) | **[obs]** |

**What is not known yet.** The consumer of the event queue and the meaning of kind 4; the sources of the event and vehicle DCB terms, the season-mode profile and the application of the per-place increments; where `veh+0x114` is consumed (vehicle crate); the fake-results shuffle and `0x51c6a0`; the per-level `AI/AI_<level>.params` read by `0x5190c0`; any consumer of `DriverSkill`; the path `0x525530` and the drift, hold-formation and turn-around actions (section 6).
