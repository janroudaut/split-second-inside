# 38 - Reference captures of the original

Tooling in `tools/ref/` observes the unmodified original from outside (guardrail 1, relaxed 2026-10-18): window capture, synthetic keyboard scancodes, file listings. No debugger, no injection, no memory read, nothing written under the install folder. Artefacts (screenshots, cadence traces, snapshots) stay in `scratchpad/ref/` (git-ignored, game content). The measured numbers are committed in `tools/ref/measurements.tsv`; `specs/checks/check_reference_tooling.py` checks them against this page without running the game.

## Tools

| File | Role |
|---|---|
| `tools/ref/ref.sh <action>` | wrapper: runs `ref.ps1` through `powershell.exe`, output to `scratchpad/ref/` (`REF_OUT` to change) |
| `tools/ref/ref.ps1` | actions `launch` (start, wait for the window titled `Split/Second`), `stop`, `shot` (client area PNG), `burst` (PNGs at a fixed interval), `cadence` (fast grabs of a small region, one hash per grab), `keys` / `walk` (scancode input, `walk` takes a screenshot after each step); `burst` and `cadence` accept `-Hold up,left` (keys held for the whole capture) and `burst` accepts `-Region`, `snapshot` (file listing), `backupsaves`, `film` (timestamped client-area frames kept in memory and written after the run, downscaled by `-Scale`; `-Schedule` replays key events at `ms` from the first grab or `g<ms>` from the go detector; stops and releases every key when the game loses the foreground; driven by `tools/ref/go.py`) |
| `tools/ref/ref.sh film` | timestamped frames kept in memory (saving never stretches the interval), scaled by `-Scale`, keys on a `-Schedule` (`ms:key:down|up|press`, or `g<ms>` from the go detector); every key is refused unless the game window is in the foreground, the film stops if it loses it and every scheduled key is released |
| `tools/ref/go.py <name>` | repeatable run: launch, closed-loop walk to the briefing, one `film`, game stopped at the end; go = the top letterbox band turns from black to picture for 1.5 s |
| `tools/ref/to_race.py` (`to_race.sh`) | closed loop from the intro to the race: screenshot, classify the screen (`screens.py`), send Enter only on a recognised screen |
| `tools/ref/screens.py` | screen classifier: bright-pixel masks of a text band, templates cut from game screenshots stay in `scratchpad/ref/tpl/` |
| `tools/ref/flow.py` | frame changes and phase-correlation scroll between consecutive frames of a region burst |
| `tools/ref/cadence.py` | changes per second and gap statistics from a `cadence` trace |
| `tools/ref/diff_snapshots.py` | created, removed or modified files between two snapshots |

Input is `keybd_event` with scancodes (set 1, extended flag for arrows), because the menus ignore a short press: Enter needs a hold of about 300 ms on the vehicle screen (80 ms was ignored). The process is DPI aware so that the client rectangle is in physical pixels.

## Measured facts

Tags: `[run]` = observed by running the original through these tools; `[cad]` = `cadence.py` over a `cadence` trace. Values are in `tools/ref/measurements.tsv`.

- `[run]` The window titled `Split/Second` exists 3.56 s after `Start-Process` (3.33 and 3.58 s on two other runs).
- `[run]` The client area is 2560x1600 on a laptop whose primary screen reports 2048x1280 at 125 percent scaling: the game creates its window at the physical size, whatever the Windows scaling.
- `[run]` Reachable by keyboard: intro movies (Enter skips), title screen ("press Enter"), main menu (French install: Saison, Jeu rapide, En ligne...), Jeu rapide, mode (Course), track (Centre ville), vehicle (Ryback Brawler), race grid. Enter on the grid opens the pause menu (Reprendre, Recommencer, Quitter).
- `[cad]` Distinct frames reach the screen at 29.7 to 30.0 per second in the main menu and on the race grid, median gap 33.2 ms (p90 about 42 ms), measured with a 240 Hz panel and a grab every 8.6 ms (about 117 grabs per second, so a 60 Hz change rate would have been seen). This is a presentation rate seen from outside, not the simulation rate; compare chapter 3 (fixed 60 Hz step) and `docs/32-display-and-adapter.md`.
- `[run]` Saves: `Documents\Disney Interactive Studios\Split Second\_4a616e.sav` (57,536 bytes before and after, rewritten during a menu walk into a race; `4a616e` is the ASCII profile name "Jan" in hex) and `config_ss.cfg` (65 bytes, opened but not rewritten). The registry key `HKLM\SOFTWARE\WOW6432Node\Disney Interactive Studios` exists (content not read).
- `[run]` No file under the install folder changed size or modification time (212 files compared); 16 last-access times moved (exe, DLLs, `dfe`, `ssversion.ini`, the movies used), none of them `.ark`: NTFS access times are lazy, so this is not a read log.

## Not verified

- File open order: a non-elevated shell is refused ("Access denied"); recorded on 2026-10-18 with an elevated `logman` Microsoft-Windows-Kernel-File trace (`tools/ref/trace_kernel_file.ps1`, 200 s, keywords 0x90) while the menus were walked to the vehicle screen and the user played. `tools/ref/open_order.py` reduces the CSV to `tools/ref/open-order.tsv`: 274 distinct paths opened by the game process, 42 of them `.ark`. At start-up all level archives (`*.ark`, `sectors/*.static.ark`, `sectors/*.stream.ark`) are opened first, in the order downtown, end_sequence, graveyard, nem_downtown, nem_graveyard, nem_storm, nem_training, nem_warehouse, powerplant, airport_test_03, docks, then `resident.ark`, the `*powerplays.ark` and `seclusion.ark`. This is the open order, not the read order inside an archive (the create event carries no offsets). The raw trace (230 MB) stays in the git-ignored `scratchpad/ref/`.
- Frame cadence by PresentMon or DXGI ETW: neither is available without installing or elevating. The screen-grab cadence cannot see frames faster than about 9 ms nor repeated identical frames.
- Replays, the HUD speed and an absolute speed curve were not captured (see the driving section).

## Driving capture (P9b)

Tags: `[loop]` = `to_race.py` closed loop; `[burst]` = screenshots with keys held; `[cad]` = `cadence.py`; `[flow]` = `flow.py`.

- `[loop]` The walk Saison (Enter on every menu: main menu, episode, event, vehicle) then two briefing pages (Course tutorial, event) reaches the race in about 62 to 69 s after launch. The vehicle screen came at 35.8 s in one run and 65.9 s in another: fixed delays cannot work, hence the screenshot loop. A new profile or save state changes the screens; the walk starts from the profile that already exists (saves backed up first; the profile file had already been rewritten once by the first walk).
- `[loop]` Each briefing page needs its own Enter; the first Enter of the second page is ignored if sent during the page transition, so the loop repeats Enter every 6 polls on the same screen.
- `[burst]` Enter during the start cinematic opens the pause menu (Reprendre, Recommencer, Changer evenement, Quitter). The start is: briefing, black, SPLIT/SECOND logo, car close-ups, a grid view with explosions, then the race (about 10 s after the last Enter).
- `[burst]` Throttle is the Up arrow; W (scancode 0x11) is ignored (French keyboard: that key is Z). Left and Right steer: the car yaws to the matching side and the drift state appears (label DERAPAGE); opposite keys give opposite sides. The camera follows behind the car and the car body shows at a large angle to the view during the drift.
- `[cad]` While driving, distinct frames reach the screen at 29.9 per second (centre region, 2500 grabs, median gap 33.3 ms, p90 45.7 ms), the same 30 Hz presentation as in the menus.
- `[burst]` The HUD has no numeric speedometer: position (8E /8), lap (TR 1/3), an energy gauge and action labels only.
- `[flow]` No speed curve could be obtained: the phase-correlation shift of a road patch (600 frames, 61 ms apart) changes sign and size from frame to frame because of turns, perspective and other cars. The mean absolute frame difference follows the scene, not the speed.
- `[loop]` With no key after the briefing the player car drove itself for over 60 s (it took the drift state and held 3rd of 8). Whether this is an assist, an autopilot or the cause is something else was not established.

Comparison with `ss-driving` (docs/36: 51 mph at 5 s, 14.1 mph per second peak, plus or minus 51.3 degrees of heading at full lock):

| ss-driving scenario | original, measured | verdict |
|---|---|---|
| speed after 5 s of throttle, peak acceleration | not measurable from screenshots (no speedometer, flow unusable) | not compared |
| steering symmetric, plus and minus 51.3 degrees | left and right inputs give mirrored yaw and drift (qualitative) | symmetry agrees, magnitude not measured |
| 60 Hz step | 30 Hz distinct frames while driving | presentation rate only; step rate unknown |
| a car with no input stands still (the port) | the original car drove itself without input in one run | discrepancy to explain before replaying a start |

## Start flow and launch (P9c)

Tags: `[film]` = `go.py` / `ref.sh film` frames with timestamps (640x400 reductions, frame interval 60 to 110 ms, so event times carry about plus or minus 0.1 s). Values in `tools/ref/measurements.tsv`.

- `[film]` Letterbox end (go) comes 5.05 s after the Enter that leaves the second briefing page (5.01 to 5.12 s, 4 runs): this is the 5.0 s `startline_p` sequence. No 3-2-1 and no GO text appear in any of 8 runs. The cars launch with tyre smoke during the sequence, about 2.5 s before go; the HUD (8E /8, TR 1/3) shows after go; the gap message to 7th place appears about 11 s after go.
- `[film]` The race is live while the player idles: with no key the car coasts to a stop on the yellow plate 8 to 10 s after go and the gap message grows. Control is the player's from about go (steering held from before the launch is ignored until go-0.7 to go+0.2 s).
- `[film]` The earlier reports of a car that drove itself (P7c, P9b) are explained by traffic: a parked car stayed 120 s after go, then the AI pack lapped it, one car touched it and it drifted forward (label DERAPAGE). It is not an assist, an autopilot or a pending "press to go". P7c's 49 s was not recomputed and was not reproduced in P9c (four idle runs, none moved before contact).
- Port against this: the sandbox's 3 s countdown with locked controls does not exist in the original, which uses a rolling start inside the sequence and gives the player the car at go. The player starts 8th of 8: slot 8, 68 m behind the lap line in the level data.
- `[film]` Launch from rest on the plate (Up held, `L1`): the start gantry leaves the top of the frame 3.58 plus or minus 0.1 s after the key. The port (`ss-native --camtrace`, Musclecar_01, full throttle) needs 4.50 s from slot 1; the plate is 10.6 plus or minus 1.5 m ahead of slot 1 (gantry post-to-post width 236 px at rest in the original, 184 px in the port, port gantry fitted at 17.98 m wide and 48.1 m away from the slot-1 camera, rms 1.7 px), which gives 3.86 plus or minus 0.2 s from the plate: ratio original / port 0.93 plus or minus 0.06. Radar tower and plane tail passes agree to within about 0.3 s after the same offset correction. Read: consistent with the port's launch within the error bar; no tuning is made.
- Not usable: a fit of the gantry width over time gives a time scale of the port's launch between 0.96 and 1.32 depending on the FoV law assumed for the original; the original's FoV against speed is not measured. A numeric speed curve (0-100 km/h, top speed) and a car-body match were not obtained. The car was inferred to be Musclecar_01; that was wrong, the season's car is the Ryback Tornado (`truck_03`, see the A1 follow-up below).
- `[film]` Steering (`S1`: Up from rest, Left held 1.4 s starting 3.59 s after the throttle at about 38 mph, then Right held 1.5 s): the camera's yaw rate, from phase correlation of the horizon band, reaches about 16, 36, 50 and 63 degrees per second at 0.6, 0.8, 1.0 and 1.2 s after the Left key (error about 30 percent: weak correlation peaks, FoV law assumed). The port with the same script (`ss-native --script ... --camtrace`) reaches 33 and 43 degrees per second at 0.4 and 0.6 s and hits a wall at 4.5 s: its camera responds about 0.4 s earlier, the keyboard of the port being an instantaneous full lock; the original's keyboard steering looks rate-limited **[inf]**. The Right press made the original spin (60 to 100 px per frame for 3.5 s) and stop: no right-turn comparison. A radius at constant speed was not obtained (keys cannot hold a constant speed).
- `[film]` Two launches from rest agree on the gantry event (3.58 s and about 3.5 s, rest positions a few metres apart).

### Follow-up (Z1): rolling start and keyboard steering in the port

- The sandbox now has the rolling start as an option (`ss-native --flying-start`, docs/41 section 10): the 5.0 s sequence is the whole wait, the cars (the player's included, **[inf]**) launch 2.5 s before its end, the driver's inputs count from the go. Idle driver, Musclecar_01: 28.8 mph at the go, a stop 6.6 s later after 58 to 59 m. The original's idle player stops 8 to 10 s after the go on the plate at the lap line (about 68 m from slot 8): the port stops about 2 s sooner and 15 % short. Not tuned.
- The exe's keyboard path adds no ramp: a key is the constant 1.0 or 0 (`0x40f0f0`), the local stream makes `right - left`, squares the stick (`x * |x|`, response word `0xd5c1ac` = 1), clamps, and the vehicle's steering update bounds the followed angle by `MaxSteeringRate x TimeSteeringToSensitivity(hold time)` (Musclecar_01: 45 deg/s, full sensitivity after 0.22 s), which the port already has: its wheel angle reaches 10.7 degrees at 35 mph 0.32 s after the key (docs/41 section 10.1). Replaying S1 with the current build gives a camera yaw rate of 27, 41 and 44 deg/s at 0.4, 0.6 and 0.8 s (a six-tick central difference of the camera forward; the earlier 33 and 43 at 0.4 and 0.6 s used another smoothing) and the wall at 1.0 s. The original's later build-up (16, 36, 50, 63 deg/s at 0.6 to 1.2 s) is therefore not explained by the input path **[?]**; the camera measure carries about 30 % error, so no input filter was invented.

### Follow-up (A1): the original's car, a same-camera pair

- `[run]` The vehicle screen of the season walk reads RYBACK TORNADO (number 99, blue and white). The `DICT` key `TEXT_truck_03` is RYBACK TORNADO and `TEXT_musclecar_01` RYBACK BRAWLER (the quick-play default): the original's player car in these captures is `truck_03`, not Musclecar_01 (`measurements.tsv`, `launch_car`). The Musclecar_01 figures above stay as measured on that port car.
- `[film]` Launch from the plate with the Tornado as the port car: the port needs 4.23 s for the 27 m that the original covers in 3.58 s (Musclecar_01: 3.90 s), ratio original / port 0.85 against 0.92 for the coupe, the same error bar (plus or minus 0.2 s on the distance, docs/38 above); the port's truck accelerates about 15 % slower than the original's. Not tuned **[?]**.
- `[run]` Rest frame: `go.py A1cap --count 90 --interval 250 --scale 2` (the idle car on the plate, the chase camera at rest, 1280x800); its statistics are in `measurements.tsv` (`rest_frame_original`) and the pair with the port is read in docs/40 section 22.6. The port frame at the same place: `SS_SPAWN_AHEAD=5 ss-native --car truck_03 --slot 1 --png 180 --every 180` (the car 5 m ahead of slot 1; the plate is 10.6 m ahead).
- `[run]` A drive with the throttle held and no steering (`go.py A1drive --schedule "g0:up:down,g16000:up:up"`) keeps the car on a continuous road past the WELCOME sign and the radar tower, where the port's car falls through a missing deck (docs/40 section 22.5).

## Comparison opportunities

- Render: same-state screenshots (menu, vehicle screen, grid) against the `ss-render` output for layout, colour and resolution handling; the 2560x1600 client area gives the original's viewport at the physical size.
- Timing: the 30 Hz presentation in menus and on the grid against the 60 Hz step and the `ss-display` rate plan; a trace during actual driving is the next measurement.
- Camera and driving: `burst` frames at fixed intervals from the grid and the first seconds of a race give camera position over time to compare with `ss-camera` and `ss-driving` once a start state can be replayed.
- Saves: the profile file is named from the profile name in hex, which fixes the loader path for the port.

## Mistakes made while building the tools

- First `snapshot` walked the whole of `ProgramData` and `AppData` (over 100 s); it now skips known noise and stops at depth 3 outside the install folder.
- The first `snapshot` format string used a backtick before `\t`, writing a literal `\t` separator; fixed and the first pair was parsed with the literal separator.
- The user's save file was rewritten by the first walk because no backup was taken beforehand; `backupsaves` was added, and the backup of the post-run state is in `scratchpad/ref/saves_backup`.
