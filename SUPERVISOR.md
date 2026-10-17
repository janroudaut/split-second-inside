# SUPERVISOR (SUPERVISEUR) — autonomous steering of the Split/Second project
This file is the **source of truth** for working without human prompting. A scheduled wake-up (session cron)
reopens this file; each pass reads the state, makes progress, updates the state, then stops.
## Mission
**Goal (specified by the user): a FAITHFUL and above all DOCUMENTED reimplementation** — behaviour identical to the original; implementation details are left to the supervisor's judgement. Rule: when facing a choice, first reproduce what the original game did (measured in the exe or the data); every choice is recorded with its evidence and confidence level in `docs/` (decision register); modern improvements (ultra-wide, recent gamepads, high resolutions…) are **options disabled by default**, never a change to the reference behaviour.
Rebuild the Split/Second engine in Rust, **strictly personal** use (see `docs/12-havok.md`):
data formats, physics (in-house layer + Havok), wgpu rendering compilable to wasm, Xbox gamepads, high
resolutions, level editor. Final documentation goal: `docs/blog.md`.
## Guardrails (Garde-fous) (never, even when autonomous)
1. **SecuROM**: do not remove the protection, do not dump a game process, do not launch the game to
   extract code. Static analysis of the file on disk only.
2. **Do not modify** the game's installation folder (read-only). Delete nothing outside `out/`, `analysis/`,
   and the project's temporary folders.
3. **Nothing published**: no `git push`, **no remote** (the git repository is a strictly local safety net), no upload, no public artifact. The game data and the code
   derived from Havok stay local.
4. **No new global installation** and no modification of `~/.claude.json`, `settings.json`, the cron or the
   MCP servers without an explicit request from the user (Ghidra + REA are already in place).
5. **Shared machine**: Ghidra headless ≤ `MAXMEM=3G`, `nice`, a single instance; do not cancel an in-flight
   REA request (this destroys the Ghidra session).
6. Nothing irreversible or external without agreement: when in doubt, write the question in `docs/QUESTIONS.md` and
   **move on to the next task** (never block waiting for an answer).
7. **The user's other local repositories (e.g. `/home/jroudaut/projects/alta`): read-only** (read, `ls`, `grep`, `git status/log/diff`); no writes, no commits, no builds or tests there. Deliverables stay in this project; an integration is described in the docs.
## Pass protocol (Protocole d'une passe)
1. `tools/supervisor/health.sh` → read the state (processes, analysis files, last activity).
2. Pick the **first `doing` task**, otherwise the first `todo` of the backlog below.
3. Work in **short slices** (one precise question at a time); prefer `tools/q.py` and the TSV files
   (`analysis/`) before calling REA (each REA call ≈ 3 KB of metadata); decompile in batches (`batch_decompile`).
4. After each useful result: update `docs/` (the step's file + `mistakes.md` on a misstep) and the project memory.
   Visual docs: a Mermaid diagram whenever it says more than text (flows, states, hierarchies, memory layouts,
   breakdowns). New file → a line in `docs/README.md` **and** in `docs/_sidebar.md`.
   Check the blocks: `tools/mermaid-check.sh docs/<file>.md` (≈ 4 s per block; without arguments: all docs).
5. **Frequent, atomic commits** (user request: Gource timeline): one commit per logical change during the work (`tools/supervisor/snapshot.sh "docs: …" path…`, prefixes `docs:`, `specs:`, `tools:`, `analysis:`, `supervisor:`), not only at the end of a pass. Update the backlog (status, attempts, one-line notes), then **`tools/supervisor/snapshot.sh "<short message>"`** (local commit; the script refuses any file larger than 5 MB), then stop cleanly.
## Error handling (Gestion d'erreur) (resume without waiting for the user)
- Every error is **logged** in `docs/mistakes.md` (what / cause / fix), even when fixed.
- A failing approach → **change method** (no identical repetition). Max **2 attempts** per
  approach, **3 approaches** per task; after that status `blocked` + reason in the backlog + question in
  `docs/QUESTIONS.md`, and move on to the next task.
- Tool unavailable (REA/Ghidra): fall back on Python (`tools/q.py`, `tools/rtti.py`), on `objdump`, or on the saved
  Ghidra project (`tools/ghidra/run_script.sh`, **without re-analysis**). REA session lost: `open_binary` again
  (analysis ≈ 8–25 min, timeout already set to 1 h) or stay on the TSV files.
- Timeout exceeded: launch in the background (`nohup`/background task) and resume on notification.
- No pass may end without having written its state in this file.
## Stop condition (Condition d'arrêt)
Backlog entirely `done` or `blocked`: write `docs/blog.md` (summary post, mistakes included), write the
wrap-up in `docs/QUESTIONS.md`, then **delete the wake-up** (`CronDelete`).
## Backlog (Backlog) (priority order) — statuses: todo / doing / done / blocked
| # | Task | Status | Attempts | Notes |
|---|---|---|---|---|
| T1 | Time rewind (docs/13): structure, rings, cinematic replay, loop, state machine, **trigger = takedown cameras** | done | 3 | secondary remainder: rings of the 10 other subsystems; position/velocity pose functions 0x8bf030, 0x8bd600, 0x8bba80, 0x8bc700, 0x8bc730 = junction with T5 |
| T2 | Vehicles: [done] collision callback, 32×32 table, two settings trees (A linked by name, 71 files; B = Havok vehicle kit), loader `0x8da2e0`, **layout of the Chassis sub-block (30 settings, offsets, ranges) and mass factors per category (0 standard, 1 drone, 2 boss; actual values)** (docs/19 A.1–A.2, `check_vehicle_registry.py`); [also done] the 17 registrars (227 lines, `check_vehicle_registrars.py`, docs/19 A.3–A.6); [remaining] reading of `Mods` (B), layer names, `cRejectRaycastChassisListener`, keyframed trucks | done | 5 | friction/restitution corrected (mistake no. 63); Havok vehicle kit to confirm (T12/T5) |
| T3 | Rest of `Physics::`: filters, triggers, break-off, activation, TOI, pools | done | 1 | |
| T4 | Havok 5.5 `.hkx` reader in Rust (crate `hkx/`, docs/16): 193 files, 102,058 objects, 0 errors, `cargo test` 4/4, wasm OK (cross-checked) | done | 1 | remaining: pointer following, MOPP blobs and spline animations, comparison with the exe's `cSSHavokBinaryPackfileReader` (REA); meaning of `userTag`; 3,582 bodies with 1 kg mass (default export value?) |
| T5 | Havok as used by the game: world, rigid bodies, broadphase, solver (starting from the calls of T1–T3) | done | 1 | only what the game calls |
| T6 | Formats `IRDS` / `RDHS` / `r0108` (agent B, docs/17, 4 checks): IRDS 3,899/3,899, RDHS 1,274/1,274, r0108 variant A 11,385/12,346 (cross-checked: `specs/run.sh` 16/16 PASS) | done | 1 | remaining: variant B (961), uv/normals/tangents, orphan `.bin` files, role of the `.cxf` files, pass keys; reading in the exe (`cResourceManager<T>`) not traced; geometry exportable to OBJ (3 examples) |
| T7 | File names: exploit `analysis/strings.tsv` + paths built at runtime | done | 1 | 594/15,199 resolved |
| T8 | Rust workspace skeleton `ss/` (ss-engine, ss-render wgpu 30, ss-native winit 0.30, ss-web): native and wasm `cargo check`, 2 tests, "no I/O" rule verified (cross-checked) | done | 1 | limits: intermittent native launch under WSLg and no pixel verified; ss-web not tested in a browser (wasm-bindgen CLI absent); ss-render not linked to ss-engine; questions in docs/QUESTIONS.md |
| T9 | Xbox gamepad plan (gilrs) + arbitrary resolutions: [plan done in docs/18]; [remaining] `gilrs` implementation of `Input`, original thresholds (PlayerInput in the exe), resizable render targets | done | 1 | depends on T8 (done) |
| T11 | Takedown cameras: `RewindTimeMarker` (who sets it), `Cameras::cTakeDownCameraMode`, `cGameEventSequenceCameraMode`, sequence director, control handover (`ai_to_human…`) | done | 1 | functions 0xab2140, 0xab2c60, 0xa9b4b0, 0xa98820, 0xa9b7e0; strings.tsv |
| T12 | Middleware usage: linked vs used functions (Havok, FMOD, D3D/D3DX, DirectInput/XInput, Scaleform, Quazal), dead code; plan and limits in docs/22; requires extending `ExportAnalysis.java` (address ranges, data references) | done | 1 | measured starting points: XInput = 1 import (ordinal 3 = XInputSetState), D3DX = 7 imports; lower and upper bound, never a single figure |
| T13 | Review ch. 3: startup, main loop, fixed 60 Hz step, sub-steps, update order (starting point: `0x4b2670`, `docs/13` §5) | done | 1 | thread of the review |
| T14 | Ch. 4: rendering (Crayon2), post-processing, tone mapper (formulas in the CXF bytecode), projection construction (vertical or horizontal FOV?), particles, sectors | done | 1 | decisions C3 and C4 of docs/21 |
| T15 | Ch. 9: audio (FMOD, `LLAudio2`, `DynamicMixer`, `AudioStateMachine`) | done | 1 | |
| T16 | Ch. 8: AI (`SSAI`, `AIBase`, Nemesis drivers) | done | 1 | |
| T17 | Ch. 10: interface (Scaleform, `Gfx…_T` commands, front-end) | done | 1 | |
| T18 | Ch. 11: network (Quazal, `Net`) | done | 1 | |
| T19 | Ch. 12: memory, `JobStream`, sector streaming | done | 1 | |
| T20 | Ch. 13: internal tools (TweakVar, `.params`, live update) | done | 1 | |
| T21 | Cameras: document the camera movements (Tripod/Cameras vocabulary, `Cameras/Data` data, `CameraDirector` shot grammar), production **style guide**, JSON dataset, **artifact** | done | 1 | user request: deliverables now; material in memory (`camera-knowledge-idea`) |
| T22 | Camera resources for Fast Track Studio (`resources/alta-camera/`: JSON, style guide, README); **no MCP server on that side** (user instruction) | done | 1 | alta read in read-only mode |
| P1 | Phase 2 (implementation, goal: complete and faithful reimplementation): asset pipeline in Rust, crate `ss-assets` (ark entries, r0108 A/B meshes, DDS/SXET textures, `.params`, level layout), validated on the real data | doing | 1 | tests skip when the game folder is absent | (first delivery merged)
| P2 | SM3 shader pipeline: bytecode parser and translator to WGSL (crate `ss-shader`), validated against `tools/shaders/sm3sim.py` | doing | 1 | feeds the renderer | (first delivery merged)
| P3 | Driving model: read the vehicle update (around `0x7d4740`, `0x8c1450`, chassis block `+0x1120`) and document, then transcribe in Rust (`ss-vehicle`) | doing | 1 | biggest unknown of the physics | (first delivery merged) Phase B part 1 merged: 18 components transcribed (spring, body roll, low speed, steering, drift, wheel rotation...); collision 0x8d2720, drive torque 0x8bff30/0x8ce010, wheel classifier 0x8c8e50 and the six big wheel handlers, Nemesis update 0x7d4740 remain.
| P4 | Rigid-body world replacing the Havok subset the game uses (docs/12 section "What the game uses", docs/review/05): broadphase, contacts, TOI, collision table 32x32 | doing | 1 | after P3 | (first crate delivered; see docs 25 / 27)
| P5 | Renderer: scene passes, HDR targets, tone mapper, projection (decision C4), particles, sectors | doing | 1 | after P1, P2 | (renderer core delivered; scene passes need P1/P2 integration)
| P6 | Game loop and state machine (30 fps display, fixed 1/60 step, substep order from chapter 3/5), rewind system. **Decision C9 (user, 2026-10-17): the display rate must be configurable above the original 30 fps (60, 120, 240...)**: default stays 30; simulation stays fixed 1/60; rendering interpolates between the last two simulation states (alpha = accumulator / step); cameras and effects interpolated too; to be added to `ss-game` after the first draft and to the renderer (P5) | doing | 1 | after P4 | (ss-game, ss-rewind delivered; C9 interpolation still to add)
| P7 | Cameras (Tripod/Cameras, director grammar), takedown sequences | doing | 1 | after P5, P6 | (first crate delivered; see docs 25 / 27)
| P8 | AI drivers, audio (FMOD banks .fev/.fsb), interface (Scaleform GFx movies, AS1/2), front-end, network stubs | doing | 1 | after the core loop runs | (formats, AI crate, AS1/2 VM delivered; FMOD playback, GFX rendering, network stubs, front-end remain)
| T10 | **Complete "Sanglard-style" review** (docs/review/, plan 00-plan.md, period boxes outside the main thread) then `docs/blog.md` (summary); delete the wake-up at the end | deferred | 0 | after T1–T9 and T11–T20; writing of the "ready" chapters can be parallelised | (user, 2026-10-17: later; blog judged of little interest next to everything else produced)
## Code conventions (Conventions de code) (user request, retroactive)
- **Code comments in English** (comments, docstrings, `//!`, `///`). The `docs/` documents are now in English as well;
  messages displayed by the programs are not comments.
- **File format ⇒ ASCII "packet" diagram** in the comment of the module that reads it: one line per 4-byte
  word, offsets on the left, named fields, sizes and unread fields flagged. In a Rust `//!`, put the
  diagram in a ```` ```text ```` block (otherwise rustdoc compiles it). Document only what the code reads or what has
  been verified on the data, and say so.
- **Specs / checks before code (user request)**: a claim about a format or a behaviour is
  marked `[obs]` only if a check in `specs/checks/` measures it on all the relevant data; the check is written, run,
  and only then the code. A failing check corrects the hypothesis; it is never weakened. `specs/run.sh` must pass
  before merging an agent's work and at the end of any pass that touched code.
- **No `unsafe`** in our Rust crates (wasm target): `#![forbid(unsafe_code)]` at each root, verified by
  `specs/checks/check_no_unsafe.py` (negative test included). A need for `unsafe` is a question for the user
  (`docs/QUESTIONS.md`), never a silent exception.
- The comment rules of `~/.claude/CLAUDE.md` remain valid outside diagrams (no comment that narrates the
  code, no history).
## Parallel mode (Mode parallèle) (agents)
The bottleneck is the Ghidra session (a single one, ≤ 3 GB): **T1, T2, T3, T5 stay serial** and are done by the
supervisor. Work that needs neither the exe nor Ghidra can run in parallel in background agents.
| Agent | Task | Exclusive write scope |
|---|---|---|
| A | T4 — Havok 5.5 `.hkx` reader in Rust (FINISHED) | `hkx/` (standalone crate, no root workspace), `tools/hkx/`, `docs/16-havok-packfiles.md` |
| B | T6 — `r0108` / `IRDS` / `RDHS` formats (FINISHED) | `tools/formats/`, `analysis/formats/`, `docs/17-irds-r0108-formats.md` |
| C | T8 — native + wasm Rust skeleton (FINISHED) (`ss-engine`, `ss-render` wgpu, `ss-native`, `ss-web`) | `ss/` (its own workspace, depends on `../ssark`), `docs/18-rust-skeleton.md` |
Common rules:
- **Forbidden to agents**: editing `SUPERVISOR.md`, `docs/README.md`, `docs/_sidebar.md`, `docs/mistakes.md`,
  `docs/QUESTIONS.md`, the memory, the cron, the MCP servers; calling REA/Ghidra (single session, reserved for the supervisor).
  They record mistakes and questions **in their own doc** ("Mistakes" and "Questions" sections); the supervisor
  merges (backlog, `mistakes.md`, index, sidebar) when the agent has finished.
- Same guardrails as above (SecuROM, nothing published, game read-only).
- Shared machine: `nice`, `cargo -j 3`, no more than 2 GB of memory per agent (the Ghidra session must not be
  killed by a lack of memory).
## Supervisor journal (Journal du superviseur) (one line per pass: date — task — result — next)
- 2026-10-16 19:25 — setup — file + health.sh + wake-up — T1
- 2026-10-16 ~19:40 — fix: 33 missing level archives extracted, size bug of the .stream.ark files fixed (mistakes no. 19–21), docs/15 architecture added — T1
- 2026-10-16 ~19:55 — T1 — RewindTime system mapped (3-method interface, 11 subsystems, 1024×360 history), mistake no. 24 (reversed direction) fixed, docs 13 and 15 rewritten — T1: decompile the save/restore methods of cVehicleRewindTimeManager
- 2026-10-16 ~20:13 — parallelisation — agents A (T4), B (T6), C (T8) launched in the background, exclusive scopes; supervisor stays on T1 (Ghidra) — merge their docs when they return
- 2026-10-16 20:20 — T1 — rings (360×0x400, 800×0x4c), cinematic replay (velocity = delta×60 Hz), order restore→simulate→record, central state machine (+0x100 mode…); mistakes no. 25–26; docs/13 rewritten, diagrams validated — next: trigger (0x7bdf30/0x4c2130/0xa9b4b0/0xab2140) then T2; agents A/B/C still running (merge on return)
- 2026-10-16 20:22 — T1 finished — rewind trigger = takedown cameras (engine strings: RewindTimeMarker, Rewind/SlowMo/Cut criteria, RaceSetup options); actions 0x32/0x33 = debug command; docs/13 §7 + validated sequence diagram; T11 added — next: T2 (vehicles); agents A/B/C still running
- 2026-10-16 20:27 — T4 finished (agent A) — report cross-checked: 193 .w57, cargo test 4/4, wasm OK, docs/16 + mermaid OK; mistakes merged (no. 28–32), README/sidebar up to date; docs/12 fixed (91 → 193) — T2 in progress (chassis collisions), agents B and C still active
- 2026-10-16 20:28 — T8 finished (agent C) — report cross-checked: native+wasm check OK, 2 tests, I/O rule OK, docs/18 + mermaid OK; mistakes no. 33–37 and 6 questions merged; T9: plan done — T2 (chassis collisions) in progress; agent B (T6) still active
- 2026-10-16 20:29 — T2 — chassis collision callback dissected (4 methods), 32×32 type table rebuilt by replaying 0x7d9b20 (analysis/collision-type-matrix.tsv, 30 pairs, 17 types), docs/19; mistakes no. 38–40 — next: cCollisionFilter layers, vehicle config ↔ .params; agent B (T6) still active
- 2026-10-16 20:54 — T2 — collision settings found in data (.params: vehicle handling, rigidbodies), .params format documented, docs/19 §4; mistake no. 41 — next: function that loads Mods/Collisions into the vehicle config (+0x1158…), layers; agent B (T6) still no report
- 2026-10-16 21:18 — conventions — code comments in English (translated, retroactive) + ASCII "packet" diagrams for formats (ssark, hkx, reflect, sxet_dds); specs/ created (7 checks + run.sh, all PASS in 1 min 32); forbid(unsafe_code) on 8 roots; docs/20; mistakes no. 42–43 — next: T2 (Mods/Collisions loader); agent B (T6) receives the new rules
- 2026-10-16 21:21 — local git repository created (2 commits, 112 files, never a remote) + snapshot.sh + check_git_safety; agent B (T6): 1st report received, IRDS 3899/3899 and RDHS 1274/1274 cross-checked by the supervisor, r0108 check in progress; B relaunched with the specs/English rules, second report expected before merging docs/17
- 2026-10-16 21:24 — T2 — collision settings: 6/25 names in the exe (check_params_exe_names), registry 0x8df100 (mass factors per category, exact names), docs/19 §5; mistake no. 44 (wording too strong) — next: caller 0x8da2e0 and Configs loader; agent B (T6) still active (checks in progress), docs/17 not merged
- 2026-10-16 21:28 — T6 finished (agent B) — report cross-checked by `specs/run.sh` (16/16 PASS including its 4 checks, 2 min 53) and by the supervisor's own runs of the parsers; docs/17 + index/sidebar, 14 mistakes (no. 45–58) and 6 questions merged; docs 04/15 and FORMATS.md fixed — all agents are finished; next: T2 (loader 0x8da2e0), then T3/T5/T7/T9/T11
- 2026-10-16 21:45 — questions from the agents: decision register docs/21 (12 questions: 5 decided/resolved with evidence, 1 major result "DirectInput, XInput = rumble only", 6 in progress); check_cxf_links (1271/1271); wasm-bindgen installed locally; mistakes no. 59–60; project goal = faithful and above all documented reimplementation; T12 (middleware linked/used + replacements) planned; "Sanglard-style" review requested (plan to come)
- 2026-10-16 21:48 — "Sanglard-style" review planned (docs/review/00-plan.md, 18 chapters, work order T13 then T14); archaeological approach in boxes outside the main thread (docs/review/digs.md, 14 measured datable facts, check_dating.py); T13–T20 added to the backlog; period facts: exe linked on 2010-05-05 (MSVC 8.0), zlib 1.2.3, Havok 5.0/5.1/5.5, static CRT, DirectInput, SM3
- 2026-10-16 21:55 — T2 — major correction: two vehicle settings trees (A linked by name, 71 files; B = Havok vehicle kit data); loader 0x8da2e0 → 18 registrars; Havok vehicle kit linked (13 classes, 6/7 identical names); docs/19 §4 rewritten, docs/12 and 22 completed; check_vehicle_configs (7/7); mistakes no. 61–62 — next: link registered names and offsets (registrars 0x8e5130… 0x8dc800), then T13
- 2026-10-16 21:58 — T2 — layout of the Chassis sub-block taken from 0x8df100 (30 settings, offsets, ranges; analysis/vehicle-chassis-registry.tsv); data ranges = code ranges on 2,053 occurrences; mass factors = slots 0x1180…0x11a0, categories 0/1/2 + crashed state (5), actual values (boss ×0.1 vs drone ×10, etc.); friction/restitution correction; check_vehicle_registry (6/6 after fixing a pairing that was too broad); mistakes no. 63–64 — next: the 17 other registrars, then T13
- 2026-10-16 22:22 — user request: (1) idea "cameras / style guide / MCP for Fast Track Studio" put in **memory only** (T21, T22 `deferred`, measured material kept); (2) **no more interaction with the other local repositories** (guardrail no. 7); transparency: 4 files of the alta repository had been read in read-only mode before the instruction, nothing modified — T2 remains the current task
- 2026-10-16 22:23 — rule updated: other local repositories **read-only** allowed (guardrail no. 7); T21/T22 reactivated (camera deliverables: documentation, style guide, JSON, MCP, artifact); found: camera data = `Cameras/Data/<id>.params` sections (id = Unix timestamp 2009-2010) + `CameraDirector` shot grammar (CrashMode, TakeDownSequences, PowerplaySequenceDirector)
- 2026-10-16 22:25 — resume point before /compact: camera work T21/T22 in progress, detailed state and next steps in the `camera-knowledge-idea` memory; `tools/cameras/params.py` written; shot grammar measured (139 scenarios, 408 active shots, median cut 1.70 s); T2 paused (Chassis registry done, 17 registrars remaining); T13 to come
- 2026-10-16 22:55 — T21/T22 done: `tools/cameras/build_dataset.py` → `analysis/camera-knowledge.json` (2,791 sections, 49 signatures, 108 scenarios/1,310 shots), check `check_camera_dataset.py`, `docs/review/{cameras,camera-style-guide}.md`, `resources/alta-camera/`, private artifact https://claude.ai/artifact/Vjspku9UrAQDabCfY7CDY9. MCP server removed on request. Remaining: section→`*Data` class pairing, CrashMode, vertical/horizontal FoV. Rule: no search outside the project/`~/projects`.
- 2026-10-16 23:20 — T14 done (agent): `docs/review/04-rendering.md`, `check_render_chain.py` (50 checks), `tools/shaders/{d3d9dis,sm3sim}.py`; C4 decided: the data's FoV = vertical angle at 16:9 (view width 2·tan(fov/2)·16/9). Remaining: 4:3/16:9 choice at runtime, split screen, sRGB output, pass order. T13 and T2 in progress (agents).
- 2026-10-16 23:40 — T13 done (agent): `docs/review/03-main-loop.md`, `check_main_loop.py` (63 assertions); display capped at 30 fps, no fixed 1/60 s simulation (2 ticks per 1/30 s, max `NetTemp/TickRateMax`), Update then Render per frame. To do: renumber the T13 mistakes (66–71 duplicated with T14/T2) once T2 has finished.
- 2026-10-16 23:55 — T2 (continued) done (agent): 17 registrars (174 floats, 49 curves, 3 vectors, 1 boolean), A.1 corrected (31 floats, `Mass`), 136 file values outside the code's range (ranges = metadata?). T13 mistakes renumbered 76–81 (numbering collision between parallel agents: in future, an agent writes its mistakes in its report and the supervisor inserts them). T2 remaining: `Mods` (B), layers.
- 2026-10-17 00:20 — T20 done (agent): `docs/review/13-internal-tools.md`, `check_tools.py` (67 assertions); 5,415 variable registration sites, 1,302 conforming `.params` files, `NullTweakInterface` only implementation (no network link), debug menu built unconditionally, `Cheats/qa_menus` in BSS. Remaining: `.params` parser not located, link between built names ↔ nodes. Mistakes no. 82–88 inserted.
- 2026-10-17 01:10 — T15 (audio, `check_audio.py` 72 checks) and T16 (AI, `check_ai.py` 80 assertions) done (agents); mistakes no. 89–101 inserted. Entire documentation translated to English (impersonal voice, no first person); files renamed in English (docs/revue → docs/review, erreurs.md → mistakes.md). Remaining: translate SUPERVISOR.md; update docs/review/03-main-loop.md §8 question 2 with the audio answer (T15).
- 2026-10-17 02:10 — T17 (interface, 66 assertions), T18 (network, 44), T19 (memory/streaming, 102), T11 (powerplays and rewind, 52) done (agents); mistakes no. 102–120 inserted; corrections: chapter 3 (0x537d00), docs/15 (Quazal 414), docs/13 §7 (RewindTimeMarker). Review chapters written: 3, 4, 7, 8, 9, 10, 11, 12, 13. Remaining: T12 (middleware, ch. 1/14), T3, T5, T7, T9, then T10 (complete review + blog); SUPERVISOR.md to translate into English.
- 2026-10-17 05:10 — T3 (chapter 5 physics, 115 assertions), T5 (Havok as used: vehicle kit linked but never constructed, bounds A/B/C), T7 (2,594 paths resolved out of 26,665 hashes, 10 assertions) done; mistakes no. 121–135; middleware pie charts in docs/22. Remaining: T12 (middleware, ch. 1/14), T9 (gamepads/resolutions), chapters 1, 2, 6, 14–17 + foreword, T10 (complete review + blog); SUPERVISOR.md to translate; T2 stays doing (Mods, layers) — to fix: the Havok vehicle kit is not the driving model (docs/19 §4.B).
- 2026-10-17 07:30 — T12 (middleware: ch. 1 and 14, docs/22 rewritten, 53 assertions), T9 (input: original DirectInput pipeline, 45 default lines; resizing + FOV rule C4; `gilrs` blocked by missing libudev, see QUESTIONS), chapters 0, 2, 6, 15, 16, 17 done (agents); mistakes no. 136–165; check_middleware_pies removed (superseded). Review: all chapters written (0 to 17). Remaining: T10 (overall proofreading + blog.md + delete the cron), T2 (Mods tree B, layers), translate SUPERVISOR.md, reconcile outdated figures (docs/03, docs/04, docs/21 B2/digs E11 big-endian, check_vehicle_configs docstring).
- 2026-10-17 09:20 — T2 done (tree B has no reader: only 2 path strings in the exe, registered once and never read; 32 layer names recovered; the raycast listener is a self-exclusion filter). Stale figures reconciled (`check_doc_figures.py`, 35 assertions). Editorial pass T10 part 1 (contradictions in chapters 3/10/11 fixed, `check_review_links.py`, `docs/blog.md` 1,099 words). Mistakes no. 166-179. SUPERVISOR.md translated to English. Remaining: human read of the blog and chapters, final T10 step (delete the cron), open points listed in the "Not determined yet" sections, `gilrs` (needs libudev-dev).
- 2026-10-17 11:40 — Wave 4 of open points (agents): `.params` parser located (`0xabc460`, lexer `0xabb5e0`) and no text writer in the exe; `Present` at `0x50e400` (vsync interval from `[0xd646b4+0x148]`), order of the 137 post-loop calls, HDR targets are A16B16G16R16F; r0108 variant B, orphan `.bin`, empty `SRDS` and pass keys (CRC-32) settled; 48 of 49 camera signatures matched to a class, Near/Far are clip planes, CrashMode added (28 scenarios, median cut 0.5 s), no run-time FOV choice (the 4:3 value is dead data); mistakes no. 180-196. Open: second reader of camera FOV +0x48, `cShake` vs `cRandomZoom` ambiguity, stream texture name prefix, 8 meshes of c14a787d, UI option behind the vsync byte.
- 2026-10-17 13:00 — user: `libudev-dev` installed (unblocks `gilrs`, agent launched); T10 deferred (final review pass and blog post postponed; keep the cron until the user says to close).
- 2026-10-17 15:00 — gilrs adapter done (crate `ss-pad`, default filters off, 50 assertions in check_input.py); browser test of ss-web in headless Chromium (`tools/web-test/`): loads and starts with a software WebGPU adapter, clean error without one (start returns Result), canvas readback inconclusive, WebGL2 fallback inactive (cause open); mistakes no. 197-202. Open: visible-browser check, pump wiring in ss-native/ss-web, run.sh does not run ss-pad tests.
- 2026-10-17 17:00 — user: go for the complete and faithful reimplementation, in the most logical order. Phase 2 backlog added (P1 to P8); wave 1 = P1, P2, P3.
- 2026-10-17 17:30 — user: plan for display rates above 30 fps (60, 120, 240). Recorded as decision C9 (see row P6); to be written into docs/21 once the touch-controller agent has finished editing the registry; `ss-game` follow-up agent after P6 delivers.
- 2026-10-17 20:30 — wave 1b delivered by agents: ss-physics (44 tests, tables replayed from the exe), ss-game and ss-rewind (41 tests), ss-camera (22 tests, maths read from the exe), ss-audio-formats and ss-gfx-formats (422 samples, 136 movies, all Layer II); mistakes no. 211-229. P1, P2, P3 still running. Next: C9 interpolation in ss-game, P5 renderer, vehicle crate integration with ss-physics, AI/UI VM.
- 2026-10-17 21:00 — user: C9 refined (any display rate, not only multiples of 30, e.g. 144 Hz; capped by what the graphics card and monitor expose); new decision C10: graphics adapter selection on hybrid laptops (Intel iGPU + NVIDIA dGPU: prefer the discrete one, user override). Recorded in docs/21; a display/adapter agent (P5b) follows.
- 2026-10-17 22:30 — wave 1 delivered: ss-assets (12,361 models, lexer/parser from the exe), ss-shader (75,262 shaders parse, translate and validate; GPU-checked), ss-vehicle + chapter 6b (0x7d4740 is the Nemesis truck, the car update is 0x8c1450); mistakes no. 230-244. Cleanup needed: stale figures in docs/17 6.6, review/02, review/13 5.1; skeleton check crate counts; run.sh tests for the new crates.
- 2026-10-18 00:10 — wave 2 delivered: C9 interpolation in ss-game (DisplayLoop, Interpolate, StatePair, rewind read-only), renderer core (15 targets re-derived, 6 post passes, 8 tone-mapper variants), ss-ai (64 assertions), ss-gfx-vm (46 opcodes reached over 136 movies); mistakes no. 249-266. P5b (display and adapter) still running. Next: integration slice (level load + render + vehicle on the physics world) and the remaining systems.
- 2026-10-18 00:40 — P5b delivered: ss-display (rate plan capped by the monitor, adapter ranking with hybrid-laptop handling, --display-rate/--adapter/SS_ADAPTER), 21 tests, 17 assertions; verified only under WSLg (llvmpipe, 59.99 Hz): the hybrid laptop and 144 Hz cases are untested on real hardware (user to test); mistakes no. 267-269. Wave 3 (P1b materials, P1c levels, P3b vehicle) running.
- 2026-10-18 03:30 — wave 3, first report merged: P3b (ss-vehicle: 59 unit tests, 105 assertions, 35 fingerprints; interface traits with ss-physics; 47 Nemesis settings); mistakes no. 274-280. P1b (materials) and P1c (levels) still running: their commits are arriving, reports pending.
