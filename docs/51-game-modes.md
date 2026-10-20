# 51 — Game modes: the season beyond the race, and the Elimination mode

**The question.** The port runs one kind of event, a lap race against seven cars. The season has 72 events and the quick-play menu offers six game modes. **Which modes exist in the data, how many events use each, what rules does the executable give each one, and which of them does the port run?** The answer decides what the next gameplay work is: a mode that fills 11 events of 72 is a sixth of the career.

> Provenance: written by Claude under human direction (task Y31). Code: `ss/ss-modes/` (new crate: `setup.rs`, `rank.rs`, `elimination.rs`, `session.rs`, `timetrial.rs`), `Options::game_mode` and `Sim::elimination` in `ss/ss-sandbox/src/sim.rs`; tests `ss/ss-modes/tests/real_data.rs`, `ss/ss-sandbox/tests/elimination.rs`, `ss/ss-sandbox/tests/time_trial.rs`; check `specs/checks/check_y31_game_modes.py`. Tags: **[obs]** measured by that check or by a test on the data or the exe bytes, **[inf]** chosen or deduced, **[?]** open. Nothing was run in the original and no debugger or Ghidra session was used: the exe is read through `analysis/analysis.sqlite` and a capstone disassembly of the file.

## 1. Result: eight season modes, three kinds of port state

| Season `GameMode` | Setup `Type` | Events (qualifier + extra, championship) | Rules read in the setup file | Port |
|---|---|---|---|---|
| `QuickRace` | Race | 21 (21 + 0) | 3 laps by default, 8 racers, ends on laps, ranked by Disqualified, Distance Raced, Total Race Time | **playable** (docs/39, 41, 44, 46) |
| `ChampRace` | Race | 11 (championship) | as `QuickRace`, AI difficulty file `Champ`, 3 laps | **playable** |
| `FinalChampRace` | Race | 1 (championship) | as `ChampRace`, laps overridden to 3 | **playable** |
| `Elimination` | Elimination | 11 (9 + 2) | Time Based windows 60 s then 6 x 20 s, delay 0.1 s, ends on elimination and on "last x players" (1), laps ignored, AI file `Elimination` | **partial**: rules ported, tested on the real sim, career hand-over done; section 3 |
| `TimeTrial` | Time Trial | 11 (5 + 6; all 11 fix the car) | 1 lap, 1 player plus generated times, goals enabled, hardcore self-firing powerplays on, triggered ones off, ranked by Total Race Time | **partial**: places ported (section 5); no ghost, goal medals or hardcore powerplays |
| `Nemesis` | Survival | 8 (7 + 1) | `nem_*` tracks, 1 player, 45 s countdown refilled by overtaking trucks, 1 life, Nemesis on, 42 laps, ranked by Score then Distance | absent |
| `HelicopterSurvival` | Air Strike | 4 (2 + 2) | 1 player, 3 lives, Nemesis (helicopter) on, ends on lives or Nemesis destroyed, ranked by Score | absent |
| `HelicopterRevenge` | Air Revenge | 5 (4 + 1) | 1 player, Nemesis on, ends when the Nemesis is destroyed, ranked by Total Race Time | absent |

Events by state **[obs]** (`tests/real_data.rs`, `modes.counts=[33, 11, 11, 8, 4, 5, 0]`): playable 33, partial 22, absent 17, of 72. By `Type`: Race 33, Elimination 11, Time Trial 11, Survival 8, Air Strike 4, Air Revenge 5, Other 0. **Elimination and Time Trial tie at 11 events; Elimination was taken first because 9 of its events are qualifiers (a Time Trial has 5), and because it is the only non-race mode offered in all three play modes (single player, multiplayer, split screen) of `ui/logic/trackfiltration.xml`.** The quick-play catalogue lists 11 sub-tracks for `QuickRace`, `TimeTrial` and `Elimination`, 4 for `Nemesis` and 5 for each helicopter mode.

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
8. **Vehicle.** The vehicle-state component `0x432290` calls `0x8bc620` for a racer whose `+5` is set (it writes a flag at `+0x1865` and a position offset at `+0x187c`); a finished racer that is not eliminated gets `+0x1866`. What the first does to the car on screen is not decoded **[?]**.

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
| Eliminated AI cars | keep driving; only their rank and finish change; no explosion | **[inf]** |
| Human's finish time in the outcome | the race clock at the human's elimination | **[inf]** |
| Position Based, Cross Finish Line, Lapped Car | refused: `Session::new` returns `None` if a setup enables one | no setup does **[obs]** |

Measured on the real sim (`tests/elimination.rs`, downtown A, the autopilot and seven AI cars, AI file `Elimination`) **[obs]**: the seven eliminations come at 60.13, 80.15, 100.17, 120.19, 140.23, 160.25 and 180.28 s of race time (the 0.1 s delay plus about one frame per window), each victim is the racer last in distance when its window ended, the order out was racers 5, 6, 4, 3, 7, 2, 1, the autopilot survived and finished in first place at 180.28 s, and the result went through `Career::finish_race` (credits of place 1, no leaderboard: `ELIMINATION` has no board definition, so none is written, matching docs/49 section 5c). `tests/real_data.rs` runs the same session with synthetic speeds so that the human is the first one out (place 8, credit 5, no board).

## 4. What the mode needs that the port does not have

- A start from the menu: the native and web loops build their `Options` without `game_mode` and without AI by default; `Options::game_mode` is the hook and the season event's `GameMode` the value (both loops already call `Sim::outcome` and `Career::finish_race`).
- The HUD: the countdown element, the position element, the warning sounds and the "eliminated" message (strings `TEXT_ELIMINATION_IN`, `Menu/Elimination/eliminated`).
- The car's end: the `0x8bc620` effect on an eliminated car, the camera when the player is out, and removing eliminated AI cars from the road.
- The AI skill of the mode: the difficulty file `Elimination` is selected by the test; its reading is the one of docs/44.
- The tutorial (`ShownEliminationTutorialVideo`, `PlayTimeElimination`, `EliminationSurvived` in the profile).

## 5. Time Trial: the places come from generated times

The mode has `Max players = 1` and `Fill remaining slots with dummy players = true`: the human drives alone and the seven other results are numbers. `0x79cae0` reads the player's DCB for the mode (`0x7d7b50` on the object at `+0x988`, or `0x78cca0` on `+0x9a8` when the object's first field is 2) and the episode modifier at `+0x9a4`, adds them (the log line "Skill = %.3f, (Player DCB = %.3f + EpisodeModifier = %.3f)") and calls `0x78d110`, which fills eight floats **[obs]** (bytes locked by the check):

| Entry | Value |
|---|---|
| 0 | -1 (the human's slot) |
| 1 | `Time to beat in Season Mode` of the track overlay (`002;` in `RaceSetupOverlay/DCB/TimeTrial`) |
| 2..7 | time to beat + `share(i)` x `Time difference for last AI vs DCB`(skill) + `random[0,1)` x `Time trial max randomness` (0.5 s) |

`share(i) = clamp((i/7 - (i-1)/7) x 0.5 + (i-1)/7, 0, 1)`, that is 0.214, 0.357, ..., 0.929; the curve is the 10-sample piecewise-linear table `56 53 50 ... 29` over `[0, 1]` evaluated by `0x579220`; the random generator is the engine's at `0xd368c4` (docs/44). `0x79ca40` stores the eight as `{index, 0, time}` records. The human's place is its rank among them.

The overlay of an event is `gamelogic/tracks/<track>/params/racesetupoverlay_<subtrack>[<variation if 2 or more>].params`; the 11 events have one each, with the same curve and randomness, and times to beat of 69, 70, 77, 81, 85, 88, 89, 95, 98, 109 and 114 s **[obs]** (`tests/real_data.rs`).

Port: `ss_modes::timetrial` has `Curve` (the `0x579220` port), `ai_times`, `place` and `order`; `Career::finish_race` then pays the credits of that place and writes the `<TRACK>_<SUB>_TIMETRIAL` board with the lap time (`tests/time_trial.rs`: the autopilot drives Graveyard B alone in a Truck_02, 138.07 s against a time to beat of 114 s, place 5 of 8 with the test's generator). **Missing**: the player's `TimeTrialDCB` and the episode modifier reach `ai_times` only through the caller (the career has the DCB, not the `+0x9a4` modifier source **[?]**); the exe's random state at that moment is not reproducible, so the seven times are exact only without the randomness term; a tie with a generated time is resolved as a win for the human **[?]**; the lap-time goals, the hardcore self-firing powerplays (`Use Hardcore Powerplays`) and the pre-race "time to beat" screen.

## 6. The three modes still absent

| Mode | What the data fixes | What is missing |
|---|---|---|
| Survival (`Nemesis`, 8 events) | one player on a `nem_*` track, a truck convoy (`Selection0..7 = TruckTemplate`, `8..14 = DemolitionTemplate`), a 45 s countdown refilled by 10 s per truck overtaken (`Truck Overtake`), 1 life, score from overtakes (base 5,000 plus 10 % per overtake), combos of 3 actions per level, rolling start at 60 mph, respots by the Nemesis respot system | the Nemesis component (`cNemesis`, vtable `0xba6b90`), the truck AI (`ssai`, docs/44), the countdown and lives components, the score |
| Air Strike (`HelicopterSurvival`, 4) | one player, 3 lives, the helicopter Nemesis, end on lives or Nemesis destroyed, ranked by Score | the helicopter and its weapons, `gamelogic/nemesis/helicoptertemplate.params` |
| Air Revenge (`HelicopterRevenge`, 5) | one player, the helicopter as the target, end when it is destroyed, ranked by time, `Time to beat` from the overlay | as above |

Their results go to the boards `NEMESIS` and `HELICOPTERSURVIVAL` by points and `HELICOPTERREVENGE` by time (docs/49 section 5c: `0x485c30` treats `HELICOPTERREVENGE` as a time mode).

## 7. Open **[?]**

- The frame time `0xd72320` of the delay and whether the logic frame is 1/30 or 1/60 s.
- Where the Disqualified key of an eliminated racer comes from, and whether an eliminated car keeps its distance.
- The effect of `0x8bc620` and of the `+0x1866` flag on the vehicle.
- The order of component updates between racers inside one frame (it decides, for the human as last survivor, the tick of the finish).
- The source of the episode modifier `+0x9a4` and the profile field that holds the Time Trial DCB for the call of `0x79cae0`.
- The Position Based variant (`0xd0b564..0xd0b56c` targets 6, 3, 1 by lap) and Cross Finish Line: coded in the exe, off in all data, not ported.
- Whether the table of `Rank By` values reaches the HUD in the same order.

## 8. Mistakes

1. **Search outside the project.** A `find /` for `season.xml` was started before the data was known to be under `out/resident/`; it ran in the background for minutes and found nothing useful. Fix: the data is always read from `out/resident/` and the ark names; the scope rule (project only) was restated.
2. **A `cat >` without its heredoc** waited on standard input and blocked a command until the timeout; commands now write files with the editor tool.
3. **A probe took the first `Time to beat in Season Mode` in an overlay**, which belongs to the Air Revenge group, and printed 125, 130, 105 s for Time Trial events. The Rust test reads the `DCB/TimeTrial` group and failed against the probe's numbers; the group-specific values (69 to 114 s) are the right ones.
4. **A check asserted a `cmp` at `0x442860`**; the instruction is the jump target `0x44285c`, `0x442860` is the `setne`. Corrected in the check.
5. **`Race::hud` takes the number of opponents**, not of racers: the first Elimination HUD said 9 racers. Test caught it.
6. **A Time Trial test chose a locked event** and saw no credit; the career opens an episode by its play order, so the test sets that field.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| How many modes does the season use? | 8 `GameMode` names, 6 `Type`s, 72 events: Race 33, Elimination 11, Time Trial 11, Survival 8, Air Revenge 5, Air Strike 4 | **[obs]** |
| Is there a Detonator mode? | no: a popup movie and barrel texts only | **[obs]** |
| What does Elimination do? | seven windows (60 s, then 20 s), the worst-placed survivor out each time after 0.1 s, the last one standing wins | **[obs]** exe, **[inf]** port choices |
| Does the port run it? | rules and career hand-over yes, headless on the real sim; no menu start, HUD or car effect | **[obs]** |
| Where do Time Trial places come from? | seven generated times from the overlay's time to beat and the DCB curve | **[obs]** |
| What is left in the season? | Survival, Air Strike, Air Revenge (17 events), and the interactive side of Elimination and Time Trial (22 events) | **[obs]** |
