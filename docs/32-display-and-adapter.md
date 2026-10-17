# 32 — Display rate and adapter selection (`ss-display`)

Task P5b. Implements decisions C9 (display rate) and C10 (adapter selection) of `docs/21`. Marks: **[obs]** observed or measured, **[inf]** inferred, **[?]** not verified. Check: `specs/checks/check_display_adapter.py`.

## 1. Result in one sentence
**[obs]** The pure crate `ss/ss-display` turns a user setting plus a capability report into a display plan, and ranks graphics adapters with a hybrid-laptop policy; `ss-native` applies both (`--display-rate`, `--adapter`, `SS_ADAPTER`), `ss-web` feeds it a measured `requestAnimationFrame` cadence. **[?]** Nothing ran on a hybrid laptop or on a high-refresh monitor.

## 2. Structure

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

## 3. Display rate (C9)

### 3.1 Original behaviour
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
- `SPIN_S` = 2 ms is a tuning constant **[?]**: Windows default timer granularity (15.6 ms) overshoots a plain sleep; the value was not measured on Windows.

## 4. Adapter selection (C10)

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
**[inf]** The browser chooses the adapter; `ss-web` passes `PowerPreference::HighPerformance` as a hint. The cap is the measured cadence; presentation is Fifo-like (no mode choice). `ss-web` has no frame loop yet, so the plan is exported (`display_plan`) but not applied.

## 5. Verification
**[obs]** `cargo test -p ss-display`: 21 tests on tables of monitors (60, 75, 100, 120, 144, 165, 240 Hz, 59.94, variable refresh, unknown) and of adapter sets (Intel + NVIDIA laptop with DX12 and Vulkan entries for both GPUs and the Basic Render Driver, AMD APU + dGPU, single iGPU, llvmpipe alone, desktop NVIDIA, virtual adapter, reversed order, rejected surface). `wasm32-unknown-unknown` builds `ss-display` and `ss-web`.

**[obs]** Under WSLg through X11 (`WAYLAND_DISPLAY` unset): one adapter listed (llvmpipe, Vulkan, type Cpu); `winit` reports 59.986 Hz; `--display-rate 144` is clamped to 59.99 Hz with the reason; 90 frames take 3.08 s at the default (30 Hz), 2.09 s at 45, 0.33 s uncapped (Mailbox accepted).

**[?]** Not verified: a hybrid laptop (Intel + NVIDIA, DX12 and Vulkan both listed; whether `is_surface_supported` is true for the discrete GPU on Optimus); a 144 Hz or variable-refresh monitor; sleep accuracy on Windows; the web measurement in a browser; the Wayland session of WSLg (the connection broke at presentation in this sandbox; not compared with the code before this task).

## 6. Not done
- Variable-refresh detection; battery-aware choice (a "low power" preference).
- A settings screen: `offered_rates` is ready, the menu belongs to the interface work.
- Applying the plan in a browser frame loop.

## Test on the user's Windows laptop (2026-10-17)

Hardware: Intel Iris Xe + NVIDIA GeForce RTX 3070 Ti Laptop GPU, a 240 Hz panel. `ss-native` built for `x86_64-pc-windows-gnu` from WSL (`tools/win-run.sh`) and run through WSL interop. `SS_FRAMES` reaches the Windows process only with `WSLENV=SS_FRAMES`.

| Observation | Tag |
|---|---|
| wgpu lists 5 adapters: Intel (Vulkan, DX12), NVIDIA (Vulkan, DX12), Microsoft Basic Render Driver (CPU, DX12); all report `surface ok`, including the discrete GPU on a hybrid laptop. | [obs] |
| Default choice: NVIDIA RTX 3070 Ti, DX12, "hybrid system, discrete GPU preferred over integrated Intel". `--adapter Intel` selects the Intel DX12 entry by override. | [obs] |
| winit reports the monitor at 240000 mHz; offered rates: 30, 60, 120, 144, 165, 240. | [obs] |
| `--display-rate 240` gives target 240 Hz, FIFO, vsync-locked, 4 renders per tick; `144` gives a timer plan, 2.4 renders per tick; `uncapped` selects Mailbox. | [obs] |
| Measured pacing (frames over wall time, startup of 2.8 s subtracted): 30 Hz about 31 fps, 60 Hz about 63, 144 Hz 152 fps (+5.8 %), 240 Hz 247.6 fps (+3 %), uncapped about 496 fps for the triangle. | [obs], approximate |
| In Chrome on the same machine the three WebGPU power preferences all return the Intel Iris Xe: the web build cannot select the NVIDIA GPU. | [obs] |

**[?]** The 144 Hz timer plan overshoots by about 6 %: the 2 ms spin and the Windows sleep granularity were not tuned (a higher-resolution timer is the candidate). Whether FIFO presentation gates frames on a 240 Hz panel in windowed mode, or the compositor does, was not isolated. DX12 is preferred over Vulkan by hypothesis; both work. The window opens on the desktop during the runs.

