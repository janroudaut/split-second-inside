# 32 — Display rate and adapter selection (`ss-display`): a 30 Hz game on a 240 Hz hybrid laptop

**The question.** The original sleeps to a 1/30 s slice and presents once per frame; it was built for fixed-refresh displays and for machines with one GPU. The goals of this port include high refresh rates and modern machines, which often carry two GPUs. What should a faithful reimplementation do with a 144 Hz or 240 Hz panel, and which graphics adapter should it pick on a laptop with an integrated and a discrete GPU, **without changing the simulation and without hiding the decision from the user**? Task P5b implements decisions C9 (display rate) and C10 (adapter selection) of `docs/21`.

> Provenance: written by Claude under human direction. Tags: **[obs]** observed or measured, **[inf]** inferred, **[?]** not verified, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). Check: `specs/checks/check_display_adapter.py`.

**[ctx]** In 2010 an LCD panel was almost always a fixed 60 Hz device, and a hybrid-GPU laptop was a new category (NVIDIA announced Optimus in February 2010). **[inf]** The original therefore had no reason to query a monitor rate or to choose among adapters; both questions are new to this port, and the answer is policy rather than reproduction. The original's 30 Hz behaviour stays the default (section 3.1).

## 1. Result: a pure crate turns a setting and a capability report into a plan
**[obs]** The pure crate `ss/ss-display` turns a user setting plus a capability report into a display plan, and ranks graphics adapters with a hybrid-laptop policy; `ss-native` applies both (`--display-rate`, `--adapter`, `SS_ADAPTER`), `ss-web` feeds it a measured `requestAnimationFrame` cadence. **[?]** Nothing ran on a hybrid laptop or on a high-refresh monitor.

## 2. Structure: a pure crate, two platform hosts

```mermaid
flowchart LR
  native["ss-native<br/>winit monitor, wgpu enumerate_adapters,<br/>sleep + spin"] --> display
  web["ss-web<br/>rAF measurement, HighPerformance hint"] --> display
  display["ss-display (pure, no dependency)<br/>rate.rs, adapter.rs"]
  native --> render["ss-render<br/>Renderer::from_adapter"]
  web --> render
  classDef core fill:#e8f4ea,stroke:#3a7d44
  class display core
```

| Item | Role |
|---|---|
| `ss-display::rate` | `RateSetting`, `Caps`, `plan`, `offered_rates`, `refresh_mhz_from_timestamps`, `Pacer` |
| `ss-display::adapter` | `AdapterDesc`, `Pref`, `select`, `listing` |
| `ss-render` | `Renderer::from_adapter(adapter, surface, w, h, present_mode)`; `new` now requests an adapter and delegates to it |
| `ss-native` | adapter enumeration, monitor query, command line, frame pacing |
| `ss-web` | `measure_refresh_mhz()`, `display_plan(setting, mhz)`, `HighPerformance` hint |

## 3. Display rate (C9): the original 30 Hz stays the default, everything else is a plan

### 3.1 What the original does
**[obs]** The original sleeps to a 1/30 s slice before each frame, then presents once (`docs/review/03-main-loop.md` section 8.1). The simulation step is 1/60 s. The `Present` interval comes from an unlocated option byte, default unknown **[?]**.

### 3.2 Settings
| Setting | Flag value | Meaning |
|---|---|---|
| `Original30` | `original` (default) | 30 Hz, as the original |
| `Fixed(hz)` | `144`, `143.9`, `60hz` | any positive rate, not only multiples of 30 |
| `MatchMonitor` | `match` | the monitor refresh rate, `Present` blocks on the blank |
| `Uncapped` | `uncapped` | no limiter; Mailbox, else Immediate |

### 3.3 Capability report (`Caps`)
- `monitor_mhz`: `MonitorHandle::refresh_rate_millihertz()` natively, the median of 30 `requestAnimationFrame` intervals on the web (`None` when unknown).
- `modes`: the surface present modes (Fifo is always assumed available).
- `variable_refresh`: always `false` in the glue **[?]**; no portable query exists.

### 3.4 Decision table (`plan`)
| Case | Target | Present | Pacing | Cadence |
|---|---|---|---|---|
| request above the monitor rate (beyond 0.5 %) | monitor rate, reason `ExceedsMonitor` | Fifo | vsync-locked | smooth |
| request equal to the monitor rate (within 0.5 %: 59.94 vs 60) | monitor rate | Fifo | vsync-locked | smooth |
| request below the monitor rate | request | Fifo | timer: sleep, then spin the last 2 ms | smooth if the ratio is an integer (or variable refresh), else uneven (floor, ceil blanks) |
| request above 1000 Hz | 1000, reason `AboveMax` | | | |
| monitor unknown, request above 30 | request kept, reason `MonitorUnknown` (vsync limits it) | Fifo | timer | unknown |
| `Uncapped` | none | Mailbox, else Immediate | unpaced | smooth |
| `Uncapped`, Fifo only | monitor rate, reason `UncappedNeedsMailboxOrImmediate` | Fifo | vsync-locked | smooth |

**[inf]** A capped target uses Fifo (no tearing, always available) and a software timer, so `Present` blocking and the timer cannot disagree for long. Examples: 144 on a 144 Hz panel is vsync-locked; 120 on 144 gives cadence 1 or 2 blanks per frame (uneven, physical limit of a fixed-refresh panel); 30 on 144 with Fifo gives 4 or 5 blanks per frame (36 or 28.8 fps instantaneous, 30 on average), a visible judder bounded by one refresh period (6.9 ms) that only variable refresh removes. The original 30 Hz cap is kept untouched for fidelity; snapping to a divisor is not done.

`renders_per_tick = target / 60` is exposed for diagnostics (144 Hz gives 2.4). The interpolation itself belongs to `ss-game` (`docs/26`).

### 3.5 Menu
`offered_rates`: 30, 60, 120, 144, 165, 240 filtered by the monitor rate (+0.5 %), plus the native rate (59.94 replaces 60). Unknown monitor: the full list. The user can still type any value on the command line; `plan` clamps it and returns the reason.

### 3.6 Pacing details
- `Pacer::next_deadline(now)`: previous deadline plus one period, never earlier than now; a late frame restarts at once and re-anchors, with no burst (same no-catch-up rule as the original loop, `docs/26`).
- `SPIN_S` = 2 ms is a tuning constant. Measured on Windows in section 7: the mean rate does not depend on it (0, 0.5 and 2 ms give 144.0 fps), so it only trades CPU time for the jitter of the frame start; the value is kept and `SS_SPIN_MS` overrides it natively.

## 4. Adapter selection (C10): prefer the discrete GPU, say so in the log

### 4.1 Policy
1. Every adapter of the primary backends is listed (`enumerate_adapters`); GL only when the list is empty.
2. Rank key: device type (discrete, integrated, virtual, other, CPU), then API (Metal, DX12, Vulkan, WebGPU, GL), then enumeration index (stable tie-break). Names `llvmpipe`, `softpipe`, `swiftshader`, `microsoft basic render` count as CPU even if reported as Other.
3. Only adapters that support the surface (`Adapter::is_surface_supported`) qualify. If the best-ranked adapter does not, the next one is used and the log says which adapter was rejected.
4. Hybrid laptops: the discrete GPU is chosen even when the display is wired to the integrated one, as long as the surface accepts it (the driver copies frames) **[inf]**; the log names the integrated GPU passed over.
5. DX12 before Vulkan is a guess **[?]**; both entries of each GPU stay in the list, so an override can select either.

### 4.2 Override
| Source | Effect |
|---|---|
| `--adapter <v>` | wins over the environment |
| `SS_ADAPTER=<v>` | used when the flag is absent |
| `auto` or empty | policy above |
| a number | index in the printed list, exact entry |
| other text | case-insensitive name substring, best-ranked surface-compatible match |

An override that matches nothing, is out of range or cannot present falls back to the automatic choice, with the reason in the log line. No usable adapter ends the program (exit 1).

### 4.3 Log
One line per adapter (`[i] name (vendor, type, api, driver, surface ok|rejected)`), then `adapter [i] ...: <basis>`, then the monitor rate, the offered rates and the plan.

### 4.4 Web
**[inf]** The browser chooses the adapter; `ss-web` passes `PowerPreference::HighPerformance` as a hint. The cap is the measured cadence; presentation is Fifo-like (no mode choice). `ss-web` applies the plan in its `requestAnimationFrame` loop (section 7).

## 5. Verification: tables of monitors and adapters, one WSLg run
**[obs]** `cargo test -p ss-display`: 21 tests on tables of monitors (60, 75, 100, 120, 144, 165, 240 Hz, 59.94, variable refresh, unknown) and of adapter sets (Intel + NVIDIA laptop with DX12 and Vulkan entries for both GPUs and the Basic Render Driver, AMD APU + dGPU, single iGPU, llvmpipe alone, desktop NVIDIA, virtual adapter, reversed order, rejected surface). `wasm32-unknown-unknown` builds `ss-display` and `ss-web`.

**[obs]** Under WSLg through X11 (`WAYLAND_DISPLAY` unset): one adapter listed (llvmpipe, Vulkan, type Cpu); `winit` reports 59.986 Hz; `--display-rate 144` is clamped to 59.99 Hz with the reason; 90 frames take 3.08 s at the default (30 Hz), 2.09 s at 45, 0.33 s uncapped (Mailbox accepted).

**[?]** Not verified: a hybrid laptop (Intel + NVIDIA, DX12 and Vulkan both listed; whether `is_surface_supported` is true for the discrete GPU on Optimus); a 144 Hz or variable-refresh monitor; sleep accuracy on Windows; the web measurement in a browser; the Wayland session of WSLg (the connection broke at presentation in this sandbox; not compared with the code before this task).

## 6. What this crate does not do
- Variable-refresh detection; battery-aware choice (a "low power" preference).
- A settings screen: `offered_rates` and `set_display_rate` are exposed (section 7.3), the menu belongs to the interface work.

## Test on the user's Windows laptop (2026-10-17): the discrete GPU is selected, the web build cannot select it

Hardware: Intel Iris Xe + NVIDIA GeForce RTX 3070 Ti Laptop GPU, a 240 Hz panel. `ss-native` built for `x86_64-pc-windows-gnu` from WSL (`tools/win-run.sh`) and run through WSL interop. `SS_FRAMES` reaches the Windows process only with `WSLENV=SS_FRAMES`.

| Observation | Tag |
|---|---|
| wgpu lists 5 adapters: Intel (Vulkan, DX12), NVIDIA (Vulkan, DX12), Microsoft Basic Render Driver (CPU, DX12); all report `surface ok`, including the discrete GPU on a hybrid laptop. | [obs] |
| Default choice: NVIDIA RTX 3070 Ti, DX12, "hybrid system, discrete GPU preferred over integrated Intel". `--adapter Intel` selects the Intel DX12 entry by override. | [obs] |
| winit reports the monitor at 240000 mHz; offered rates: 30, 60, 120, 144, 165, 240. | [obs] |
| `--display-rate 240` gives target 240 Hz, FIFO, vsync-locked, 4 renders per tick; `144` gives a timer plan, 2.4 renders per tick; `uncapped` selects Mailbox. | [obs] |
| Measured pacing (frames over wall time, startup of 2.8 s subtracted): 30 Hz about 31 fps, 60 Hz about 63, 144 Hz 152 fps (+5.8 %), 240 Hz 247.6 fps (+3 %), uncapped about 496 fps for the triangle. | [obs], approximate |
| In Chrome on the same machine the three WebGPU power preferences all return the Intel Iris Xe: the web build cannot select the NVIDIA GPU. | [obs] |

**[obs]** The apparent 6 % overshoot of the 144 Hz plan was a measurement artefact (the start-up time was subtracted by estimate); section 7.2 measures it inside the program and finds no overshoot. Whether FIFO presentation gates frames on a 240 Hz panel in windowed mode, or the compositor does, was not isolated. DX12 is preferred over Vulkan by hypothesis; both work. The window opens on the desktop during the runs.

## 7. Platform loops (task P6b): one loop for both hosts

Both platforms now run the same loop: `ss_game::DisplayLoop::frame` (pump, update when ticks are due, render once with `alpha`), fed with measured real time, on top of the plan of this crate.

```mermaid
flowchart LR
  T["winit redraw (native)<br/>requestAnimationFrame (web)"] --> P["pacing<br/>Pacer + sleep/spin, or rAF skip"]
  P --> F["DisplayLoop::frame(dt)"]
  F --> PU["pump: ss_pad::pump<br/>(+ touch overlay, web)"] --> EI["EventInput"]
  F -->|"ticks > 0"| U["update: ticks += n, Input::poll"]
  F --> R["render: ss-render triangle and clear"]
```

`DisplayRate::for_target(plan.target_hz)` selects the tick logic: a 30 Hz target keeps the original `FrameLoop` (2 ticks per 1/30 s, `alpha` = 1); every other target, vsync-locked or unbounded included, uses the 1/60 s accumulator. Only 30 Hz changes the ticks; the other `DisplayRate` classes differ in their advisory `sleep_ms`, which both hosts ignore because the plan paces. The update is a counter and a `Input::poll` for now (no simulation is attached), the render ignores `alpha` (the triangle has no moving state).

### 7.1 Native (`ss-native`)
- The pump is `ss_pad::pump` on a `Gilrs` (the crate re-exports the type); when the backend cannot start (no udev), the loop runs without pads and logs it.
- The timer plan is unchanged: deadline from `Pacer`, `std::thread::sleep` to the deadline minus the spin tail, then a spin. **[inf]** On Windows `std::thread::sleep` already uses a high-resolution waitable timer (Rust 1.93), so no extra timer is needed; a direct `CreateWaitableTimer` call would need `unsafe`, which the project forbids.
- At exit (`SS_FRAMES`), a report gives the mean rate and the tick rate after ten warm-up frames and the interval extremes. `SS_SPIN_MS` overrides the spin tail. `tools/win-run.sh` forwards `SS_FRAMES`, `SS_SPIN_MS` and `SS_ADAPTER` to the Windows process.

### 7.2 The mean rate equals the target at every setting (Windows laptop of the section above, 240 Hz panel, 600 frames, DX12 on the RTX 3070 Ti)
| Setting | Mean rate | Ticks per second | Frame interval range |
|---|---|---|---|
| 30 | 30.00 fps | 60.00 | 30.9 to 35.8 ms |
| 60 | 60.00 | 60.00 | 12.5 to 20.8 ms |
| 120 | 120.01 | 60.11 | 5.6 to 11.0 ms |
| 144 | 144.02 | 59.90 | 4.3 to 9.8 ms |
| 165 | 165.00 | 59.95 | 3.7 to 8.5 ms |
| 240 (vsync-locked) | 240.02 | 59.90 | 1.7 to 6.8 ms |
| uncapped (Mailbox) | 479.95 | 59.48 | 0.5 to 5.0 ms |

**[obs]** The mean rate equals the target at every setting and the simulation runs at 60 ticks per second whatever the display rate. The interval spread is the fixed 240 Hz refresh quantising the frames (4.17 ms steps), the "uneven" cadence of section 3.4, not a pacing error. Spin tail 0, 0.5 and 2 ms at 144 Hz: 144.03, 143.99, 144.01 fps. The earlier 6 % figure came from subtracting an estimated start-up time. **[?]** The report measures when the loop starts a frame, not when the frame reaches the screen; no capture-based check of the presented cadence was made.

### 7.3 Web (`ss-web`) and settings hook
- `start_loop(setting)` (after `start`) measures the refresh rate, builds the plan and runs a `requestAnimationFrame` loop. A timer plan skips callbacks until half a monitor period before its deadline, so 144 on a 240 Hz panel runs on every second or third callback (uneven by physical limit). The loop reads rAF timestamps for `dt`.
- Input: `ss_pad::pump` drains the browser Gamepad API through `gilrs` into the same thread-local `EventInput` as the touch overlay (`touch::with_input`), then `update` polls it.
- Settings hook: `offered_rates(refresh_mhz)` returns the menu rates; `set_display_rate(setting)` re-plans the running loop and returns the plan text; `loop_stats()` reports frames and ticks. Natively the same function is `ss_display::offered_rates(&caps)`; a menu only has to call it and restart the plan.
- **[obs]** Harness `tools/web-test/loop.html` in Chrome on the Windows laptop (WebGPU, 240 Hz): original setting for 2 s gives 60 frames and 120 ticks (30 fps, 2 ticks per frame); switching to uncapped gives 430 frames and 237 ticks in the next 2 s, with the plan text `locked to vsync` (the browser exposes no Mailbox). Headless Chromium does not run `requestAnimationFrame`, so the loop cannot be tested there.
- **[?]** Not verified: a physical pad through the loop (the Gamepad path itself is the one of docs/18 section 8.4b), a touch device, rates other than the original and uncapped in the browser, a 144 Hz monitor.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| What is the default display behaviour? | the original: 30 Hz, 2 ticks per slice, no change to the simulation | **[obs]** |
| Does the simulation depend on the display rate? | no: 60 ticks per second at every setting from 30 to uncapped (59.48 to 60.11) | **[obs]** |
| Which adapter is chosen on the hybrid laptop? | the discrete NVIDIA RTX 3070 Ti on DX12, all five entries report `surface ok`; `--adapter Intel` overrides | **[obs]** |
| Can the web build pick the discrete GPU? | no: in Chrome the three power preferences return the Intel Iris Xe | **[obs]** |
| Is DX12 better than Vulkan here? | not shown: preferred by hypothesis, both work | **[?]** |

**What is not known yet.** Presented cadence as seen on screen (the report measures frame starts, not scan-out); sleep accuracy on other Windows setups; variable-refresh behaviour; whether FIFO or the compositor gates frames on a 240 Hz windowed panel; a physical pad and a touch device through the loop; the original's `Present` interval option byte.
