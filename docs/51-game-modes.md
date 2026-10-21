# 51 — Game modes: the season beyond the race, and the Elimination mode

**The question.** The port runs one kind of event, a lap race against seven cars. The season has 72 events and the quick-play menu offers six game modes. **Which modes exist in the data, how many events use each, what rules does the executable give each one, and which of them does the port run?** The answer decides what the next gameplay work is: a mode that fills 11 events of 72 is a sixth of the career.

> Provenance: written by Claude under human direction (task Y31). Code: `ss/ss-modes/` (new crate: `setup.rs`, `rank.rs`, `elimination.rs`, `session.rs`, `timetrial.rs`), `Options::game_mode` and `Sim::elimination` in `ss/ss-sandbox/src/sim.rs`; tests `ss/ss-modes/tests/real_data.rs`, `ss/ss-sandbox/tests/elimination.rs`, `ss/ss-sandbox/tests/time_trial.rs`; check `specs/checks/check_y31_game_modes.py`. Task Z32 added `ss/ss-sandbox/src/mode.rs`, `ss/ss-modes/src/sound.rs`, the HUD layouts and countdown overlay of `ss/ss-hud/src/feed.rs`, `ss/ss-sandbox/tests/modes_flow.rs` and `specs/checks/check_z32_modes_flow.py` (sections 4 and 5). Task N32 added `ss/ss-modes/src/survival.rs`, `convoy.rs`, `run.rs` and `results.rs`, `ss/ss-modes/tests/golden.rs` and `tests/survival.rs`, `ss/ss-sandbox/tests/survival.rs`, `tools/modes/golden_n32.py`, `specs/data/modes-golden-*.tsv` and `specs/checks/check_n32_survival.py` (section 6). Task B33 added `ss/ss-modes/src/heli.rs`, `ss/ss-modes/tests/heli.rs`, `tools/modes/golden_b33.py`, `specs/data/modes-golden-{heliscore,helidamage,airrevenge,airstrike,timetrial}.tsv`, the Timer element of `ss-hud` and `specs/checks/check_b33_modes_rest.py` (sections 5.1 and 6.13). Task A33 added `ss/ss-sandbox/src/survival.rs`, `ss/ss-modes/tests/real_data.rs` counts, `ss/ss-sandbox/tests/modes_flow.rs` (Survival test), `ss/ss-hud/tests/survival.rs` and `specs/checks/check_a33_survival_flow.py` (section 6.14). Tags: **[obs]** measured by that check or by a test on the data or the exe bytes, **[inf]** chosen or deduced, **[?]** open. Nothing was run in the original and no debugger or Ghidra session was used: the exe is read through `analysis/analysis.sqlite` and a capstone disassembly of the file.

## 1. Result: eight season modes, three kinds of port state

| Season `GameMode` | Setup `Type` | Events (qualifier + extra, championship) | Rules read in the setup file | Port |
|---|---|---|---|---|
| `QuickRace` | Race | 21 (21 + 0) | 3 laps by default, 8 racers, ends on laps, ranked by Disqualified, Distance Raced, Total Race Time | **playable** (docs/39, 41, 44, 46) |
| `ChampRace` | Race | 11 (championship) | as `QuickRace`, AI difficulty file `Champ`, 3 laps | **playable** |
| `FinalChampRace` | Race | 1 (championship) | as `ChampRace`, laps overridden to 3 | **playable** |
| `Elimination` | Elimination | 11 (9 + 2) | Time Based windows 60 s then 6 x 20 s, delay 0.1 s, ends on elimination and on "last x players" (1), laps ignored, AI file `Elimination` | **partial**: started from the menu (native and web loops), rules, HUD countdown, sounds, braking victims, career hand-over; open: the camera of an eliminated player, the ranking of an eliminated car, section 7 |
| `TimeTrial` | Time Trial | 11 (5 + 6; all 11 fix the car) | 1 lap, 1 player plus generated times, goals enabled, hardcore self-firing powerplays on, triggered ones off, ranked by Total Race Time | **partial**: started from the menu, generated times with the profile's DCB and the episode modifier, target-time HUD and lap clock, places (sections 5, 5.1); the exe has no ghost and no medal, the hardcore flag is dead; the self-firing powerplays of the mode are not wired |
| `Nemesis` | Survival | 8 (7 + 1) | `nem_*` tracks, 1 player, 45 s countdown refilled by overtaking trucks, 1 life, Nemesis on, 42 laps, ranked by Score then Distance | **partial**: started from the season by both loops, the convoy as points on the circuit, the wreck read from the car, HUD on the offscreen path (section 6.14) |
| `HelicopterSurvival` | Air Strike | 4 (2 + 2) | 1 player, 3 lives, Nemesis (helicopter) on, ends on lives or Nemesis destroyed, ranked by Score | **partial**: started from the season through `mode::options` and ended on `Sim::outcome()` as Survival is (the loops are unchanged and type-checked, not run), the helicopter drawn over the route with its missile waves, the points of the waves and the generated scores, results and board (sections 6.13, 6.16) |
| `HelicopterRevenge` | Air Revenge | 5 (4 + 1) | 1 player, Nemesis on, ends when the Nemesis is destroyed, ranked by Total Race Time | **partial**: as Air Strike, ranked by time; the power the player earns by dodging missiles fires the powerplays that damage the helicopter (section 6.16) |

Events by state **[obs]** (`tests/real_data.rs`, `modes.counts=[33, 11, 11, 8, 4, 5, 0]`): playable 33, partial 39, absent 0, of 72 (the Air Strike and Air Revenge events were absent until F34). By `Type`: Race 33, Elimination 11, Time Trial 11, Survival 8, Air Strike 4, Air Revenge 5, Other 0. **Elimination and Time Trial tie at 11 events; Elimination was taken first because 9 of its events are qualifiers (a Time Trial has 5), and because it is the only non-race mode offered in all three play modes (single player, multiplayer, split screen) of `ui/logic/trackfiltration.xml`.** The quick-play catalogue lists 11 sub-tracks for `QuickRace`, `TimeTrial` and `Elimination`, 4 for `Nemesis` and 5 for each helicopter mode.

**Detonator is not a mode.** The word appears in the exe only as the front-end popup movie `FE_detonator_Popup.gfx` and the barrel texts `Detonation Time`; no setup file, no event and no catalogue entry carries it **[obs]** (`analysis/strings.tsv`, 8 hits). `gamelogic/gamemodes/demolition.params` exists (948 settings, no `Type`) and is the name of the AI difficulty file of `Nemesis` (`Demolition`), not an event mode.

Setup files that no season event uses **[obs]**: `nemesismulti`, `nemesissplitscreen` (Survival), `timetrialnopowerplays` (Time Trial), `tutorial`, `endsequence`, `unlockvid`, `development`, `learning*`, `carcapture1..4`, `aiskilltests`, `demolition`.

## 2. The setup file and the `Type` enum

`gamelogic/gamemodes/<season GameMode, lower case>.params` (the path hash of docs/02 over that string finds it in `resident.ark`) is a `!directory: /RaceSetup` text with about 840 settings for a race and 1,400 to 2,400 for the other modes; the groups are `AI`, `Cameras`, `DCB/AI Skill`, `Game Mode`, `HUD`, `LDC`, `LapTimeGoals`, `Logic/*` (Laps, Countdown, Lives, Nemesis, Elimination, EndGame, Ranking, Respot, RollingStart, SelfFiringPowerPlay, TriggeredPowerPlay, StatsTracker...), `Players`, `Powerplays`, `Scoring`, `RaceScript`. `Game Mode/Type` is an enum registered at `0xb7d770` over the table at `0xd36a68` **[obs]**:

| Value | 0 | 1 | 2 | 3 | 4 | 5 | 6 |
|---|---|---|---|---|---|---|---|
| Name | Race | Elimination | Time Trial | Survival | Air Strike | Air Revenge | Other |

The getter `0x791be0` returns the value from `0xd36ee8`. The power-bar code tests it against 1 (the Elimination multiplier at `0x43d613`) **[obs]**. `0x4d1b60` is a different parser (a bitmask over `All`, `Season`, `Race`...), and the "type 6 or 7" that docs/49 section 5 reads at `0x802870` and `0x4444f0` is the field `[session + 0x20]`, not this enum **[inf]**.

The port reads a file with `ss_modes::Setup::parse` (group and key lookup, ranges and quotes removed) and `Rules::from_setup` (kind, laps, players, end conditions, rank keys, powerplay flags).

## 3. Elimination: the rules the executable runs

`cElimination` (`GameLogicNew`, vtable `0xba9330`, slot 4 = update `0x4444f0`) is one of the per-player components of the game logic; `cEndGame` (vtable `0xba9034`, slot 4 = `0x442da0`) is another. The root update `0x446a30` adds the frame time to its clock at `+0x8` and calls the pre-update `0x4443a0` at `0x446c1c` before the players' components **[obs]**. The tweak registrar at `0x443960` maps the names to globals **[obs]**:

| Setting | Global | Value in `elimination.params` |
|---|---|---|
| `Position Based/Enabled` | `0xd6ba28` | false |
| `Cross Finish Line/Enabled` | `0xd6ba29` | false |
| `Lapped Car Elimination Enabled` | `0xd6ba2a` | false |
| `Time Based/Enabled` | `0xd6ba2b` | **true** |
| `Time Based/Start Time Delay` | `0xd6ba24` | 0.0 |
| `Elimination Time 1..7` | `0xd6ba04..0xd6ba1c` | 60, 20, 20, 20, 20, 20, 20 |
| `Delay before player is eliminated` | `0xd6ba4c` | 0.1 |

State: window index `0xd6ba34`, window length `0xd6ba44` (0 = none), window start `0xd6ba3c`, fire flag `0xd6ba38`, current target position `0xd0b570`.

```mermaid
flowchart TD
  A["root update 0x446a30: clock += dt"] --> B["pre-update 0x4443a0: fire flag = 0"]
  B --> C{"Time Based, clock > start delay?"}
  C -- no --> P
  C -- yes --> D{"window length == 0?"}
  D -- yes --> E{"index < racers - 1?"}
  E -- yes --> F["start = clock; length = Elimination Time[index]; index += 1 (max 7)"]
  E -- no --> P
  D -- no --> G{"clock - start >= length?"}
  G -- yes --> H["fire flag = 1; length = 0"]
  G -- no --> P
  F --> P
  H --> P
  P["per racer 0x4444f0"] --> Q["remaining = max(0, length - (clock - start)); target = racers - index"]
  Q --> R{"fire flag and rank >= target?"}
  R -- yes --> S["flagged; delay = 0.1 s"]
  R -- no --> T
  S --> T["flagged: delay -= dt; below 0: eliminated"]
  T --> U["cEndGame 0x442da0: eliminated racer finishes; (racers - finished) <= 1: the rest finish"]
```

Rules, each read from the bytes and locked by `check_y31_game_modes.py` **[obs]**:

1. **Arm.** With no window running, the first update after the clock passes the start delay and with `index < racers - 1` starts a window: `start = clock`, `length = times[index]`, `index + 1`, clamped to 7 (`0x444452..0x444488`). With eight racers that is seven windows.
2. **Fire.** The update where `clock - start >= length` sets the fire flag for that frame only and clears the length (`0x4444cd..0x4444e1`). The next window is armed on the following update, so a window lasts its table time plus one frame.
3. **Target.** While a window runs, each racer's component computes `remaining = max(0, length - (clock - start))` and `target = racers - index` (`0x4447a0..0x4447db`); the target keeps its value on the fire frame.
4. **Flag.** On the fire frame a racer whose 0-based rank is `>= target` is flagged and its delay is set to 0.1 s (`0x4447f6..0x444817`). Window `k` therefore flags the ranks `>= racers - k`: the worst-placed survivor each time.
5. **Eliminate.** Every update with the flag set subtracts the frame time from the delay; below 0 the output byte `+5` (eliminated) is set once (`0x4448f1..0x44490b`, `0x443e30`).
6. **Warning.** When `remaining < 10.0` (`0xbc1bbc`) and a window runs, a racer with rank `>= target` is in state 2, rank `== target - 1` in state 1, others 0. It drives the countdown element and the `Menu/Elimination/*` sounds (strings `0xbb7b08..0xbb7b84`).
7. **End.** `End Condition Elimination` makes a racer finish when its own `+5` is set (`0x442840`); `End Condition Last x Num Player` makes every racer finish when `racers - finished <= Num Players To End Race` (1; `0x442990`, counting the `+8` bytes of the EndGame outputs with `0x4428c0`); `Wait Time Before Ending Game` is -1, so the finish is immediate (`0x442590`). Laps do not end the race (`End Condition Laps` is false).
8. **Vehicle.** The vehicle-state component `0x432290` calls `0x8bc620` for a racer whose `+5` is set; a finished racer that is not eliminated gets `+0x1866`. What the call does to the car is section 4.4.

Three more facts from the data: `Takedown Cameras Enabled` is false for the mode, `Use EliminationTimer` is on for the danger state, and the HUD file `gamemodehuds/elimination.params` carries the two elements `Elimination Countdown` (`cEliminationTimerElement`) and `Elimination Position`.

**Ranking** (`cRankingManager` update `0x43c8a0`). The rank of a racer is the number of racers ahead of it. For each of the six `Ranking n` keys in turn, the first key where two racers differ decides, `Sort By` giving the direction; a full tie goes to the lower index. `elimination.params` lists Disqualified (lowest first), Distance Raced (highest first), Total Race Time (lowest first) **[obs]**. The exe sets `Disqualified` only through the lives rule, off in this mode, so how the original keeps an eliminated car's distance from out-ranking a survivor is not known **[?]**.

### 3.1 The port

`ss_modes::Elimination` is `0x4443a0` (`pre_update`) and the time-based part of `0x4444f0` (`update_racer`), in f32 and in the same order. `ss_modes::Session` adds the ranking, `cEndGame` and the hand-over: `update(dt, distances)`, `finished`, `over`, `order`, `outcome`. `Options::game_mode = Some("Elimination")` with `ai` makes `Sim` build a session for the player and the AI cars, replaces the lap finish (the race gets `u32::MAX` laps) and feeds the session the distances along the track every racing tick, frozen during a rewind replay. `Sim::outcome` answers when the player has finished (eliminated or last standing), `Sim::hud` ranks the player by the session.

| Choice | Value | Mark |
|---|---|---|
| Frame time of the delay (`0xd72320`, a run-time variable) | the fixed 1/60 s step | **[?]** original value, **[inf]** port |
| A racer eliminated | its distance is frozen and it ranks after every survivor (the Disqualified key) | **[inf]** |
| Order of the final classification | survivor first, then the eliminated, the last one out second | **[inf]** |
| Order of components inside a frame | all eliminations in racer order, then all end-game updates | **[?]** |
| Eliminated AI cars | brake with the sticky stop where they stand (section 4.4); no explosion | **[inf]** from **[obs]** decode |
| Human's finish time in the outcome | the race clock at the human's elimination | **[inf]** |
| Position Based, Cross Finish Line, Lapped Car | refused: `Session::new` returns `None` if a setup enables one | no setup does **[obs]** |

Measured on the real sim (`tests/elimination.rs`, downtown A, the autopilot and seven AI cars, AI file `Elimination`) **[obs]**: the seven eliminations come at 60.13, 80.15, 100.17, 120.19, 140.23, 160.25 and 180.28 s of race time (the 0.1 s delay plus about one frame per window), each victim is the racer last in distance when its window ended, the order out was racers 5, 6, 4, 3, 7, 2, 1, the autopilot survived and finished in first place at 180.28 s, and the result went through `Career::finish_race` (credits of place 1, no leaderboard: `ELIMINATION` has no board definition, so none is written, matching docs/49 section 5c). `tests/real_data.rs` runs the same session with synthetic speeds so that the human is the first one out (place 8, credit 5, no board).

## 4. From the menu to the finish (Z32)

### 4.1 The mode of the chosen event

`ss_sandbox::mode::options(resident, career, event, base)` takes the `Options` the loop built for the menu's selection and applies the mode of the season event. The native loop calls it right after it builds them (`ss-native/src/main.rs`), the web loop in `start_race` (`ss-web/src/menu.rs`, after the page's `tune` query). A plain race, a quick-play start and an unreadable setup return `base` unchanged. The kind comes from `Game Mode/Type` of the event's setup file (`Rules::from_setup`) **[obs]**:

| Type | What is set | Mark |
|---|---|---|
| Elimination | `game_mode`, `race`, AI cars = `Max players - 1` = 7 with the difficulty file `elimination`; the caller's `drive_player` is kept; `Sim` ignores the laps | **[obs]** setup values, **[inf]** AI file choice (the setup names it) |
| Time Trial | `laps` = the setup's 1, no AI car (the player alone), the car fixed by the event (the menu already skips the vehicle screen), `time_trial` = the seven generated times of section 5 | **[obs]** |

The quick-play list of the port's menu holds one mode (`Race`, `ss-sandbox/src/menu.rs`), so the other modes are reached through the season only; the end of the race is the same `Career::finish_race` and the board name comes from the event's `GameMode` (`ELIMINATION` has none, `<TRACK>_<SUB>_TIMETRIAL` has). `tests/modes_flow.rs` walks the menu keys to event (0, 3) (Elimination, Downtown A) and (3, 1) (Time Trial, Docks C), builds the options, runs the real sim, hands the outcome to `Menu::finish_race` and checks the results screen **[obs]**.

### 4.2 The HUD

**The data [obs].** `GameModeHUDs/<mode>.params` has five camera sections (Bonnet, Bumper, Chase, two split-screen ones) with an `Enable <name> Element` flag and an X/Y per element, registered by `0x7cdd20` over the table `0xd38e20` of 16 names (Action, Combo, Lap, Position, Score, Opponent Score, Timer, Target Time, Target Player, Lives, Elimination Position, Elimination Countdown, Distance Driven, Target Distance, Multiplier, Large Score).

| File | Elements enabled in Chase | Power bar |
|---|---|---|
| `quickrace` | Action, Lap, Position | on |
| `elimination` | Action, Position (the lap is on only in Bonnet) | on |
| `timetrial` | Action, Position, Target Time, Timer | **off** |

No section of any of the 11 HUD files enables `Elimination Position` or `Elimination Countdown`. The positions the Time Trial file stores for them are unused.

**The movies [obs].** `cEliminationTimerElement` and `cEliminationPositionElement` hold their commands as named objects (`ElimTimerShow`, `ElimTimerSetTime`, `ElimTimerSetState`, `ElimPosSetCurrentPos`, `ElimPosSetTargetPos`..., the names are plain strings at `0xbd2478..0xbd25ec`), and `dialsinfo.gfx` defines the matching functions, but its `Dials_Info` clip places no `mc_elimTimer`, `mc_elimPos` or `mc_countdownTimer`: the placed named clips are `action_msg_score`, `mc_largeScore`, `secondaryScore_msg`, `mc_timeTrialTarget`, `mc_AIName`, `mc_largeTimer`, `mc_nemesisMultiplier`, `lapcounter` and `posIndic_current`. The Elimination elements therefore draw nothing in this build and are not fed; the `Timer` element does have a clip (`mc_largeTimer`, section 5.1). The Target Time element (`SetTargetTime(text)`, `TimerTargetShow`, `SetTargetTimePositionOverride`) exists and its label placeholder `TEXT_TARGET` reads "TARGET" in the English table.

**The Elimination countdown is the race-ends overlay [obs].** The HUD feed `0x4c5760` has an Elimination path (`0x4c592f`, taken when neither of the two countdown components, ids 8 and 7, is active): it reads the remaining time `+0xc` of the elimination output (component 5), takes `ceil` (`0x7569b0`), skips the value -1.0 (`0xba0d54`, no window yet) and otherwise sets the label `TEXT_ELIMINATION_IN` (`0x55baf0`), turns minutes and milliseconds off (`0x55c420`, `0x55c480`) and posts HUD message 2 with the value to the timer overlay (`0x55a890` -> `0x559220` -> `0x55ca60`). The overlay is `ui/hud/timeroverlay.gfx`: `0x55ca60` sends the label once (`SetTimerString`), then `SetRaceEndsSec(seconds)` when the whole second changes, and, when the value drops to the threshold `+0x4c4` (10 s, set by the constructor `0x55bd20` at `0x55c16c`), `PlayElimCountAnimation` if the element's Elimination flag `+0x4ca` is on (`EnableFlashAnimation` otherwise; `0x55c380`). The movie's functions are anonymous members of the root assigned by name (`ShowRaceEnds`, `HideRaceEnds`, `SetTimerString(zTitle)`, `SetRaceEndsMin/Sec/Mill(zCount)`, `SetMinutesEnabled`, `SetMillisecondsEnabled`, `PlayElimCountAnimation`, `EnableFlashAnimation`). The flag `+0x4ca` is set by `0x55c8b0`; who calls it with true is not traced **[?]**, the port sets it for the mode **[inf]**.

**The port.** `ss_hud::feed` has `CHASE_ELIMINATION` (lap hidden through `LapHide`), `CHASE_TIME_TRIAL` (target time on, power bar not shown, positions of the file), `HudMovies::attach_overlay` / `set_countdown(label, remaining)` (the sequence above, in the same order), `set_target_time` and `set_localizer` (the movies' `TEXT_...` placeholders through the string table). `ss_sandbox::hud::HudLayer::for_mode` picks the layout from the event's mode; `update_sim` feeds the countdown from `Sim::elimination` and the target time (the time to beat, `time_trial[1]`) from the generated times. Checked on the CPU rasteriser (`race_hud` example, MODE=elimination|timetrial, 1280 x 720) **[obs]**: with 25 s left the overlay shows "25" in its top-centre backing, with 7.3 s left the red count digit "8" (ceil); the label text is set (the movie holds "ELIMINATION IN") but is not visible in these frames **[?]**. Choices: the clock format `%.2d:%.2d.%.2d` is the exe's for time scores (`0x485c30`), the HUD's own is not read **[inf]**; the Time Trial position shows the place the current race time would take among the generated times, ending as the real place **[inf]**.

**Limits.** `HudLayer` is drawn by the offscreen path (`--png --hud`, `offscreen.rs`) and, since C34, by the native and web loops through `HudLayer::frame` (docs/43 section 9); the loops' layouts are verified on the CPU rasteriser from a live `Sim` (`tests/hud_loops.rs`, `check_c34_hud_loops.py`), not in a window **[obs]**. The "eliminated" message is not in the HUD: the only `eliminated` string is the sound event, and message `0x7b` of `0x4c59d0` is `TEXT_CRASHED` for another component **[obs]**. The race time of a Time Trial is fed to the `Timer` element (`mc_largeTimer`, section 5.1) **[obs]**; the best lap is not fed.

### 4.3 The sounds

`0x4bbf80` runs each frame for up to two local players. For the player's elimination output it keeps `edi = -1`, then: if `trunc(prev)` (`+0x10`, the remaining time of the previous frame, copied at `0x444538`) is at least the current remaining time `+0xc` and `prev` is above its truncation, a whole second was crossed and `edi = trunc(prev)`; if `now > 10.0` and `prev < 1.0` a window just opened and `edi = 0`. With `edi` in 0..10 the cue depends on the warning state 2 (in the zone) of any local player **[obs]**:

| Seconds crossed | In the zone | Outside the zone |
|---|---|---|
| 10 | `Menu/Elimination/danger` | none |
| 6..9 | `warning_beep1` | none |
| 3..5 | `warning_beep2` | `counter` for 1..5 |
| 1..2 | `warning_beep3` | `counter` |
| 0 (window opened or just ended) | none | `eliminated` |

The six events are in the front-end bank (`out/audio-events/menu.tsv`). `ss_modes::sound::cue` is the port; `Sim::take_sounds` returns the events owed to the human and the native loop plays them with `NativeAudio::play_event` (Windows with the `audio` feature; not run here, headless). The web loop does not play them yet. Measured on the real sim for an undriven human (`modes_flow.rs`): `eliminated` at tick 180 (the window opens), then `danger`, four `warning_beep1`, three `warning_beep2`, two `warning_beep3` one second apart, `eliminated` on the fire frame, tick 3787 (60.03 s after the start) **[obs]**. The cue at the start and the second one at the end are what the decoded logic gives (the output's first `+0xc` is not read, the port starts it at -1) **[inf]**.

### 4.4 The car's end

**[obs]** `0x8bc620` (called for a racer whose elimination output `+5` is set) writes `+0x1865 = 1` and the point `+0x187c..+0x1884` = the car's position (`+0x175c..`) + (1, 0, 0) x 2.0 (`0xd1f9a0..0xd1f9a8`, `0xbc4e78`). The control-mode selector `0x8c0e30` tests `+0x1865` before every other state and, when set, selects control mode 1 with that point (`0x8c116d`, `0x8c1197`) **[obs]**; that mode 1 drives the car to the point, whoever drove it, is how the port reads it **[inf]**. The vector `0xd1f9a0..0xd1f9a8` is (1, 0, 0) in the file and its readers are `0x8bc620`, `0x53fbe0` and `0x89ddd0`; the functions that take its address (`0xa1d6e6`...) were not read for writes **[?]**. It is not removed, hidden or exploded by this call; the effect of mode 1 in the controller `0x8cd730` (stop on the point, speed) is not decoded **[?]**. The DangerState component `0x444a30` is a separate effect: with `Use EliminationTimer` (on in `elimination.params`) it raises its danger flag while the player's elimination state is 2 and fades a level in over `Danger Fade In` (5 s) and out over `Danger Fade Out` (1 s) **[obs]**; the consumer of that level (a screen effect) is not traced **[?]**.

Port **[inf]**: an eliminated AI car or the eliminated human gets the full brake with the sticky stop (`Controls::handbrake`, the `+0x4c` flag) from the frame it goes out (`AiCar::halted`, `Sim::halted`); plain braking reversed the car after it stopped (11.6 m/s ten seconds later in the first test), the sticky stop holds it (under 3 m/s) **[obs]**. The camera when the player is out, and the ranking of an eliminated car, stay as section 7 says.

## 5. Time Trial: the places come from generated times

The mode has `Max players = 1` and `Fill remaining slots with dummy players = true`: the human drives alone and the seven other results are numbers. `0x79cae0` reads the player's DCB for the mode (`0x7d7b50` on the object at `+0x988`, or `0x78cca0` on `+0x9a8` when the object's first field is 2) and the episode modifier at `+0x9a4`, adds them (the log line "Skill = %.3f, (Player DCB = %.3f + EpisodeModifier = %.3f)") and calls `0x78d110`, which fills eight floats **[obs]** (bytes locked by the check):

| Entry | Value |
|---|---|
| 0 | -1 (the human's slot) |
| 1 | `Time to beat in Season Mode` of the track overlay (`002;` in `RaceSetupOverlay/DCB/TimeTrial`) |
| 2..7 | time to beat + `share(i)` x `Time difference for last AI vs DCB`(skill) + `random[0,1)` x `Time trial max randomness` (0.5 s) |

`share(i) = clamp((i/7 - (i-1)/7) x 0.5 + (i-1)/7, 0, 1)`, that is 0.214, 0.357, ..., 0.929; the curve is the 10-sample piecewise-linear table `56 53 50 ... 29` over `[0, 1]` evaluated by `0x579220`; the random generator is the engine's at `0xd368c4` (docs/44). `0x79ca40` stores the eight as `{index, 0, time}` records. The human's place is its rank among them.

The overlay of an event is `gamelogic/tracks/<track>/params/racesetupoverlay_<subtrack>[<variation if 2 or more>].params`; the 11 events have one each, with the same curve and randomness, and times to beat of 69, 70, 77, 81, 85, 88, 89, 95, 98, 109 and 114 s **[obs]** (`tests/real_data.rs`).

Port: `ss_modes::timetrial` has `Curve` (the `0x579220` port), `ai_times`, `place` and `order`; `Career::finish_race` then pays the credits of that place and writes the `<TRACK>_<SUB>_TIMETRIAL` board with the lap time (`tests/time_trial.rs`: the autopilot drives Graveyard B alone in a Truck_02, 138.07 s against a time to beat of 114 s, place 5 of 8 with the test's generator). **The skill [obs, Z32].** `[RaceSetup + 0x9a4]` is written once, by `0x47c340` in the event start `0x47c0e0`, from the event's getter `0x772ac0` -> `0x7750f0` -> `0x772620`: the `DCB Values per Episode` entry (`ui/logic/seasondcbinfo.params`, 0.55 for episode 0 to 0.70 for episode 11) at the index `0x7750f0` takes from a table of the season object (`[obj + 4 + episode * 4]`, bounded by the count at `+0x38`, the episode itself when out of range), clamped to the twelfth entry by `0x772620`. That the table is the episodes' play order is read from its use, no writer was traced **[inf]**. The other writers (`0x78e32c`, `0x78eea8`) reset and copy it. `0x79cae0` adds the profile's DCB (`0x7d7b50` on the setup object `+0x988`) to it and passes the sum to `0x78d110`. `ss_sandbox::mode::options` does the same with `Profile::dcb[3]` (`TimeTrialDCB`) and the DCB table; as the sum is over 1 for any profile DCB above 0.45 the curve is read at its last sample (29 s) in practice **[inf]**. The random term uses the port's generator seeded by the event, because the exe's state at that moment is not reproducible: the seven times are exact only without it **[inf]**.

**Missing**: a tie with a generated time is resolved as a win for the human **[?]**; the self-firing powerplays of the mode and the pre-race "Target Times" screen. Goals, medals, ghost and the hardcore flag are settled in section 5.1: the exe has none of them.

### 5.1 Goals, medals, lap clock, ghost and hardcore powerplays (B33)

**No medals by time [obs].** The executable holds no string with `medal`, `silver`, `bronze` or `time goal` (`check_b33_modes_rest.py` searches the whole image) and one `gold`, the label of a season event tile (below), and the single goal key it registers is `RaceSetup/LapTimeGoals/Goals Enabled` (`0xc1129c`, registrar `0xb7caf0`) into the cell `0xd7ed2c`. That cell has the registration and one default writer (`0x7931e9`) and no reader, so the `true` of `timetrial.params` changes nothing. The three values (`Bronze time goal` 100, `Silver` 90, `Gold` 80 s) exist in one resident overlay, the file `64930ef3.txt` = `gamelogic/tracks/docks/params/racesetupoverlay_f.params` (1 lap), sub-track F of Docks, which none of the 72 season events uses; the exe has no key for them. A medal by time has therefore nothing to be wired to: the result of a Time Trial is the place among the generated times, the credits of that place, the board `<TRACK>_<SUB>_TIMETRIAL` and the unlocks, all already in `Career::finish_race`. The personal best is the board entry itself (`TEXT_PRE_RACE_OBJECTIVE_PERSONAL_BEST`, `TEXT_BEST_TIME_TITLE`, `0x7d6770`). **The only gold is a place.** The tile of an event in the season menu takes its state label from `0x4dd040`: `locked` (`0x7794b0`, the event's lock byte `+0x138`), else `gold` when the event's finishing position `+0xf0` is 0 (first place), else `new` when it was never finished (`-1`, `0x7794d0`), else `unlocked`; the `locked` shown for some unplayed events through the flags `+0x139` and `+0x140` (`0x47a6f0`) is not read to the end **[?]**. `ss_career::profile::Tile` and `EventResult::tile(locked)` give the four labels from the stored position (the menu does not draw them yet).

**The pre-race screen [obs].** `0x7d5d70` picks its title from a mode word at `[screen + 0x194c]`: `TEXT_TARGET_TIMES_TITLE` for 1 and 4, `TEXT_TARGET_SCORES_TITLE` for 3 and 5, and lists the generated results of the event with the helper line `TEXT_PRE_RACE_TIME_TRIAL_CAR_HELPER` for the fixed car. Which game mode owns each word is not read **[?]**; the screen is not ported.

**The lap clock is the Timer element [obs].** Z32 wrote that the `Timer` element has no clip; it does. `cTimerElement` (vtable `0xbd1488`) drives `mc_largeTimer` of `dialsinfo.gfx` (text fields `txt_largeTimerMin`, `Sec`, `Mill`) through `LargeTimerShow`, `LargeTimerPositionOverride(x, y)`, `LargeTimerSetMins`, `LargeTimerSetSecs` and `LargeTimerSetHundreths` (the names lie in the run `0xbd13fc..0xbd1478` before the vtable; the setter `0x56a130` queues the three numeric calls, only when a value changed, and slot 5 clears it). The value comes from `0x5596f0`: minutes `trunc(t) / 60`, seconds `trunc(t) % 60`, hundredths `trunc(frac(t) x 100)` (`0xbc3c84`). The HUD feed `0x4c5110` calls it for the laps output's `+0x3c` (the label of the 2D path is `TEXT_TIME`), or for the countdown when the element's flag `+0x95` is set (the `Is Timer Using Countdown` setting **[inf]**); the same feed sends the output's `+0x54` to the target-time element (`0x5597f0`) **[inf]**. `timetrial.params` enables the element in Bumper and Chase at (0.6257812, 0.8476563) and (0.6656249, 0.1921875); `Show Race Time In 2D` is false everywhere. That `+0x3c` is the race time is read from the label and from the feed only; no writer of the output field was traced **[inf]**. The movie draws the minutes without padding (83.47 s gives "1", ":", "23", ".", "47").

**No ghost [obs].** The only string with `ghost` is `GHOST_RIGID_BODY_SYSTEM_TYPE`, a physics class name.

**Hardcore powerplays are a dead flag [obs].** `Use Hardcore Powerplays` (`0xd6ab37`) is registered by `0x432cd0` and no instruction reads it (docs/46 section 5.11). What the Time Trial file does enable is the self-firing starter (`SelfFiringPowerPlay/Enabled`, the only resident file that does); `ss-powerplay::selffire` ports it and nothing starts it in a Time Trial event **[?]**.

**A quirk of the generator [obs].** `0x78d110` multiplies the random term by the cell `0xd7e7ec`, which is the cell of the Air Revenge key `Air Revenge max randomness`, not `0xd7e71c`, the cell of its own key `Time trial max randomness` (which nothing reads). The 21 overlays that carry both keys hold equal values, so no time changes. `ss_modes::timetrial::ai_times` agrees with the bytes on 500 golden rows (`modes-golden-timetrial.tsv`); `Curve::eval` now associates the product as `0x579220` does (`(next - this) x (x - i x step) x (1 / step)`), a difference of one unit in the last place that the rows showed.

**Port.** `ss_hud::feed::Layout::timer`, `HudMovies::set_race_time(seconds)` (the three calls above) and `CHASE_TIME_TRIAL` with its timer position; `ss_sandbox::hud::HudLayer::update_sim` feeds `Hud::race_time`. Checked on the movie (`the_time_trial_timer_shows_the_race_time`: the texts hold "23" and "47" for 83.47 s) and on the CPU rasteriser (`race_hud` example, `MODE=timetrial`, 1280 x 720, `RACE_TIME=83.47`): "1:23.47" in yellow sits between the position and the TARGET 01:54.00 element at the bottom of the dial, clear of both **[obs]**; no frame was rendered in a window, nor at the other sizes.

## 6. Survival (Nemesis), Air Strike and Air Revenge (N32)

**The question.** Eight season events are Survival, four are Air Strike and five Air Revenge: 17 of 72 events. **What does the executable run in each, which numbers does it read from the files, and how much of it can be ported and checked without the game?** Everything here is read from `analysis/analysis.sqlite`, a capstone disassembly of the file and the extracted parameter files; the one-shot facts are locked by `check_n32_survival.py` (the addresses are instruction-exact there). The functions that take no world are replayed against the original bytes in `tools/vehicle/emu.py` (a few thousand random rows each, `specs/data/modes-golden-*.tsv`, `tools/modes/golden_n32.py`); nothing ran the game.

### 6.1 Result

| Part | State | Mark |
|---|---|---|
| Component order of a logic frame, the table of components and addresses (6.2, 6.3) | decoded | **[obs]** |
| Countdown `0x4454f0`: refill formula, clamp, gates | decoded, ported, 900 golden rows equal | **[obs]** |
| Lives `0x43f6a0`, sudden death, end of the race (`cEndGame` Lives condition and its 1.25 s wait) | decoded, ported, 1,200 golden rows equal for Lives | **[obs]** |
| Score: trucks overtaken `0x823760`, distance `0x823460`, adder `0x84a100` / `0x7afb50` | decoded, ported, 1,000 and 800 golden rows equal | **[obs]** |
| Results column `0x8003a0` / `0x802420` and the seven generated scores `0x78d290` | decoded, ported, 600 golden rows equal for the scores | **[obs]** |
| Trucks: speed block `0x4f1107`, level `0x4ecd50`, pool formulas `0x503040` / `0x502bc0` | decoded, ported, 1,200 golden rows equal for the speed block | **[obs]** |
| Trucks: coordination `0x4e4f30`, pass detection `0x4f0b20`, kinematics | coordination signs and pass order settled and ported (6.15), the trucks drawn on the circuit; kinematics a stand-in (a kinematic convoy on the main route) | **[obs]** / **[inf]** |
| Trucks: barrels, aggression, trigger, model, physics; drones; HUD; audio; intro | structure and parameters documented, not ported (the respot after a wreck is ported, 6.17) | **[obs]** / **[?]** |
| A Survival event run offscreen on `nem_downtown` | done: `ss/ss-sandbox/tests/survival.rs` (6.9) | **[obs]** |
| Air Strike, Air Revenge | the score, the damage, the generated results and the end of the race ported and checked (6.13); the helicopter drawn and moving on the route, its missile waves, the wave points and the power bar of Air Revenge (6.16) | **[obs]** / **[inf]** / **[?]** |

### 6.2 Components and addresses

`GameLogicNew` holds 29 per-player components. Each has an output object whose constructor writes the component's slot number into a global (`mov [global], n`); `[root + 0xa4 + 4 n]` is the component of the player, `[root + 0x80 + 4 m]` an input object. A component's vtable slots 3, 4, 5 are its three phases for a human player and 7, 8, 9 for the others; slot 4 is the update **[obs]** (the root update `0x446a30`).

| Slot n | Global | Component | Vtable | Update | Role in Survival |
|---|---|---|---|---|---|
| 2 | `0xd02bb4` | `cVehicleState` | `0xba7378` | `0x432470` (net `0x432290`, local `0x431f70`) | rider state of the car (6.5) |
| 6 | `0xd03c74` | `cCountdown` | `0xba96b0` | `0x4454f0` | the clock the player races against |
| 8 | `0xd03974` | `cLives` | `0xba8b0c` | `0x43f6a0` | sudden death, lives |
| 9 | `0xd03700` | `cEndGame` | `0xba9034` | `0x442da0` | ends the race 1.25 s after the last life |
| 0xa | `0xd03ab8` | `cRespot` | `0xba7c38` | `0x43c2e0` | `Nemesis Respot System` bypasses the normal respot |
| 0x10 | `0xd03218` | `cVictim` | `0xba7190` | `0x430d30` | wreck count (Countdown Wreck rule, off here) |
| 0x14 | `0xd03970` | `cNemesis` | `0xba6b90` | `0x42d280` | bridge to the Nemesis world (6.7) |
| 0x1a | `0xd03628` | `cScoring` | `0xba68f8` | `0x42abc0` | calls the score kinds below |
| 0x1c | `0xd0348c` | `cRankingManager` | `0xba8594` | `0x43c8a0` | ranks by Score, then Distance Raced |
| input | `0xd02ed4` | `cNemesisInput` | - | filled by `0x4d2330` | the 24-racer view the Nemesis system reads |
| - | - | `cScoreTruckOvertake` | `0xc22d5c` | `0x823760` | score of the trucks passed |
| - | - | `cScoreDistanceRaced` | `0xc22d1c` | `0x823460` | 5 points per 50 m |
| - | - | `cScoreBasic::AddScore` / score manager | `0xc27d88` | `0x84a100` / `0x7afb50` | adds `amount x scale` to the total at `+0x10` |
| - | - | results | - | `0x8003a0` (column), `0x802420` (rows) | points or time, `%d,%03d,%03d` |
| - | - | Survival scores | - | `0x78d290` (called by `0x79cb50`) | the seven other places |

`SplitSecondNemesis` (the trucks and the helicopter; independent of `SSAI`, docs/44):

| Class | Vtable | Update (slot 8) | Role |
|---|---|---|---|
| `cNemesisTruckAIComponent` | `0xbbcf18` | `0x4f1030` | target speed (6.7), `UpdateOvertake` `0x4f0b20`, event handler `0x4f0af0` |
| coordination (manager) | - | `0x4e4f30` | mode 0 / 1 / 2 of each truck, `[block + 8 x truck + 0xb40]` |
| `cNemesisLevelComponent` | `0xbbc8a8` | `0x4ecd50` | level, player-speed adjust; query event `0x4ed1f0` |
| `cNemesisThrowDebrisComponent` | `0xbbcda0` | `0x4efb60` | the barrels |
| `cThrowDebrisPool` | `0xbbf6ec` | `0x502bc0` ready, `0x503040` count, `0x502970` level, `0x503230` exhausted | five pools |
| `cReleaseMechanicSequential` | `0xbbf65c` | `0x500bf0` | which pool throws next |
| `cNemesisTargetPlayerComponent`, `cNemesisTriggerableComponent`, `cNemesisAggressionComponent` | `0xbbcc28`, `0xbbd458`, `0xbbc980` | `0x4ee410`, `0x4f1c20`, `0x4ed430` | who is attacked, when a truck is triggered, lane blocking (parameters only, 6.8) |
| `cNemesisKeyframedPhysicsComponent` | `0xbbd3a8` | `0x4f14a0` | the truck moves keyframed (`NemesisTruck01`), acceleration 50 |
| `cNemesisDemolitionAIComponent` | `0xbbd6a4` | `0x4f3e50` | the seven drones; Survival rule `0x4f2a70`, respot `0x4f2d70` / `0x4f3a80` |
| drone record filler | - | `0x4be250` | engine factor of a drone (6.7) |
| `cNemesisHelicopterAIComponent`, `cNemesisPlayerTriggerableComponent`, `cReleaseMechanicHelicopter`, `cScoreNemesisDestroyed` | `0xbbc4ac`, `0xbbc2bc`, `0xbbf3d8`, `0xc22d3c` | `0x4ea480`, `0x4e7310`, `0x4fe550`.., `0x823580` | 6.10 |

### 6.3 One logic frame

The root update `0x446a30(dt)` adds `dt` to the total clock (`+0x14`) and, while the state word `[root+0x10]` is 6 or 7, to the race clock (`+8`, the clock Lives reads) **[obs]**. Then, for each of the 29 components in slot order and each player, it calls the three phases (`cmp ebp, 0x1d` at `0x446d03`, slots `+0xc`, `+0x10`, `+0x14` of a human player, `+0x1c`, `+0x20`, `+0x24` of the others) **[obs]**. A Survival frame therefore runs Countdown (6), Lives (8), EndGame (9), Nemesis (0x14), Scoring (0x1a), Ranking (0x1c) in that order **[obs]**; the world step that moves the trucks and counts the passes runs before the logic **[inf]**.

```mermaid
flowchart TD
  W["world step: trucks move, UpdateOvertake counts passes"] --> C6["6 Countdown: remaining -= dt, + award per new truck, clamp 0..3600"]
  C6 --> L8["8 Lives: countdown at 0 begins sudden death; a wreck in sudden death takes the life"]
  L8 --> E9["9 EndGame: out of lives, wait 1.25 s, finish"]
  E9 --> N14["0x14 Nemesis: trucks passed += new passes, sudden death flag to the trucks"]
  N14 --> S1a["0x1a Scoring: trucks overtaken, distance raced -> score"]
  S1a --> R1c["0x1c Ranking: Score, then Distance Raced"]
```

### 6.4 The countdown (`cCountdown`)

The registrar (`0x445870`) maps `Logic/Countdown/*` to `0xd6bc44` (Enabled), `0xd0b7e0` (Initial Countdown), `0xd6bc45` / `0xd0b7e4` (Wreck: seconds per victim), `0xd6bc46` / `0xd0b7e8` / `0xd0b7ec` / `0xd0b7f0` (Truck Overtake: seconds, reduction, round-up), `0xd6bc47` / `0xd0b7f4` (Barrel Pickups reward), `0xd6bc48` / `0xd0b7f8` (Nemesis Destroyed reward). The image holds 600 s and a round-up of 5; the Survival setup sets 45 s, 10 s, 0.9 and 1 **[obs]**. A fifth reward (`0xd0b7fc`, 5 s, no tweak) is added for a second flag of the Nemesis-destroyed loop **[obs]**.

Per frame, when enabled (`0x4454f0`):

1. `previous = remaining`; nothing more unless the state word is 6.
2. `remaining -= dt`. `Wreck`: `+ victims x seconds` (off in Survival).
3. `Truck Overtake`, skipped while Lives reports sudden death (`+0x19`): `total += max(delta, 0)` where `delta = record+0x30 - record+0x34` of the player's 0x58-byte race record; if `total > highest`, `remaining += award x (total - highest)` with `award = round_up(ceil(seconds x reduction^(total-1)))`, then `highest = max(highest, total)` (`0x4455ee..0x445650`). `0x757bb0` is the C library `pow`, `0x406430` `ceilf`, `0x7567e0` `cvttsd2si`; the round-up is `v + (r - v mod r)` when `v mod r` is not 0 **[obs]**. The count `total` of one frame pays all new passes of that frame with the award of the **last** one.
4. `Barrel Pickups` and `Nemesis Destroyed` rewards (off in Survival).
5. Clamp to `[0, 3600]` (`0xba96a8`).

The award for the n-th truck passed (round 1) is 10, 9, 9, 8, 7, 6, 6, 5, 5, 4, 4, 4 for n = 1 to 12, 3 for n = 13 to 16, 2 for n = 17 to 22, then 1 **[obs]** (`truck_award_table_follows_the_ninety_percent_decay` locks the first twelve). The first eight trucks give 60 s in all, the first sixteen 89.

### 6.5 Lives, sudden death and the end

`cLives` (`0x43f6a0`) reads `Logic/Lives` (`0xd6b5b4..0xd6b5b8`, `0xd08f34` starting lives, `0xd08f38` maximum sudden-death duration). Each frame, when enabled and the EndGame output (`+8`) is not set **[obs]**:

1. With `Disable Component When Countdown Time Left` (`0xd6b5b6`, **true** in Survival): the gate flag `+0x18` is set; when the countdown's remaining time is `<= 0` and its previous value was `> 0`, **sudden death begins** (`+0x19` and `+0x1a` set, the second for that frame only); while the countdown is above 0 the component returns here and nothing below runs. A maximum duration above 0 (`-1` in Survival) would end the race when its timer runs out.
2. A **wreck** costs one life when the race clock is above 1.0 s, the rider state (`cVehicleState` output `+4`) is a wreck state (`0x431a20`: 1, 2 or 3), the previous state was not, and the Respot output `+0xe` is clear (`0x43f7ac..0x43f7f1`).
3. `lives <= 0` sets `+6` (out of lives, never cleared) and, with `Show DNF If Out Of Lives`, `+5`.

So **running out of time does not end Survival**: it begins a sudden death in which the next wreck ends the race. A wreck before that costs nothing in lives (the level loses three, 6.7). `cEndGame` (`0x442da0`) ends the race for the Lives condition: `0x442810` reads the Lives output `+6`; the wait of `0x442590` (1.25 s here) arms a pending timer (`+0x38`), decremented by `dt` each frame, and the race finishes when it goes below 0 (`0x442e02..0x442e1e`) **[obs]**. The other flags in the Survival file are inert: `End Condition Countdown` is false, laps are off (42 laps are never run out), and `End Condition When Player is 1st` is true but `0x442700` needs the session byte `+8` of `[0xd64e40]`, which the teardown code clears (`0x460ee5`, `0x47ea0b`, `0x784989`, `0x7ff92d`) and a getter exposes (`0x7d5530`), plus the race clock past 10 s and rank 0: **[inf]** it is the network flag, so the condition belongs to online play.

Rider states (log strings `0xba7468..0xba75d0`, change `0x431d90`): 0 `ONTRACK`, 1 `CRASHING`, 2 unnamed (a respot started in phase 6, held 0.5 s before 3), 3 `PERFORM_RESPOT`, 4 `HIDING`, 5 `NOUPDATE`; state 5 is also where a car goes when its lives are out (`0x43212c..0x432168`) **[obs]**. State 1 begins when the vehicle's crash machine leaves state `0x1d` and ends when `cRespot` starts a respot (`[ebp+0xc]` of the local update `0x431f70`); the machine, its transitions and what starts the respot are in 6.17 **[obs]**. The respot output `+0xe` that the Lives rule tests is the wrong-way respot flag (`0x439e88`), not a busy flag.

### 6.6 Score, results and the seven other places

Scoring is `cScoring` (`0x42abc0`) calling the score kinds whose group is enabled in `Scoring/*`; in Survival only two are, `TrucksOvertaken` and `DistanceRaced` (everything else says `Score enabled = false`) **[obs]**.

- `cScoreTruckOvertake::Update` (`0x823760`): when the player's total of trucks passed `n` (input `+0x38`) exceeds the last counted, `fresh = n - last`, `factor = (n - 1) x PerOvertake + 1`, `score = Base x fresh x factor` in x87 single precision, with `Base` 5,000 and `PerOvertake` 0.1; `trunc(score)` is stored in the output (`+0x6c`) and the float goes to `AddScore`. The first truck is worth 5,000, the second 5,500, the n-th `5,000 + 500 (n - 1)`; there is no cap (`Maximum Multiplier` 4 and the `Combo` group have no reader on this path; `cScoreBasic+0x28`, the combo, is 0 for this kind, so the multiplier is 1) **[obs]**.
- `cScoreDistanceRaced::Update` (`0x823460`): every `Every Y Meters` (50) of the record's distance (`+0x44`), `Earn X Score` (5) per whole step **[obs]**.
- `AddScore` (`0x84a100`) multiplies by the combo level + 1 when a combo is attached, and the score manager (`0x7afb50`) adds `amount x scale` to the total at `+0x10`, `scale` being 1 with `Score scale for last position` 1 and `Score scale added every second` 0 (the Survival values) **[obs]**.

Ranking keys Score (enum id 8) then Distance Raced. The results screen reads the keys in order (`0x8003a0`): Total Race Time (id 2) selects the time column, Score or no key the points column; the points are written `%d,%03d,%03d` / `%d,%03d` / `%d` (`0x80253f..0x8025c4`). Survival and Air Strike therefore show points, Air Revenge and the races time **[obs]**.

The mode has `Max players` 1 and fills the other slots, as Time Trial does. The seven other scores come from `0x78d290` (called by `0x79cb50` with the current episode): the overlay of the track holds two tables, `DCB/Survival/Scores1` (apply to the first episode of the track, but are used for **every** episode but the second) and `Scores2` (episode `Episode where this scores apply`); the second table is copied over the first when the episode matches; entry 0 is the human's slot; entries 1..7 are `ftol(rand x 2000 + table[i])` cut to hundreds, with `rand` from the engine's generator (`0x576540`, the generator of docs/44). The overlays list the same two episodes as the season (nem_downtown 4 and 10, nem_graveyard 9 and 10, nem_storm 2 and 11, nem_warehouse 5 and 8) and the tables run from 110,000 down to 10,000 (first table of nem_downtown) **[obs]**. The result is written on the `NEMESIS` board as points (docs/49 section 5c). A tie with a generated score goes to the human in the port **[?]**.

### 6.7 The trucks

**The convoy.** `Selection0..7` of the setup are `TruckTemplate.params`, `Selection8..14` `DemolitionTemplate.params`, 15..23 `None`; the number of trucks is counted by `0x790c70` as the selections whose name contains `Truck` (8) **[obs]**. `Nemesis/Demolition/<k> Initial distance from racing line` has 24 entries (50, 100, ..., 400 for the trucks 0..7; 300 to 600 for the drones 8..14; 650 to 850 for 15..23) **[obs]**; read as metres ahead of the player's start along the racing line, so that the first truck is 50 m ahead **[inf]**. The tracks are circuits of 1,459 to 1,903 m (docs/44), so each lap meets the convoy again.

**Speed (`cNemesisTruckAIComponent`, `0x4f1107..0x4f119c`)** [obs, 1,200 golden rows]: the truck's target speed, stored at `+0x58` and written to the vehicle record (`+0x21c`), is by mode: 0 `Drive Speed` (60); 1 `Drive Speed x clamp(level x 0.075 + 1.0, 0, 1.3) x scale`; 2 `Slowdown multiplier` (0.6) `x Drive Speed`; then `x 1.15` (`0xd15d80`) when the level event reports sudden death. `scale` is the level component's output `+0x20`: `(1 - f) x 0.9 + f x 1.3` with `f = clamp((mean player speed - 100) / 60, 0, 1)`, the speeds in mph (`0x4ed0b0..0x4ed0fa`). The unit of `Drive Speed` is not read; mph is **[inf]** (the 60 mph cruise of the rolling start and the unit of the player-speed blend).

**Level (`0x4ecd50`)** [obs]: with only `Trucks Overtake` enabled, `level = trucks passed x Level Increase Per Overtake (1) - levels lost`, clamp `[0, 1000]`. A player wreck takes `Levels To Lose When Player Wrecked` (3) at most every 3 s (`0x4ecf8a..0x4ecfe1`; the player flags it tests are **[?]**). The level event hands `int(level)`, the sudden-death flag and the scale to the trucks and the pools.

**Coordination (`0x4e4f30`)** writes the mode of each truck: 1 (speed up) or 2 (slow down) from the circuit distances (the table `[arg1+8]` of link starts plus the position on the link, wrapped by the 0.25 / 0.75 test) to the humans and to the other trucks, against `0xd71d48` (a tweak without a default in the image, 0 **[inf]**), `Far Distance (FROM PLAYER) for accelerate` 150 m (`0xd155a8`) and `Distance (FROM OTHER NEMESIS) to stop accelerating` 170 m (`0xd155b0`) **[obs]**. The signs are settled in 6.15: a truck with a human within 150 m behind it speeds up unless another truck is within 170 m ahead of it; with no human that close it slows down unless another truck is within 170 m behind it **[obs]** (`Convoy::modes`).

**Passing (`UpdateOvertake`, `0x4f0b20`)** [obs structure]: for each human, unless the truck's pause `+0x180` is running (1 s after a count), it computes the circuit position of the player and the truck, wraps them with the 0.25 / 0.75 test and tests whether the player is in a 20 m zone (`0xba60e8` over the circuit length) ahead of the truck's rear, the half nearer than 10 m being the "front" half; leaving the zone with the truck behind the player is a pass: if the truck's index is `(last + 1) mod 8` (6.15) it is an **Overtaken Truck** (`record+0x30 += 1`), otherwise an **Undertaken Truck** (`record+0x34 += 1`), both set the pause. The Countdown, `cNemesis` and the score read `record+0x30 - record+0x34` as the passes of the frame, which only holds if both counters are cleared every frame (the record carries a per-frame event count at `+0x20`) **[inf]**. The port tests the 20 m zone and the order rule, with no lateral test (6.15) **[inf]**.

**Attacks** [obs structure, not ported]. A truck throws barrels from a dropping position (`X 0, Y 3.125, Z -3.828`) through five pools, in order: blue AoE barrels, red death barrels (`Instant Kill on Contact`), their two sudden-death twins, and a missile pool. A pool's number to throw is `clamp(ftol(level x Increase Rate) + Initial Amount, 0, Maximum)` (`0x503040`; AoE 3, +1 per level, max 6; death 1, +0.6, max 8; sudden-death death 8, +2, max 16; the others 0), and the interval between throws `max(Minimum, Initial - level x Decrease)` (`0x502bc0`; AoE 0.3 - 0.025 per level, min 0.2; 0.3 for the others), the minimum in sudden death. A pool's level is the level, or in sudden death 1 once a level has been gained since it began (`0x502970`). The `Sequential` mechanic (`0x500bf0`) takes the first pool whose Sudden Death flag equals the mode's and that has not thrown its number, waits `Wait Time for Pool Switching` (0.5 s) when it changes pool, and when no pool is left sends the truck's untrigger event. The detonation times are 2 s (+3 variance) and 6 s (+1) for the barrels, 5 s in sudden death. `Target player rank` 0, `Closest player`, range 175 m (300 m in sudden death), no-target zone 70 m, `Check timer` 2 s, `Min Time Before Triggerable` 5 s, `Warn player 1 s before trigger` are the parameters of who is attacked and when **[obs]**; their code (`0x4ee410`, `0x4f1c20`) is not read.

**The drones.** Seven drones (`Musclecar_Drone`, `DemolitionTemplate`) follow the racing lane (docs/44) with the Survival rule of `0x4f2a70`: its mode 0 targets 1.1 times the human's speed, mode 1 1.15 times and mode 2 0.85 times the speed of the truck it tracks (`0xd15fa0..0xd15fa8`), the mode coming from gaps of 50, 80, 90 and -50 m (`0xd15fb4`, `0xd15fb0`, `0xbc4a50`, `0xd15fac`) **[obs]**; which gap is which is **[?]**. The record filler (`0x4be250`) also sets their engine factor when the game mode type is 3: the speed of the nearest other vehicle (squared distance below 1e8, speed x 2.23741) divided by `[[vehicle+0x100]+0x60]` with `MGF/nemdrones/Enable drone match speed with nearest truck` (default on, `0xd11b5c`), else the tweak `speedmultiplier` 0.9 (`0xd11b54`) **[obs]**. The `Respot ...` tweaks of `Nemesis/Demolition` (`0xd36e48..0xd36e68`) are clamped copies with no reader; only `Min time between respots`, `Enabled self destruct` and `Self destruct on humans?` are read (`0x4f3a80`, `0x4f3e50`) **[obs]**.

### 6.8 What the files hold

| File | Groups | Settings | Notes |
|---|---|---|---|
| `gamelogic/gamemodes/nemesis.params` | 339 | 1,370 | `Selection0..23`, 24 initial distances, 24 `Scoring/*` groups, the tutorial lessons |
| `gamelogic/nemesis/trucktemplate.params` | 86 | 352 | 8 trucks; also `truckmultiplayer` (325), `trucksplitscreen` (269), `tutorialtemplate` (338) |
| `gamelogic/nemesis/demolitiontemplate.params` | 84 | 325 | the drones: vehicle `Musclecar_Drone`, skill 1.0 to 1.0, `Nemesis_Drone_Explosion_P` |
| `gamelogic/nemesis/helicoptersurvival.params`, `helicopterrevenge.params`, `helicoptertemplate.params` | 86, 87, 28 | 325, 358, 89 | 6.10 |
| `gamelogic/nemesis/nemesistruckphysics.params` | 5 | 55 | the keyframed truck (47 settings extracted in `analysis/nemesis-truck-registry.tsv`) |
| `gamelogic/tracks/nem_*/params/racesetupoverlay_a.params` | 24 (9 for `nem_training`) | 127 to 128 (30) | two Survival tables of 8 scores, `Best Score Nemesis Trucks` 500,000, randomness 2,000, `Nemesis/Intro` (offset -50, height 4, speed 1) |

Arrays: the 21-sample graphs of the release mechanic and of `MissileDamageVsSpeed` (all flat in the truck file: 3 missiles, 1.5 s between salvos, 50 m between groups), the 24 initial distances, the 2 x 8 Survival scores. `nem_training` has no season event and no Survival table.

### 6.9 The port and the offscreen trial

`ss_modes::survival` has the components above (`Countdown`, `Lives`, `TruckScore`, `DistanceScore`, `PlaceTables`, `place_of`, `rider`), `convoy` the speed, level and pool formulas and a kinematic `Convoy` (trucks as points on the circuit, speed by mode with acceleration 50 mph/s **[inf]**, crossing test), `run::Survival` the frame order of 6.3 fed by a `Frame { dt, distance, speed_mph, state, respot_busy, racing }`, `results` the column rule and the point text. The golden tests replay the original bytes (`tests/golden.rs`: Countdown 900 rows, Lives 1,200, truck score 1,000, distance score 800, truck speed 1,200, places 600; every field of the output, floats bit for bit), `tests/survival.rs` runs the real parameter files (countdown 45 s then sudden death at 45 s without passes, no life lost by a wreck before it, the wreck of sudden death ends the race after the 1.25 s wait, 30 s at 90 mph pass the convoy and fill the level).

`ss/ss-sandbox/tests/survival.rs` drives `nem_downtown` A with the autopilot (`AiOptions { count: 0, drive_player: true }`, laps 42), places the eight trucks 50 to 400 m ahead, feeds `Survival::update` every racing tick with the sim's distance and speed, injects a one-second wreck five seconds after sudden death begins, then places the score among the seven generated ones and calls `Career::finish_race` **[obs]**:

| Measure | Value |
|---|---|
| Trucks passed when the race ended | 12 |
| Sudden death begins | 118.0 s of race time (45 s of countdown plus the awards) |
| End of the race | 124.3 s (5 s of the test's delay, 1.25 s of wait, one frame) |
| Points | 93,455 (the sum of `5,000 + 500 (n - 1)` for n = 1..12 is 93,000, plus the distance score) |
| Place among the generated scores | second (0-based 1), 40 credits, a `NEMESIS` board entry |

The autopilot is faster than the trucks (24 to 31 m/s once they speed up), which makes the trial a check of the rule chain, not of the difficulty; the trucks have no collision, no barrels and no respot, and the wreck is injected. The first version of this table (49 trucks, 834,635 points) included phantom passes, see 6.14; the table was measured again with the convoy drawn and the rules of 6.15 (before them: 22 trucks, 227,055 points, first place).

### 6.10 Air Strike and Air Revenge

Both modes have no trucks (`Selection0` is the helicopter template, 1..14 none), `Logic/Nemesis` on, and the same countdown / lives / EndGame components with other flags. Differences with Survival, from the three setup files **[obs]**:

| Key | Survival | Air Strike | Air Revenge |
|---|---|---|---|
| Countdown | on, 45 s, trucks refill it | off (60 s unused) | off |
| Lives | 1, sudden death gate on | 3, no gate (a wreck costs a life at once), damage-critical message on | off (starting lives 3 unused) |
| End conditions | Lives | Lives, Nemesis Destroyed | Nemesis Destroyed |
| Wait before ending | 1.25 s | 2.0 s | 0 |
| Ranking | Score, Distance Raced | Score, Total Race Time | Disqualified, Total Race Time |
| Respot | Nemesis respot system | normal | normal |
| Scores | trucks, distance | helicopter destroyed (5,000 base, +100 % per kill, 20 s timer), missile waves | helicopter destroyed |
| Power bar | on | off | on |

**The helicopter** (`cNemesisHelicopterAIComponent`, `0xbbc4ac`, update `0x4ea480`, reset `0x4e8da0`, event handler `0x4e7b70`) is a state machine over the AI links; `SetState` logs `Changing States To %s` (`0x4e8740`). The names are read from the switch at `0x4e7a20` (jump table `0x4e7a70`) **[obs]**: 0 `Disabled`, 1 (unnamed; the intro: the helicopter is placed on the leader's link `Intro/Start Offset` -50 m behind, height 4 m, `cNemesisIntroEvent`), 2 `Triggerable` (no motion), 3 `FindingRaceLeader`, 4 `BombingRaceLeader`, 5 `TravellingOnHelicopterOnlySpline`, 6 `WaitingForPlayerAtLink`, 7 (unnamed), 8 `FlyAway`. The names, the handler table (`0x4ea7c8`, one handler per state) and the 2 s of `FlyAway` are locked by the check; the helicopter decode of this section was done by a sub-agent with the same tools and everything below that the check does not lock is a **single reading [inf]**. Transitions: trigger flag from state 1 or no link to 4 (`0x4e8980`: put on the target's link, 10 m ahead); 3 to 4 when it shares the target's link (`0x4e9f2b`); 4 to 7 when `0x4e7ee0` holds (`0x4ea24a`); 5 and 6 back to the previous state when `0x4e7f60` holds; any state but 5 and 8 to 5 when a helicopter-only link is found (`0x4e82b0`); 8 to 0 after 2 s (`0x4ea697`). The entry points of 2, 6, 8 are not among the four `SetState` callers and the six inline stores **[?]**. Parameters (Air Strike): vehicle height 6 m, look ahead 60 m, find-race-leader distance 35 to 85 m, raining-death distance 50 to 100 m, follow-lead 90 to 140 m, triggerable start height 60 m, waiting look-ahead 40 m / re-activation 100 m **[obs]**.

**Damage** (`cNemesisPlayerTriggerableComponent`, `0xbbc2bc`, update `0x4e7310`, events `0x4e7140`) **[obs]**: `HelicopterLife` 16; a level-1 powerplay hit adds `DamageForLevelOnePowerplay` (1), a level-2 hit `DamageForLevelTwoPowerplay` (4, once per cycle); the damage stage is `(damage - 1) >> 2` (single reading **[inf]**); when `damage >= life` the destroy path `0x4e6f30` sets the owner's record flags `+0x4f8` and `+0x546`, `manager+0x855c` and the blow-up event. `manager+0x855c` is copied by `0x4d2330` to the Nemesis input `+0x10` that `End Condition Nemesis Destroyed` reads (`0x442ef2`), and the record flag `+0x4f8` is the Nemesis-destroyed source of the Countdown loop (`+15 s`, off in both modes). `IsDestroyable` is **false** in Air Strike (`helicoptersurvival.params`) and **true** in Air Revenge; it does not gate the destroy path (section 6.13).

**Weapon** (`cReleaseMechanicHelicopter`, `0xbbf3d8`, with `cMissileThrowDebrisPool`): missiles (`Nemesis_Missile_AOE_P`, `..._Minor_P`) in salvos given by 21-sample curves of the level (Air Strike: 3.5 to 12.5 missiles, 3.06 down to 1.07 s between salvos, about 70 down to 36 m between groups), lock and aim states of 0.6 to 3.5 s, a missile exploding 1 s in front of the player (single reading of the parameter files and of the pool code, not locked **[inf]**); the mechanic's own state machine is **[?]**.

**Score** `cScoreNemesisDestroyed::Update` (`0x823580`): on the frame of the n-th kill `value = (High x (1 - f) + Low x f) x (1 + PerDeath x (n - 1))` (the running value uses `n`) with `f = clamp(t / timer, 0, 1)`, `t` the seconds since the previous kill; with `High` = `Low` = 5,000 and `PerDeath` 1 the n-th kill is worth 5,000 n, and a first hit adds `Base for Damaged` (1,000). The five parameters are locked by the check; the formula is a single reading **[inf]**.

**What an implementation adds to Survival**: the helicopter entity and its state machine on the AI links, the damage model and the destroyed byte, the missile salvos and their level curves, the level component's wave and life sources, the lives (3, no gate) and no-lives (Air Revenge) variants, the destroyed-helicopter score, and the HUD elements `Helicopter Destroyed Score` / `Time`.

### 6.11 What is missing

1. A Survival event cannot be started from the menu: the loops build their `Options` without `game_mode`; `ss_sandbox::mode::options` (Z32) handles Elimination and Time Trial only.
2. The trucks: model and keyframed physics (`NemesisTruck01`, trailers; `nemesistruckphysics.params`), the barrel pools (spawn, velocity, spread, detonation, the powerplays `Nemesis_BlueBarrel_*_P` and `Nemesis_RedBarrel_*_P`), target / trigger / aggression logic, the exact coordination geometry and units, the pass test of `UpdateOvertake` with its lateral box, the per-frame consumption of the record counters.
3. The wreck: the rider state machine (`0x431f70`, the crash flag), the Nemesis respot after a wreck (`Logic/Respot/Nemesis Respot System`), the 3-level loss test flags.
4. The seven drones and their respot; the rolling start (40 to 60 mph); the intro (`cNemesisIntroPositionEntity`); the HUD elements (`Trucks Overtaken Score`, `Final Countdown`), the Nemesis audio manager (`0xd84390`, `0x838f10`, `Audio/Nemesis/Vehicle - *`), the stats tracker (`Trucks Passed`, `Survival Time`, `Sudden Death Time`), the takedown cameras, the danger state.
5. Air Strike and Air Revenge (6.10).

### 6.12 The Y31 table, as it stood before the decoding

| Mode | What the data fixes | What was missing |
|---|---|---|
| Survival (`Nemesis`, 8 events) | one player on a `nem_*` track, a truck convoy (`Selection0..7 = TruckTemplate`, `8..14 = DemolitionTemplate`), a 45 s countdown refilled by 10 s per truck overtaken (`Truck Overtake`), 1 life, score from overtakes (base 5,000 plus 10 % per overtake), combos of 3 actions per level, rolling start at 60 mph, respots by the Nemesis respot system | the Nemesis component (`cNemesis`, vtable `0xba6b90`), the truck AI (`ssai`, docs/44), the countdown and lives components, the score |
| Air Strike (`HelicopterSurvival`, 4) | one player, 3 lives, the helicopter Nemesis, end on lives or Nemesis destroyed, ranked by Score | the helicopter and its weapons, `gamelogic/nemesis/helicoptertemplate.params` |
| Air Revenge (`HelicopterRevenge`, 5) | one player, the helicopter as the target, end when it is destroyed, ranked by time, `Time to beat` from the overlay | as above |

Their results go to the boards `NEMESIS` and `HELICOPTERSURVIVAL` by points and `HELICOPTERREVENGE` by time (docs/49 section 5c: `0x485c30` treats `HELICOPTERREVENGE` as a time mode).

### 6.13 Air Strike and Air Revenge, ported (B33)

`ss_modes::heli` holds the pure parts; the goldens of `tools/modes/golden_b33.py` run the original bytes in `tools/vehicle/emu.py` (no game ran).

| Part | Bytes | Golden rows | Port |
|---|---|---|---|
| Destroyed-helicopter score | `0x823580` (cells `0xd36d50..0xd36d70`, enabled `0xd7eab0`) | 1,500 | `DestroyedScore` |
| Damage tail of the player-triggerable component | `0x4e7522..0x4e76fa` of `0x4e7310` | 1,200 | `Damage` |
| Air Strike scores of the seven others | `0x78d530` (table `0xd7e7f4`, randomness `0xd7e814`) | 500 | `StrikeTable` |
| Air Revenge times of the seven others | `0x78d3b0` (curve `0xd7e774`, time to beat `0xd7e7f0`, randomness `0xd7e7ec`) | 500 | `revenge_times` over `timetrial::ai_times` |
| Time Trial times (the shared generator) | `0x78d110` | 500 | `ai_times`, `Curve::eval` |

**The score [obs].** On a frame with `total > counted` (a helicopter was destroyed) the value is `(low x f + high x (1 - f)) x (1 + per_death x (n - 1))`, `f = clamp(t / timer, 0, 1)` with `t` the seconds since the first hit (`+0x30`, `High`/`Low` read from cells `0xd36d58`/`0xd36d50`) and is evaluated every frame while a helicopter is active, the whole points going to the output `+0x70`; the running value uses `n` instead of `n - 1`. A hit starts the timer and pays `Base for Damaged` once per helicopter (flag `+0x35`); a kill pays the value, resets `t`, the flag and the activity. Every step is rounded to f32: the interpreter's x87 rounds each operation, and 1,500 rows are equal only that way. The real x87 control word is not known **[?]**. With the values of both files (5,000 high and low, 1.0 per death) the n-th helicopter is worth 5,000 n.

**The damage [obs].** The hit events add `DamageForLevelOnePowerplay` (a level-1 powerplay, `0x4e72c2`) or `DamageForLevelTwoPowerplay` once per cycle (`0x4e72b7`, flag `+0x4a`); which events map to which level is **[inf]**. The tail runs every frame: at `damage >= life` the destroy path `0x4e6f30` runs once (guard `+0x48`), sets the owner's record flags `+0x4f8` and `+0x546` for that frame (they are cleared at the top of each update), and the byte `+0x35`, copied each frame to the manager `+0x855c` and from there to the Nemesis input `+0x10` that `End Condition Nemesis Destroyed` reads (`0x442ef2`). **`IsDestroyable` does not gate the destruction** (the only instruction of the image with a `+0x293c` operand is the test at `0x4e7558`, locked by the check): it is the fourth cell of the registrar `0x4f8030` (`edi + 0xc`, `cfg + 0x293c`) and only decides whether the record field `+0x828` receives the health fraction `clamp(1 - damage / life, 0, 1)` (true, Air Revenge) or -1 (false, Air Strike); the field has no reader traced **[?]** (a health bar of the HUD is the likely one **[inf]**). The record field `+0x590` receives the stage `(damage - 1) / 4` (-1 at no damage). So with life 16 and 4 per level-2 hit an Air Revenge helicopter falls to the fourth hit; whether an Air Strike player can land hits at all is not read (`gamelogic/dontloadchopperpowerplays.params` exists) **[?]**, and its race ends on the first of Lives and Nemesis Destroyed **[obs]** (the keys).

**The generated results [obs].** Air Strike (`0x78d530`): entry 0 is the human's slot (0); entries 1..7 are `ftol(rand x randomness + score of player k + 1) / 10 x 10` (the registrar fills eight cells for players 1 to 8 and the code reads players 2 to 8; hundreds in Survival, tens here). Air Revenge (`0x78d3b0`) is the Time Trial generator with its own curve (`Air Revenge  times vs DCB`, two spaces), time to beat (130 s in the sample overlay) and randomness; the skill is the DCB plus the episode modifier as in `0x79cae0`. The human's Air Strike place is its rank by score (higher first), its Air Revenge place its rank by time.

**The session [inf].** `heli::Session` runs the lives of Air Strike (3, no gate, a wreck costs a life; the same `Lives` as Survival), the damage with the powerplay hits the world reports, the score and `cEndGame` for the conditions `Lives` and `Nemesis Destroyed` with the mode's wait (2.0 s, 0 s). `Session::finish` returns the order, the time and, for Air Strike, the score list for `Career::finish_race` (the caller builds the `Outcome`). Tests on the real files: Air Revenge ends on the frame of the fourth level-2 hit (stages 0, 1, 2, 3; extra hits of one cycle add nothing), Air Strike ends 2 s after the third wreck and pays 1,000 for the first hit.

**The state machine [inf].** `heli::State` names the nine states (1 and 7 unnamed in the exe) and `Machine::step` applies the transitions of 6.10 on predicates the world evaluates (`0x4e7ee0`: the helicopter's route and the target's differ and meet; `0x4e7f60`; `0x4e82b0`); their order of priority and the entry points of states 2, 6 and 8 were not read, so the test starts those by hand.

**The missile-wave score [obs, not ported].** `cScoreMissileWave::Update` `0x8231a0` (vtable `0xc22cdc`): when the input's missile count `+0x54` is non-zero and its wave flag `+0xc0` clear, it begins the score on the first call and adds 100 points per missile to `+0x30`; the running points go to the output `+0x74`; when the wave result `+0x48` is non-zero it pays the points through `0x84a100` (and `0xba0ec0` more for the value 3) and ends; the `Score for PERFECT/GOOD/SURVIVED` keys are read by another function. The meaning of the input fields is not traced.

**Not done (B33; the motion, the weapon, the wave points, the menu start and the offscreen run are in 6.16).** The helicopter's motion on the AI links and its weapon, the wave score, the health display, the HUD elements and sounds, the start from the menu (the loops are another task's), and the offscreen kinematic run: the pure session above is exercised by tests, but no sandbox race drives it, because the powerplay hits on a moving helicopter need the entity.

### 6.14 Playing it: from the menu to the finish (A33)

**The question.** Section 6.9 ran the rules on a bare track. **What does it take for a Survival event picked in the season to start, show a HUD, end and reach the results screen in the port, and what do the files and the exe say about each step?** Everything below was read statically (`analysis/analysis.sqlite`, `tools/q.py`, the capstone disassembly); nothing ran the original. The one-shot facts are locked by `check_a33_survival_flow.py`.

| Part | State | Mark |
|---|---|---|
| `mode::options` for `Nemesis`: the seven generated scores, no AI car, the caller's pilot kept; the loops need no change (both already call it) | wired | **[obs]** setup and overlay values, **[inf]** the seeded generator |
| `Sim` runs `ss_sandbox::survival::Run` while the race is on: convoy, countdown, lives, score; the car stops when the run ends; `outcome()` and `hud()` follow | wired | **[inf]** trucks as points; the wreck is the crash machine since 6.17 |
| Season events on `nem_*` open from the menu (`MenuData::season_tracks`) | wired, native and web | **[obs]** |
| HUD: countdown overlay (`TEXT_COUNTDOWN`), large score, overtake message | drawn on the offscreen path and, since C34, in the native and web loops (section 4.2) | **[obs]** feeds, **[inf]** two sources (below) |
| Results: points column, `NEMESIS` board written with the points | wired | **[obs]** selector `0x802870`, **[inf]** the other racers' column |
| `Kind::status` of Survival | `Partial` | |

**Options and the sim.** `mode::options` reads `racesetupoverlay_<sub>.params` of the event's track, builds `PlaceTables` and calls `generate` with the season's 0-based episode index, a seeded congruential generator standing for the engine's `0x576540` **[inf]**; the overlays list the episodes 0-based (`nem_downtown` lists 4 and 10, the season holds it in the episodes numbered 5 and 11) **[obs]**. `Options::survival` carries the seven scores. The sim keeps `laps = u32::MAX` for the mode (the 42 laps of the file are never run out) and builds the run on the first racing tick, when the circuit and the start distance are known. The human is the only car (`AiOptions::count` 0; a pilot given by the caller still drives for tests). Both loops end a race on `Sim::outcome()` (`ss-native/src/main.rs` line 194, `ss-web/src/lap.rs` line 225), not on the lap finish, so the end of a Survival run reaches the results screen with no loop change **[obs]**.

**The wreck source was a stand-in [inf], replaced in 6.17.** A33 read a wreck from the car (at least 35 mph lost within 2 s, ending under 60 % of the peak with no braking, or 1.5 s upside down), held state 2 for 0.5 s and state 3 for 1.5 s and put the car back at the checkpoint with `Sim::respawn`. E34 replaced it by the vehicle's crash machine, the camera that holds the car, the decoded rider machine and the Nemesis respot (6.17); `Frame::respot_busy` is now the wrong-way flag, false in a Survival event with no wrong-way test, so the life still goes at the rising edge of the wreck state as in the files.

**A bug of the convoy stand-in (N32), fixed.** `Convoy::update` counted every sign change of `wrap(player - truck)`. The sign also flips at the antipode of the wrap, half a circuit away from the truck, where nobody passes anybody: a stopped player gained a truck per lap per truck, and the earlier trial's figures included such phantom passes. A pass now counts only when the gap is under a quarter of the circuit (`a_stopped_player_gains_nothing_when_the_convoy_laps_it`). The 6.9 table is re-measured. The index rule of `0x4f0b20` was ported afterwards (6.15).

**The HUD feeds [obs].** `GameModeHUDs/nemesis.params`, Chase: Action, Large Score, Multiplier, Opponent Score and Position on; Lap, Lives, Score, Timer and the Elimination elements off; the power bar off; `Is Timer Using Countdown` true. That last flag is `[HUD config + 0x95]` (the registrar `0x7cdd20` stores the key at `0x7cdf6f`, the getter is `0x7cdc20`).

| What | Where in the exe | Port |
|---|---|---|
| Countdown | `0x4c5110`, taken when the flag `+0x95` is set and the countdown output (slot 6) is enabled (`[out+4]`): label `TEXT_COUNTDOWN` (`0xbb8354`), minutes and milliseconds off, `ceil(remaining)` posted as message 2 to the race-ends overlay only while it is above 0 (`0x4c51c1..0x4c51c9`) | `HudMovies::set_survival_countdown`; at 0 the overlay keeps its last value |
| Large Score | message `0x30` (`0x4c33a0`, from the per-player stats struct field `+0x64`) calls `0x56af60` on the Score element (`+0xfc`) and the Large Score element (`+0x124`, built by `0x56ae50`, command `SetLargeScore`) | `show_large_score` and `set_large_score`; the field is taken to be the running total **[inf]** |
| Overtake message | `0x4c43f0`, when the Nemesis output flag `+0x438` is set: message `0x73` with `TEXT_OVERTAKE` (`0xbce690`) and the points field `+0x6c`, to the action element (`+0xe8`, `0x55f1c0`) | `show_overtake`; the points are the truck award (5,000 + 500 (n - 1)) **[inf]** that the field is that award |
| Fed since Y37 | the Multiplier element (`+0x120`, `NemesisMultiplier*`: message `0x7a` fills a pip per pass, three at most; message `0x78` is the 2D streak text) and the "+N" award (`0x55c7d0`, `addTimeV2(TEXT_BONUS, +%d%s)`, `ceil(remaining - previous)` when the countdown rises in state 6): `show_multiplier` / `fill_pip` / `add_time`, docs/43 section 10 | **[obs]** calls, **[inf]** pips never reset |
| Not fed | the Opponent Score element (`+0x100`, command `SetSecondaryScore`, fed by `0x4c61f0` with the score of another player found by `0x4c5070`: none in a single-player event); the sudden-death flag of the overlay (`0x55c340`, `Lives +0x1a`) | |

No section of `nemesis.params` enables the Lives element, so lives are not drawn (only the helicopter files enable it). The strings `Trucks Overtaken Score` and `Final Countdown` that section 6.11 listed as HUD elements belong to the debug text function `0x42e0f0` (with `Time countdown: %f` and `Lives remaining: %d`), not to the HUD.

**Results [obs].** `0x802870` chooses the score it writes to the leaderboard by `[esi + 0x2c]`: equal to 1 it is `0x5f5e100 - T` of the racer's timer (`0x8029eb`, `0x802a0e`), otherwise the integer at `[[record + 0x328] + 0x24] + 0xc`, sign-extended (`0x802aaa..0x802abb`). The port decides the same way from the outcome: `Outcome::scores` holds the points of the eight racers in a points mode and is empty in a time mode; `Career::finish_race` then writes `points_score` and `Summary::points_mode` makes the results movie show `TEXT_LOBBY_POINTS` and `points_text` for every row. Before this task `finish_race` wrote a time score whatever the mode, and N32's trial only asserted that a board was written. The seven other racers' column is the generated score; what the original shows in the time mode for them (nothing here) is **[?]**.

**Measured [obs]** (`modes_flow.rs`, the menu keys to the first Survival event, `nem_storm` A, the autopilot driving, the test taking the wheel for a straight run at the wall twice):

| Measure | Value |
|---|---|
| Walk | title, main menu, season, episode 3, its second event; the car is chosen on the vehicle screen (no fixed car) |
| First wreck (after 20 s of race clock) | state 3, 1 life left, not in sudden death |
| Sudden death begins | tick 5,820 (97.0 s); 7,020 (117 s) before the crash machine ran (6.17) |
| Race ends | tick 6,463 (107.7 s): a wreck in sudden death, 1.25 s of wait; 7,599 (126.7 s) before 6.17 |
| Trucks passed, points | 6, 37,875 (11, 83,065 before 6.17) |
| Place among the generated scores, board | sixth; `NEM_STORM_A_NEMESIS` holds 37,875 (second and 83,065 before 6.17) |

`survival_hud_*` frames (offscreen, 1280 x 720, French strings, `nem_downtown`, the autopilot) show the countdown overlay at the top centre (36 s after 12 s, 52 s after 24 s with the awards, 55 s at 36 s; measured again after 6.15), the running total (15, 16,560, 30,105), the overtake message (`DOUBLER` for `TEXT_OVERTAKE`) and the position (8th of 8, twice, then 7th at 30,105 points among 90,000 to 30,000) **[obs]**. The cyan power-bar arc was drawn in these three frames although the layout turns the power bar off (`Power Bar Turned On` false); C34 settled it (docs/43 section 9): `SwitchOnDials` is unconditional in the exe, but the flag stops both the power-level feed and the component's per-frame draw, so the port neither feeds nor draws the power movie when the layout turns the bar off, and the arc is gone from the Survival and Time Trial frames **[inf]** (the draw path is read, no original frame compares).

**What stays missing.** The trucks are drawn since 6.15; there are no barrels, drones, intro, Nemesis audio or takedown cameras (the wreck and the respot are 6.17); the loops' HUD is drawn on the CPU rasteriser only (docs/43 section 9). The mode is `Partial`.

### 6.15 The convoy on the road (D34)

**The question.** In 6.14 the eight trucks were points on the circuit and a wreck was a speed-drop heuristic. **Which model are the trucks, where do they stand, what does `UpdateOvertake` do with the order of the passes, and what feeds the wreck of `cVehicleState`?** Read statically (`analysis/analysis.sqlite`, `tools/q.py`, the extracted files); nothing ran the original. Locked by `check_d34_survival_trucks.py`.

| Part | State | Mark |
|---|---|---|
| Model of the trucks: `NemesisTruck01` (`cNemesisVehicleInstanceComponent/Visual model filename` of `trucktemplate.params`) | drawn | **[obs]** |
| The eight trucks placed on the main route at the convoy's positions, drawn by the scene renderer on the offscreen path and through `Session::frame` (so by both loops) | done | **[obs]** model and files, **[inf]** wheels, height, heading |
| Pass rule of `0x4f0b20`: a pass pays only for the next truck of the order; a truck passed, lost and passed again pays once | ported, tested | **[obs]** rule, **[inf]** who writes the last index |
| Signs of the coordination `0x4e4f30` | settled, the port had one test the wrong way round | **[obs]** |
| Wreck of `cVehicleState`: chain traced to a state word; the producer is the camera mode id (6.17) | decoded and ported in 6.17 (E34) | **[obs]** |
| Barrels | not done | |

**The model.** `trucktemplate.params` names `NemesisTruck01` for the vehicle instance (the other `Visual model filename` is empty). `resident.ark` holds `vehicles/bodies/nemesistruck01/nemesistruck01_{high,low}.model`, the wheel models `_fw_` and `_bw_` in the same two details, the containers `nemesistruck01.textures` and `nemesistruck01_whls.textures`, `nemesistruck01.xml` (an identity node tree) and a 128-byte `nemesistruck01.rdata` **[obs]**. The body is a tractor unit with a fifth-wheel plate and no trailer, textured and lit like a car (the rig's vehicle ambience, no livery, no deform file). The load is the car's load without the livery and the `.deform` points: `ss_sandbox::trucks::Layer`, one scene per truck and part (a scene carries one model matrix), eight trucks of five scenes (body, four wheels), the shader cache shared between the scenes. `Visual::new` builds it when the game mode is `Nemesis`.

**The wheels [inf].** `nemesistruck01.rdata` is not the `u32 1, u32 4` table of the car configs: its words are `1, 10` and then records of twelve words, of which the archive holds the first two and the beginning of the third (128 bytes; the entry's own size field says so). The records carry the front wheel centres (-0.9835, 0.4836, 4.2074) and (0.9988, 0.4829, 4.2055) and, in the third, a rear wheel at (-1.0895, 0.4813, -2.5684) followed by a second centre of the same side. The port draws the front pair and one rear wheel on each side (the right one mirrored). The rear fender has room for a second axle, so a tandem is probably missing **[?]**; the ten records the header announces are not all in the file.

**The placement.** `Track::at(s)` gives the position and the heading at `s` metres along the main route of the circuit: from the node with the smallest distance, the end node of each node's first outgoing link, in increasing distance (the nodes of the side branches are left out). `Sim::truck_poses` maps each truck of `Convoy` to a pose (`trucks::pose`: lateral, up and forward rows, the origin on the racing-line node), and `Session::frame` hands them to `Visual::render` in `CarPlacement::trucks`, which places the scenes for the camera and the shadow passes. The trucks are drawn at their tick (no interpolation between ticks) and have no collision: the autopilot drives through them **[inf]**. On `nem_downtown` A the eight trucks stand 55.5, 105.4, 155.3, 205.3, 255.2, 305.2, 355.2 and 405.1 m from the start point when the race begins (the initial distances of `Nemesis/Demolition` are 50 to 400 m from a start grid that is about 5 m behind the line) **[obs]**.

**What the frames show.** `survival_convoy` frames (offscreen, 1280 x 720, `nem_downtown`, the autopilot, the HUD on, `out/survival-convoy/frame_1290.png`, `frame_1320.png`, `frame_1350.png`, at 21.5, 22.0 and 22.5 s of the clip): at 21.5 s one truck seen from behind in the middle distance at the foot of the overpass, a grey cab with black wheels and a lit rear window, and a much smaller second shape at the tunnel mouth, the HUD at 46 s and 10,550 points with the `DOUBLER` message; at 22.0 s the grey rear wall of a cab (45 s, 10,550) just ahead on the right of the car's wing; at 22.5 s that rear wall (a ladder, two hose coils and two thin vertical pipes) fills the top of the middle of the picture with the car's rear wing overlapping its foot (45 s, 10,555): the car passes through the truck, which has no collision. A side view with the orbit switch (`SS_ORBIT=70,16,4`, `out/survival-convoy-orbit/frame_1335.png`) shows the whole tractor: a cab with a mesh grille, two exhaust stacks, a dark steel body with a white stripe, the fifth-wheel plate behind the cab, the front wheel under the bumper and one rear wheel at the end of the fender, standing on the road with its shadow on the asphalt **[obs]**. The HUD of the `survival_hud` frames is unchanged by the trucks.

**The pass rule (`0x4f0b20`).** Per truck and human: the circuit gap `d = truck - human` (metres); the truck is in the zone when `0 < d < 20 m` (`0xba60e8`), in its front half when `d < 10 m` (`0xba0ec4`). A truck that was in the zone and no longer is, with the front flag, is a pass of the human: the human went by (a truck that overtakes the human enters the zone from behind and leaves it past 20 m, so it counts nothing). The expected index is `(last + 1) mod trucks` (`0x4f0d18..0x4f0d2a`: one human; with several humans a global array `0xd71df4` of next indices is used and advanced the same way) and it is compared with the truck's index (`0x4f0d6d`): a match adds one to the record `+0x30` (Overtaken), a miss one to `+0x34` (Undertaken); both set the truck's 1 s pause (`+0x180`), during which the truck is not tested. `Convoy` keeps `last` (initially -1), the zone flag and the pause of each truck. After a wreck the car is put back 80 m behind the truck the rule expects next (6.17): the trucks it had passed are not met again and the next truck of the order still pays. Tests: `a_truck_passed_lost_and_passed_again_pays_once`, `the_order_wraps_after_the_last_truck` (the player laps the circuit and meets truck 0 again), `a_pass_pauses_the_truck_for_a_second`. The writer of `[block + 0xc]`, which the exe reads as the last counted truck, is `cNemesis` (`0x42d609`, 6.17): the running count of the net passes, so the port's `last` is the same count less one **[inf]**; the branch of `0x4f0de2` that clears the flag and resynchronises the next index (human busy or not racing) is not ported.

**The coordination signs (`0x4e4f30`).** For each truck the exe tests the humans first: `d = (truck - human) x circuit` with the 0.25 / 0.75 wrap, and a human counts when `d > 0xd71d48` and `d < 150 m` (`0x4e511c..0x4e5132`). The image holds a NaN at `0xd71d48` (a tweak set at run time; 0 in the port). With a human near the mode is 1, then every other truck is tested: `d' = (truck - other) x circuit`, and the mode becomes 2 when `-170 < d' < 0` (`0x4e5229`, `0x4e523e`, `0x4e5243`), i.e. another truck within 170 m **ahead**. With no human near the mode is 2, and becomes 1 when another truck has `0 < d'' < 170` (`0x4e5320..0x4e5347`), i.e. a truck within 170 m **behind**. N32 had the first test the other way round (a truck slowed when another was behind it), so the rear trucks overtook the front ones (the stand-in has no collision between trucks) and the convoy lost its order, which the index rule then punished: with the signs of the exe the order stays, and `UpdateOvertake` pays on every lap.

**The wreck (`cVehicleState`), as D34 left it.** `0x431f70` starts the crash state (2 when the state word is 6, else 3) from `[ebp + 0xc]`, and `ebp` is the **cRespot output** (slot `0xa`, `0xd03ab8`), not a vehicle field **[obs]**. The respot component `0x43c2e0` clears that byte at `0x43c308` each frame and the respot start routine sets it (`0x43ba7d`); it starts when `0x43a420` (`0x4399a0()` or the vehicle input bytes `+0x3f`, `+0x48`) or `0x43a450` (accumulators `+0x70`, `+0x74` of the component against tweaks at `0xd066e0..0xd066e4`) answers yes, the choice between the two being a byte `+0xc` of the input of slot `0xd02d78` (`0x43c596`) **[obs]**. The vehicle input is built by `0x4d2730` from a state word of the first human's per-player block: `+0x3e` is the state in {5, 8}, `+0x40` state 2, `+0x48` state 5 with `[state + 0x57e]` set, `+0x3f` state `0xb` **[obs]**. D34 could not say what writes that word or what the accumulators of `0x43a450` stand for; E34 found both (6.17): the word is the id of the player's camera mode (`0xa9a274`), the accumulators are the pop-out, pop-in and near-player waits of an AI car, and the port runs the decoded chain.

**Barrels.** Not done: a barrel is a keyframed-physics body thrown from the truck's drop position through five pools (6.7), which needs bodies in `ss-physics`, a launch rule, a damage rule and models; the pool formulas themselves are ported and checked.

**What remains.** Collision between the car and the trucks (the keyframed truck physics, `0x4f14a0`), the tandem axle, barrels, interpolation of the truck poses between ticks (the writer of the last-index field and the producer of the vehicle state word are found in 6.17).

### 6.16 The helicopter on the road (F34)

**The question.** B33 ported the score, the damage and the generated results, and left the helicopter's motion and weapon open (6.13). **Can an Air Strike or Air Revenge event picked in the season start, show a helicopter, shoot at the player, end and reach the results screen, and what do the files say about who damages whom?** Read statically (`analysis/analysis.sqlite`, `tools/q.py`, the extracted files); nothing ran the original. Locked by `check_f34_air_modes.py`.

| Part | State | Mark |
|---|---|---|
| `mode::options` for `HelicopterSurvival` and `HelicopterRevenge`: the seven generated scores or times, no AI car, the caller's pilot kept (`Options::heli`) | wired; all nine season events get results | **[obs]** files, **[inf]** the seeded generator and the DCB slot |
| `Sim` runs `ss_sandbox::heli::Run`: states, route, waves, hits, wreck, session, `outcome()`, `hud()` | wired | **[inf]** motion and waves, **[obs]** every number it reads |
| The helicopter model, drawn through the trucks' scene hook (`Session::frame`, `CarPlacement::trucks`, `Visual::render`) | drawn | **[obs]** file, **[inf]** nose axis, no rotor animation |
| HUD: Air Strike Large Score; Air Revenge timer, target time and power bar | drawn on the offscreen path; the loops call `HudLayer::frame` with the same sim (type-checked, not run) | **[obs]** layout, **[inf]** feeds |
| Results screen and board: `_HELICOPTERSURVIVAL` by points, `_HELICOPTERREVENGE` by time | wired | **[obs]** selector `0x802870` |
| `Kind::status` of both modes | `Partial`; `real_data` counts (33, 39, 0) | |

**Who damages the helicopter [obs].** `Player Attacking Chopper Enabled` (registrar `0x5051c0`, key at `0xbbfe70`) is **false** in `helicoptersurvival.params` and **true** in `helicopterrevenge.params`; `IsDestroyable` follows (6.13). In Air Strike the player never damages the helicopter: `Logic/PowerBar` is disabled in its setup (the HUD turns the bar off), `Nemesis Destroyed` is an end condition that the player cannot reach, and the points come from `Scoring/MissileWave` (enabled: SURVIVED 100, GOOD 500, PERFECT 1,000, average speeds bad 60 and good 100 mph; combo of `Scoring/Combo`: 3 actions per level, multipliers 1 to 4, GOOD and PERFECT feed the combo, SURVIVED does not). In Air Revenge `Scoring/MissileWave` is off and `PowerBar/MissileWave` is on (`Missile Dodge` 5, `Perfect Wave Bonus` 30, registrar `0x43d0f0`); the power levels need 33, 66 and 100 percent (`Powerbar`). So the loop of Air Revenge is: dodge missiles, fill the bar, fire at the helicopter. `dontloadchopperpowerplays.params` lists nine powerplays that are **not** loaded (`NemesisHelicopterExplosion_P`, the damaged stages 1, 3 and 4, the blue and red explosions, `Nemesis_Missile_Explosion_P`, `_Trail_P`, `_AOE_P`): they are the helicopter's own effects, not a weapon of the player **[obs]**, so no level geometry hits the helicopter and the port's hit is a power-bar fire **[inf]**.

**The wave points: readers [?].** The registrar `0xb79080` stores the five keys (`Score for PERFECT` `0xc10db0`, GOOD, SURVIVED, `Average speed (good)`, `(bad)`) in the cells `0xd7e9f8`, `0xd7ea00`, `0xd7ea08`, `0xd36d40`, `0xd36d48`, and `0x791d60` clamps them from the cache (`0x792f48`, `0x792f7a`, `0x792fac`, `0x792fdb`, `0x793018`); the image holds no other operand on these cells, so the reader of the five values is not found. The port reads the average speed of the player during the wave against the two speeds (at or above good: PERFECT, at or above bad: GOOD, below: SURVIVED) **[inf]**.

**The DCB slot of the Air Revenge times [inf].** `0x79cbd0` (Air Revenge), `0x79cc40` (Air Strike) and `0x79cae0` (Time Trial) call the same getter `0x7d7b50` on the object at `+0x988`, with the episode modifier at `+0x9a4`; the getter compares names (the string objects `0xd828f0`, `0xd82878`, `0xd82918`, `0xd82968`, `0xd82940`) and its choice is not traced **[?]**. The five setup files carry no per-mode DCB key: `RaceSetup/DCB/AI Skill` is identical in Time Trial, Air Strike, Air Revenge and Survival. The profile holds four DCBs named `RaceDCB`, `ChopperDCB`, `NemesisDCB` and `TimeTrialDCB` (strings `0xba3f0c`, `0xba3f00`, `0xba3ef4`, `0xba3ee4`, one registrar `0x41afa0`): the Time Trial takes the last, so the port takes `ChopperDCB` (`dcb[1]`) for the Air Revenge times; the Air Strike generator reads no DCB.

**The model.** The three helicopter files name `Generic\Models\Helicopter_Bell206B_01\Helicopter_Bell206B_01`; `resident.ark` holds `generic/models/helicopter_bell206b_01/helicopter_bell206b_01.model` (hash `6c41271d`, 360,936 bytes) and `.textures` (`9b0aae44`, 1,968,268 bytes) **[obs]**. `trucks::Layer::load_heli` loads it as one scene (the truck layer's `part`, with the path as an argument) and `Visual::new` picks it for the two modes. The frames show a tan and olive attack helicopter with a bubble canopy, stub wings carrying pods, a red tail fin and a rotor blurred by the renderer: the model is static (no rotor animation) **[obs]**. The nose is the model's -z axis (the first frames, with the pose along +z, showed the nose towards the camera) **[inf]**.

**The helicopter.** `Machine` of 6.13 drives it. It starts in `Intro`: 50 m behind the human, 4 m high; after `Min Time Before Triggerable` (5 s) the trigger puts it in `BombingRaceLeader`, 10 m ahead of the human (`0x4e8980`) **[obs]** numbers. Bombing keeps it ahead on the main route (`Track::at`) at a distance between `Raining Death` `Minimum Target Distance` and `Maximum Target Distance` (50 and 100 m) that grows with the human's speed (0 to 160 mph), smoothed with `Target Distance Interpolation` (0.07 per tick) and moved with `Time To Get To Target` (0.35 s) capped by `Max Velocity` (150 m/s), at `Vehicle Height` (6 m) over the road **[inf]**. The race ending without a destruction sends it to `FlyAway` (2 s, then hidden); a destruction makes it fall and spin for 4 s **[inf]**. `only_link` (the helicopter-only spline, state 5) is never true: no link of the `.lip` is identified as helicopter-only, so states 5, 6, 7 are never entered **[?]**.

**The missiles [inf].** A wave starts when the helicopter is bombing, the rider is on the track, `Min Time Before Triggerable` (5 s) and `Wait Time After Respots` (4 s for Air Strike, 5.5 s for Air Revenge) have passed and the time since the last wave has reached `TimingBetweenSalvosGraph` (3.06 s falling to 1.07 s; the 21 samples over `TimeMax` 19.84 s of bombing). It has `NumberToThrowGraph(level)` missiles (3.5 to 12.5 over levels 0 to 20, rounded), launched one every `interval / n` seconds (0.12 to 0.4 s) after the `Reaction Time` (1.5 s). A missile flies `Seconds for the Missile to Explode infront of player` (1 s) to the point the human reaches in that time at the velocity it had at the launch (30 percent, `Number of Missiles Before Player as Ratio`, are minor ones aimed up to 1.25 s further ahead, radius `Radius for Minor` 4 m; the others use `Radius` 10 m), and explodes there; the radius is scaled by `RadiusVsSpeed Multiplier` (0.70 at standstill falling to 0.25, the speed taken as a fraction of 200 mph). A car inside the radius while the rider is on the track is wrecked: rider state 2 for 0.5 s, then state 3 for 1.5 s with `Sim::respawn` at its beginning, a life in Air Strike (`Lives`, no gate), the combo reset, the whole power lost where `Logic/PowerBar/Wrecked` says so (`Lose All Power if Wrecked`: true in Air Revenge, false in Air Strike), and `Levels To Lose When Player Wrecked` (2 in Air Strike, 3 in Air Revenge) off the level. The level rises by one per wave survived where `Helicopter Wave` is enabled (Air Strike, 1 wave per level; Air Revenge: disabled, level 0). A wave with no hit pays by its result (above) times the combo multiplier into the session's score; in Air Revenge each missile that did not hit adds `Missile Dodge` to the power and a PERFECT wave adds `Perfect Wave Bonus`. The `AntiCheat` terms, the aim and lock states (0.6 to 3.5 s), the wave types (`Standard`, `Slalom`), `DistanceBetweenGroups` and the missile pool are not read: the aim is the straight-line prediction of the human's velocity. **Wall wrecks do not count**: only a missile wrecks the car, because the crash machine of 6.14 is not wired; the human can still drive into a wall and keep their life **[inf]**.

**The player's attack [inf].** Air Revenge only (`Player Attacking Chopper Enabled`): when the power reaches 66 percent (`Power required to activate level 2`), the helicopter is bombing and within 150 m along the route, and a second has passed since the last fire, the port fires a level-2 powerplay: it calls `Damage::powerplay_starts(2)`, spends 66 percent and delivers one hit (4 damage of 16, so four hits destroy the helicopter). The level-1 case (33 percent, 1 damage) is not used. The human has no fire button in the sandbox, so this stands for the press the original asks for.

**The session.** `heli::Session` of 6.13 does the rest: Air Strike ends 2.0 s after the third wreck, Air Revenge on the frame of the destruction; `Run::outcome` hands `Career::finish_race` the order, the time and, for Air Strike, the eight points of the racers (`Outcome::scores`); Air Revenge leaves `scores` empty and the board takes `0x5f5e100 - T`. The seven counters of the episode (`Waves Passed`, `Perfect Waves`, `Air Strike Combo`, `Crashes`) are kept by the run but not handed over: the map from `ThisRaceStat` to `Outcome::stats` is not read **[?]**.

**The HUD.** `GameModeHUDs/helicoptersurvival.params`, Chase, is the Survival layout (Large Score at (0.2687, 0.4406), position and action, no power bar, Lives element off): `CHASE_SURVIVAL` with the Large Score fed with the session's points. `helicopterrevenge.params`, Chase: no lap, the timer (0.6812, 0.2641), the target time (0.7539, 0.5672) and the power bar on: `CHASE_AIR_REVENGE`; the target time is the first generated time **[inf]** (the sample overlay's time to beat). The record field `+0x828` (the health fraction, 6.13) has no reader traced, so no health bar is drawn **[?]**; the Lives element is off in the Chase section of both files, so no lives are drawn; the Opponent Score, Multiplier and the missile-wave messages are not fed.

**Measured** (`tests/modes_air.rs`, the menu keys to the first event of each mode, the autopilot driving; `tests/heli_frames.rs` for the frames):

| Measure | Air Strike | Air Revenge |
|---|---|---|
| Event (season indices) | episode 1, event 2, `airport_test_03` A | episode 5, event 1, `docks` C |
| Bombing begins | tick 479 (8.0 s: the 3 s countdown and the 5 s trigger time) | |
| First missile in flight, first wreck | ticks 671 and 956 (11.2 s, 15.9 s) | |
| Missiles fired, dodged, waves survived | 14, 11, 1 | |
| End | tick 1,772: the third wreck and 2.0 s | tick 2,401: four level-2 hits (damage 0, 4, 8, 12, 16) with the bar filled by the test every 10 s (`Enable Cheat` of the `PowerBar` group); 3 wrecks, 13 missiles dodged |
| Result | 500 points, 8th among generated 35,240, 25,270, 18,460, 12,490, 8,250, 5,220, 2,360; board `AIRPORT_TEST_03_A_HELICOPTERSURVIVAL` as points | 37.03 s, 1st among generated 130.0 to 199.7 s; time board `DOCKS_C_HELICOPTERREVENGE`, `scores` empty |

The generated Air Strike scores run from 2,360 to 35,240 on that overlay and a PERFECT wave at the first combo level pays 1,000: a human who dodges has to survive tens of waves to win a place, which is the order of magnitude of the data. The autopilot does not dodge (the aim is its own velocity), so it is hit by most waves; **the tuning of the miss rate for a human is not measured** **[?]**. Frames (`downtown` A, offscreen, 1280 x 720, French strings, the autopilot, `out/air-strike/frame_0720.png`, `frame_0760.png`, `frame_0800.png`, `out/air-revenge/frame_0780.png`): in the Air Strike frames the car is seen from behind on the viaduct road with the helicopter in the upper left of the picture, small, above the left barrier and the road-sign gantry, an olive body under blurred rotor blades (in `frame_0800.png` it is at the top-left corner, cut by the frame edge, over the `WATERFRONT / NORTH SHORE` gantry), the HUD showing the position `8E /8` and the Large Score `0`; in the Air Revenge frame the helicopter is larger at the top left (canopy to the left, red tail fin towards the camera), and the HUD shows `1ER /8`, the timer `0:10.00`, the target `CIBLE 02:10.00` and the cyan power-bar arc around the car **[obs]**.

**What remains.** The missiles are not drawn (no model on the pool `missile_01`, no trail or explosion), nor the wave warnings and messages; the rotor, the damaged stages and the blow-up of the model; the helicopter-only spline and the other states; the aim, lock and wave types; the wave result thresholds and the reader of the five scoring cells; a fire button and the level-1 powerplay; the health bar and the reader of `+0x828`; the wreck from the crash machine; the stats counters; the Nemesis audio; tuning against a human player.

### 6.17 What wrecks a car and puts it back (E34)

**The question.** 6.14 took a wreck from a drop in speed and put the car back at the last checkpoint; 6.15 followed the chain from `cVehicleState` to a state word of the 0x590-byte per-player block and did not find what writes it. **What makes a car wrecked, when is it put back, where, how fast, and what protects it?** Read statically (`analysis/analysis.sqlite`, `tools/q.py`, capstone, the extracted files); nothing ran the original. The one-shot facts are locked by `check_e34_wreck_respot.py`; the pure logic is `ss-modes/src/wreck.rs`, replayed against the original bytes in `ss-modes/tests/wreck.rs` (`tools/modes/golden_e34.py`, seven files of `specs/data/modes-golden-*.tsv`, 12,400 rows).

| Part | Where in the exe | Port | Mark |
|---|---|---|---|
| The state word of the per-player block | id of the player's current camera mode, stored by `0xa9a274` | `wreck::camera` | **[obs]** |
| The wreck | the vehicle's crash machine out of state `0x1d` (`0x4d2a14`, `0x4c0750`) | `Car::update_with_crash`, `Feed::crash` | **[obs]** |
| Rider machine | `cVehicleState` `0x431f70` (with `0x431d90`, `0x431df0`, wrapper `0x432470`) | `Rider` (2,500 rows) | **[obs]** |
| Human trigger, wreck time | `0x43a420`, `0x4399a0`, `0x791250` | `human_due`, `timed_out`, `WreckTimes::time` (1,500 and 700 rows) | **[obs]** |
| Forced respot | `0x439d80` (wrong way, fall, manual button, vehicle flags) | `forced` (2,500 rows) | **[obs]** |
| AI gate | `0x43a450` with `0x439680`, `0x439800`, `0x430e50` as queries | `AiGate` (2,500 rows) | **[obs]**; no AI car runs it in the sim |
| Crash camera hand-over | `cNewCrashCameraMode` `0xab2ec0` | `new_crash_next` (1,500 rows), `Camera` | **[obs]** rule, **[inf]** the shot list (3 s cap) |
| Respot speed of a human | `0x439400` | `human_speed` (1,200 rows) | **[obs]** |
| Respot place in Survival | `0x43a6a0`: 80 m behind the truck `(passes + 1) mod trucks` | `Run::respot_target`, `Sim::respot_on_route` | **[obs]** rule, **[inf]** the point it measures from |
| Respot place elsewhere | link search `0x44b8c0` (`0x44ac20`, `0x44b400`, `0x44b5a0`, `0x449a10`, `0x449580`, `0x449e50`) | `ss_ai::respot`, transcribed in 6.18 | **[obs]**; the clearance test **[inf]** |
| Vehicle reset and protection | `0x4cd320` applier, `0x8bfb80` reset | `Car::respawn` plus the speed and the 0.25 s window (6.18) | **[obs]** |

**The state word is the camera mode [obs].** The per-player camera object (`0xa99d70`) asks the current mode for the next one through vtable slot 4 (`0xa99dfa`), switches to `[camera + id x 4 + 0x24]` (`0xa99e3a..0xa99e4c`) and `0xa9a1e0` stores `[current mode + 8]`, the mode's own id, in the first dword of the block (`0xa9a26e..0xa9a274`). The ids are the constants the constructors push to `0xab64c0`: Player 0, Crash 1, NewCrash 2, SplitScreenCrash 3, TakeDown 5, GameEventSequence 6, PostRace 7, RubberNeck 8, Paused 9, OnlineIntro 0xa, WaitForRespot 0xb (4, 0xc and 0xd name no class). `0x4cffb0` calls `0x4d2730` with fourteen stack arguments: argument 9, the block read at `0x4d2802`, is `[world + 0x30]` (the first human's block, whatever the racer), argument 8 the two masks `[world + 0x194]`. `0x4d2730` turns the id into the flags the respot reads: `+0x3e` for RubberNeck and TakeDown, `+0x40` for NewCrash, `+0x3f` for WaitForRespot, `+0x48` for TakeDown with the block byte `+0x57e`. So the producer that 6.15 could not find is the camera: a human is respotted when its camera says so.

**The wreck is the crash machine [obs].** `0x4d28b0` sets the byte `+0x7d` of input 0 to `[veh + 0x67c] != 0x1d` (`0x4d2a14`), the state of the machine of docs/19 (`0x1d` is normal driving); the camera input `+0x12` (the NewCrash trigger, `0x4c0750`) is the same test and `0x7bd7c0` of `0xd71264` not being 1 (a session test **[inf]**). Nothing else starts a crash in a race; a respot resets the machine (`0x8c9270`, `Car::reset_mode`). The sim ran the machine nowhere before this task: since E34 `Sim` runs it (`Car::update_with_crash`, the chassis contacts, the generator `0xd48974`) in a Survival event only, so that every other mode and every replay stays bit for bit what it was.

**The rider machine [obs].** `0x431f70` does nothing while a race word (`[[world+4]+0x20]`) is 6 or 7 in the phases 0, 1, 3 and 4 of the game state (it clears the flag and returns); in the other phases (2, and 5 to 7, where a respot in phase 6 reaches state 2) the update runs. `0x431d90` changes the state, zeroes the time in state (`+0x3c`), logs and tells the camera object. Transitions, in the order the code tests them:

| State | Condition | Next |
|---|---|---|
| any, race running | a car without a human asks to hide (`0x431df0`: input bytes `+0xc` clear, `+0xd` not 1, `+0xe` set) | 4 HIDING |
| phase 7 | network mode (`0x4467f0` = 1) and not racing, or the byte `+0x51` | 4 |
| 0 ONTRACK | `cRespot` started a respot (output `+0xc`) | 2 when the phase is 6, else 3 |
| 0 ONTRACK | the crash flag of input 0 (the position is kept at output `+0x18`) | 1 CRASHING |
| 1 CRASHING | respot started, lives left | 2 (phase 6) or 3 |
| 1 CRASHING | respot started, no lives left (`+5` of the second lives output, or `cLives` `+4` and `+6`) | 5 NOUPDATE |
| 2 | time in state above 0.5 s (`0xba7338`) | 3 PERFORM_RESPOT |
| 3 | the next update | 0 |

Output `+0x14` is true in state 3 (`0x439d80` reads it); the applier `0x4cd320` reads the state itself (`0x4cd3d3`). The timeline of 6.14 (state 2 for 0.5 s, then 3 for 1.5 s) was wrong in order and duration: CRASHING lasts until the respot is decided, state 2 (a respot in phase 6) 0.5 s, state 3 one update.

**The respot component [obs].** `cRespot` `0x43c2e0` (`Logic/Respot/Enabled`, `0xd066dc`) clears its start byte `+0xc` first (`0x43c308`). It acts only when the rider is CRASHING or `0x439d80` forces it (`0x43c3ea..0x43c3f3`; `NOUPDATE` and the vehicle input byte `+0x38` stop it): it records the race time and the crash position the first time, searches the respot link and point of the crash (`0x44b8c0`, output `+0x10` position, `+0x20` direction, `+0x34` link), then asks `0x43a420` for a human (byte `+0xc` of the input of slot `0xd02d78`) or `0x43a450` for the others, and starts the respot (`0x43b7c0`: the speed `+0x30`, the byte `+0xc` set at `0x43ba7d`, the accumulators and the clock reset). `0x43a420` is `0x4399a0` or the WaitForRespot flag or the TakeDown flag; `0x4399a0` is the time in the rider state above the wreck time of the position while the NewCrash camera is not showing. **Forced reasons (`0x439d80`)**: the vehicle input bytes `+0x39`, `+0x3b`, `+0x3c`, `+0x18` (with no wreck state); the wrong-way component's byte `+5`; a height under -200 m (`0xba7e88`); wrong way for longer than `Wrong Way Time Before Respot` (6 s, `0xd06700`), which also sets the respot output `+0xe` (the byte `cLives` reads as the respot being busy, 6.5: it is the wrong-way flag, not a busy flag); the manual respot button when `Manual Respot` (`0xd066dd`, false); a rider with `+0x14` and input `+0xd` while racing; with the byte `+4` of the component of global `0xd02928` set (the race is over **[inf]**), a value `+0x53c` of it at or above 0.

**The wreck time [obs].** `0x791250(rank, ai)` is `Wreck time in seconds` (human) or `Wreck time for AI in seconds` times `Wreck time scale for Position k` of the 0-based position (a position past the eighth keeps the base): 3.0 s in the race, Elimination and Time Trial files, 1.5 s in Nemesis and the two helicopter files, 2.0 s for AI everywhere, all eight scales 1.0. It is only the time-out of a human who is not under the crash camera: the NewCrash camera blocks `0x4399a0` (vehicle input `+0x40`) until it hands over.

**The crash camera [obs, the shots [inf]].** The Player mode returns NewCrash from the camera input `+0x12` (`0xab3c40`, through `0xab6540`). NewCrash (`0xab30e0` enter, `0xab36c0` update, `0xab2ec0` next) runs a list of up to four shots of the camera director through sub-states, the chooser `0xab35d0` ending the sequence (`+0x18`) once more than `3 - 0.75` s have passed (`0xba3850`, `0xd5bc3c`), and hands over to WaitForRespot (`0xb`) when the shots are over after the first frame, or above 3 s on the first-frame flag (set on entry, cleared once the time passes one tick). The port replaces the shot list by its longest total, 3 s (`CRASH_CAMERA_MAX_S`); real sequences are not read and may end earlier **[inf]**. WaitForRespot (`0xab0b80`) returns 6 or itself with the intro and outro tags of the cutscene shots, which are not part of a wreck. The way back to Player is event driven (`0xd9a38c` forces mode 2, the others go through the camera event queue `0x799110`) and was not followed: the port leaves WaitForRespot when the crash flag clears **[inf]**.

**The AI gate [obs].** `0x43a450` answers false when the camera mode is RubberNeck or TakeDown, when another racer is not crashing (or has started a respot) and respotted less than 0.25 s ago (`0xc6fe50`), when the wreck time of the AI (2 s) has not run out, or while `0x439680` says a victim of a wreckage is still waited for (`Maximum Seconds in Victim of Wreckage Condition` 2.5 s). Then three waits: the **pop-out** (`0xd066de`), for a car in a human's view for less than `2 x 2 + 5` s (`Additional Seconds Allowed to Wait for Visibility Delays` 2 s, `Maximum Respot Delay Time for Non Human Players` 5 s): `+0x70 += dt`; the **pop-in** (`0xd066df`), for a respot point seen by a human (`0x430e50` under 1): `+0x74 += dt`; the **near-player delay**, for a respot point near a human (`0x439800`: `Minimum Time to Player` 0.75 s, `Near Player Arc Half Angle` 30 degrees) until `Maximum Delay Duration` (3 s) has passed: `+0x80 += dt`. Each wait answers false and the car is respotted when none holds. The AI cars of a race run it since 6.18 (the Survival event still has none: its trucks are points).

**Where and how fast [obs, the point [inf]].** In Nemesis (`Nemesis Respot System/Enabled`, `0xd6afe4`, true in `nemesis.params` only) the start routine takes `0x43a6a0` instead of the link search. For one human it picks the truck `(cNemesis +0x434 + 1) mod trucks` (`0x43a6ed..0x43a6f7`): `+0x420` of `cNemesis` takes the net passes of each frame (`0x42d5a7..0x42d5c7`), `+0x434` is its running maximum (`0x42d5d6`, `0x42d5de`) and `+0x420` is copied to `[block + 0xc]` (`0x42d609`), which is the field `0x4f0b20` reads as the last truck counted: this closes the open item of 6.15, and the truck the respot picks is the one the pass rule expects next. The car is put 80 m (`0xba7e94`) back along that truck's link from the projection of a vector the truck component keeps (`0xa1d460`, `0xa1ca60`; the record words `+0x57c..0x584` are the truck's own position **[inf]**), its direction is the link's and its speed `0x439400`. For a human that is the link's `Respot Speed Overwrite` when above 1 mph, else `Post-crash rolling start speed` (70 mph in every file, `0xd36ae8`, times 0.44694445), less `(lead + 0.5) x 0xd06758` mph when the vehicle input flag `+0x41` says so, not below 0. The car is therefore moving, not stopped. Elsewhere the point comes from the link search `0x44b8c0`: not a free-link search (the values `0x44b5a0` tests are the open flag of a route and two flag bytes of the start node, not an occupancy, 6.18) and not a branch of `0x43a6a0`, which the start routine reaches only behind the Nemesis flag. 6.18 transcribes it; the respawn button of the sim keeps `Race::respawn_point` (the last checkpoint, stopped).

**Protection and penalty [obs].** The applier `0x4cd320` runs for each racer; the respot output byte `+0xf` (the second mask of `0x4d2730`) sets `veh + 0x1864`, the horizontal-up crash byte of docs/19, and at rider state 3 it places the car (`0x44b9b0` from the stored position and direction) and calls the vehicle reset `0x8bfb80`: the calls `0x8bd0a0`, `0x8bd600`, `0x8bba80`, `0x8bbb30` (reset, transform and velocity of the body: the velocity is the facing times the speed), the four wheel spins = speed / radius, and `veh + 0x189c = Vehicle/Respot/Time to disable collisions for` (`0xd486a4`, 0 to 10 s): a collision-disable window of 0.25 s, the image's value, which no extracted file overrides (6.18); the chassis filter already reads that counter as the kick time. `Wreck penalty` and `Power gained on auto-respot` (`RaceSetup/Powerbar`) are 0 in all six mode files: a respot costs no power. `cLives` takes the life at the rising edge of CRASHING (6.5), so a wreck costs it at the crash, not at the respot.

**Ported.** `ss_modes::wreck` (`Rider`, `Camera`, `Wreck`, `forced`, `human_due`, `AiGate`, `human_speed`, `new_crash_next`) and `ss_sandbox::survival::Run` (crash flag in, respot target out, replacing the speed-drop detector, the 0.5 s and 1.5 s timers and the checkpoint respawn of 6.14). In the sim a Survival event runs the crash machine, so a car that hits something hard is wrecked by the same classifier and the same states as in the vehicle tests; `Sim::respot_on_route` puts it 80 m behind the next truck at 70 mph.

**Measured [obs]** (`ss-sandbox/tests/wreck.rs`, `nem_storm` A, full throttle straight from the grid, no autopilot, the car runs into the wall under the bridge):

| Measure | Value |
|---|---|
| First wreck | tick 1,440 (24.0 s), crash machine state 23 |
| NewCrash camera until WaitForRespot | 3.02 s |
| Respot starts | 3.03 s after the crash (the update after the hand-over) |
| State 2 until state 3 | 0.50 s |
| State 3 | one update, then ONTRACK |
| Car after the respot | 69.9 mph, 86.7 m behind the truck the pass rule expects (80 m at the start of the respot; the truck keeps its 24 to 31 m/s during the 0.5 s of state 2) |
| Wrecks of the autopilot alone | 0 in 120 s on `nem_downtown` and on `nem_storm` |

`modes_flow` (the menu to the results, `nem_storm`, the test takes the wheel for a straight run at the wall once before the sudden death and again in it): the figures of 6.14 changed because the crash machine now wrecks the car and the respot puts it behind the next truck: sudden death at tick 5,820 (97.0 s, was 7,020), the race ends at tick 6,463 (107.7 s, was 7,599), 6 trucks and 37,875 points (was 11 and 83,065), sixth among the generated scores (was second), 4 wrecks. Only the first is the test's own run at the wall; the three others are the autopilot's: the test takes the pilot away while the human drives and hands it back after each respot, and the re-attached pilot (its follower state is stale) enters the hairpin near 1,040 m at 82 mph with the steering at full lock and leaves the road. A pilot that stays attached did not wreck in 80 s after a respot at 70 mph 40 and 200 m ahead of it (one-off runs on `nem_storm`, `supercar_04` and `musclecar_12`), and alone it never wrecks (0 in 150 s on `nem_downtown` and `nem_storm`) **[inf]**: the place and the points of this row measure the stand-in driver more than the respot. Frames: `out/survival-wreck/frame_1430.png .. frame_1700.png` (offscreen, 1280 x 720, `nem_storm`, the Survival HUD): the car upended against the wall beside a truck at tick 1,485 (countdown 52, 16,685 points), upright and nearly still under the chase camera at 1,595 (countdown 50), then back on the road at 1,650 and 1,700 (49 and 48) **[obs]**.

**What stays open.** The shots of the crash camera and the way back to the Player mode; `Forward Respots for Race Time` and `Snap Start Positions` (the placement of every respot outside Nemesis is 6.18); the wheel spin of the reset; the drone respot (`0x4f2d70`, `0x4f3a80`, the `Nemesis/Demolition` respot keys); the crash machine for the helicopter modes of 6.16 (the AI cars and the races are 6.18); the rewind frames, which do not capture the machine, and the `SS_FX` spark tap, which the chassis listener of a Survival event replaces; what `0x4d28b0` and the camera feed give the flags `+0x39`, `+0x3b`, `+0x3c`, `+0x18` of the vehicle input; and the first truck of the pass rule: the exe starts `+0x420` at 0 and expects index `(0 + 1) mod trucks` first, the port counts from -1 **[?]**.

### 6.18 The crash and the respot in a race (G35)

**The question.** 6.17 decoded what wrecks a car and left three things open outside Survival: where a respot puts the car (the link search of about 2,600 bytes), what the vehicle's crash machine does to a race when it runs, and what protects the car after the respot. **Where does a wrecked car come back in an ordinary race, for the human and for an AI car, and does running the crash machine change a race that has no wreck?** Read statically (`analysis/analysis.sqlite`, capstone) and replayed on the interpreter (`tools/vehicle/emu.py` over the lane objects of the real `.lip` files, `tools/ai/lane_emu.py`); nothing ran the original. The one-shot facts are locked by `check_g35_race_respot.py`; the pure logic is `ss-ai/src/respot.rs`, replayed in `ss-sandbox/tests/respot_golden.rs` (`tools/ai/golden_respot.py`, 1,909 rows of `specs/data/ai-golden-respot.tsv`); the car side is `ss-sandbox/src/wrecks.rs`, tested in `ss-sandbox/tests/g35_wrecks.rs`.

| Part | Where in the exe | Port | Mark |
|---|---|---|---|
| Link the car was last on | `cRespot` `+0x98` (`0x43c3e2`, bookkeeping `0x43c409..0x43c4c8`) | `Wrecks::last`, the lane search of the route planner | **[obs]** rule, **[inf]** the locator |
| Search | `0x44b8c0`, mode 0 | `respot::respot` | **[obs]** |
| Open link that allows a respot | `0x44b5a0` with `0x4496a0`, `0x44aa60`, `0x44b400` | `Lane::open_link`, `link_ok`, `find_open`, `walk` (622 rows) | **[obs]** |
| Candidate loop | `0x44ac20` | `respot::choose` (487 rows, ground and clearance hooked) | **[obs]** |
| Lateral slot | `0x449a10` | `respot::slot` (800 rows) | **[obs]** |
| Ground ray | `0x449580` | `World3::ground` (`World::cast_ray`) | **[obs]** shape, **[inf]** the ray's layer |
| Clearance | `0x449e50` | `World3::clear`: no other car in the 5 m by 50 m corridor | **[inf]** |
| Heading | `0x439070` (with `0xa1c780`) | `respot::heading` | **[obs]** 50 m of lane, **[inf]** the choice at a fork |
| Speed, human | `0x439400` | `human_speed` with the node extra `+0x24` | **[obs]** |
| Speed, AI | `0x439400`, the other branch | the human speed | **[?]** |
| Collision window | `0xd486a4` into `veh+0x189c` by `0x8bfb80` | `NO_COLLISION_S` into `t189c` | **[obs]** |
| AI trigger | `0x43a450` | `AiGate` with stand-ins for the camera queries | **[obs]** gate, **[inf]** its inputs |

```mermaid
flowchart TD
  A["cRespot: rider CRASHING or forced<br/>0x43c2e0"] --> B["last link of the car +0x98<br/>(else nearest to the crash)"]
  B --> C["0x44b5a0: open section and start node allows a respot?<br/>else walk 0x44b400 / nearest open section 0x44aa60"]
  C --> D{"0x44ac20 candidate: start node allows,<br/>free slot 0x449a10, ground 0x449580, clear 0x449e50"}
  D -- "no (up to 2,100 links)" --> E["next link: same section or open section,<br/>behind when the node flag +0x29 is set"]
  E --> D
  D -- "yes, or after 200 links" --> F["link, point, +0.2 m along the normal<br/>0x43b7c0 then 0x439070 heading, 0x439400 speed"]
  F --> G["rider state 2 for 0.5 s, state 3: 0x44b9b0 frame,<br/>0x8bfb80 reset, 0.25 s without collisions"]
```

**Two corrections to 6.17 [obs].** First, `0x43a6a0` has no branch for the other modes: the start routine `0x43b7c0` reaches it only behind `Nemesis Respot System` (`0xd6afe4`, `0x43b915`, call at `0x43b932`); elsewhere the position and the link that the search of `cRespot` stored (`0x43c57c`, outputs `+0x10`, `+0x34`) stand, and with no link the routine returns before it sets its started byte (`0x43b9a5`, `0x43ba7d`), so no respot starts and `cRespot` tries again on the next update. Second, the values `0x44b5a0` and its helpers test are not an occupancy: the first float of a section's extra against 0.01 (`0xbc07ac`) says whether the route is open (1.0 in all 344 sections of the 18 tracks, 0 for a route a powerplay timeline closed), the byte `+0xd` of that extra is read once, and two bytes of the start node's extra decide the rest.

**What `cRespot` gives the search [obs].** The link under the car is kept in `+0x98` while the rider is on track and the route of that link is open; when the car crashes the search starts from it, with the crash position (recorded at the first update), the number of racers and the positions of the racers (`+0x175c` of each vehicle, through the vehicle input `+0x14`). The vehicle input also carries a mode word at `+0x1c` with the debug fields of `Respot/Force Respot` beside it (`+0x18`, `+0x24`); in play it is 0, and the modes 1 and 2 of `0x44b7e0` (100 m back or 200 m ahead of a given link, `0xd6acd8 + 0x54` and `+0x50`) belong to that panel **[inf]**: not ported. A car never tracked starts from the nearest link to the crash (`0xa1a1a0`).

**The walk [obs].** Bytes of the node extra (`+0x28` to `+0x2b`, word 10 in `ss_level::track`): `+0x28` allows a respot at the node (3,201 of the 3,954 nodes of the 18 tracks), `+0x29` sends the walk backwards along the lane (502 nodes), 252 nodes have neither. Of the link under the car, `0x44b5a0` keeps the link itself when its section is open and its start node allows a respot (`0x4496a0`); when the start node does not, the walk `0x44b400` looks through the neighbours (ahead, or behind when `+0x29` is set), skips one whose section is closed while the car's is open, and when none has a node that allows a respot it jumps to the nearest open section (`0x44aa60`: the first link of the next open section, the last of the previous one, recursing through closed ones) and starts again. A closed section whose byte `+0xd` is 0 tries the walk first; otherwise it goes straight to the nearest open section. The executable recurses without end on a cycle of closed sections: the port stops a branch at a link already on its path. Replayed on random open and closed patterns over five real tracks: 622 rows, bit for bit.

**The candidate loop [obs].** `0x44ac20` tests the link, and when its start node allows a respot the candidate is the start node's position moved to a free lateral slot (below), dropped on the ground by the ray `0x449580` (from 2.5 m above to 15 m below; no ground refuses the candidate), lifted 0.2 m along the ground normal (`0xd0dd7c`), then checked by `0x449e50`. The first clear candidate wins, and so does any candidate after 200 links (`0x44aff8`) whatever the check says. Otherwise the next link is the first successor that stays in the section or enters one whose first float is above 0.0001, else the last one tried; the successors are those behind when the start node has `+0x29`, else those ahead, and a link with no successor ahead ends the search; the length of every link left behind is added to a distance that `cRespot` keeps for the fairness rule (`Forward Respots for Race Time`, off); after 2,100 links the search gives up. The run of the original over 487 candidate rows (a hash of the point stands for the ray and for the check) matches the port in the link, the point and the distance walked; 364 rows walk on past the first link.

**The lateral slot [obs].** `0x449a10` takes the point at the start of the link. The width between the two edge points gives the slot count `n = trunc(0.4 x width)` (`0xba28e8`, truncated by `0x7567e0`, at least 1, at most the number of racers); every racer but the car itself that stands within 3 m of the spot along the link takes the slot of its lateral coordinate. With none, the spot is the middle of the width; otherwise it is the free slot nearest to the middle index `n / 2` (the lowest on a tie) at `(k + 0.5) / n` of the width, kept between 0.2 and 0.8; with every slot taken the point stays at the start node. 800 rows, 593 with cars, 28 with no free slot, bit for bit.

**The clearance [inf].** `0x449e50` builds a box at the candidate, 2.5 m to each side and 25 m to each end along the heading, and casts its edges against the shapes of every body within 50 m (`0x79e8d0`, five steps along the box). The Havok query is not rebuilt: the port refuses a spot with another car's centre inside the corridor widened by the half extents of a car, which defers a respot until the cars ahead and behind are 27 m away or further **[inf]**.

**The spot, the heading and the speed.** The start routine stores the position, and `0x439070` the heading: from the spot towards the lane point 50 m ahead of its projection on the link (`0xd0670c`, which is the `TrackCurvature` `Orientation Look Ahead` of the file); `0xa1c780` ranks the successors at a fork by their heading, the port takes the one in the same section **[inf]**. The applier lifts the car again by 0.2 m along the same normal and gives it the frame of the normal and the heading (`0x44b9b0`); the car moves along the heading at the speed of `0x439400`. For the human that is the node extra's `Respot Speed Overwrite` (`+0x24`) when above 1 mph (16 nodes, 80 to 100 mph), else the rolling start speed, 70 mph. The other branch starts from the word `+4` of the node extra when above 0 (285 nodes) or the car's top speed (`*[veh+0x830]`) and reduces it by the curvature of the lane ahead (`0x439210`) through a static curve of 11 points (`0xd6b070`, evaluated by `0x579220`; the tweak `Respot speed proportion (to the max speed of the car)` may feed it): not decoded **[?]**, the port gives the AI cars the human speed **[inf]**.

**The collision window [obs].** `Vehicle/Respot/Time to disable collisions for` (`0xd486a4`, registered at `0xb8af32`, 0 to 10 s) is 0.25 s in the executable's image and no extracted parameter file holds the key, so the window is 0.25 s. `0x8bfb80` copies it into `veh+0x189c`, the counter the chassis filter reads as the kick time (`ss_vehicle::chassis_filter::KICK_TIME`, 0.25 s, which refuses the collision types 1 and 8 while it runs): the respot sets it, no new switch in `ss-physics` is needed. The open item of 6.17 closes.

**The crash machine in a race [obs].** `Options::wrecks` (off in `Options::default`, on for a plain race, an Elimination and a Time Trial in `mode::options`; a Survival or a helicopter event keeps its own handling) attaches the crash machine and the chassis listener to the human and to every AI car, with one generator for all (`0xd48974`, stepped in the order human, AI cars). The first run of the machine in a race diverged from the one without it within 7 ticks, with no wreck: in normal driving `mode_step` writes the centre of mass every tick, and the adapter rebuilt the body's position as `origin + rot x com` from `tf.pos - rot x com`, moving the body by one ulp. The write is now skipped when the centre does not change (every Survival figure is unchanged: the `wreck`, `survival`, `modes_flow` and `replay` tests pass). The human's car is then identical with and without the machine in the three races tried for 2,449 (downtown, first impact the machine reacts to), 2,700 and 2,700 ticks (docks and graveyard, the end of the 45 s compared): the machine changes a race at the first impact, where the original's contact and reaction code acts, not before.

**Measured [obs]** (`g35_wrecks.rs`; the human drives at full throttle from the grid and hits a wall, no pilot):

| Measure | downtown A | docks B |
|---|---|---|
| First wreck (rider CRASHING) | tick 1,578 | tick 2,102 |
| Car put back (PERFORM_RESPOT) | tick 1,790: 212 ticks, 3.53 s (crash camera 3 s, state 2 0.5 s) | tick 2,314: 212 ticks |
| After the respot | 70.0 mph, on lane link 188 | 69.9 mph, on lane link 74 |
| From the car's place at the first crash tick | 18.9 m | 10.9 m |

The same in an Elimination with seven AI cars (crash tick 2,389, back at 2,601, 69.9 mph) and in a Time Trial (1,578, 1,790, 70.0 mph, the wreck time 3 s of both files). The AI cars, four 120 s races with the human on the pilot (downtown, docks, graveyard, powerplant): 19 respots by the rider machine, the time in CRASHING 2.03 s on average (the AI wreck time is 2 s, `0x791250`), every car back on the lane at 70 mph give or take 12; the stuck monitor of docs/44 fires 18 times in those races with the machine against 41 without, the others being cars that crashed. Frames (`out/g35-wreck/frame_1560.png` to `frame_1900.png`, offscreen, 1280 x 720, downtown A, the human's chase camera, viewed): 1560 the car in the air above the road, 1640 upside down on it, 1760 upright against the wall on the left, 1800 and 1840 on the middle of the road under the overpass, upright, rolling at 70 mph. The renderer draws the human's car and the trucks only, so there is no frame of an AI respot.

**What stays open.** The clearance test as the executable casts it and the choice of the successor at a fork (`0xa1c780`); the AI respot speed (`0x439210`, the curve `0xd6b070`); the visibility and near-player queries of the AI gate (`0x430e50`, `0x439800`, `0x439680`), for which the port uses the human's heading as a camera (a car within 35 degrees and 400 m is in view, a spot within 30 degrees and 0.75 s of travel is near) **[inf]**; the debug modes 1 and 2 of the search; `Forward Respots for Race Time` and `Snap Start Positions`; the wrong-way, fall and manual reasons for the AI cars; the helicopter modes (they have no crash machine); the frames of an AI respot; the rewind of the crash machine.

## 7. Open **[?]**

- The frame time `0xd72320` of the delay and whether the logic frame is 1/30 or 1/60 s.
- Where the Disqualified key of an eliminated racer comes from, and whether an eliminated car keeps its distance.
- The effect of `0x8bc620` and of the `+0x1866` flag on the vehicle.
- The order of component updates between racers inside one frame (it decides, for the human as last survivor, the tick of the finish).
- The source of the episode modifier `+0x9a4` and the profile field that holds the Time Trial DCB for the call of `0x79cae0`.
- Whether the original plays the `eliminated` cue at the start of the first window, and the initial value of the output's `+0xc`.
- Who sets the overlay's Elimination flag `+0x4ca` (`0x55c8b0`), the visibility of the countdown label, and the controller behaviour of mode 1 after `0x8bc620`.
- The consumer of the DangerState level, the camera when the player is eliminated, and whether the laps output's `+0x3c` is the race time (section 5.1).
- The Position Based variant (`0xd0b564..0xd0b56c` targets 6, 3, 1 by lap) and Cross Finish Line: coded in the exe, off in all data, not ported.
- Whether the table of `Rank By` values reaches the HUD in the same order.
- Survival (section 6): the value of the near bound `0xd71d48` (a NaN in the image); the unit of `Drive Speed` and of the keyframed `Acceleration`; the lateral extent of the pass zone of `UpdateOvertake` and who clears the record counters `+0x30` / `+0x34` each frame; the player flags the level component tests for the 3-level wreck loss (`0x4ecf8a`); which gap each of the four thresholds of the drone rule `0x4f2a70` tests; the producer of the vehicle state word behind the cRespot output `+0xc` (6.15); the code of the target, trigger and aggression components; the tie rule of `0x79c9a0` between the human and a generated score.
- Air Strike and Air Revenge (sections 6.10, 6.13): the entry points of helicopter states 2, 6 and 8 and the roles of states 1 and 7, the priority of the transitions, the reader of the health field `+0x828`, the input fields of the missile-wave score, the x87 precision of the original, the internal state machine of the helicopter release mechanic.
- Air Strike and Air Revenge on the road (section 6.16): the reader of the five `Scoring/MissileWave` cells (`0xd7e9f8`, `0xd7ea00`, `0xd7ea08`, `0xd36d40`, `0xd36d48`), hence the PERFECT / GOOD / SURVIVED rule; the DCB slot of the Air Revenge times; the aim, lock and wave types of the missile mechanic; the map of the episode counters to `Outcome::stats`; the helicopter-only links; the nose axis and the rotor of the model; the player's powerplay fire (button, level 1, reach).

## 8. Mistakes

1. **Search outside the project.** A `find /` for `season.xml` was started before the data was known to be under `out/resident/`; it ran in the background for minutes and found nothing useful. Fix: the data is always read from `out/resident/` and the ark names; the scope rule (project only) was restated.
2. **A `cat >` without its heredoc** waited on standard input and blocked a command until the timeout; commands now write files with the editor tool.
3. **A probe took the first `Time to beat in Season Mode` in an overlay**, which belongs to the Air Revenge group, and printed 125, 130, 105 s for Time Trial events. The Rust test reads the `DCB/TimeTrial` group and failed against the probe's numbers; the group-specific values (69 to 114 s) are the right ones.
4. **A check asserted a `cmp` at `0x442860`**; the instruction is the jump target `0x44285c`, `0x442860` is the `setne`. Corrected in the check.
5. **`Race::hud` takes the number of opponents**, not of racers: the first Elimination HUD said 9 racers. Test caught it.
6. **A Time Trial test chose a locked event** and saw no credit; the career opens an episode by its play order, so the test sets that field.
7. **The Elimination HUD was planned from the sentence "the HUD file carries the two elements"** (section 3 as first written). The file only names them: every `Enable` is false, and the first implementation fed `ElimTimer*` calls into clips that `dialsinfo.gfx` never places, so nothing showed. The real feed (the race-ends overlay) was found by following `TEXT_ELIMINATION_IN` to `0x4c5760`.
8. **A hard-coded time to beat (114 s) in the Time Trial flow test** came from another event; the test now reads the overlay of the event it walks to.
9. **Plain braking for an eliminated car** made it reverse after it stopped (11.6 m/s ten seconds later); the sticky stop flag holds it.
10. **The sound test expected only the ten warning cues**; the decoded logic also plays `eliminated` when the window opens and when it ends, and the test now says so.
11. **The first parameter reader of the check used `\w+` for numbers** and cut `0.0968749` to `0`; the pattern now takes dots.
12. **A zero-context patch staged for `ss-native/src/main.rs` put two of my hunks inside statements** (the diff placed pure insertions next to a duplicated line while other sessions' hunks shifted the lines), and the commit did not compile. Found by building `git archive HEAD` in a scratch folder; fixed with the blocks inserted at their anchors, and every later partial commit is built from the archive first.
12. **(N32) A wrong argument order in the first score golden.** `cScoreTruckOvertake::Update` and `cScoreDistanceRaced::Update` take the input record as their second argument (three pushes before `mov ebx, [esp + 0x14]`) and the score output as the third; the first generator passed the record third, no row scored and the Rust side disagreed. Fix: count the pushes, then read the integer copy from the output.
13. **(N32) `Setup::parse` cut a key at the " = " inside a quoted name** (`'Initial Amount (smaller = faster release)' = 0.3`), so the pool fire rate read 0. Fix: a quoted key ends at `' = `.
14. **(N32) A test helper restarted the player's distance at every call**, which flipped the convoy's crossing test and paid the countdown; the trace of the rows showed passes at the wrong time. The helper now carries the distance.
15. **(N32) The overlay groups are `RaceSetupOverlay/...`, not `RaceSetup/...`**: the score tables read as absent until the prefix was added. A sandbox test also expected eight passes in 20 s at 90 mph where the arithmetic (trucks keep 24 m/s, 320 m gained) gives six; the test runs 30 s.
16. **(N32) `End Condition When Player is 1st` was read as a Survival rule.** `0x442700` needs the byte `+8` of the session singleton, which is the network flag (cleared by the teardown, read by a getter); in a single-player Survival it never holds.
17. **(N32) The first draft of section 6 carried three wrong numbers**: a vtable for `cVictim` made up from a neighbour (`0xba7190` is the one), Air Strike's destroyed-helicopter base (5,000, not 1,000) and the sum of the first sixteen awards (89, not 94). Each is now taken from the RTTI list, the setup file or the table the Rust test locks.
18. **(N32) Two addresses were copied wrongly into the check** (`0x446c50` for `0x446c4d`, and `[esp + 0x8]` for `[esp + 8]`, the form the instruction table stores); the check lists the real ones. The interpreter lacked the one-operand `imul` that `0x78d290` uses for its division by 100; `tools/vehicle/emu.py` now has it.
19. **(B33) "The `Timer` element has no clip" (Z32, section 4.2)** was inherited and wrong: `mc_largeTimer` is placed and `LargeTimer*` are its functions; the claim came from looking for the names `mc_elimTimer`/`SetTimer(zString)` of another element. The HUD now shows the race time.
20. **(B33) The first score port kept x87 intermediates in f64** (6 of the 129 kill rows of the golden differed in the last bit); the interpreter rounds every operation to f32 and so does the port. The first `Curve::eval` associated the interpolation as `lo + diff x t` with `t = u x inv`, one unit in the last place from `0x579220`; the Air Revenge rows caught it.
21. **(B33) The first Air Strike golden wrote the score table for players 1..7**; the code reads players 2..8 of an eight-cell table. The damage golden hooks the destroy path, so its manager byte is the pass-through of `+0x35`, not the destroyed state; the test says so.
22. **(B33) The first Air Strike session test wrecked inside the first second**, where the lives rule (clock above 1.0) pays nothing; and a compile break came from another session's uncommitted `Outcome::scores` field, so `Session::finish` returns its own `Finish`.

19. **(A33) The convoy stand-in counted the antipode of the wrap as a pass.** A stopped car 'passed' twenty trucks in a minute; the first N32 figures (49 trucks, 834,635 points) held such passes. Fix: a pass counts only under a quarter of the circuit; the table of 6.9 is re-measured.
20. **(A33) The 0.25 s impact window of the first wreck detector never fired**: a wall scrape at full throttle takes about 2 s to stop the car. A 2 s window with a 'not braking' condition replaced it.
21. **(A33) `0x560970` was first read as the Large Score element's setter**: it belongs to the Opponent Score element (`SetSecondaryScore`, stored at `+0x100`); the Large Score is fed by message `0x30`. Found by following the stores of the element table, not the name of the string.
22. **(A33) 'Trucks Overtaken Score' and 'Final Countdown' as HUD elements (section 6.11)**: both strings sit in the debug function `0x42e0f0`.
23. **(A33) `HudLayer::for_mode` read the string table with `entry()` on an `_unnamed/...` path**, which only an extracted folder resolves; the offscreen path over `resident.ark` failed with 'no string table' (the Elimination countdown, section 4.2, had the same latent defect). It goes through `ResidentSource` now.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| How many modes does the season use? | 8 `GameMode` names, 6 `Type`s, 72 events: Race 33, Elimination 11, Time Trial 11, Survival 8, Air Revenge 5, Air Strike 4 | **[obs]** |
| Is there a Detonator mode? | no: a popup movie and barrel texts only | **[obs]** |
| What does Elimination do? | seven windows (60 s, then 20 s), the worst-placed survivor out each time after 0.1 s, the last one standing wins | **[obs]** exe, **[inf]** port choices |
| Does the port run it? | yes from the season menu (native and web loops): rules, countdown overlay and sounds decoded and ported, victims brake, career hand-over; the interactive loops draw no HUD yet | **[obs]** exe and tests, **[inf]** port choices |
| What does the Elimination HUD show? | the position; the countdown is the race-ends overlay (`ceil(remaining)`, label `TEXT_ELIMINATION_IN`); the dedicated Elimination elements are disabled in the data and have no clip | **[obs]** |
| What happens to an eliminated car? | `0x8bc620`: control mode 1 towards a point 2 m away, flag `+0x1865` | **[obs]**, effect of mode 1 **[?]** |
| Where does the Time Trial skill come from? | profile `TimeTrialDCB` + `DCB Values per Episode[play order]` | **[obs]** |
| Where do Time Trial places come from? | seven generated times from the overlay's time to beat and the DCB curve | **[obs]** |
| What is left in the season? | Survival (8 events) is decoded and ported headless, started by no loop; Air Strike and Air Revenge (9 events) have their score, damage, generated results and end ported and checked (6.13), the helicopter itself is not; the gaps of section 7 for Elimination and Time Trial (22 events) | **[obs]** |
| What ends a Survival race? | not the countdown: at 0 it begins a sudden death, and the next wreck takes the only life; 1.25 s later the race finishes | **[obs]** |
| How does a truck pay time? | `ceil(10 x 0.9^(n-1))` seconds for the n-th truck passed (10, 9, 9, 8, ...), added as `award x new passes` each frame, clamp 0 to 3,600 | **[obs]**, 900 golden rows |
| How is Survival scored? | the n-th truck gives `5,000 + 500 (n - 1)`, plus 5 points per 50 m; the seven other places are generated from two tables of the track overlay; ranked by Score, shown as points | **[obs]**, 1,800 + 600 golden rows |
| What are the trucks? | 8 keyframed `NemesisTruck01` at 60 (mph **[inf]**), x 0.6 when slowed, up to x 1.3 with the level, x 1.15 in sudden death; barrels from five pools by level | **[obs]** formulas, **[inf]** the convoy motion |
| Is `End Condition When Player is 1st` a Survival rule? | no: it needs the network flag | **[obs]** bytes, **[inf]** meaning |
| Does a Time Trial have medals, goals or a ghost? | no medal by time and no ghost: the exe has no such string; `Goals Enabled` is a cell nothing reads; the three goal values sit in one unused overlay; the only `gold` is the season tile of a first place | **[obs]** |
| Where is the Time Trial lap time shown? | the Timer element (`mc_largeTimer`, `LargeTimer*`), fed by `0x5596f0` with the laps output `+0x3c` | **[obs]**, source field **[inf]** |
| What does `IsDestroyable` do? | only the health fraction written for the HUD; the helicopter is destroyed at `damage >= life` either way | **[obs]** |
| How are Air Strike and Air Revenge results generated? | `0x78d530` scores (tens) and `0x78d3b0` times, 500 golden rows each | **[obs]** |
