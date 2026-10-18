# Logbook — Split/Second port

Logbook kept as the work progresses (successes **and** mistakes). The summary post will be in `blog.md` at the end.

> Provenance: this documentation is written by Claude (an AI assistant) under human direction, from static analysis of the game executable and its data. Claims are tagged `[obs]` (measured by a check in `specs/checks/`), `[inf]` (inferred) or `[?]` (unknown).

| File | Contents |
|---|---|
| [01-first-contact.md](01-first-contact.md) | Inventory of the installation, first findings on the exe |
| [02-ark-format.md](02-ark-format.md) | Decoding the `.ark` container and its compression |
| [03-names-and-hashes.md](03-names-and-hashes.md) | Recovering the hash function and the file names |
| [04-resource-contents.md](04-resource-contents.md) | File types, DDS textures, formats still opaque |
| [05-securom-and-limits.md](05-securom-and-limits.md) | SecuROM protection: what was done, and what was refused |
| [06-rea-and-ghidra.md](06-rea-and-ghidra.md) | REA + Ghidra installation, timeouts |
| [07-ghidra-confirms-lzss.md](07-ghidra-confirms-lzss.md) | Ghidra finds the decoder and confirms the deduced format |
| [08-signature-dead-end.md](08-signature-dead-end.md) | Dead end: format signatures are not constants in the exe |
| [09-rtti-and-ark-classes.md](09-rtti-and-ark-classes.md) | MSVC RTTI: engine classes, ArkLoader, CXF shaders |
| [10-analysis-export.md](10-analysis-export.md) | Exporting the analyses to stop rerunning Ghidra |
| [11-wasm-architecture.md](11-wasm-architecture.md) | Constraints and split for a browser version (wasm) |
| [12-havok.md](12-havok.md) | Physics: scale of Havok 5.5, in-house layer, strategy |
| [13-in-house-physics-layer.md](13-in-house-physics-layer.md) | First steps in Physics:: (time rewind) |
| [14-supervisor.md](14-supervisor.md) | Autonomous supervisor: steering file + relaunch + error recovery |
| [15-original-game-architecture.md](15-original-game-architecture.md) | Architecture of the original game, with Mermaid diagrams |
| [16-havok-packfiles.md](16-havok-packfiles.md) | Rust reader for Havok 5.5 packfiles (agent A): 193 files, 102,058 objects |
| [17-irds-r0108-formats.md](17-irds-r0108-formats.md) | IRDS, RDHS, r0108 formats (agent B): materials, shaders, models; 4 checks |
| [18-rust-skeleton.md](18-rust-skeleton.md) | Rust workspace skeleton; gamepad input (original DirectInput pipeline, 45 default rows) and arbitrary resolutions (C4 FOV rule) |
| [19-vehicle-collisions.md](19-vehicle-collisions.md) | Chassis collisions: 32×32 type table, filter, response, events |
| [20-specs-and-checks.md](20-specs-and-checks.md) | Specs/checks-before-code method, `unsafe` rule, what the checks corrected; also `check_doc_figures.py` (corrected figures pinned against the checks, the corpus and the exe), `check_vehicle_tree_b.py`, `check_review_links.py` |
| [21-decision-registry.md](21-decision-registry.md) | Decision register: answers to the agents' questions, evidence, certainty |
| [22-middleware-usage.md](22-middleware-usage.md) | Middleware linked vs reached: one closure for Havok, Scaleform, Quazal, zlib, CRT and 17 DLLs, strict and function-tail graphs, 45,679 functions, dead-code shares (Havok 11.9 % unreferenced) |
| 23 | [Assets crate](23-assets-crate.md) | `ss-assets`: archive entry kinds, `r0108` A/B meshes, DDS/SXET textures, `.params` lexer and parser ported from the exe, level manifest; coverage and what is not decoded |
| 24 | [Shader pipeline](24-shader-pipeline.md) | SM3 bytecode to WGSL: parser, IR, translator, interpreter oracle, coverage on 75,262 bytecodes, GPU validation (`ss-shader`) |
| 25 | [Physics crate](25-physics-crate.md) | `ss-physics`: rigid-body world replacing the Havok subset (shapes, SAP broadphase, SAT/GJK narrow phase, filter tables generated from the exe, material mixing, solver, joints, TOI policy, queries) |
| 26 | [Game loop and rewind crates](26-game-loop-and-rewind-crates.md) | `ss-game` (frame loop, states, call schedules) and `ss-rewind` (rings, central machine, rewind rule, hand-back timers); `check_game_loop_crate.py` |
| 27 | [The ss-camera crate](27-camera-crate.md) | camera state, Tripod behaviours read from the exe (noise, rail, FoV ramp, roll, drift, spring, time warp), blenders, director grammar, generated parameter structs, open items |
| 28 | [Audio and UI format crates](28-audio-and-gfx-format-crates.md) | FSB4/FEV1/Layer II decoder, mixer and engine-state XML, GFX v8 tags, AS1/2 disassembler and coverage, FSCommand findings |
| 29 | [Renderer core](29-renderer-core.md) | `ss-render`: 15 render targets re-derived from the exe, six fullscreen post passes (copy, Gaussian, log/exp luminance, bright pass, tone mapper with 8 variants), pass list with explicit TODO slots, frame input with interpolation alpha |
| 30 | [The ss-ai crate](30-ai-crate.md) | AI manager update order, driver construction for 5 kinds, difficulty and rubber banding from the exe, PI steering chain, generated parameter structs |
| 31 | [The ss-gfx-vm crate](31-gfx-vm-crate.md) | ActionScript 1/2 virtual machine over the 136 Scaleform movies: 49 opcodes, timeline, host trait, golden traces |
| 32 | [Display rate and adapter selection](32-display-and-adapter.md) | `ss-display`: refresh-rate plan capped by the monitor, hybrid-laptop adapter ranking, command-line flags (decisions C9, C10) |
| 33 | [Material crate](33-materials-crate.md) | `ss-materials`: IRDS records, RDHS schemas, CXF shader libraries (vertex and pixel bytecode per block), device-variant digit, model material key to shader pair and bindings, 378 unresolved keys; the IRDS and material keys are export-time identifiers, not hashes |
| 34 | [The ss-level crate](34-level-crate.md) | level content and placement from bytes: sector info and stream-texture layout, start grids, triggers, powerplay definitions, placed models and timelines, AI track (under the RACING path), collision packfile references, model-reference resolution counts |
| 35 | [Render states, pass state sets and vertex declarations](35-render-states.md) | The state cache of the exe (shadow table, scopes, flushes), the 20 typed setters, the baseline, the state sets per pass and in the scene renderer, vertex declaration maps and matching to shader inputs; `ss-materials::render_state`. |
| 36 | [The driving crate](36-driving-crate.md) | `ss-driving`: a car on the rigid-body world over real level collision: collision geometry from `HavokMaterialExport`, chassis body from `0x8cfa70`, wheel rays with the reject-self listener, stand-in wheel forces. |
| 37 | [The scene renderer](37-scene-renderer.md) | The render graph (`GBuffer_RT`, `lighting`, `forward_alpha`, shadow and reflection targets, formats and sizes), the G-buffer channel groups, viewports for 1 to 4 views, the sky and shadow states, the frame program of `0x4b7bb0`; `ss-scene` and its pipeline sweep over the 11 levels. |
| 38 | [Reference captures](38-reference-captures.md) | `tools/ref/`: launching, screenshotting and keyboard-driving the unmodified original; measured presentation cadence (about 30 distinct frames per second in the menu and on the grid), save and config locations, what could not be traced without elevation. |
| 39 | [The first lap](39-first-lap.md) | `ss-sandbox` and the `--level` mode of `ss-native`: one real level loaded from the archives, the physics world, the car on a start slot driven by the transcribed vehicle model, the fixed 1/60 step under the display loop, the level drawn with textures, a follow camera, keyboard and pad; offscreen PNG and replay commands, the stand-in for the missing lighting stage, the car body that does not render yet, run on the Windows GPU. |
| 40 | [The lit picture](40-lighting.md) | The car body renders (variant B vertex streams are cage-frame coordinates, vertex texture from the `.deform` points), the light rig (`lightrigs/<rig>/<rig>.params`), the exe's own `ss_global_light_pass` shader (combination names are CRC-32 of the feature string), the G-buffer packing, the engine constant bank, the sky object, exposure, and what blocks shadows and reflections. |
| 41 | [A race for the sandbox](41-race-state.md) | Countdown, lap line, laps and times, progress along the AI track, respawn at the last checkpoint, the rewind system wired to the car (restore, physics, record; offsets, clamps, hand-back), the 28 degree drop yaw explained, display-rate independent replay with button presses. |
| 42 | [Audio and the `ss-audio` crate](42-audio.md) | All 422 bank samples decoded (2 GB of WAV, figures pinned), the 255 events and their parameters (no RPM parameter: the engine sound is the Tonic engine and its gear tables), the music structure, `ss-audio` (mixer, 3D positioning, event/parameter model, gear-table engine sound, backend trait, cpal backend on Windows), a measured 10 s engine sweep |
| 43 | [The in-race HUD](43-hud.md) | The five HUD movies, the font library found in `resident.ark`, the exe-side feed (position, laps, action, power bar) with addresses, a CPU GFx renderer with glow filters and blend layers, the overlay pass; bitmaps and the 2D message not yet |
| 47 | [Front-end menus and settings](47-frontend-settings.md) | The 22 front-end screens with ids and constructors, the controller's command queue, the 10-byte menu input record and its Flash key codes, the title and main-menu movies and their calls, the `DICT` string tables (self-relative offsets, five languages), `FE_*` texture banks with real pixels (the HUD bank has none), `textWidth` / `_width` through a host callback; the settings file `split-second-port.ini`, pad profiles with a raw-code learn mode, the settings screen, and the `--menu` flow of `ss-native`; check `check_frontend.py` |
| 45 | [The first lap in the browser](45-web-build.md) | `ss-sandbox` runs in a Web Worker over the real archives (`FileReaderSync` on `Blob.slice`, 1.75 GB, never read whole), wgpu on WebGPU into an `OffscreenCanvas`; folder picker, keyboard, Gamepad API and touch overlay; BC textures or a CPU decoder (BC1/2/3/5); measured in Windows Chrome (load 32 to 36 s, 11 to 13 fps on an Iris Xe, 0 build errors, 618/618 textures), WebGL2 blocked at the first pipeline; harness `tools/web-test/lap.html`, check `check_web_lap.py` |
| 44 | [AI drivers in the sandbox](44-ai-drivers.md) | The follower of the exe read (20-entry predicted path, slots, addresses), the control chain compared bit for bit with the interpreter on 180 rows, AI cars on the other grid slots of the same physics world with real places in the HUD, a pinned race of eight AI cars on graveyard (lap times for the five difficulty files), the stand-in aim point marked as inferred |
| [review/00-plan.md](review/00-plan.md) | **Architecture review in the Sanglard style**: charter, chapters, status, work order |
| [review/00-foreword.md](review/00-foreword.md) | Chapter 0: method (static analysis only), limits (protection, no launching), certainty tags, conventions, provenance (written by Claude under human direction), chapter map (`check_chapters_0_15_16_17.py`) |
| [review/01-overview.md](review/01-overview.md) | Chapter 1: the executable (sections, link date, protection stub), third-party share of .text, platforms, engine layers, map of the review |
| [review/02-data-and-archives.md](review/02-data-and-archives.md) | Chapter 2 — Data and archives: 42 archives, flag-byte LZSS, case-insensitive `h*31+c` path hash (exe `0x571080`), 9,119 of 26,665 names recovered, content kinds (`check_chapter2.py`) |
| [review/digs.md](review/digs.md) | Digs: measured datable facts, rules for the period sidebars |
| [review/03-main-loop.md](review/03-main-loop.md) | Chapter 3: startup, game states, 30 Hz frame loop, 1/60 s fixed timestep, substep order |
| [review/cameras.md](review/cameras.md) | Cameras: Tripod/Cameras, `Cameras/Data` data, director grammar |
| [review/camera-style-guide.md](review/camera-style-guide.md) | Production style guide drawn from the measurements |
| [review/04-rendering.md](review/04-rendering.md) | Review chapter 4: projection (FOV), SM3 shaders, tone mapper, HDR chain, particles, sectors |
| [review/13-internal-tools.md](review/13-internal-tools.md) | Chapter 13: tweak variables (TweakVar), `.params` format, loader, "Catnip" systems, debug menus, live or dead |
| [review/08-ai.md](review/08-ai.md) | Chapter 8 — Artificial intelligence: SSAI/AIBase/DrivingAI classes, per-frame AI update placement, driver construction, difficulty and per-car data, dead code (`check_ai.py`, 80 assertions) |
| [review/09-audio.md](review/09-audio.md) | Chapter 9 — Audio: dedicated audio thread, double-buffered command queue (52 handlers), 92 of 1,114 FMOD functions imported, home-made mixer/DSP/voice layers, banks vs code (`check_audio.py`) |
| [review/05-physics.md](review/05-physics.md) | Chapter 5: physics, Havok and its in-house layer (world, collision filter, callbacks, triggers, break-off, activation, TOI, pools, substep order); `check_physics_rest.py`, 115 assertions |
| [review/07-powerplays-and-rewind.md](review/07-powerplays-and-rewind.md) | Review chapter 7: powerplay timelines, the camera-helper rewind marker and its 16-slot pool, takedown camera mode, rewind amount (62.5 factor, 360/180 clamps), half-speed playback, control hand-back timers (0.5 s / 2.0 s) |
| [review/10-interface.md](review/10-interface.md) | Chapter 10: Scaleform GFx 2.x linked vs reached, home-made `AppGfx::cRenderer`, 324 typed `Gfx…_T`/`as…_T` commands = bound ActionScript function names, 136 `.gfx` movies, front-end as a 3D scene (22 layers = 22 screen classes), HUD params, UI position in the frame loop (`check_interface.py`, 66 assertions) |
| [review/11-network.md](review/11-network.md) | Chapter 11: Quazal NetZ/Rendez-Vous, the Net/ATVNet layers, the `cATVNetManager` singleton and its modes, the three server environments, state machines, leaderboards, `NetTemp` tick variables, what the port keeps or stubs (`check_network.py`, 44 checks) |
| [review/12-memory-and-streaming.md](review/12-memory-and-streaming.md) | Chapter 12: allocators (Slag heap, per-thread, 64 MiB), thread census (15 sites), JobStream, BackgroundLoader, overlapped file reads, sector streaming budgets, unread tweaks, port requirements (`check_memory.py`, 102 checks) |
| [review/06-driving-and-collisions.md](review/06-driving-and-collisions.md) | Chapter 6 — Driving and collisions: Havok vehicle kit linked but never built, 227 settings in 17 registrars, 32x32 collision-type table, mass factors, tree B unread (`check_chapter6.py`) |
| [review/06b-vehicle-update.md](review/06b-vehicle-update.md) | Chapter 6b: the per-vehicle update, instruction by instruction: substep order, vehicle object and binder, 18 transcribed components (spring, body roll, low speed, steering with nudge, drift, wheel rotation, earlier set) with Rust tests, 47 named Nemesis truck settings, the rigid-body boundary traits, open questions (collision, drive torque, wheel handlers) |
| [review/14-middleware.md](review/14-middleware.md) | Chapter 14: the middlewares linked, used, replaced and dead; ranges between a strict and a tails reachability graph; imports per DLL (`check_middleware_usage.py`) |
| [review/15-platforms.md](review/15-platforms.md) | Chapter 15: console heritage in the PC build: PS3/Xenon voice-over pairs, mixer presets, console-named params file, per-console shadow tweaks, UI movie entry points, `…Tex360` shader names, word order in `r0108`; what the PC build selects is open |
| [review/16-what-the-port-learned.md](review/16-what-the-port-learned.md) | Chapter 16: Rust without `unsafe`, the browser target, checks before code, the decision registry, what worked and what failed by mistake family |
| [review/17-annexes.md](review/17-annexes.md) | Chapter 17: glossary, index of cited addresses, all checks with their claims, mistakes index by family |
| [blog.md](blog.md) | Short summary of the review: frame loop, rewind, vehicle model, cameras, middleware share, network; four numbers backed by checks |
| [mistakes.md](mistakes.md) | Chronological log of all mistakes |
| [QUESTIONS.md](QUESTIONS.md) | Pending questions for the user (non-blocking for the supervisor) |

Code: `../ssark/` (Rust library + CLI), `../tools/` (Python exploration scripts), `../FORMATS.md` (formats status).
