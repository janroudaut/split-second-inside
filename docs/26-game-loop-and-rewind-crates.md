# 26 — Game loop and rewind crates (`ss-game`, `ss-rewind`): a fixed-step loop and a frame ring, rebuilt without a clock

**The question.** The original runs on a 1/30 s slice with two physics ticks per slice, and its rewind feature replays the last six seconds of a race. How do you reproduce both in crates that may not read the clock, touch a file, or use `unsafe`, so that the same code builds natively and for `wasm32-unknown-unknown` ([11](11-wasm-architecture.md))? This is Phase 2, task P6. The two crates have no dependency, no I/O, no clock and `#![forbid(unsafe_code)]`; they transcribe [docs/review/03-main-loop.md](review/03-main-loop.md), [docs/review/07-powerplays-and-rewind.md](review/07-powerplays-and-rewind.md) and [docs/13](13-in-house-physics-layer.md).

> Provenance: written by Claude under human direction. Tags: **[obs]** locked by `specs/checks/check_game_loop_crate.py` or an exe test, **[inf]** inherited from the chapters, **[?]** open, left as a documented TODO in the source, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain).

**[ctx]** A fixed-step loop with an accumulator is the usual way a console-first engine of that era kept physics deterministic while the frame rate varied; the original's loop is of that kind, which is why the clock can be reduced to one injected number (the measured real seconds of the last frame).

## 1. `ss-game`: the frame loop is a pure function of one injected number

Time is injected: `FrameLoop::plan(raw_dt, tick_rate_max)` takes the measured real seconds. The platform layer measures it and performs the sleeps. That single choice keeps the crate free of any clock and testable without waiting.

| Module | Content | Source |
|---|---|---|
| `clock` | `FrameLoop`: accumulator in 1/30 s slices, real dt capped at 0.2 s, 2 ticks per slice, ticks clamped to `1..TickRateMax` (10), `Sleep` to the slice, `lag >= 5` gives `Sleep(5)`, no catch-up. `FrameHost` trait: `sleep_ms`, `pump`, `update(ticks)`, `render`, called in that order, render once. `TickOverrides` (`FixTickRate`, forced replay ticks, single-player 1 tick) | ch.3 §4 |
| `state` | `GameState` (8 states), `successors()` = the 14 edges of the §3 diagram, `StateMachine` (Exit then Enter on change; a state is kept while *Run* returns it) | ch.3 §3 |
| `schedule` | `PreCall`, `SubstepGroup` (18 groups, `SUBSTEP_SCHEDULE`), `POST_LOOP_CALLS` (137 addresses) and `PostCall::name` (names only for the documented roles) | ch.3 §6-7 |
| `update` | `run_update(host, ticks, overrides)`: prologue, tick overrides, game time, rewind machine, `N = substep_count`, preparations, `N` substeps, 137 post-loop calls. `UpdateHost` supplies the actual work | ch.3 §5-7 |

What the checks lock:

- **[obs]** `SLICE`, `STEP` equal the floats at `0xba0c14` and `0xba0d20` (`ss-game/tests/exe.rs`, check).
- **[obs]** The post-loop list equals the chapter's list, hence the exe (`check_frame_order.py` locks the chapter).
- **[obs]** Update-then-render once per frame; the runner never renders (test `render_once_after_update_never_in_substep`).
- Restore runs before the physics step when replaying, record after it when recording (the chapter's §10). The task wording "save-before/restore-after" is the reverse of what the chapter measured; the chapter wins.

**Open points kept as TODO in the source [?]:**

- priority between the three tick overrides (guessed order: fix, replay, single player);
- how a state designates its successor (modelled as the value *Run* returns; `InGameMovie` accepts any successor);
- the debug-freeze path (`0x4b2120`);
- the initial value and update point of the substep `time`;
- whether the end-of-substep observer runs on a throttled substep (skipped here);
- the position of the 11 indirect calls among the 137 direct ones;
- the role of most post-loop targets (unnamed).

## 2. `ss-rewind`: a ring of 360 frames, and one rounding detail that matters

| Module | Content | Source |
|---|---|---|
| `ring` | `Ring<T>`: capacity, start, count; overwrites the oldest when full | docs/13 §3 |
| `manager` | `Subsystem` trait (3 methods), `Manager` (central state: <= 64 subsystems, mode, frame counter, loop flag, half-speed flag, playback request, `update` = `0x7bdea0`, `step_playback`, `substep(restore, physics, record)`), `FrameHistory<S>` (generic 360-frame history) | docs/13 §1, §5, §6 |
| `vehicle` | `VehicleFrame` (0x400 bytes, 32 slots), `PartEvent` (0x4c bytes), `VehicleRewind` (360 frames + 800 events, velocity = position delta x 60, events replayed by time) | docs/13 §3-4 |
| `rule` | `rewind_frames(last, offset, reference, clamp)`: offset x 62.499996 truncated, three reference modes, `N <= 10` plays live, clamp 360 (takedown) or 180 (event sequences) | ch.7 §6 |
| `handback` | 0.5 s / 2.0 s timers, selected by camera mode id 5, tweak range [0, 10] | ch.7 §7 |

- **[obs]** The offset is truncated to whole frames *before* the integer subtraction (`cvttss2si` at `0xa9b576`, `0xa9b59d`), then `sub`; the chapter's formula is otherwise unchanged. This is encoded in `rewind_frames` and tested.
- **[obs]** Constants 62.499996 (`0xc5c124`), 0x168, 0xa, 0xb4 are checked against the exe.
- **[inf]** Half-speed playback restores each frame twice (frames f0, f0, f1, f1, ...); `update` returns 1 while replaying; `current_frame` during playback.
- Tests: ring wrap-around (many laps, 360 and 800), restore exactness (500 recorded, last 100 replayed, values compared), request clamped to the history, loop and half-speed, 64-subsystem limit, record sizes via `size_of`.

**Open points [?]:**

- end-of-playback behaviour of the loop flag (modelled: set = replay the segment, clear = back to recording);
- the segment table (12-byte records at `+0x11c`) is not modelled, the request is a frame count;
- the ring contents of the ten other subsystems (only the vehicle one is decompiled);
- marker pool (16 records of 0x178 bytes) and timeline entries are not part of this task;
- the marker frame `-1` yields `N = 0` per the chapter although the machine code leaves `eax` stale on that path (benign: 0 and any stale value below 11 play live).

## 3. Display rates above 30 fps (decision C9): interpolate, never change the simulation

The simulation stays at the original rate; only the drawing is decoupled. Modules `ss-game::display` and `ss-game::interp`; integration tests in `ss-game/tests/display.rs` (dev-dependencies `ss-rewind`, `ss-camera`; the crates stay dependency-free).

- `DisplayLoop::plan(raw_dt, tick_rate_max)` returns `{sleep_ms, ticks, alpha}`. `DisplayRate::Hz30` (default) delegates to `FrameLoop` unchanged with `alpha = 1` **[obs]** (test `hz30_is_the_original_loop`). Above 30, the accumulator counts 1/60 s steps: `ticks` may be 0 (render only), `alpha = acc / STEP` **[inf]**. 240 Hz gives sequence ticks 0,0,0,1 and alpha 0.25, 0.5, 0.75, 0.
- Kept from the original: real dt capped at 0.2 s, ticks clamped to `TickRateMax`, no catch-up (the excess is dropped). The accumulator is `f64` with a 1 microsecond tolerance so that four 1/240 s frames make one tick.
- Vsync independence: `sleep_ms` is an advisory cap (`interval - dt`); `alpha` depends only on measured time, so any `Present` interval is correct. `Uncapped` never sleeps.
- `Interpolate` (f32, `[f32; N]`, `Quat` slerp with nlerp fallback, `Transform`); `Camera::lerp` in `ss-camera` (position and scalars lerp, orientation slerp, flags from the later state).
- `StatePair<T>`: the last two simulation states. `push` per tick, `teleport` (no interpolation towards the new state for that tick: respawn, camera cut, rewind boundary), `hold` (tick that produced no new state), `sample(alpha)`, `sample_span(span, alpha)` (fraction `(ticks since push + alpha) / span`).
- Rewind: `FrameHistory::frame` is read-only; the host pushes the restored frame into the pair. Playback start and loop wrap are teleports; consecutive indices push; a repeated index (half speed) is a `hold` and the sampling uses `span = 2`, which is continuous at the push (tests `playback_*`, `half_speed_*`, `loop_wrap_teleports`). The drawn state lags the simulation by one tick (standard cost of interpolation). The `ss-rewind` model replays forward only; descending sequences work identically since the pair is direction-agnostic (test `backward_stepping_*`).
- `Timebase::{Simulation, WallClock}` flags an effect; wall-clock effects are drawn with real time, never interpolated.

The platform wiring is done: `ss-native` and `ss-web` call `DisplayLoop::frame` (docs/32 section 7); `DisplayRate::for_target` maps an arbitrary target to the tick class.

**Open [?]:** which effects of the original are wall-clock driven (only `0x50cf60`, the frame dt, is known to read the clock); a settings UI (the hooks exist, docs/32 section 7.3).

## 4. Checks

`specs/checks/check_game_loop_crate.py`: workspace membership, forbid-unsafe, no clock or I/O in sources, constants against the exe, schedules and state graph against the chapters, and the Rust test suites (59 tests), the C9 display-rate claims.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Can the original loop run without reading a clock? | yes: `FrameLoop::plan` takes the measured dt; the host sleeps | **[obs]** |
| Are the slice and step the original's? | yes, same floats as `0xba0c14` and `0xba0d20` | **[obs]** |
| Is the post-loop schedule the original's? | yes, 137 calls, equal to the chapter's list | **[obs]** |
| How is the rewind offset rounded? | truncated to whole frames before the integer subtraction | **[obs]** |
| How does the game draw above 30 fps? | 1/60 s accumulator steps plus interpolation of the last two states; Hz30 is the original loop unchanged | **[obs]** (Hz30), **[inf]** (above 30) |

**What is not known yet.** The items marked **[?]** above: the priority between tick overrides, the debug-freeze path, the role of most post-loop targets, the segment table and the other ten rewound subsystems, and which effects of the original are wall-clock driven.
