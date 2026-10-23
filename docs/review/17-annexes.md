# Chapter 17 — Annexes: glossary, addresses, checks, mistakes

**The question.** After sixteen chapters, a reader needs four things to check a claim or to find the way back: the vocabulary, the places in the
executable the chapters keep coming back to, the checks that lock the numbers, and the log of what went wrong. This chapter collects them. Nothing in
it is new analysis; every entry points to the chapter or the check where the fact was established.

The annexes are, in order: a glossary (§1), an index of the addresses cited across chapters (§2), the list of checks with their claims (§3), the
mistakes index by family (§4), then what is not known (§5). **[obs]** marks point to
[`specs/checks/check_chapters_0_15_16_17.py`](../../specs/checks/check_chapters_0_15_16_17.py), which verifies the tables below (the figures, the files
named, the addresses, the partition of the mistakes); **[inf]** is an inference; **[?]** an unknown.

```mermaid
flowchart LR
    EXE["SplitSecond.exe<br/>+ 42 archives"] --> AN["analysis/<br/>exported tables"]
    EXE --> OUT["out/<br/>extracted data, untracked"]
    AN --> CHK["specs/checks/<br/>executable claims"]
    OUT --> CHK
    CHK --> REV["docs/review/<br/>chapters, tagged claims"]
    CHK --> MIS["docs/mistakes.md<br/>log of errors"]
    MIS --> FAM["specs/mistake_families.tsv<br/>six families"]
    FAM --> ANN["this chapter, §4"]
    NOTES["docs/NN-*.md<br/>working notes"] --> REV
    REV --> PORT["ssark, hkx, ss/<br/>Rust, forbid(unsafe_code)"]
```

---

## 1. Glossary

Terms are listed alphabetically. "Where" gives the chapter (or working note) that explains the term in context.

| Term | Meaning | Where |
|---|---|---|
| AppGfx | the studio's own layer over Scaleform, including the custom renderer `AppGfx::cRenderer` | ch. 10 |
| `.ark` | the archive container of the game: a header, a table of 20-byte entries, then the stored data; 42 archives | `docs/02`, ch. 0 |
| ATVNet | the studio's online layers (`Net`, `ATVNet`) above Quazal; `cATVNetManager` is the singleton | ch. 11 |
| BackgroundLoader | the second job system, one worker thread, for sector streaming and audio loading | ch. 12 |
| Bootup | the initial game state, a static object constructed before `WinMain` | ch. 3 |
| BSS | the zero-initialised part of the image after the stored `.data`; it cannot be read from the file | ch. 5, mistakes 38, 83 |
| Catnip | the family of tweak servers and live editors in the run-time type information (`PowerplayTimelineCatnip`, `PhysicsEntitiesCatnip`...) | ch. 13 |
| check | an executable script in `specs/checks/` that measures a claim on the real data and passes or fails | ch. 0, `docs/20` |
| Crayon | the studio's rendering engine (namespace `Crayon`, layer `Crayon2`) | ch. 4 |
| `.cxf` | compiled shader bytecode; 1,271 files, all Direct3D 9 Shader Model 3 | ch. 4, ch. 15 |
| decision registry | `docs/21`: the answers to the agents' questions, each with its evidence and certainty | ch. 16 |
| DICT | the string table format of the front-end text: a lookup2 hash table with self-relative offsets, one file per language | ch. 10, `docs/47` |
| dig | a period sidebar: one measured dated fact plus at most one sentence of context | `digs.md` |
| DirectInput | the Windows input API through which the original reads pads (DirectInput 8); XInput is used for vibration only | ch. 16, `docs/21` (C6) |
| doubled bank | a `.textures` container with 1 x 1 stubs in its first half and real sizes in its second, whose pixels are in a `.streamtex` entry next to it | ch. 10, `docs/47` |
| DynamicMixer | the studio's audio mixer layer driven by `DynamicMixer.xml` (groups, stacks, presets) | ch. 9 |
| fixed timestep | the 1/60 s step with which the simulation advances, several times per 1/30 s frame | ch. 3 |
| FMOD | the audio middleware; Ex 4.28.9 plus the Event library, 92 of 1,114 exported functions imported | ch. 9 |
| FSB / FEV | FMOD sample banks and event projects | ch. 9 |
| GFx / Scaleform | the Flash-based interface middleware; the movies are `.gfx` files | ch. 10 |
| Havok | the physics middleware, version 5.5, statically linked | ch. 5, `docs/12` |
| `.hkpps` | the Havok packfile of a subtrack's powerplays: animated systems, keyframed bodies, trigger boxes, areas of effect | ch. 7, `docs/46` |
| hkx / packfile | the Havok binary packfile format (`.w57` files); `hkx` is also the Rust reader | `docs/16`, ch. 16 |
| IAT | import address table: the pointers to the functions of the system DLLs | ch. 9, ch. 12 |
| `imm32` | a 32-bit immediate operand in code; the raw scan for it finds the code that uses an address | ch. 15 |
| IRDS / RDHS / SXET / `r0108` | material instances, shader-program schemas, texture containers and mesh files of the data | `docs/17`, ch. 2 |
| JobStream | the first job system: particles and frustum culling, two streamers and four workers | ch. 12 |
| `.lip` | the AI lane file of a track: nodes, links and sections with their extras | `docs/44`, ch. 8 |
| LLAudio2 | the low-level audio layer over FMOD (35 classes) | ch. 9 |
| LZSS | the compression of the archive entries: a 4,096-byte ring, zero-filled, write position 4,078 | `docs/02`, mistake 4 |
| MOPP | the bounding-volume tree code of Havok collision shapes, found in the packfiles | `docs/16` |
| Nemesis | the truck-and-helicopter opponent system (`SplitSecondNemesis` components), independent of the `SSAI` hierarchy | ch. 8 |
| Oats | the three serializers of the tweak data (binary, XML, tweak variables) | ch. 13 |
| `.params` | the text format of tweak data: `!directory:` lines, group headers, `'name' = value (min, max);` rows | ch. 13, `docs/19` |
| path hash | `h = h*31 + c` over the path; the archives carry hashes, not names | `docs/03` |
| port | the Rust reimplementation built beside the analysis | ch. 16 |
| powerplay | a scripted event on the track, authored as a timeline in the level data; its animations are Havok spline clips in a `.hkpps` packfile | ch. 7, `docs/46` |
| PPU / SPU | the PlayStation 3's general-purpose core and its satellite cores, named in some tweak variables and log strings | ch. 15 |
| Quazal / NetZ / Rendez-Vous | the networking middleware: object replication and matchmaking | ch. 11 |
| `rel32` | the 32-bit relative operand of `call` and `jmp`; the raw scan over it finds callers the call table misses | ch. 9, ch. 12 |
| rewind | the game's time rewind: the state of 11 subsystems is recorded in rings and played back | ch. 7 |
| RTTI | run-time type information of the compiler, the source of class names and hierarchies | `docs/09` |
| `.sav` | the player's profile: a tagged tree behind a position-keyed xor | ch. 16, `docs/49` |
| SecuROM | the copy protection that wraps the executable (`.secu` section); not removed by this work | ch. 0, `docs/05` |
| Slag | the studio's heap, built on one 64 MiB block | ch. 12 |
| SM3 | Direct3D 9 Shader Model 3, the shader generation shared with the consoles | ch. 15 |
| spec | one testable sentence stated before the check that measures it | `docs/20` |
| stand-in | a value, sound or rule of the port that no measurement supports, tagged as such where it is used | `docs/42`, `docs/48` |
| `.streamtex` | the entry holding the pixels of a doubled texture bank (a size word then a DDS file, repeated) | ch. 10, `docs/47` |
| substep | one 1/60 s iteration inside a frame; the order of the calls in it is fixed | ch. 3, ch. 5 |
| supervisor | the steering file and loop (`SUPERVISOR.md`) that merges the work of the agents | ch. 0 |
| tail jump | a `jmp` used instead of `call` plus `ret`; invisible to a call table | mistake 89 |
| takedown camera | the camera mode that replays a wrecked rival from several angles | ch. 7 |
| thunk | a one-instruction function that jumps to another; the `jmp [IAT]` stubs, the state-slot jump `0x413530` | ch. 3 |
| TOI | time of impact: Havok's continuous collision handling | ch. 5 |
| Tonic | the studio's engine-sound player (`Tonic::Grain::Playback`): a granular replay of recorded engine runs stored as `.tonic` / `.tonic2` files, not a synthesis | ch. 9, `docs/42` |
| Tripod | the namespace of the camera code | `cameras.md` |
| TweakVar | the registry of tuning variables, each with a pointer, a range and a name | ch. 13 |
| vtable | a class's table of virtual-function pointers; stores of its address mark constructors | ch. 5, ch. 9 |
| wasm / WGSL | WebAssembly and the WebGPU shading language: the browser target and its shader language | ch. 16 |
| Xenon | the code name of the Xbox 360 **[ctx]** | ch. 15 |

---

## 2. Index of the addresses cited across chapters

Virtual addresses in the loaded image (base `0x400000`), as everywhere in the review. The table, in address order, keeps the addresses a reader meets in several chapters
and the keystones of the single-chapter arguments. **[obs]** The check verifies that every address appears in every chapter listed beside it, and that every address
cited in three or more of the chapters 3 to 13 and 15 appears here.

| Address | Role | Chapters |
|---|---|---|
| `0x401040` | body run by the `Init::Main` thread, leading to the state loop | 3 |
| `0x405eb0` | thread-creation wrapper (create, priority, affinity, resume) | 9, 12 |
| `0x410f60` | bootstrap step that creates the audio system and reads the audio thread's configuration | 3, 9, 12 |
| `0x413530` | slot-2 thunk shared by all states, jumping to `0x558880` | 3 |
| `0x417940` | `Update(ticks)` of the in-game state | 3, 9, 10, 12 |
| `0x417e70` | `Render` of the in-game state | 3, 10 |
| `0x429170` | reader of the per-stage record with the two voice-over fields | 15 |
| `0x4513e0` | per-frame update of the view extents (field of view) | 4 |
| `0x487a20` | integer tweak-variable registrar | 12, 13 |
| `0x487ae0` | float tweak-variable registrar | 7, 12, 13 |
| `0x4af6a0` | the function reached from `Update` that calls the flush | 3, 9, 10 |
| `0x4b2670` | the fixed-timestep substep runner | 3, 4, 8, 9, 10, 11, 12 |
| `0x4b2dd0` | start of the substep loop body in `0x4b2670` | 3, 5, 8 |
| `0x4b31be` | end of the substep loop body in `0x4b2670` (the order was measured between the two) | 3, 5, 8 |
| `0x4b4f90` | the fixed-step runner called from `Update` | 3, 9, 10 |
| `0x4bd520` | the substep call that sends type-4 events to the AI queue (`0x519190`) | 3, 5, 8 |
| `0x50aaf0` | the projection matrix | 4 |
| `0x50b180` | the view-extent layout used by the projection | 4 |
| `0x5193f0` | the `SSAI` wrapper of the AI update | 8 |
| `0x522e20` | registrar of the `Powerplays/Multipliers` variables | 8 |
| `0x530290` | the global `operator new` (current thread's heap) | 12, 13 |
| `0x539e30` | builds the physics job pool `0x53ec60` | 5, 12 |
| `0x53a390` | the physics-world step (starts a worker and waits) | 3, 5 |
| `0x558760` | the state loop | 3, 10 |
| `0x558880` | the frame loop (1/30 s, two ticks) | 3, 10, 11, 13 |
| `0x56a680` | shared empty callback stub (`ret 4`) | 5, 10, 12 |
| `0x662420` | the thread wrapper used by the physics workers | 5, 12 |
| `0x78f2f0` | engine-core init step: builds the Direct3D back buffer request (A8R8G8B8, D24S8) and the two streamer configuration records | 3, 4, 12 |
| `0x7b1540` | loader of `PlayerLOD_ps3.params` | 15 |
| `0x7bdea0` | returns N, the number of substeps | 3, 8 |
| `0x7bdf30` | the rewind machine, once per frame | 3, 7, 8 |
| `0x7d8120` | shared empty stub (audio command handler, renderer slot 3) | 5, 9, 10 |
| `0x7d9b20` | initialiser of the 32 × 32 collision-type matrix | 5 |
| `0x7ec270` | end of the flush chain that hands the command queue to the audio thread | 3, 9 |
| `0x7ec9b0` | the audio thread's loop | 3, 9 |
| `0x7ecac0` | creation of the audio thread by `cApu` | 9, 12 |
| `0x84d850` | registration of the per-console shadow tweak variables | 15 |
| `0x84eef0` | second function referencing the per-console shadow names | 15 |
| `0x8634c0` | `LLAudio2::Update` | 9 |
| `0x867210` | code holding the only `registerDSP` site | 9 |
| `0x8674f0` | `LLAudio2` system constructor | 9 |
| `0x872c40` | constructor of the online manager (its call of `0x9fdf70` is guarded by `0xd91d8c`) | 11 |
| `0x8df100` | the vehicle settings registrar (31 float-tweak calls) | 13 |
| `0x9fdf70` | the only constructor of the Rendez-Vous implementation | 11 |
| `0xa172b0` | `WinMain` | 3 |
| `0xa18020` | creation of the `Init::Main` thread (entry `0xa17ff0`) | 3, 12 |
| `0xa9b4b0` | the takedown mode computing the rewind frame count | 7 |
| `0xab2c60` | polling of the camera-helper marker queue | 7 |
| `0xabcb30` | `AIBase::cAIManager::Update` | 8 |
| `0xac61a0` | the vehicle loader log line with the PS3 SPU heap | 12, 15 |
| `0xb662d0` | static constructors: the 8 game states and the tuning variables | 3, 13 |
| `0xbc53d8` | CRC-32 table (reflected, seed `0xffffffff`, no final xor): command names, camera names, the profile tree node names | 7, 10, 13 |
| `0xd57e80` | the table of network mode names | 11 |
| `0xd64e88` | the initial state object (`Bootup`) | 3 |
| `0xd65ff4` | global object whose method is called at the start of `Render` | 3, 10 |
| `0xd830c0` | the collision-type matrix (in `.bss`) | 5 |
| `0xd91c48` | the audio system global | 3, 9 |
| `0xd91d8c` | the flag that gates the Rendez-Vous implementation | 11 |

---

## 3. The checks and the claims they lock

Every file of `specs/checks/` is listed with the claim it measures. `specs/README.md` carries a shorter table (17 rows when this annex was written); the
list below is built from the docstrings of the files themselves and lists the 171 files that existed on 2026-10-23 (`check_a40_brush_skid.py` is the 163rd, `check_b40_ai_vehicles.py` the 164th, `check_d41_survival_barrels.py` the 166th, `check_e41_career_screens.py` the 167th). The `Ch.` column of the rows added in phase 2 gives the chapter whose subject the check serves, not the number of a `docs/` note. `Ch.` is the chapter the check locks, `—` when it serves a working note.

| Check | Claim measured | Ch. |
|---|---|---|
| `check_analysis_db.py` | the derived `analysis/analysis.sqlite` (functions, calls, strings, disassembly, xrefs) agrees with the TSV sources; skipped when absent | 1 |
| `check_audio_gfx_formats.py` | FSB4/FEV1 banks, Layer II samples, mixer XML, GFX tags and AS1/2 coverage over the 136 movies | 9 |
| `check_blog.py` | every number quoted in `docs/blog.md` is backed by the checks it cites or measured on the data | 0 |
| `check_post4_visualization.py` | every number of Part 4 (viewer, rabbit hole) is a literal of note 50 or the posts, and the graph figures equal the built graph | 0 |
| `check_audio_crate.py` | `ss-audio` and the full decode of the banks: 422 samples to WAV (557,694,720 frames, frame counts equal the FSB lengths), ffmpeg comparison (290 within 1 LSB), 255 events and their parameters (no RPM parameter), music structure, the three engine recordings, the 10 s engine sweep control track and spectrum, crate hygiene and wasm32 | 9 |
| `check_camera_crate.py` | the `ss-camera` crate against the exe: generated parameter structs, update and blend slots, setter offsets, constants | 7 |
| `check_chase_camera.py` | the in-race chase camera: the 9 chase-camera parameter files of `vehicledatabase.xml` found as unnamed `resident.ark` entries by the lowercase path hash, the 263-setting registry against the registrar `0xa824b0` and its sub-registrars, the `cChaseCamera` vtable slots and constants, the golden scenarios regenerated by the interpreter and the Rust replay | 17 |
| `check_bonnet_bumper.py` | the player's bonnet and bumper cameras: the 9 camera files of `vehicledatabase.xml` found by the lowercase path hash, the 167- and 119-setting registries against the registrars `0xa8e220` / `0xa8aac0` (group path from the push / pop stack), constructor defaults run on the interpreter, dead data per file, vtable slots and constants, the cycle rule (`0xa99d70`, `0xa99c30`, the tweak variable `CameraDirector/Default Player Cam`), the idle helpers, the golden scenarios regenerated by the interpreter and the Rust replay of 7 scenarios x 2 parameter sets x 2 cameras and the bonnet in-air case | 7 |
| `check_e1_srgb.py` | where the exe reads and writes sRGB (docs/40 section 25, task E1): the sampler block's `SRGBTEXTURE` is cleared by `0x506780` and set only at four sites of the vehicle material constructor `0xac13d0` (type 11 = 1) with the data sampler loader never setting it; `SetSRGB` on the reflection target (`0x7a27f0`, cleared by `0x7a3660`) and the UI render texture (`0x776a90`), all under `0xd722a4`; `SRGBWRITEENABLE` enabled by `0x50a4b0`, whose only caller is `cSSBloomEffect` `0x492f50`; the port's sRGB livery, reflection view and final-pass curve, with the offscreen frame measured against the power curve (5th percentile, saturation), tests and wasm32 | 4 |
| `check_c22_tone_exposure.py` | the exposure, bloom and tone chain read from the exe (docs/40 section 26, task C22): the record offsets of `0x550900`, the copy of `0x48d8f0` that forces the filmic byte, the shader registers of `0x491b10` (Key, Scale, Toe, Shoulder, `K`, `White^2`, curve `max(Curve, 1)`, `2 x Brightness`), `ExpLuminance_MulAdd = (1, 0)`, the first-frame rate 1, the 13-tap box on the 16 x 16 target, the +-1/32 taps and the 1/16 inset, sigma = Blur Amount, the bloom targets, `SRGBWRITEENABLE` around the tone-mapper draw; the midday rig values; the port sources, tests, wasm32 and the offscreen frame against the original idle capture (EMD, median) | 4 |
| `check_k25_multi_event_look.py` | the original filmed on six more conditions (docs/38 section 9, docs/40 section 27, task K25): `go.py --event/--quick/--pages`, rule G1 on seven conditions (season events 1 to 4, quick play of three levels: requested rig or first line of the subtrack, two lines per subtrack), the sky-box chromaticity of the predicted rig nearer than the other line in all seven, quick play Centre Ville identical to event 2 and event 4 different, the limits pinned (whole-frame EMD picks the wrong rig for events 2 and 4, luma gaps) and the measurements rows; skips the frame statements when `scratchpad/ref/k25` is absent | — |
| `check_g1_rig_choice.py` | how the exe picks the light rig of a race: the resolver `0x790950` (exact subtrack and rig name, else the first line of the subtrack, else line 0; three callers), the season start `0x414050` handing the event's `LightRigName` (`+0x9c`) to the race setup `+0x2f0`, the no-event defaults `A` / `default`; all 72 events match a line, 30 are not the first line of their subtrack; `Rig::pick` and its test | — |
| `check_n26_sky_per_rig.py` | what the light rig feeds to the sky, the grade and the materials (docs/40 section 28, task N26): the rig fields `+0x180` Emissive Scale, `+0x184` Sky Emissive Scale and `+0x390` Set Name, the writer `0x88ac50` and the setter `0x889cc0` of `sslighting_constants1` (z, w), the stage copy of the cube-set string, no light block reading `.z` while 60 material blocks of `downtown.ark` and 5 of `truck_03_mid.fxc` do, a Set Name per rig (26 of 28 with a cube directory), the port reading them and feeding the constant, the unit test and wasm32, event 1 keeping EMD 0.024 and luma 116.8, event 4 saturation within 0.05 of the original, the sky box moving by more than 30 levels with a 20-degree yaw; skips the renders when the binary or the captures are absent | — |

| `check_seq_camera.py` | the scripted cameras of the race sequences: update slots and setter offsets of the subject behaviors and base cameras, spline constants, every shot and camera data name of the 5 race levels and the 23 resident `startline_p` files resolved, `SegmentLength` against the chord sum, the golden replays by the interpreter and `cargo test -p ss-camera`, wasm32 | 17 |
| `check_chase_events.py` | the event-driven parts of the chase camera: contact, bump, nemesis and powerplay shakes, free look, interest point, camera collision with scripted Havok hits; field map against the exe, 78 golden scenarios replayed by the interpreter and the Rust test | 17 |
| `check_particles.py` | the particle classes and effects of docs/48: vtables and the three record visitors with their offsets, every one of the 161 field names as a visitor string, enum tables, the vehicle attach-point table, the entry classes behind the timeline effect types, the class census over the resident and 11 level archives (71 files, 2,606 records) and the ranges of 316,486 values (a second implementation of the Rust test), the controller template names, the SimpleMotionBlur, dof_24bit, per-object motion blur and lens flare shaders, the `TiledLighting_*` constants no light pixel shader reads, the light-shaft names absent from the exe, the Rust tests (determinism at every display rate, passive contact tap, timeline resolution by name), the wasm32 build | 4 |
| `check_game_loop_crate.py` | the `ss-game` and `ss-rewind` crates against the exe and chapter 3: loop constants, 137-call list, state graph, rewind constants | 3 |
| `check_gfx_vm.py` | the `ss-gfx-vm` crate: opcode census of the 136 movies against the interpreter and its unit tests, no `unsafe` and no I/O, golden traces, the `_global.gfxVersion` string and its code in the exe, `cargo test` and the wasm32 build | 10 |
| `check_display_adapter.py` | the `ss-display` crate (rate plan, adapter ranking), its glue in `ss-native`/`ss-web`/`ss-render`, the flags documented in docs/18 and docs/32, constants against the exe and `ss-game` | 3 |
| `check_platform_loops.py` | the `ss-native` and `ss-web` loops: `DisplayLoop` driven by winit and `requestAnimationFrame`, `ss_pad::pump` into the shared `EventInput`, settings hooks, `DisplayRate::for_target` test, wasm32 and native builds, docs | 3 |
| `check_physics_crate.py` | the `ss-physics` crate: tables replayed from the exe, world constants, TOI policy, scenarios | 5 |
| `check_assets_crate.py` | the `ss-assets` crate: census, `r0108` A/B over 12,361 models, DDS/SXET structure, `.params` lexer tables in the exe, level manifest, wasm build | 2 |
| `check_shader_crate.py` | the `ss-shader` crate: 75,262 bytecodes parsed, translated and validated, interpreter against `sm3sim.py`, GPU run of the WGSL | 4 |
| `check_ai.py` | AI class hierarchies, `cAIManager` update and placement in the frame, driver construction, per-car difficulty data, dead code | 8 |
| `check_materials.py` | the `ss-materials` crate: 1,280 `CXF` files parsed, blocks equal to the `RDHS` blocks, device variant digit and the exe code that applies it, record/shader/CTAB agreement, 12,361 models resolved to shader pairs (378 unresolved), pass key hashes, sampler state routine, `cargo test`, wasm32 build | 4 |
| `check_render_states.py` | the render states of the exe (docs/35): the state cache and its flushes, the 20 typed setters, the 39-state baseline, pass-key getters, state sets of decals / alpha / corona / posh_alpha / alphatest, colour outputs per pass, the vertex type and usage maps, built-in declarations, the generated `ss-materials` table against a fresh extraction, `cargo test`, wasm32 build | 4 |
| `check_scene_renderer.py` | the render graph of `0xa06f80` (kinds, builders, G-buffer / `lighting` / `forward_alpha` / shadow / reflection targets, sizes and formats through the switch `0x9fb8e0`), the debug-toggle write masks of `0x4b8870` and the clear flags, the viewport function `0x7943e0` on the emulator against the Rust table, the call order of `0x4b7bb0`, the sky scope and defaults; the `ss-scene` crate: pipelines for every (pass, material) of the 11 levels on a software adapter, vertex-shader numeric check, the guard flags at their defaults, wasm32 build | 4 |
| `check_ai_crate.py` | the `ss-ai` crate against the exe and the data: generated difficulty block (registrar, constructor, duplicate and missing registrations), rubber-banding and control-chain operands, update order, `cAIInputStream` record copy, DCB sum, `cargo test`, wasm32 build | 8 |
| `check_level_crate.py` | the `ss-level` crate and the level data: path rules of the exe (the `environment` and `powerplays` mounts, `RACING` track path), sector info layout and `streamtex` naming, entities, trigger and timeline CRC references, powerplay info, AI track against its text dumps, respot boxes through the `hkx` reader, 5,520 new names, `cargo test`, wasm32 build | 6 |
| `check_lens_flare.py` | the lens flare of docs/48 section 6.3: the two flare effect classes and their vtables, which one owns FlareSun, FlareEnvironment and FlareKicker (and the absence of any Kicker setting string), the call order and blend-state arguments of `0x499fb0` and `0x499220`, the handle and parameter offsets of `0x497730`, the constructor defaults of `0x4996c0`, the copy of `0x48d8f0` and the Gaussian of `0xae0250`, the tap weights and pass rotations of the two aberration shaders, the three `lensflare/*.model` files of 11 levels (FlareSun a unit quad of the `default` pass), the 45 post-process files, the Rust tests and the wasm32 build, an offscreen render with the sun in view, and the Start Grid fade in the offscreen `--hud` path | 4 |
| `check_driving_crate.py` | the `ss-driving` crate: the geometry of the 27 collision files (null `vertexBase`, `HavokMaterialExport` totals against the Rust reader, filter infos 9 / 27 / 28 against the layer table), the chassis creation `0x8cfa70` (inertia formula, constants), the material types of the layer-9 triangles against the surface table, start-slot orientation, the headless driving scenarios with the real vehicle model (settling on the springs, acceleration, steering, the 18 start slots, a car without `.rdata`), wasm32 build | 6 |
| `check_sector_visibility.py` | the sector visibility rule of the scene renderer (docs/37 section 7): the LOD tweaks and their `.data` defaults, ForceLOD, the level rule `0x7c5570`, the SectorVisibility enum and row default, the `CityStatic|%s_rig%d` models and the flag bytes of `0x82eda0` / `0x82d810`; the static models of the 11 levels named by (sector, rig, L or MD), flags against presence, bounds against flags, citylod distances; the `ss_scene::visibility` unit tests | 4 |
| `check_first_lap.py` | the first-lap slice (`ss-sandbox`, `--level` mode of `ss-native`): the car body model paths in `resident.ark`, the camera spring constants against the data medians, the scripted drive (byte-identical across runs and display rates, steering sign on screen, picture mirror and stick sign of docs/39 section 6a), the offscreen renderer on downtown (pipelines, textures on the GPU, lit and changing frames), the native `--replay` and `--png` commands, git-ignored `out/`, wasm32 build | 4 |
| `check_lighting.py` | the lit first-lap image (docs/40): the exe's CRC table and feature table, the `.deform` file, the light combination container and the CRC naming of its blocks, the rig and sky files, the car cage rebuilt inside the node boxes, wasm32 and no `unsafe` | 4 |
| `check_visuals_p5f.py` | the lit picture of the first lap after P5f: the `cmp` direction of the lighting shader and the flags fed to the level, the wheel model rule of `0xac92b0` for the 47 cars with an `.rdata`, the post chain settings of the 28 rigs, the shadow cascade atlas layout, the Rust tests and the wasm32 build | 4 |
| `check_visuals_p5g.py` | the final overlay of the post chain (cube lookup, gradient and vignette) and its GPU test, the 66 colour cubes as 1024x32 A8R8G8B8 strips, the PostProcessDatabase state merge, the rig choice, the car paint constant `c63.z`, the paraboloid environment map layout, the Rust tests and the wasm32 build | 9 |
| `check_race_state.py` | the race state and rewind of the sandbox (docs/41): rewind rule constants and substep order, the 18 tracks (nodes, lap line, grid behind the line), countdown, lap start, respawn on the last checkpoint, bit-exact replay of the recorded car state, the race replay with button presses byte-identical at every display rate, the drop-yaw explanation, wasm32, no `unsafe` | 4 |
| `check_flying_start.py` | the rolling start and the keyboard steering path (docs/41 section 10, docs/38): the exe bytes of the keyboard getter `0x40f0f0` (1.0 or 0) and of the local input stream `0xabae10` (right minus left, response word `0xd5c1ac` = 1, signed square, clamp), the Musclecar_01 steering rate and sensitivity ramp, the 300-tick sequence with a launch in its last 150 ticks, a driver's held inputs ignored until the go, the roll and stop on the real grid, the default options keeping the countdown, the `--flying-start` flag, wasm32 | 4 |
| `check_a1_visuals.py` | the original's car and the port's body (docs/40 section 22): the `DICT` of `resident.ark` read with lookup2 (`TEXT_truck_03` RYBACK TORNADO, `TEXT_musclecar_01` RYBACK BRAWLER, `TEXT_musclecar_12`), the engine-fed sampler units of `truck_03_high` and the by-name binding (the underbody with and without the livery within 15 levels), the airport span (route level over a 79 m link, 93.7 m of `RCA00_AT_road*` slabs, the collision world falling under it, pinned by `airport_route.rs`), the same-camera pair against the statistics of the original's idle frame (saturation, histogram distance, bright pixels), wasm32, `forbid(unsafe_code)`, docs | 4 |
| `check_b3_launch_shadow.py` | the Tornado's launch and the shadow acne (docs/38 B3, docs/40 section 23): the `Truck_03` engine data (curve, scale 0.1, range 185, rear drive, traction control, mass 2200), the catch-up gate bytes of the exe (`0xd0de78`, `0x44c4e0`, `0x791be0`) and its only consumers, the port's 4.7 / 12.4 / 21.2 mph at 1, 2, 3 s, the 6-texel receiver bias, ss-scene tests, wasm32, `forbid(unsafe_code)`, docs | 4 |
| `check_a22_standing_start.py` | the standing-start gap of the Tornado (docs/38 A22): the exe bytes of the human engine factor (`0x4bee50`, `veh+0x548`) and of the `cLessonsOutput` writes (`0x424c80`, `0x424e30`), no `hkHBXs` file and no `HandlingModifierBox` class in 76 level packfiles of the 11 levels, the 0.25 s fall of the from-rest runs, the settled Tornado's 1.56 / 6.5 / 15.3 m at 1 / 2 / 3 s, the gantry width law fitted on six port frames, the original's lag behind the settled port under three field-of-view readings, docs and measurements | 4 |
| `check_f23_ai_speed_factor.py` | the engine speed factor of the AI cars (docs/44 section 6b): the exe bytes of the skill clamp, the human gate, the curve call and the store at `veh+0x548` in `0x4bee50` and of the evaluator `0x579220`, 400 + 600 golden rows regenerated from the interpreter, coverage of human / `+0x169e` / component / out-of-range rows, the Rust port replayed bit for bit, the single AI-only write site, wasm32 builds of `ss-ai` and `ss-sandbox`, docs | 8 |
| `check_s28_ai_target_speed.py` | the destination speed of the exe's AI cars (docs/44 section 6c): `0x5204c0` (entry 4 x ideal-speed curve) stored at `record+0x14` by `0x522510` and read by the pedals `0x524710` alone, the block's speed-multiplier curve passed to `0x579220` at two sites only, the action arbitration `0xabdd50` and the priorities of FollowClose / HoldFormation / Drift, 120 + 120 golden rows regenerated from the interpreter, the Rust port replayed bit for bit, the off-by-default `exe_target_speed` option, a nem_downtown race with and without the second scaling, wasm32 builds, docs | 8 |
| `check_hud.py` | the in-race HUD (docs/43): the new resident names (hud.textures, gfxfontlib.gfx) and movies by hash, the DICT key hash (444 of 488 keys), the Rust figures of `ss-hud` (fonts resolved, texts, glow nodes, skipped bitmaps, position core box), wasm32, no `unsafe` | 1 |
| `check_frontend.py` | the front-end menus and settings (docs/47): the 22 screen ids against the constructors, the main-menu targets, the key codes of `0x4dca10`, the `DICT` offset rule on the five language tables, the SXET stem rule (425 of 525 external images, 388 with pixels), the Rust tests of `ss-frontend`, `ss-settings`, `ss-pad`, `ss-sandbox` menu, wasm32, no `unsafe`, the settings file never inside the original save folder | 1 |
| `check_texture_banks.py` | the full-size images of the resident doubled `.textures` banks (docs/47 section 5): the `.streamtex` format strings and their callers in the exe, 87 doubled containers = 87 `u32 size \| DDS` entries, 47 of 47 named containers matched by path with format, size and mips, HUD / InGame1-3 / vehicleselect banks, the Rust tests of the bank loader, wasm32 | 1 |
| `check_bink.py` | the 94 Bink 1 videos (docs/28 section 2.7, docs/47 section 5.4): container figures, the 16 `_Bink` imports and path strings of the exe, the Rust decoder equal to FFmpeg's YUV 4:2:0 on all 94 files (62 whole, 32 first 60 frames), Rust tests, wasm32, no `unsafe` | 1 |
| `check_frontend_3d.py` | the 3D layers of the front-end and what feeds their surfaces (docs/47 sections 2.6, 5.2, 5.4): `frontendmapv2.xml` (22 layers, 4,002 models of 63 files, 14 dynamic menus, 65 texture swaps of which 17 Bink), the model element reader of the exe (`0x458990`) and the folders it names, the (index, path) video tables of the screen classes in `.data` (main menu 10 cards beside their name table, quick-play modes and tracks, event tracks, episodes), the 100 unresolved images by name class, the camera field of view through `cameras.xml`, and the Bink audio decoder equal to FFmpeg's `binkaudio_dct` on a stereo and a mono track | 10 |
| `check_frontend_live.py` | the live 3D front-end (docs/47 section 2.6): the exe's light-rig path (`0x4630f0` passes `timeofday_01` and the models folder to `0x88bf20`, which reaches `%sLightRigs/%s/%s.params`; the six rig files in resident.ark and the rig's sun and empty sky), the animation of the runtime model (`0x45c610` copies animAxis, animSpeed, oscillator, arcAngle; `0x45bdd0` constants and rotation builders; 3,922 animated map models), the `ss_water` pass key of the glass shards, the 21 podium-car textures in `generic.textures`, the Rust tests and the wasm32 build | 10 |
| `check_career.py` | the career and profile (docs/49): the scrambled save file (known plaintext, 232 balanced markers, 145 named nodes, 1,072 typed fields, the five bytes a menu walk rewrites), the exe's CRC table, section versions, serialiser names, platform hooks and eight-profile loop, the season data (72 events, car and credit tables, 48 achievements), the `ss-career` tests and wasm build | 10 |
| `check_career_result.py` | the result hook of the career (docs/49 section 5b): the championship table cell setter and getter, the points array 8 to 1, the event credit and reset code in the exe, `Career::finish_event`, the native and web call sites, the guarded `localStorage` profile, the ss-career tests and the native and wasm32 builds | 10 |
| `check_h24_career_store.py` | the local leaderboard cache of the ordinary game modes (docs/49 section 5c): the 31 hash `0x530450`, the 100-record table `0x795970`, the update `0x795b60` (zero score, strict unsigned 64-bit greater, first free slot) and its single caller `0x802870` with the `0x5f5e100` time score, the readers (display screens only), the 40 boards of `leaderboard_def.xml` by mode and value type, the all-zero `TrackRecords` of the backup, the interpreter reproducing 47 hash and 164 update rows of `specs/data/career-records-golden.tsv`, the Rust tests (rows, round trip on a copy of the save), the wasm32 build | 10 |
| `check_ai_race.py` | the AI opponents of the sandbox (docs/44): the follower of the exe (vtable slots, 40-byte path entries, aim point and speed code), the control chain bit for bit against the interpreter (180 rows), 4,084 link boxes, 18 pilot lines and grids of 8 slots, eight AI cars alone on graveyard for the five difficulty files (finishers, lap times, grid order), default off, wasm32 | 11 |
| `check_ai_lane.py` | the `.lip` lane geometry (layout from 0x24: nodes, links, sections and their extras, node frame forward against the successor direction, edge lengths of 4,084 links, section chains of 344 sections), the navigator and follower replays against the interpreter (rotation, world, plane, length, node, offset, advance, follow) and the constants of the static params object `0xd726a0` | 8 |
| `check_ai_planner.py` | the AI route planner and car locator (docs/44): vtables of the two planner classes, constants, route reset `0x49d350`, golden files regenerated from the interpreter (1,200 locator rows, 7,515 planner rows) and the Rust replay bit for bit | 8 |
| `check_ai_obstacle.py` | the obstacle code of the AI follower (docs/44 section 3b): call structure of `0x520f20`, `0x520a30`, `0x521c50` in the exe, the neighbour filter `0x4bd680` (100 m) and the chassis box fields, the grid constants (10 x 15 cells, 10 m rows, 1/15 columns), the swept box `0x578450`, the static constants `0xd72810..0xd72824`, the interpreter regenerating 1,200 golden rows and the Rust replay bit for bit (400 sweeps, 120 grids, 80 candidate lists, 120 player selections, 160 link-under-point rows, 80 follower scenarios of 4 updates), the 21 race-setup overlays that keep the lane at the start, wasm32 | 8 |
| `check_r5_render.py` | the sun vector of `0x88ac50` (turns of 2 pi, signs), the five light-scattering handles fed by `0x8944a0` and their registers c27..c30, the vehicle compositor (47 `_bodypaint.textures`, 69 named stickers, the A8R8G8B8 targets, alpha blend, number-plate constants, slot data), the reflection render (defaults, passes, shader constants, blend, basis, the model files of the level archive), the PostProcessDatabase state machine (slot order, fade fields, weights, Start Grid timing), the Rust tests and the wasm32 build | 4 |
| `check_ark_decode.py` | every entry of every archive decodes (LZSS, 4-byte prefix as size) | 2 |
| `check_ark_hash.py` | the path hash is `h*31 + c`; the 19 paths of `frontendpowerplays.ark` find their entries | 2 |
| `check_ark_header.py` | identical header skeleton and consistent table across the 42 archives (37,113 entries) | 2 |
| `check_audio.py` | FMOD imports (92 of 1,114), the `EventSystem` through its vtable, the audio thread and command queue (52 handlers), banks vs code, mixer data, the recorded command stream | 9 |
| `check_camera_dataset.py` | the camera dataset equals the `Cameras/Data` sections; 108 director scenarios, 1,310 plans; 28 CrashMode scenarios, 112 shots | — |
| `check_camera_classes.py` | 48 of 49 parameter signatures equal the parameter set of one `*Data` class; the 4:3 field of view is stored, blended and never read (dead ratio test at three sites) | 4 |
| `check_chapter2.py` | numbers of the data-and-archives chapter re-measured: inventory, LZSS, path hash, recovered names, contents | 2 |
| `check_chapter6.py` | numbers of the driving chapter: vehicle kit linked but never built, collision-type table replay, loader and registrars, Chassis block | 6 |
| `check_chapters_0_15_16_17.py` | console traces (strings, references, data), the foreword numbers, the Rust workspace, the mistakes families, the annex tables and the cross references of chapters 0, 15, 16 and 17 | 0, 15, 16, 17 |
| `check_collision_matrix.py` | replaying `0x7d9b20` yields the documented 32 × 32 collision matrix (symmetric, 30 pairs, 17 types) | 5, 6 |
| `check_cxf_links.py` | 1,271 `.cxf` files, all Shader Model 3, each named after an `RDHS` block of its archive | 4, 15 |
| `check_doc_figures.py` | the figures corrected in the working notes `docs/01` to `docs/22` agree with the checks and data that supersede them | — |
| `check_dating.py` | the datable facts of the executable: link date 2010-05-05, MSVC 8.0, build unit of 30 April 2010, zlib 1.2.3, Havok 5.0 to 5.5 formats, static C runtime | 0, digs |
| `check_formats_links.py` | links between files: `IRDS` to `RDHS`, textures to `SXET`, `r0108` material keys to `IRDS` | — |
| `check_formats_open.py` | `r0108` variant B, float16 outliers, `SRDS`/`CXF` names, streamed textures, CRC-32 pass keys | — |
| `check_git_safety.py` | the repository is local: no remote, no tracked file over 5 MB, nothing tracked from `out/` or the Ghidra project | 0 |
| `check_havok_usage.py` | where Havok sits in `.text`, the entry surface from the game, three nested reachability bounds, which Havok parts the game uses | 5 |
| `check_input.py` | how the original reads pads (DirectInput 8 setup, half-axis normalisation, thresholds, default binding tables) and that the Rust input module equals the executable rows | 16 |
| `check_interface.py` | the 136 `.gfx` movies, the 324 typed commands, Scaleform linked vs reached, the custom renderer, the front end and the HUD parameters | 10 |
| `check_irds_format.py` | 3,899 `IRDS` files parse byte for byte, with their invariants | — |
| `check_main_loop.py` | startup chain, the frame loop at 1/30 s with two ticks, the fixed 1/60 s step, the substep order of `0x4b2670` | 3 |
| `check_frame_order.py` | `Present` wrapper and its 11 call sites, vsync parameters, the 137 post-loop calls of `0x4b2670`, HDR target formats | 3, 4 |
| `check_memory.py` | allocators (Slag heap, per-thread, 64 MiB), the thread census, `JobStream`, `BackgroundLoader`, overlapped reads, sector streaming budgets, unread tweaks | 12 |
| `check_middleware_usage.py` | linked versus reached for every library by one reachability method with three nested bounds | 14 |
| `check_names.py` | the recovered archive paths all hash into the archive tables; counts of the recovery run | 2 |
| `check_names_p11.py` | the P11 name rules (vehicle-database ids, light rigs, sibling families, directory headers): hit rates, chance-hit bounds, the negative results (palettes, kernel open order) | 2 |
| `check_names_p18.py` | the P18 name rules: nine camera files of the vehicle database and four shader-combo paths of the exe's strings, 13 rows grade A, chance-hit bounds, idempotent merge | 2 |
| `check_names_r1.py` | the R1 name rules: sector parts of the static and stream archives, wheels, powerplay model packages (`.mcl`, `.tex.crcs`), PhysicsInstances, 13,156 rows grade A, joint chance-hit bounds, idempotent merge | 10 |
| `check_names_w3.py` | the W3 name rules: digit and sibling variants of resolved paths, the decoy-controlled vocabulary sweep (`physicsdebris`, `<level>_po.textures`, `sectors/<level>.*`, `skydome`, front-end models), 199 rows (59 A, 140 B), the 211 R7 rows merged, 24,145 of 26,665 resolved (22,692 before the J24 rules), signatures of the 4,172 hashes anonymous after R7 | 12 |
| `check_names_j24.py` | the J24 name rules: car-body tail families, sibling extensions (`.low.textures`, `.streamtex`, `.deform`, `.parts`, `.phys`, `.mcl`), level camera and parameter files, text-file tokens with a decoy run, seclusion files; 1,453 rows (1,424 A, 29 B), exe attestation of the suffixes, 24,145 of 26,665 resolved, classification of the 2,520 anonymous | 22 |
| `check_network.py` | Quazal and the `Net`/`ATVNet` layers: RTTI census, imports, servers, the manager singleton, state tables, the flag gating Rendez-Vous, the Xbox-style session strings, the data side | 11 |
| `check_no_unsafe.py` | `#![forbid(unsafe_code)]` at every crate root, no `unsafe` keyword, and a negative test proving the rule bites | 16 |
| `check_params_exe_names.py` | only 6 of the 25 `Mods/Collisions` setting names exist as strings in the executable | 6 |
| `check_params_format.py` | the grammar of the 1,302 `.params` files (492,992 rows, no deviation) | 13 |
| `check_params_parser.py` | the `.params` parser `0xabc460` and its lexer, the no-op `!directory` slot, run-time registered names, the null export sink | 13 |
| `check_physics_rest.py` | the physics layer around Havok: bring-up, world configuration, collision filter, callbacks, triggers, break-off, activation, time of impact, pools, substep order | 5 |
| `check_r0108_format.py` | `r0108` variant A (11,385 files): `.stream` naming rule, nodes, geometry inside the boxes; 64-bit values read as two words, high word first | — |
| `check_powerplays.py` | powerplays (docs/46): the entry-class vtable slots and the tick constant in the exe, the downtown A figures recomputed from the XML, the header relations of the 1,334 spline animations, the `ss-powerplay` figures (decoded clips, three powerplays evaluated, determinism over display rates) | 7 |
| `check_powerplay_decision.py` | how a powerplay is triggered (docs/46 section 5): the call order of `0x544980`, the eight 0x10268-byte player blocks, the phantom overlap masks (`0x79d0f0`, `0x79d150`), the 20 candidate slots with their 0.5 s grace, the candidate conditions of `0x545c00` (the 0.75 m is a moving-asset offset, not a car), `cTriggeredPowerPlay` slots and tweak defaults, the call set of the eligibility `0x435280`, the cost and switch loads (35 / 70 / 100 in the image, 33 / 66 / 100 in the race setups), the request record `0x79c290` and the start path `0x543fd0` -> `0x543300` -> `0x543240`, the victim box and the four estimator tweaks, the shipped `gameplayparameters.params`, the hit box volumes of `0x544430`, downtown A data (PowerLevel 1 and 3, no automatic trigger, danger zones), the race setups' `Auto Triggered` / `Self Firing` keys, the Rust decision tests tick by tick, the wasm32 build | 7 |
| `check_powerplay_info.py` | the placed pre and post models of `<level>_powerplayInfo.dat` (docs/46 section 5.9): the 12 records of the collapsing building at the definition's `worldmtx`, 258 of 340 records resolving as `<stem>.model` (35) or `<stem><rig>.model` (223), the six rig digits of the three pre sections of subtrack A, the Pre / Post entries of the timelines resolving by the same rule, the five unresolved `C<n>_I` models, the sandbox's swap, the build | 7 |
| `check_powerplay_estimate.py` | the powerplay target estimator `0x448fe0` (docs/46 section 5.10): its call set, the zone stride and count, the constants, the tweaks 0.3 / 0.1 that no code reads and 70 / 120 passed twice as the curve cap limits of `0x49be40`, the four call sites, the interpreter reproducing 2,030 golden rows, the Rust port equal to them bit for bit (60 normalisations, 120 closest points, 300 sphere and 700 box sweeps, 400 route advances, 450 estimates), the decision offering a trigger for a car on the route on downtown A, the wasm32 build, and the call sets, tweaks and constants of the starters read in section 5.11 (self firing `0x432cd0`..`0x433950`, check `0x432a40`, AI `0x4360f0`) | 7 |
| `check_rdhs_format.py` | 1,274 `RDHS` files parse byte for byte; 36,987 blocks | — |
| `check_render_chain.py` | projection construction, `.fxc` containers, the 16 tone-mapper shaders, luminance, rendering RTTI | 4 |
| `check_renderer_core.py` | render-target table with sizes and the 16x16 R32F luminance chain, the bright-pass, Gaussian and down-sample shaders, the `ss-render` core against them (targets, WGSL constants, pass list, tests, wasm) | 4 |
| `check_review_links.py` | the links of the review resolve, every check is listed here, the chapter map is complete, the cross-chapter corrections of the editorial pass hold | all |
| `check_rewind_structure.py` | 11 rewind subsystems built by a single function, 4 virtual slots each | 7 |
| `check_takedown_cameras.py` | takedown cameras, the rewind marker and its 16-slot queue, the rewind amount, control hand-back timers | 7 |
| `check_touch.py` | the virtual controller: every on-screen control reaches a bound row of the Xbox 360 table, no I/O and no dead zone in the touch logic, web glue in `ss-web` only, section 8.7 and decision C8 present | 16 |
| `check_web_lap.py` | the first lap in the browser (docs/45): `ss-web` reads the four archives lazily (`FileReaderSync` over `Blob.slice`, bounded blocks, one streamed pass over `resident.ark`), the BC1/BC2/BC3 CPU decoders (unit tests, and a native frame without BC compression against the BC frame), the committed Windows Chrome measurements (native figures, 0 build errors, no console error), harness and rows | 16 |
| `check_web_polish.py` | the browser polish (docs/45 section 10, docs/47): `LocalStorage` and the worker's `PostStorage` for the settings, the touch options (scale, left-handed layout tests, opacity, haptics, mode), the worker menu phase and level choice, the page's window and devicePixelRatio fit with the `size=` override, the recorded Windows Chrome sizes, wasm32 build, rows | 15 |
| `check_web_e3.py` | the browser build at parity with the native one, run in headless Chrome (docs/45 section 11, docs/42 section 5.5b, docs/49 section 5b): the worker's `events` / `engine` / `play` messages and the page's grain engine, state engine and event bank, the page options (`flying`, `ai`, `drive`, `laps`, `intro`, `car`), the 3D backdrop loaded off the frame, wasm32 and native builds, and the recorded runs (season race to the finish with the profile kept after a reload, blocked storage, events started, no deadline miss, engine note against the native table, three front-end layers, frame statistics) | 15 |
| `check_audio_integration.py` | sound in the slice and the browser (docs/42 section 5): the director and its stand-in policy, the feed (pack round trip, countdown 3-2-1-GO, RPM from the car's gear tables, slip, impacts), banks by name, music sections of a track and finish stingers, powerplay audio entries against the FEV projects (2,251 entries, 439 names, 55 resolved), wasm32 and Windows builds, the committed cpal and WebAudio counters | 9 |
| `check_audio_events.py` | the 63 FMOD projects of `resident.ark` read to the last byte by an independent reader (915 events, 1,252 bank waves, 11 reverb presets, the five variant projects, the labelled sync point of Swooshes.fsb), the Rust reader against it, the collision / scrape / swoosh / surface / menu events and their parameters, the car's audio controller in the executable (calls, contact-class table, strength path, 13 tweak defaults, thresholds, intervals) pinned on the file, the Tonic trigger chain (ten sequences, polled slots, kinds of the 60 banks, speaker gains, the filter units), and offline renders analysed numerically against a recomputed mix (nothing played) | 9 |
| `check_tonic.py` | where the engine sound comes from (docs/42 section 6): 60 `.tonic`/`.tonic2` grain banks and 118 FMOD files (63 FEV1, 55 FSB4, 1,157 Layer II samples) found in `resident.ark` by path hash (211 names), the grain format walked to the last byte of all 60 files, an independent IMA decoder equal to the Rust one sample for sample, block headers equal to the running decoder state (58,934 blocks), the 30 per-car recordings, the grain player's rising and falling pitch over a 12 s run, wasm32 build | 9 |
| `check_grain.py` | the grain scheduler of the Tonic engine (docs/42 sections 6.4 and 6.7 to 6.10, task W1): the generator, the 1/61 window and the other constants of `0x8a1740` / `0x8a2d70` read in the executable, 1,056 steps of both functions run on the executable's bytes and equal bit for bit to the Rust transcription (the committed vectors are regenerated and equal), the car's bank chosen by the `AudioFile` of the vehicle database in both layouts, wasm32 and Windows builds, and the numeric analysis of an offline render of `supercar_04.tonic` (block length on the reciprocal law, fundamental four times the block rate and equal to the recording's, no click over a 12 s run) | 9 |
| `check_c2_engine.py` | the Tonic state engine, the filters after the grains and the world's sounds of the car (task C2, docs/42 sections 8.3 to 8.10): the six state vtables (21 slots, 20 handlers in `0x85d610..0x85f610`), the cEngine vtable slot of `0x8576e0`, the literals of the message builder and the tyre function; the golden files of the DSP chain (352 rows), the state engine (2,560 rows: parser, 23 callbacks, 800 machine frames, 400 whole frames) and the tyre function `0x8ceba0` (600 cases) regenerated from the executable and equal to the committed ones, the bit-for-bit Rust replays and the wasm32 build; offline renders of a scripted drive of two cars analysed with numpy (level, rpm against speed with the gear sawtooth, spectral centroid against rpm, no click at the block joins, gear one-shots on the frames of the state transitions, one voice per fired trigger) and of the swooshes (407 boxes, velocity law), the 37 menu events, the car-car contact, the tyre loops and the rolling opponent | 9 |
| `check_g23_ai_audio.py` | the engines of the AI cars and the 3D law of the voice (task G23, docs/42 section 9): the table of 22 recordings at `0xd3e428`, the preload `0x7f30c0` (generator, probing, comparison with the human cars), the controller `0x840160` (the AI branch calls only the roll / crash controller; the contact, landing, scrape and tyre sounds are the listener's car's), the AI branch of the engine object (volume, position, velocity only; no named parameter), the message fields behind the volume, the voice property table, the response curves `0xae2630` and the focus tweaks; the vectors of the picks (342 rows: `0x7f30c0` itself), of the volume update (40 streams of 180 frames: `0x840160` itself) and of the 3D voice (`0xae2630` and `0x8ba3b0`, 520 rows) regenerated from the executable and equal to the committed ones, the Rust replays (picks, volumes bit for bit, voice volume to 1.2e-7), wasm32 and Windows builds; 21 of the 22 recordings found in `resident.ark` (`Truck_07` is not); offline renders analysed with numpy (distance law, speed law, wrecked car, focus factor, seven cars, pass-by) | 9 |
| `check_i24_bink_audio.py` | the Bink audio of the 94 videos and the movie sound of the port (task I24, docs/42 section 10): 146 tracks (62 files without audio, 7 with 2, 21 with 5, 1 with 6, 3 with 7), 138 at 44,100 Hz and 8 at 48,000 Hz, no non-finite sample, duration within 1.5 frames of the video; the FFT decoder equal to FFmpeg; `MovieSound` offline renders (length, audio clock ends on the last frame); the viewer track list and WAV endpoint; cargo tests, wasm32, `forbid(unsafe_code)`, install unchanged | — |
| `check_l25_native_audio.py` | the native audio run on the real device (task L25, docs/42 section 11): six window scenarios read from `analysis/l25-native-audio.tsv` (no deadline miss, late callback or stream error; frames equal the clock; mix under 1 ms on average and 10 ms at worst; latency 20 to 40 ms; the menu under full scale with 9 sounds; races clip under 1 %; the engine line within 10 % of the section 6.9 prediction); the fixes in the sources (silent grain source before the first drive, pilot throttle fed to the director, clip counter, no allocation in the callback) and their cargo tests; Windows audio build, wasm32, `forbid(unsafe_code)`, docs | — |
| `check_u29_audio_limiter.py` | the opt-in output limiter (task U29, docs/42 section 12): off by default (`Mixer::limiter` None, built only by `enable_limiter`; flag, `SS_AUDIO_LIMITER`, `[audio] limiter` and the web parameter wired); its unit tests (bit-for-bit identity under the ceiling, no sample over 0.9, continuous gain, attack and release, block independence, DC removal); wasm32 and Windows builds; the six L25 scenarios with and without it (`analysis/u29-audio-limiter.tsv`: no full-scale sample, DC under 0.001, reduction under 7 dB max) and the THD of sines (`analysis/u29-limiter-thd.tsv`) | — |
| `check_reference_tooling.py` | the `tools/ref/` capture tooling exists and never writes to the install folder or attaches to the process; the measurements of `tools/ref/measurements.tsv` (launch time, 30 Hz presentation, save and config files, ETW refusal) match docs/38 | — |
| `check_tools.py` | the `TweakVar` system, the `.params` loader, the debug menus, live updates | 13 |
| `check_vehicle_configs.py` | two vehicle-setting trees: the game's config linked by name (71 files) and the Havok vehicle kit data | 6 |
| `check_vehicle_update.py` | the per-vehicle update `0x8c1450`: substep order, call sequence, vehicle object and binder, the truck correction of `0x7d4740`, Havok motion slots, curve evaluator, constants and the transcribed pieces, the Nemesis truck settings and update, the collision, tyre, drive and engine functions replayed against the interpreter (`tools/vehicle/emu.py`, `specs/data/vehicle-golden-*.tsv`), the absence of a gearbox, the `ss-vehicle` crate | 6 |
| `check_vehicle_callback.py` | the chassis callback vtable `0xc362e8` and its slots, the 32 x 32 type table and jump table of `0x8c7570`, the constants, the Chassis-constructor defaults (0.7, 0 words), the golden vectors of the callback, the response and the filter regenerated by the interpreter and the Rust replay | 13 |
| `check_vehicle_crash_state.py` | the mode state machine of the vehicle: dispatcher `0x8cd730` and its state -> handler table, the classifier `0x8c8e50` with its generator object `0xd48974` (static seed, a single reference), the corner test `0x8c85c0`, step 5 `0x8c0e30` and its tweaks, the dead byte `0xd97a38`, the three multi-phase handlers `0x8cb190`, `0x8cbf60`, `0x8cca40` (sizes, jump table, record strides, constants), the absence of any store of state `0x1d` outside the reset and the constructor, the golden vectors of eleven functions regenerated by the interpreter, `cargo test -p ss-vehicle crash` and the wasm32 build | 13 |
| `check_r3_fidelity.py` | the x87 transcendentals and the integration step (task R3): the trig sites keep the value on the stack (`0x667af0`, the `fcos` + `fcompi` compares), the CRT `acos` SSE2 and x87 paths and the CPUID word `[0xd9b7ec]`, the nudge's `fldl2e` .. `fscale` exp, `0x655040` (size, calls, constants, quantised table) in the `hkpSimulation` island step, the proximity pass `0x8c3b30`, the debris accumulator `0x8d2600`, the spark gate of `0x8c67f0` with `0x8da980`, the box callbacks, golden vectors of the new functions and 24,155 hardware vectors, `cargo test` of ss-vehicle and ss-physics and the wasm32 build, the CRT `asin` of the heading angle | 6 |
| `check_x2_havok_step.py` | where the Havok 5.5 step, contact constraints and solver live (task X2): the world constructor's simulation-type switch and the multithreaded vtable `0xbf1e5c`, the 16-entry job table `0x6382b8`, the island solve `0x6544f0` (accumulators, contact points, Jacobians, solver `0x6bf460`, write-back, integration, in order), the solver-info stores (`world +0x2b4` / `+0x2b8` / `+0x2c0`, gravity vectors), the callers of the three integrators `0x655040` / `0x655670` / `0x656de0`, the mass-changer atom 0x18 and its processor, golden vectors of `0x655670`, `cargo test` of `single_step` and the wasm32 build | 5 |
| `check_y2_island.py` | the island pieces of the Havok step transcribed from the executable (task Y2): the jump tables, helper calls, sanity constants and packer of the accumulator builder `0x6568f0` and the island integration `0x656de0`, the reset vector `0xd7a6d0` filled by the static initialiser `0xb77b20` (a table entry at `0xb9d1dc`, run on the interpreter to (1, 0, 0, 0)), the golden vectors of both routines regenerated by the interpreter with every instruction of the two routines executed, `cargo test` of the bit-for-bit Rust replay and of the optional exe-order path on a car on the ground, the wasm32 build and the source rules | 16 |
| `check_b1_jacobian.py` | the contact Jacobian builder `0x6dbee0`, the post-processing `0x65e760` / `0x65e520` and the licence-key gate `0x6e29b0` transcribed from the executable (task B1): call site and sizes, the double and float constants and the absence of writers of the writable ones, three golden files regenerated with instruction coverage, the key arithmetic of the shipped word, the 28-type atom table of the joint builder `0x6d41b0`, the world constructor's silence about the solver-info class records (superseded: written through an indexed `lea`, docs/25 section 18.1), the replays and exe-solver scenarios of `ss-physics`, the option off by default, wasm32 | 16 |
| `check_b22_solver.py` | the solver-info block, the step context, the new-contact routine, the export pass and the joint rows of the Havok island solve transcribed from the executable (task B22): the world constructor's class-record loop and its constants, the context constructor and the step prologue, the constants and callers of `0x65bbd0`, the export jump table and the size and result-count tables against the Rust ports, the solver's dispatch of the types 5..14, 23, 24 and the three call-outs, six golden files regenerated with instruction coverage, the replays and exe-solver scenarios of `ss-physics`, the option off by default, wasm32, the docs and the annex row | 40 |
| `check_b2_powerplay_rest.py` | the systems of a powerplay before it starts (docs/46 section 6.1, task B2): the factory, update and request bytes of the pose instance (`0x57d350`, `0x589270`, `0x7a7560`, `0x7a7610`), the skin `pose x inverse(reference) x (p + offset)` that keeps the stored size of 107 of 123 systems at the first pose (13 in model space), the 8 MOPP storage meshes of the airport powerplay file, `roadanim2` covering the airport span (the four slabs end before it) with 0 of 15 samples of the link without a deck against 8, the car drive, the thin-hull ray test, the opt-in rule, wasm32, the docs and the annex row | 7 |
| `check_e2_powerplay_ai.py` | how the AI drivers and the self-firing starter trigger powerplays (docs/46 sections 5.11 to 5.13, docs/44 section 5c): the writer of `0xd6c260` and the route distance `0x447a10`, the check `0x432a40` and the starter `0x433950` (game mode 6, human bytes), `SelfFiringPowerPlay/Enabled` true in the Time Trial race setup only, the AI candidate evaluation `0x4360f0` (skipped power test, weight rule), the action `0x52ce20` with its gate, chance, delay and 20 s history, the shared generator `0xd11b64` stored at `+0x10ec`, the scoring rate functions, the two golden files regenerated by the interpreter (1,300 self-firing rows, 600 weight rows) and the Rust ports bit for bit, an AI race that fires on downtown A and on the airport with the standing deck, wasm32 | 7 |
| `check_c1_paint_shadow.py` | the lavender body, the shadow offset and the packing constant (docs/40 section 24, task C1): `0xac2c40` raises the colours to 2.2 (double `0xc15670`) when the tweak `game_setup/enable_srgb` (`0xd722a4`, default 1) is set, `0x484b50` converts paint, lacquer and flake, `0xac5070` dirt, undercoat and base metal (nine `pow` sites); `surfacedamagecommon.params`; the `ps3` shadow group (slope 2.5 and bias0 > bias1 > bias2 in 41 of 43 rig files); the Tornado's deck navy against pale violet with the raw palette, the body's Laplacian within 1.3 and 1.5 of the shadow-off frame; unit tests and wasm32 | 4 |
| `check_crash_state_registry.py` | the registrar `0x8d9b50` of the crash-state object run on the executable (2,289 settings) against `Vehicles/CrashState/Generic.params` in both directions, the constructor image `0x8d5500`, the generated `crash_registry.rs` | 8 |
| `check_vehicle_suspension.py` | the suspension unit `0x8bd9e0` and its callees, the two ray jobs (suspension rays `radius + spring length` long, 50 m clearance rays), the material type -> surface slot table `0xc1ad68` and the slot names `0xd3c258`, the `<car>.rdata` wheel centres (39 of the 68 car names) and the constructor defaults of the others, the kinematic snapshot `0x8be590` with the ground frame `0x8be1d0`, the clearance half of `0x8bfd60`, the hooks `0x8bf2f0`, `0x8d1380`, `0x8d1010`, `0x8d0290`, the draft feed `0x8d1510` and the box push `0x8d1700`, the golden vectors of these functions regenerated by the interpreter, `cargo test -p ss-vehicle --lib` and the wasm32 build | 6 |
| `check_workspace_crates.py` | every member of the `ss/` workspace exists and has a role row in `docs/18` section 2 (the member list is read, no count is pinned) | 16 |
| `check_vehicle_tree_b.py` | the second vehicle-settings tree has no reader, the 32 collision layers have names, the role of the chassis ray-reject listener | 6 |
| `check_vehicle_registrars.py` | the 17 sibling registrars of `0x8df100` and the settings table they define (227 lines) | 6 |
| `check_vehicle_registry.py` | the Chassis registrar `0x8df100`: 2,053 occurrences in the registered group, data ranges equal code ranges, nine mass slots | 6 |
| `check_viewer.py` | the local data viewer `tools/viewer/` (docs/50): loopback-only bind, foreign Host and path traversal refused, no network reference, writes only under `out/viewer/`; the index equals `ssark list` and an independent LZSS decode, hex pages are slices, names and filters, SXET image offsets, FSB / Tonic WAV lengths, model, lane, Bink and save-tree responses, the size-map rows (`/api/map`) against `/api/entry`, the install unchanged | — |
| `check_preview_viewer.py` | the static exports of the data viewer (`tools/preview/export_viewer.py` into `out/preview/viewer/`, the reduced copy; `--full` into `viewer-full/`, original bytes; both private): a column file per index source, an entry file and a raw file of length `min(size, limit)` per archive entry, 300 random raw files equal to the independent decoder `ssark-cat`, texture, model, sound and video lists lying inside their files, an export of at most 2 GB, and default pages that do not load the adapter | — |
| `check_r0108_variant_b_preview.py` | the viewer draws `r0108` variant B (float16 vertices) through the reference parser: every entry whose word 1 is not 0x10 parses and yields a mesh, a mesh is trusted when its vertices fall inside its node's bounding box (`score >= 0.9`), every mesh of the powerplay archives passes and the ones that do not are all in `resident.ark` (946 of 965 models drawn, 1,687 parts not drawn; docs/17 section 5.5) | — |
| `check_r27_frontend_framing.py` | the vehicle-select camera (task R27, docs/47 section 2.6): the constructor `0x4723a0` and update `0x472040` (camera and car placeholders to `0x467aa0`), the `truck` / `unique_03` / `unique_04` class test `0x4730c9`, the offset behavior `0xa5f670` (XOffset 1.12872, YOffset 0.66397, FoV 54), the idle view-mode cameras (4 + 4, pause 15 s), and the port's car against two 2560 x 1600 captures of the original (Tornado, Cobretti) at two sizes: scale within 2 percent, shift within 8 px | — |
| `check_q27_standing_proxies.py` | the standing pieces of the powerplays on the other levels (docs/46 section 6.2, task Q27): the pose instance of every type-5 entry created at load and appended to the singleton's list in the exe (`0x57d350`, `0x7a8e50`, `0x7a8a00`), the census of the standing entries and pieces of the 12 subtracks that have powerplays, the three families of bodies that carry a gap of the open racing line (road-swap models, dam grill proxies, airport stage collisions), a car steered along the line crossing the closed gaps and falling without them, a level without carriers identical to the bare level, the AI races of four levels with and without the carriers, the default unchanged (replay digests), wasm32, the docs and the annex row | 7 |
| `check_t28_frontend_livery.py` | the scrambled front-end liveries (task T28, docs/47 section 2.6): the body of a front-end car is drawn with 32-bit indices above 65,535 indices per draw, and the port's hood and fender crops of the Tornado and the Cobretti have luma steps within 1.3 times the original's and a mean luma within 35 percent | — |
| `check_v29_frontend_look.py` | the look of the front-end vehicle screen (task V29, docs/47 section 2.6): the race number 99 is the default of `0x484740`, the screen's post state is `Frontend 10` (database integer under `FE_vehicle_select`, loop `0x454df0`) with its tone mapper and bloom, the rig's packing 0.1 and emissive scale 5, bit 1 of a draw offset marks 32-bit indices (read by `r0108.py`), and the lit render's Tornado hood luma is within 15 percent of the original's | — |
| `check_w30_career_flow.py` | the end of a race wired end to end (task W30, docs/49 section 5d): the order of `0x802870` (fill `0x802420`, rows `0x801500`, timer `0x4296a0`, board update `0x795b60`, championship hook `0x801440`), the 8-record loops of the two row builders (`0x801500` object at +0x1e8, `0x8018a0` at +0x3b0), the time format, headings and menu strings, the `raceresults.gfx` commands with their argument counts, `Career::finish_race` (board before cell), the results screen without a new `Stage`, the native and web call sites, the AI-driven integration test (profile round trip, board, results page, Continue and Restart), wasm32 | 10 |
| `check_x30_frontend_floor.py` | the front-end floor, car environment and plate (task X30, docs/47 section 2.6): the planar reflection class `0x7a09d0` with its four `PodReflection_*` constants and `planar_reflection`, the mirror `0x79ff50`, the quarter-size half-float target `0xb209d0`, the tweaks of `uitweaks.params` (blur 0.5390625, Fresnel power -0.1234375, fade 0.7085937, object distance 0.3), `View Mode Pause` 18 in the data against 15 at `0xd0eab0`, the front-end ReflectionMap loader `0x7a2dd0` with the literal `REMOVE_ME`, a `reflection` placeholder in 21 of the 22 layers, the 18-triangle `alpha` quad `FE_Asset_VehicleName` and the movie that feeds it, and the port's renders against the original captures (Tornado hood and door within 10 percent, floor median under 15 where it read 170, no cyan glow, Cobretti median above 140 and 90th percentile within 10) | — |
| `check_y31_game_modes.py` | the game modes of the season (task Y31, docs/51): the 72 events by `GameMode` (21 / 11 / 1 / 11 / 11 / 8 / 4 / 5) and by setup `Type` (Race 33, Elimination 11, Time Trial 11, Survival 8, Air Strike 4, Air Revenge 5), the `Type` enum table `0xd36a68`, the Elimination, Time Trial, Survival and helicopter setup values, the `cElimination` tweak map and the arm / fire / target / flag / delay sites of `0x4443a0` and `0x4444f0`, the `cEndGame` conditions `0x442840` and `0x442990`, the Time Trial times `0x78d110` and curve `0x579220`, the `ss-modes` unit and real-data tests, the Elimination and Time Trial races on the real sim, wasm32, the docs and this row | — |
| `check_z32_modes_flow.py` | the season event's mode from the menu to the finish (task Z32, docs/51 section 4): the Elimination sound cues `0x4bbf80` (bands 10 / 6 / 3, six events), the previous remaining time `+0x10`, the DangerState `0x444a30` and `Use EliminationTimer`, the eliminated-vehicle call `0x8bc620` and control mode 1 of `0x8c0e30`, the countdown feed `0x4c5760` (`ceil`, -1.0, `TEXT_ELIMINATION_IN`, message 2) and the overlay constructor threshold, the element table `0xd38e20` and the `GameModeHUDs` enable flags (no Elimination element enabled; Time Trial Chase positions), the Time Trial episode modifier `0x47c340` / `0x772620`, the HUD layouts and countdown overlay tests, the menu -> mode -> sim -> results flows on the real data, the Y31 tests, wasm32, the docs and this row | — |
| `check_n32_survival.py` | the Survival (Nemesis) mode (task N32, docs/51 section 6): the nemesis, trucktemplate and `nem_*` overlay parameters (countdown 45 s, award 10 s x 0.9, 1 life, sudden-death gate, Score then Distance, eight trucks and seven drones, two score tables per track and the season episodes), the component slots and the root update order, `cCountdown` `0x4454f0`, `cLives` `0x43f6a0`, the rider-state predicates, the `cEndGame` Lives condition, `cScoreTruckOvertake` `0x823760`, `cScoreDistanceRaced` `0x823460`, the truck speed block `0x4f1107`, the level blend, the pool formulas, `UpdateOvertake`'s 20 m zone, the Survival scores `0x78d290`, the results column `0x8003a0` with its enum ids, the drone speed match, the six golden files against the interpreter, the ss-modes tests, the offscreen Survival event on nem_downtown, wasm32, the docs and this row | — |
| `check_b33_modes_rest.py` | the rest of the Time Trial and the helicopter modes (task B33, docs/51 sections 5.1 and 6.13): no medal, silver, bronze, time-goal or ghost string in the exe (the one `gold` is the season tile label of a first place, `0x4dd040`, and `ss-career`'s `Tile` test), `Goals Enabled` a cell nothing reads, the three goal values in one unused overlay, `Use Hardcore Powerplays` unread, the lap clock as `cTimerElement` (`LargeTimer*`, `0x5596f0`, `mc_largeTimer`, Chase position), the Time Trial generator multiplying the Air Revenge randomness cell; `cScoreNemesisDestroyed` `0x823580`, the damage tail of `0x4e7310` (`IsDestroyable` gates the health fraction only), the Air Strike scores `0x78d530` and Air Revenge times `0x78d3b0`; five golden files (1,500 / 1,200 / 500 / 500 / 500 rows) equal to the interpreter, the `ss-modes` helicopter tests and the Timer HUD test, wasm32, no unsafe | — |
| `check_a33_survival_flow.py` | a Survival event from the season menu to the results screen (task A33, docs/51 section 6.14): the HUD countdown feed `0x4c5110` (flag `+0x95` `Is Timer Using Countdown`, `TEXT_COUNTDOWN`, ceil above 0, message 2, the award call `0x55c7d0`), the scoring feeds (`0x4c61f0` and `0x560970` belong to the Opponent Score element, message `0x30` to Score and Large Score, message `0x73` `TEXT_OVERTAKE` to the action element), the leaderboard score selector of `0x802870` (`[esi+0x2c] == 1`: `0x5f5e100 - T`, else the integer), the two strings only the debug function `0x42e0f0` uses, `nemesis.params` (Chase elements, no Lives element in any section); the points board and column, the convoy fix, the HUD feeds, the menu-to-results Survival test, the offscreen HUD frames, wasm32, the docs and this row | — |
| `check_c34_hud_loops.py` | the race and mode HUDs in the interactive loops (task C34, docs/43 section 9): `Power Bar Turned On` (`[config + 0x94]`, getter `0x7cdc10`) stops the power-level feed `0x4c6840` and the component draw `0x568080` (`0x55a300` -> `0x568060` -> `[component + 0x90]`) while `SwitchOnDials` (`0x567160`, event 3) is unconditional, the flag per `GameModeHUDs` file, the four layouts on the CPU rasteriser from a live `Sim` (arc 3,934 px in the race, 75 in Time Trial, 64 in Survival), wasm32, one `HudLayer::frame` call per loop, the docs and this row | — |
| `check_y37_hud_messages.py` | the 2D message path of the race HUD (task Y37, docs/43 section 10): `0x55a890` ids and the `0x5623e0` text table, the proximity feed `0x4c7dd0` (race state 6, 50 m / 100 m, timer 5 s then 30 s, defaults of `0x4c9af0`, value `gap / (mph x 1609 / 3600)`, message `0x88` / `0x5b`), `TEXT_X_SECONDS_TO_POSITION_Y` in English and French (the T36 message `À 5.3s DE LA 7E PLACE`), the lap feed `0x4c53c0`, the place feed `0x4c6400`, the `+N` award `0x55c7d0` / `addTimeV2`, no params file for the section, the queue and rule tests, the real-movie draw, the gap message on a live race in French (28.0 s, `7E PLACE`), the Survival award and pips frame, hud_loops unchanged, wasm32, the page language reaching the lap worker, the docs and this row | — |
| `check_d34_survival_trucks.py` | the Survival convoy drawn and the pass rule (task D34, docs/51 section 6.15): `NemesisTruck01` and its nine files in `resident.ark`, the 128-byte `rdata` wheel records, `UpdateOvertake` `0x4f0b20` (index rule `(last + 1) mod trucks` at `0x4f0d18..0x4f0d2a`, Overtaken `+0x30` / Undertaken `+0x34`, 20 m zone, 1 s pause), the signs of the coordination `0x4e4f30` (another truck ahead within 170 m slows a truck that has a human behind, a truck behind speeds up one that has none), the wreck chain of `cVehicleState` (cRespot output `+0xc`, `0x43a420` / `0x43a450`, vehicle input `0x4d2730`), the convoy tests, `Track::at`, `trucks::pose`, eight poses from the sim, the offscreen frames, wasm32, the docs and this row | — |
| `check_f34_air_modes.py` | Air Strike and Air Revenge playable offscreen (task F34, docs/51 section 6.16): the helicopter files' model `Helicopter_Bell206B_01` and its `.model` / `.textures` in `resident.ark` (hashes `6c41271d`, `9b0aae44`), `Player Attacking Chopper Enabled` (false in Air Strike, true in Air Revenge; registrar `0x5051c0`), the Air Strike wave scores (100 / 500 / 1,000, speeds 60 and 100 mph) and the five cells with no reader found (`0xd7e9f8`, `0xd7ea00`, `0xd7ea08`, `0xd36d40`, `0xd36d48`), the Air Revenge power bar (dodge 5, perfect wave 30; levels 33 / 66 / 100), the nine effects of `dontloadchopperpowerplays.params`, the shared DCB getter `0x7d7b50` of `0x79cae0`, `0x79cbd0` and `0x79cc40`, both HUD Chase sections, the census (33, 39, 0), the nine events' results, the menu walks of both modes to the results screen, the helicopter frames, wasm32, the docs and this row | — |
| `check_e34_wreck_respot.py` | what wrecks a car and puts it back (task E34, docs/51 section 6.17): the state word of the per-player block is the id of the current camera mode (`0xa9a274`, the constructor ids 0 to 0xb, the block `[world + 0x30]` as stack argument 9 of `0x4d2730`), the wreck is the crash machine out of state `0x1d` (`0x4d2a14`, `0x4c0750`), the rider machine `0x431f70`, `cRespot` `0x43c2e0` with its triggers `0x43a420`, `0x4399a0`, `0x43a450` and the forced reasons `0x439d80`, the wreck times `0x791250` (`WreckSequence` of six mode files), the crash camera `0xab2ec0` (3 s), the Nemesis respot 80 m behind the truck `(passes + 1) mod trucks` (`0x43a6a0`, writer `0x42d609`), the human speed `0x439400` (70 mph), the reset `0x8bfb80`, the `RaceSetupStatic` respot tweaks, the seven golden files (12,400 rows, `tools/modes/golden_e34.py`), the ss-modes and ss-sandbox tests, the offscreen frames of a wreck, wasm32, the docs and this row | — |
| `check_g35_race_respot.py` | where a wrecked car comes back in an ordinary race (task G35, docs/51 section 6.18): the link search `0x44b8c0` (the last link of `cRespot`, the walk `0x44b5a0` over the open flag of the section extra and the node extra bytes `+0x28`, `+0x29`, the candidate loop `0x44ac20` with its 200 and 2,100 link limits, the lateral slot `0x449a10`, the ground ray `0x449580`, the clearance `0x449e50`), `0x43a6a0` reached only behind the Nemesis flag, the heading `0x439070` and the speeds `0x439400`, the collision window `0xd486a4` (0.25 s in the image, no file overrides it, the chassis filter's kick time), the node extras of the 18 tracks, the golden file (1,909 rows of the interpreter over real lanes, `tools/ai/golden_respot.py`), `ss_ai::respot` equal to it bit for bit, the human wreck and respot in a plain race, an Elimination and a Time Trial, the AI respots (19 in four races, the stuck monitor 41 to 18), the crash machine invisible until the first impact, the options default off, the offscreen frames, wasm32, the docs and this row | — |
| `check_v35_window_run.py` | the first look at the port in a real window, native and browser (task V35, docs/45 section 13): the frame rates of the native window and of the page (14.0 fps in a race with the render at 63.6 ms, the HUD pass about 25 ms of it, Vulkan and uncapped unchanged, 20 to 22 fps in the browser), the front-end keeping one 3D layer (GPU out of memory at the vehicle screen), the plain season race with seven opponents, the update and render cost in the session log, the captures of out/v35 and the docs section | — |
| `check_w35_original_pace_steering.py` | AI pace, steering and wall contact measured on the running original (task W35, docs/38 W35): the first AI car's passes of the idle player (airport A 121.8 / 245.5 / 371.0 s after go, downtown A 136.4 / 288.8 s) against the port's idle-player AI races with the placeholder and the exe target speed (ratios 0.96 to 0.98 on the airport, 1.01 to 1.11 on downtown), the camera yaw rate of the original against the port (correlation 0.94, scale 0.90) and the rail contact (original yaw collapses, port loses over half its speed in one tick), the docs and this row | — |
| `check_p36_perf.py` | the native window's frame rate in a race (task P36, docs/45 section 14): 12.5 fps before, the old L25 binary as slow (no code regression), 23.1 with the Dx12 frame-latency waitable object off (the 0.5 s presentation stall), 29.1 with the HUD dirty rows; the instance option, the dirty-row canvas and its equivalence test, the prompt bar clearing TEXT_VERSION, the docs and this row | — |
| `check_h36_collision_feel.py` | a rail contact goes through the chassis collision callback (task H36, docs/19 section 7): scenery points get no friction and no restitution in the normal state (golden rows), the free-drive slice attaches the callback, the D4 keys keep a speed ratio above 0.7 (0.49 before), a 51.7 mph rail hit scrapes and a 57.1 mph one wrecks | — |
| `check_a38_ai_respot.py` | why AI cars lose time after a wreck and what the exe does (task A38, docs/51 section 6.19, docs/44 section 5e): the gate `0x43a450` only accumulates `+0x70` / `+0x74` (no cap on the pop-in wait), the queries `0x430e50` (distance over twice the speed of each human faster than 1 m/s), `0x431120` and the component `0x4313f0` (tweak `0xd03da8`, 2 s), `0x439800` (`fcos` of the raw angle, rider states 1 to 3 skipped), the AI branch of `0x439400` (node word, `0x8bc120`, `0xa1d460`, `0x439210`, curve `0xd6b070`), the reset `0x8bfb80` into `0x8bd0a0` that clears `veh+0x1864`, the `racesetupstatic.params` values, the interpreter rows (300 + 400 gate, 450 of each lane kind) and the crate tests, the before / after tables of `specs/data/a38/` | — |
| `check_a39_ai_bends.py` | why AI cars wreck at the edges of their lane and what the exe does around it (task A39, docs/44 section 5f, docs/51 section 6.20): the chassis filter `0x8c67f0` asks `0x8c6550` for the triangle's material (call `0x8c6c0f`, default `0x19`), the Drift priority `0x51f2c0` reads the BSS byte `0xd72640` (field `+0xe8` of the object `0xd72558`, `'Drift Enabled'`, one writer `0x786c1d`), `veh+8` / `veh+0x1758` from `0x78f760` of the player record (`0x8c4afe`, `0x8c3a24`), `Musclecar_12` turn speeds 50 / 100 / 150 mph, the follower's turn speed against the port's full-lock cornering, the tables of `specs/data/a39/` (guard, no-callback rows equal to A38, the callback split, the trace of one wall brush, 154 crash starts, lane and wall rays), `Options::ai_wrecks` off by default, the crate tests and the wasm32 build | — |
| `check_a40_brush_skid.py` | what turns a wall brush into a 40 degree skid with the chassis callback on, and why the AI cars with the callback lost their races (task A40, docs/44 section 5g, docs/19 section 7b, docs/25 section 10): the order of the callback slots in the exe (filter `[vtbl + 0x14]` then response `[vtbl + 4]` only for a kept point, `[event + 0x20]` set on a rejection, event `[vtbl + 8]` once per confirmed point, reaction `[vtbl + 0x10]` at the removal), the Drift switch `0xd72640` written only in the `cTestResults` stepper `0x786bd0` behind the setting `SSAI/Evolution/Enabled` (`0xd7e3a8`), `enableToiWeldRejection` on in the cinfo, the trace of the brush of downtown car 0 (the 25.9 m/s and 40 degrees of one tick are the continuous collision; its normal is 78 degrees off its triangle, the rule of `ccd::weld_rejected` drops it), the tables of `specs/data/a40/` (ghost impacts, skid onsets, finishers before and after, the contact counters, the rejected contacts, the callback split, the AI physics files), the rule and the switch in `ss-physics`, the event of a kept point only in `ss-driving`, the crate tests and the wasm32 builds | — |
| `check_b40_ai_vehicles.py` | which vehicle each AI car drives, the `ai_wrecks` default and the powerplant's respawns (task B40, docs/44 sections 5h and 5i, docs/46 section 6.2): `AssignAIVehicles` `0x517e90` (the `ChampRace` and `FinalChampRace` file names pick the rivals `0x5170a0`, every other race the generic drivers `0x517280`), the windows (-0.19 / 0.01, 0.15, `0.25 * dcb + 0.01`), the eight draws of the engine's generator with the seeds `0x75bcd15`, `0x29a` and `GetTickCount`, the key being the vehicle's `PlayerSkillLevel` (`+0x19c`) and the floor the episode's `Min Vehicle Skill` (`+0x9ac`), the 39 driver vehicles with their AI physics files and percarinfo rows, the stuck monitor `0x52d3e0` and the fall test `y < -200` of the respot, the tables of `specs/data/b40/` (72 runs: cloned cars against the roster, `ai_wrecks` off against on, the powerplant with and without the carriers), the crate code, the tests and the native default | — |
| `check_d41_survival_barrels.py` | the barrels and the drones of Survival (task D41, docs/51 sections 6.21 and 6.22): the `Sequential` mechanic `0x500bf0` (last pool -1, the 0.5 s switch wait, `0x503230` and `0x502bc0`), the release `0x502ed0`, the barrel clock `0x502cc0` (stay-alive cut), the launch `0x503290`, the trigger `0x4f1aa0` and the target test `0x4ee0a0`, the four pools and the Sequential, target and trigger values of `trucktemplate.params`, the explosion timelines of `downtownpowerplays.ark` (blue 8 m without crash, red 11.1375 m with crash proportion 0.5), the two barrel models of `nem_downtown.ark`, the drone rule `0x4f2a70` (gaps 50, 80, 90, -50 m, factors 1.1, 1.15, 0.85), the respot window `0x4f3a80`, `Musclecar_Drone` on `AIMuscleDrone` and its files, the four golden files of `golden_d41.py`, the model and sandbox tests, the unchanged Survival trial and flow, the offscreen frames, wasm32, the docs and this row | — |
| `check_e41_career_screens.py` | the screens around a race (task E41, docs/49 section 5e): the mode word `0x7d5290` (eleven names compared case-insensitively, words 0 to 8, the icon table `0xc1fdc8`, the titles of `0x7d5d70` and `0x7d6770`), the objective chain of `0x7d5d70` (`0x779500`, `0x775fa0`, `0x775900`, `0xa05fe0`, the loops from place 8, the nine keys), 696 interpreter rows (mode word, comparator `0x7d53f0`, player-row update `0x7d5c40`, `0x775900`), the personal best (`0x4c7570`, `0x4c3560`, `0x807730`, `0x799e50`, the dead online form `[strip + 0x800]`, `TEXT_BEST_LAP` unread), the race end (`0x8082d0`, `0x8080b0`, `0x808a10`, the flag writes of `0x773f50`, `0x801ec0`), the movies `eventobjectives.gfx` and `raceend.gfx`, the staff-credit list, the ss-career, ss-hud, ss-frontend and ss-sandbox tests (frames of both screens on the real movies, the Survival message), wasm32, the docs and this row | 10 |
| `check_g42_race_flow.py` | the screens around a race wired into the key flow (task G42, docs/49 section 5e.5): the pre-race activation `0x806820` (caption `TEXT_CONTINUE;;;;`, button mask 1, state 1), the FSCommand table `0xd3fa64` (TransInFinished 0, TransOutFinished 1, TotalCreditsActive 2) and `0x8091f0` (commands 9 and 10), the results captions of `0x801be0`, the movies' functions, the ss-sandbox tests that walk the menu keys (pre-race, race, strip, results, Continue's destination: season race, Time Trial, Survival, quick play; the HUD message), the ss-frontend tests, ss-native and wasm32 builds and the docs | 10 |
| `check_f42_emu_flags.py` | the integer flags of the interpreter `tools/vehicle/emu.py` (task F42, mistake 944, docs/review/06b section 13 method): `tools/vehicle/test_emu_flags.py` runs 8, 16 and 32-bit register forms of add, sub, adc, sbb, cmp, logic, neg, not, inc, dec, shifts, rotates, mul, imul, div, idiv, bt*, cmovcc, setcc, lahf and sahf in the interpreter and natively on the host CPU and compares registers and the defined flags; `neg` is not special-cased and E41's interpreter subclass is gone | 10 |
| `check_h43_web_flow.py` | the whole season loop in the browser (task H43, docs/45 section 16): the worker keeps the menu layer through the race, records once with `MenuLayer::finish_race`, waits the native 240 ticks, then `menu::resume` hands the renderer back to a menu loop (strip, results, Continue's destination, next race); `Renderer::recycled` gives each phase its own device (wgpu's WebGPU backend frees dropped resources only at garbage collection: the second level drew a black canvas) and `MenuLayer::rebind` follows; the recorded headless Chrome runs of `tools/web-test/h43-flow.mjs` in English and French (three races from one page, a picture in each, Continue back to the event list, RETRY EVENT, pause 0 frames and resume, the profile written, no console error), wasm32 build, docs | 15 |
| `check_i43_hud_events.py` | wrong way, the Elimination messages and the game-event powerplays (task I43, docs/43 section 10, docs/46 section 5.6, docs/51 sections 6.23 to 6.25): the detector `cTrackLogic` `0x437920` (facing `0xba7ae0` XOR reversing `0xba7adc`, 200 m behind the best, `+0xc` cleared otherwise), the warning byte `+0xd` of `cRespot` (`0xd06704`) and the forced respot (`0xd06700`, flag `+0xe`), the HUD posters `0x4c56b0` (`0x17` / `0x18`, vehicle state `0x1d`) and `0x4c81a0` (`0x5a`, `0x57`, `0x5c`, `0x56`, `0x55`), the wreck posters `0x4c43f0` (`0x21`, `0x79`, `0x78`) and `0x4c6400` (`0x40`), `cGameEventPowerPlay` `0x441b10` (the four lists, one-shot 1, 1, 0, 1, the race states 5, 6, 7), 6 s / 2 s and 2.5 s in `racesetupstatic.params`, the PGE timelines of the five levels (effect types 0, 1, 4, 5, 8 only, the lap ones empty), the scheduler, wrong-way and Elimination tests on the real tracks (warning 2.02 s, respot 6.02 s, `DANGER` and `ELIMINATED`), hud_loops / y37 / g35 unchanged, wasm32, the docs and this row | — |

---

## 4. The mistakes index by family

`docs/mistakes.md` had 135 entries when this annex was written (it has 571 by 2026-10-18; entries 136 onward are not classified), numbered in the order they were logged. Each belongs to **one** family in
[`specs/mistake_families.tsv`](../../specs/mistake_families.tsv); the partition is verified by the check, and the lists below are produced from it by
`tools/review_annex.py`. The family is a judgement about the *main* cause; many entries touch two.

| Family | Entries | The lesson that stuck |
|---|---|---|
| F1 Format or model hypothesis too narrow | 21 | a rule that holds on the examples seen is a hypothesis; rerun the check on everything and refine |
| F2 Absence taken for proof | 15 | name the scope of an absence: the right file, the right prefix, the raw scan, the pointer search |
| F3 Wrong place, wrong shape, wrong reading | 41 | bound reads by a section's raw size, disassemble before writing a check, read the element type |
| F4 Claim stronger than its check or evidence | 14 | word the label exactly as the assertion; a check that cannot fail proves nothing |
| F5 Numbers carried without recounting | 9 | a count is recomputed by the check that quotes it |
| F6 Tooling, environment and process | 35 | read the clock, bound the output, use a unique scratch folder |

<!-- mistakes-index:begin -->
### F1 — Format or model hypothesis too narrow (21)

- 2. LZ brute force no. 1 without result
- 4. LZSS ring filled with `0x20`
- 5. Classic hashes without result
- 6. Hypothesis "name table = entry at the minimum offset"
- 7. False lead `!directory:`
- 20. Uncompressed size in the table unreliable in `.stream.ark`
- 29. `hkClassMember`: 24 bytes, not 20
- 42. `.params` grammar assumed too narrow, four times
- 43. Hypothesis "4 spaces of tabulation" forgotten
- 46. IRDS: "11 null bytes" after a name, then wrong reading
- 47. IRDS: groups read as `(n, n)`: 500 files failing
- 48. RDHS: 5 groups + 2 sampler lists, then reversed `END\0` terminator
- 49. r0108: buffer size read little-endian, `u64` read big-endian
- 50. r0108: vertex positions "at byte 10"
- 51. r0108: vertex buffer chosen by stride then by box score
- 52. r0108: a single "bounds" entry read, 4,232 files without member
- 53. SXET: empty table, constant `0xffff0000`
- 54. `.static` → `.stream` link by size: 1,103 ambiguous cases
- 55. r0108 check: "draw == node index" fails (299,261 / 299,444)
- 69. Wrong sign in the `ExpLuminance` hypothesis
- 134. Digit-only legacy names accepted (T7)

### F2 — Absence taken for proof (15)

- 13. Search for format signatures in the exe
- 41. File searched by hash although extracted under its name
- 62. Count of "0 occurrences" taken for a real absence
- 79. Absences asserted on a call graph without indirect calls
- 80. Flag assumed constant
- 86. `E8` byte scan without overlap
- 89. "Unused" concluded from an absence in `calls.tsv` (T15)
- 97. Absence measured in the wrong place (T16)
- 99. Dead-code analysis stopped one level too early (T16)
- 104. Stray leading byte in an extracted string address (T18)
- 109. Global reachability underestimated by unrecognised roots (T17)
- 112. Fields of a record judged never written (T11)
- 118. `GetOverlappedResult` missing from an IAT call scan (T19)
- 119. Callers invisible in `calls.tsv` (T19)
- 123. Constructors "without callers" by mistake (T5)

### F3 — Wrong place, wrong shape, wrong reading (41)

- 24. Direction of two methods inverted
- 25. History ring wrongly sized
- 31. Wrong columns in the first friction statistics
- 38. Table read at the wrong place (BSS)
- 39. Bytes instead of words
- 40. `switch` cases read as floats
- 59. Function decompiled on the strength of a middleware string
- 60. Search for XInput constants without checking the imports
- 61. Code names attached to the wrong data file
- 63. Friction and restitution swapped
- 68. Ghidra pseudo-code taken for the binary
- 71. `Mass` omitted from the plan of the `Chassis` sub-block
- 72. Function size guessed
- 73. Settings extractor: wrong offsets and ranges, found by cross-checking
- 76. Hypothesis "the physics step receives the raw constant 1/60" (T13)
- 77. Loop read from the decompiled type
- 78. Function ranges truncated by `functions.tsv`
- 83. Initial values read from outside the file
- 87. `Catnip` prefix searched as a referenced string
- 90. FMOD imports taken for the FMOD API actually used (T15)
- 91. Constructor `this` read from `ecx` (T15)
- 92. FEV project paths treated as file names (T15)
- 93. Streamed list split on spaces (T15)
- 95. Disassembly windows too short (T16)
- 103. Name table read as (name, value) instead of (value, name) (T18)
- 106. `0x537d00` taken for an interface command queue (T17)
- 107. `Gfx…_T` classes assumed to be message objects (T17)
- 108. MSVC mangling `$0A@` read as 10 instead of 0 (T17)
- 111. `RewindTimeMarker` taken for a runtime object placed on impact (T11)
- 113. Sequence-name flag read backwards (T11)
- 114. BSS read as `.data` (T19)
- 115. Min/max regex of tweaks (T19)
- 116. `esp` shift after `push` (T19)
- 117. Unreliable thread-config emulator (T19)
- 121. Havok zone drawn too wide (T5)
- 122. Data references taken for game calls (T5)
- 124. `hkpVehicleViewer` classed in the vehicle kit (T5)
- 127. Event slots sized 0xb0 (T3)
- 128. "Physics step" taken for a step (T3)
- 129. Gravity default quoted instead of the shipped value (T3)
- 130. Truncated function size in the filter replay (T3)

### F4 — Claim stronger than its check or evidence (14)

- 33. Native `wgpu` backends not enabled
- 44. Code-to-data links asserted before measurement
- 64. First registry check too broad
- 66. FOV verdict too broad
- 67. Check labels stronger than their code
- 74. Check labels stronger than their code (again, cf. no. 67)
- 85. Check label inverting min and max
- 98. Claim stronger than its check (T16)
- 100. Unverified "format string" assertion (T16)
- 120. Check labels stronger than their code, first draft (T19)
- 125. Tautological assertion written then removed (T5)
- 126. Vehicle kit assumed active from shared member names (T5)
- 131. Tautological assertions in the first check draft (T3)
- 135. Chance-hit bound read as grade (T7)

### F5 — Numbers carried without recounting (9)

- 19. Incomplete extraction presented as complete
- 28. Wrong number of `.w57` files ("295")
- 65. Shot grammar figures not reproducible
- 82. Token table counted as 17 instead of 18
- 84. Claim "only `cSerialiseTweakVar` is constructed" written before counting
- 94. First-draft counts corrected by the check (T16)
- 102. Quazal class count differs between documents (T18)
- 110. UI class counts quoted from memory (T17)
- 132. Unverified entry count 15,199 (T7)

### F6 — Tooling, environment and process (35)

- 1. Skill installation blocked
- 3. `python3 -I` + local import
- 8. Radare2 `/ ` + `axt` on the whole binary
- 9. SecuROM inconsistency
- 10. `setup` without a filter
- 11. `claude mcp add -e … rea`
- 12. Ghidra timeouts at 330 s
- 14. Tracing back from the LZSS decoder
- 15. `analyzeHeadless -max-memory 3G`
- 16. `tools/rtti.py`
- 17. `ExportAnalysis.java` does not compile
- 18. Status misread
- 21. Duplicate output folders
- 22. Invented timestamp
- 23. `tools/q.py` crashed
- 26. Invalid Mermaid diagram
- 27. Recurrence of error no. 22 (invented timestamp)
- 30. Out-of-buffer read
- 32. `hkx-dump` header lines mixed into the TSV output
- 34. `frame.present()` no longer exists in `wgpu` 30
- 35. Commands that time out or kill the shell
- 36. Compilation memory peak not measured
- 37. Dependency `gilrs` declared but unused
- 45. `python3 -I` on own scripts: `ModuleNotFoundError: common`
- 56. Parsers' `common.py` conflicting with `specs/checks/common.py`
- 57. Temporary files `rdhs/cxf/irds.txt` written to `/home/jroudaut/tmp_dir` (outside authorized...
- 58. JSON output of `link_streams.py` redirected into `mesures.txt` (825 KB)
- 70. Context throughput and memory
- 75. Context cost of REA reads
- 81. Needless voluminous output
- 88. `objdump` fails with "Cannot allocate memory" when the machine is loaded (T20, minor) →...
- 96. Parser crash on the `rtti-all.txt` summary line (T16)
- 101. Over-complex check abandoned (T16)
- 105. Shared scratch directory overwritten by another agent (T18)
- 133. Cross product of two 272k vocabularies (T7)

<!-- mistakes-index:end -->

---

## 5. What is not known yet
- **[?]** The glossary is not exhaustive: it holds the terms the chapters use without defining each time, not every class name.
- **[?]** The address index keeps the addresses cited in three or more chapters plus keystones; a function cited twice may be missing. The complete list is the text
  search of the chapters.
- **[?]** Entries 136 to 571 (436 entries, logged by the later tasks) are not classified; the family file would need extending, and the counts of §4 and of chapter 16 describe the first 135 only.
- **[?]** The family of an entry is a judgement; a different reader might split F3 (the largest) further.
- **[?]** `specs/README.md` has not been extended to the checks absent from its table; the list in §3 is the complete one.

## 6. Checks that lock this chapter's numbers
[`specs/checks/check_chapters_0_15_16_17.py`](../../specs/checks/check_chapters_0_15_16_17.py) (annex section): every file of `specs/checks/` is listed in §3 (a file
added after this chapter is reported, not failed), every address of §2 appears in each chapter named beside it and every address cited in three or more chapters is
listed, every glossary term occurs in another document, the family file partitions entries 1 to 135 and its counts equal the table of §4, the generated lists of
§4 equal the output of the generator, and the figures quoted by the other three chapters of this review exist in their sources. The wording of the glossary, the roles in
§2 and the claims in §3 are summaries and have no check beyond the presence of what they name.

## 7. Mistakes made on the way
See §4. No mistake specific to this annex was logged.
