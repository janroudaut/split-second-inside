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
| [18-rust-skeleton.md](18-rust-skeleton.md) | Native + wasm Rust skeleton (agent C): wgpu 30, winit 0.30, controller and resolution plan |
| [19-vehicle-collisions.md](19-vehicle-collisions.md) | Chassis collisions: 32×32 type table, filter, response, events |
| [20-specs-and-checks.md](20-specs-and-checks.md) | Specs/checks-before-code method, `unsafe` rule, what the checks corrected |
| [21-decision-registry.md](21-decision-registry.md) | Decision register: answers to the agents' questions, evidence, certainty |
| [22-middleware-usage.md](22-middleware-usage.md) | Plan: linked vs used functions (Havok, FMOD, D3D, XInput), dead code |
| [review/00-plan.md](review/00-plan.md) | **Architecture review in the Sanglard style**: charter, chapters, status, work order |
| [review/digs.md](review/digs.md) | Digs: measured datable facts, rules for the period sidebars |
| [review/03-main-loop.md](review/03-main-loop.md) | Chapter 3: startup, game states, 30 Hz frame loop, 1/60 s fixed timestep, substep order |
| [review/cameras.md](review/cameras.md) | Cameras: Tripod/Cameras, `Cameras/Data` data, director grammar |
| [review/camera-style-guide.md](review/camera-style-guide.md) | Production style guide drawn from the measurements |
| [review/04-rendering.md](review/04-rendering.md) | Review chapter 4: projection (FOV), SM3 shaders, tone mapper, HDR chain, particles, sectors |
| [review/13-internal-tools.md](review/13-internal-tools.md) | Chapter 13: tweak variables (TweakVar), `.params` format, loader, "Catnip" systems, debug menus, live or dead |
| [review/08-ai.md](review/08-ai.md) | Chapter 8 — Artificial intelligence: SSAI/AIBase/DrivingAI classes, per-frame AI update placement, driver construction, difficulty and per-car data, dead code (`check_ai.py`, 80 assertions) |
| [review/09-audio.md](review/09-audio.md) | Chapter 9 — Audio: dedicated audio thread, double-buffered command queue (52 handlers), 92 of 1,114 FMOD functions imported, home-made mixer/DSP/voice layers, banks vs code (`check_audio.py`) |
| [mistakes.md](mistakes.md) | Chronological log of all mistakes |
| [QUESTIONS.md](QUESTIONS.md) | Pending questions for the user (non-blocking for the supervisor) |

Code: `../ssark/` (Rust library + CLI), `../tools/` (Python exploration scripts), `../FORMATS.md` (formats status).
