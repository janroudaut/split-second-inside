# Split/Second architecture review: plan

Final deliverable of the project, requested by the user: **a very thorough analysis in the style of Fabien Sanglard**, of a 2010 game
engine read *from the inside*, without the source code. The project's goal is a **faithful and, above all, documented reimplementation**;
this review is its background documentation. The blog post ([`docs/blog.md`](../blog.md)) is its summary.

## What "Sanglard style" means here
- **An investigation, not a catalogue.** Each chapter starts from a concrete question ("how does the game rewind time?"),
  follows the clues, and ends on a mechanism that is actually understood.
- **Verifiable detail.** Addresses, sizes, constants, short excerpts of decompiled pseudo-code (labelled as decompiler output,
  not as original source), measurement tables across the whole corpus.
- **Lots of diagrams**: Mermaid for flows, states and dependencies; ASCII "packet" diagrams for binary formats; tables for
  numbers.
- **Honesty.** Each chapter says what is not known and points to the mistakes made along the way
  (`docs/mistakes.md`), which are part of the story.

## Writing rules
1. **Certainty tags** on every claim: **[obs]** measured (ideally by a check in `specs/checks/`), **[inf]** inferred,
   **[?]** unknown. A claim without a measurement is never `[obs]`.
2. **The thread is technical**: by subsystem, from the most structural to the most specialised. The **period** (2008-2010) is
   **not** the thread of the narrative.
3. **Period sidebars** (the "archaeological" approach): off the main thread, 5 to 8 lines, one measured dated fact plus at most one sentence
   of context `[ctx]`. Rules and raw material are in [`digs.md`](digs.md).
4. Code excerpts are **short**, annotated, and carry their address; function names are the ones Ghidra invents
   (`FUN_…`) unless RTTI or a message string gives a real one.
5. Each chapter ends with **"What is not known yet"** and with the list of checks that lock down its numbers.
6. Language: English; code identifiers in English; code comments in English.

## Chapter template

```mermaid
flowchart LR
    Q["The question"] --> S["What is known<br/>with certainty tags"]
    S --> H["How it is known<br/>method, measurements, checks"]
    H --> M["The mechanism<br/>diagrams, annotated excerpts"]
    M --> L["What is not known yet"]
    M -.-> E["Period sidebar<br/>off the main thread, optional"]
```

## Chapters, status and sources

Legend: every chapter is **written** (state after the editorial pass of task T10; at the start of the work the states were ready, partial or to investigate). The task column keeps the task that produced the material.

| No. | Chapter | Target content | Existing material | Task | Status |
|---|---|---|---|---|---|
| 0 | Foreword | method (static analysis, checks), limits (protection, no launching during the analysis; observation of the original from outside allowed since 2026-10-18), conventions | `docs/05`, `docs/20`, `specs/` | — | written |
| 1 | Overview | the executable, the middlewares, the platforms, the layers | `docs/15`, `docs/21`, `docs/22` | T12 | written |
| 2 | Data and archives | the 42 archives, LZSS, path hash, names, content formats | `docs/02`, `03`, `04`, `17` | T7 | written |
| 3 | Startup and main loop | entry point, initialisations, fixed timestep at 60 Hz, substeps, update order | `docs/13` (simulation loop) | **T13** | written |
| 4 | Rendering | Crayon2 engine, sectors and occlusion, materials (RDHS/IRDS/CXF), post-processing, tone mapper, FOV, particles | `docs/17`, `docs/21` (C3, C4) | **T14** | written |
| 5 | Physics: Havok and its layer | linked Havok 5.5, packfiles, in-house layer | `docs/12`, `13`, `16`, `19` | T3, T5 | written |
| 6 | Driving and collisions | vehicle model, `.params` tuning, collision table | `docs/19` | T2 | written |
| 7 | Powerplays, Nemesis and rewind | timelines, opponents, takedown cameras | `docs/13`, `docs/15` | T1, T11 | written |
| 8 | Artificial intelligence | `SSAI`, drivers, driving contexts | RTTI (`docs/15`) | **T16** | written |
| 9 | Audio | FMOD, `LLAudio2`, dynamic mixer, state machine | RTTI (`docs/15`) | **T15** | written |
| 10 | Interface | Scaleform, typed `Gfx…_T` commands, front-end | `docs/15` | **T17** | written |
| 11 | Network | Quazal, lobbies, competitions | RTTI (`docs/15`) | **T18** | written |
| 12 | Memory, tasks and streams | allocators, `JobStream`, sector streaming | `docs/09` (archive loader) | **T19** | written |
| 13 | Internal tools | tuning variables, `.params`, live update | `docs/19`, `FORMATS.md` | **T20** | written |
| 14 | The middlewares: linked, used, replaced | dead code, overrides, workarounds | `docs/22` | T12 | written |
| 15 | Platforms and console legacy | per-platform data, big-endian fields, SM3 | `docs/21` | — | written |
| 16 | What the port showed | Rust without `unsafe`, wasm, specs before code | `docs/11`, `18`, `20`, `21` | T8, T9 | written |
| 17 | Appendices | mistakes log, checks, glossary, address index | `docs/mistakes.md`, `specs/README.md` | — | written |

## Update of 2026-10-18: the review follows the port

The plan above was written before the implementation phase. The port (`docs/23` to `docs/49`) has since turned several chapters into code and produced new measurements, so the chapters are kept current by a dated **Port update** section (task D1 for chapters 0 to 8; chapters 9 to 17 are handled by a separate pass). The main thread of each chapter is not rewritten; an update lists what was measured or transcribed since, with the certainty tags kept, and strikes, in the chapter-3 style, the open questions it answers.

| Chapter | Port documents it now points to | Main additions |
|---|---|---|
| 0 Foreword | `docs/38`, `docs/README.md` | observation of the original from outside (guardrail 1 relaxed, 1b), the `[run]` tag, section 6.1 on the port |
| 1 Overview | `docs/23` to `docs/49` | layers mapped to crates; what has no crate (network, memory layer) |
| 2 Data and archives | `docs/03`, `43`, `48`, `49`, `34`, `33` | names 83.6 % then 85.1 % (R7 +211, W3 +199), `.sav` format, HUD `.streamtex`, particle `.bin` entries, `.lip` geometry |
| 3 Main loop | `docs/26`, `32`, `38`, `39`, `41`, `45` | the loop as `ss-game`, 30 Hz confirmed on the original, configurable display rate, browser frame rate |
| 4 Rendering | `docs/24`, `29`, `33`, `35`, `37`, `40`, `48` | shaders, render states, targets, sector visibility, lighting, tone mapper, effects |
| 5 Physics | `docs/25` | `ss-physics`, x87 block, integration step, EPA cap |
| 6 Driving | `docs/36` | callback and mass rule as code, car on a real level |
| 6b Vehicle update | `docs/36` | x87 measurements, state machine closed, status of the open questions |
| 7 Powerplays and rewind | `docs/27`, `27c`, `41`, `46` | timelines played, rewind wired, takedown director, race-start sequence |
| 8 AI | `docs/30`, `44` | `.lip` decoded, locator, planner and follower transcribed, eight-car races |

Other pages of the review set that the table above did not list: [`digs.md`](digs.md) (rules and raw material of the period sidebars), [`cameras.md`](cameras.md) and [`camera-style-guide.md`](camera-style-guide.md) (the camera dataset and the style guide drawn from it), and [`17-annexes.md`](17-annexes.md), whose check index is updated with every new check.

## Order of work (historical: the order in which the chapters were produced)
1. **T13 (main loop)** first: it is the thread that ties everything else together, and the simulation loop has already been glimpsed
   (`docs/13`, section 5).
2. **T14 (rendering)** next: it is the most anticipated chapter and the one where visual fidelity is decided.
3. The remaining "to investigate" chapters (AI, audio, interface, network, memory) are handled **with the same method as
   physics**: RTTI, vtables, message strings, then targeted decompilation in batches.
4. The "ready" chapters can be written **in parallel** (background agents, no Ghidra), as for T4, T6 and T8.

## Quality control before declaring a chapter done
- every `[obs]` claim is backed by a check that passes (`specs/run.sh`);
- the diagrams pass `tools/mermaid-check.sh`;
- period facts are kept off the main thread and tagged `[ctx]`;
- the "What is not known yet" section exists and is honest;
- the chapter is in `docs/_sidebar.md` and in `docs/README.md`.
