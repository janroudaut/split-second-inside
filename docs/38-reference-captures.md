# 38 - Reference captures of the original

Tooling in `tools/ref/` observes the unmodified original from outside (guardrail 1, relaxed 2026-10-18): window capture, synthetic keyboard scancodes, file listings. No debugger, no injection, no memory read, nothing written under the install folder. Artefacts (screenshots, cadence traces, snapshots) stay in `scratchpad/ref/` (git-ignored, game content). The measured numbers are committed in `tools/ref/measurements.tsv`; `specs/checks/check_reference_tooling.py` checks them against this page without running the game.

## Tools

| File | Role |
|---|---|
| `tools/ref/ref.sh <action>` | wrapper: runs `ref.ps1` through `powershell.exe`, output to `scratchpad/ref/` (`REF_OUT` to change) |
| `tools/ref/ref.ps1` | actions `launch` (start, wait for the window titled `Split/Second`), `stop`, `shot` (client area PNG), `burst` (PNGs at a fixed interval), `cadence` (fast grabs of a small region, one hash per grab), `keys` / `walk` (scancode input, `walk` takes a screenshot after each step), `snapshot` (file listing), `backupsaves` |
| `tools/ref/to_race.sh` | `launch` + `walk` from the intro to the race grid (open loop, see limits) |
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
- `to_race.sh` is open loop: the intro length changed between two runs, and the same Enter sequence that reached the main menu once landed on the title screen the second time. Inspect the shots and pass a different `STEPS`.
- Driving input (throttle, steering), replays and the race itself were not captured.

## Comparison opportunities

- Render: same-state screenshots (menu, vehicle screen, grid) against the `ss-render` output for layout, colour and resolution handling; the 2560x1600 client area gives the original's viewport at the physical size.
- Timing: the 30 Hz presentation in menus and on the grid against the 60 Hz step and the `ss-display` rate plan; a trace during actual driving is the next measurement.
- Camera and driving: `burst` frames at fixed intervals from the grid and the first seconds of a race give camera position over time to compare with `ss-camera` and `ss-driving` once a start state can be replayed.
- Saves: the profile file is named from the profile name in hex, which fixes the loader path for the port.

## Mistakes made while building the tools

- First `snapshot` walked the whole of `ProgramData` and `AppData` (over 100 s); it now skips known noise and stops at depth 3 outside the install folder.
- The first `snapshot` format string used a backtick before `\t`, writing a literal `\t` separator; fixed and the first pair was parsed with the literal separator.
- The user's save file was rewritten by the first walk because no backup was taken beforehand; `backupsaves` was added, and the backup of the post-run state is in `scratchpad/ref/saves_backup`.
