# Chapter 16 — What the port learned: Rust without `unsafe`, a browser target, and checks before code

**The question.** The review was written beside a reimplementation in Rust. What did that reimplementation teach, which of its rules held up against
the executable and the data, which failed, and what does the log of mistakes say about the way the work was done? The chapter is an honest balance
sheet, not a success story: the port is a skeleton, the review is the larger part of the output, and some of the early plans were corrected by what
the analysis found.

The analysis proceeds in this order: the answers (summary), the Rust workspace and the `unsafe` rule (§1), the browser target as a design
constraint (§2), checks before code (§3), the decision registry (§4), what worked and what failed (§5), what the work leaves for the next phase
(§6), then what is not known (§7). **[obs]** marks point to
[`specs/checks/check_chapters_0_15_16_17.py`](../../specs/checks/check_chapters_0_15_16_17.py) or to the check named beside the claim; **[inf]** is an
inference; **[?]** an unknown.

## Summary: what the work settled

| Question | Answer | Mark |
|---|---|---|
| How much Rust exists? | **29 members in the `ss` workspace**, plus `ssark` and `hkx` (state of 2026-10-18; the first draft of this chapter counted six crates and about 2,000 lines). Roles in `docs/18` section 2, one row per member, checked by `check_workspace_crates.py`. A text count finds 794 `#[test]` attributes in the `src/` and `tests/` folders of the members (some are `--ignored` probes) | [obs] |
| Is there `unsafe`? | none in the project's own code: every crate root carries `#![forbid(unsafe_code)]`, and a negative test proves the attribute bites | [obs] |
| Does the code compile for the browser? | yes, to `wasm32-unknown-unknown` | [obs] |
| Has it run in a browser? | **yes** (phase 2): the first lap of downtown runs in Chrome 155 with hardware WebGPU, 116.8 fps on an Intel Iris Xe after the sector rule ([`docs/45`](../45-web-build.md)); the first draft said "no" | [obs] |
| Does the core stay free of files, threads and clocks? | yes for the two original core crates (`check_chapters_0_15_16_17.py`); the newer crates are written the same way ("pure, no I/O" in `docs/18`) but only these two are text-searched | [obs] / [inf] |
| Did checks-before-code change results? | yes, repeatedly; the log had 135 entries when this was written (571 by 2026-10-18; entries 136 onward are not classified into families) and 14 of the first 135 are claims found stronger than the check or evidence behind them | [obs] |
| Did early plans turn out wrong? | yes, at least four: the gamepad API (XInput vs DirectInput), the FOV convention, the active status of the Havok vehicle kit, the shader count; phase 2 adds more (section 10.5) | [obs] |
| What is the largest gap? | no longer "nothing is drawn": the first lap is drawn lit, with a car, shadows and a post chain, and driven on the physics world. Open: **nobody has driven it side by side with the original**, the sound has never been listened to, and most of the gaps are listed per chapter ("What is not known yet") | stated in the notes |

---

## 1. The workspace and the `unsafe` rule

### 1.1 What exists
> **Update (phase 2).** The paragraph below describes the state when this chapter was first written. The workspace now has 29 members; they are listed with their roles in `docs/18` section 2 and grouped in section 10.1 below.

**[obs]** Six Rust crates, in three roots: `ssark` (the `.ark` reader and its command-line tool), `hkx` (the Havok 5.5 packfile reader) and the
`ss` workspace with `ss-engine`, `ss-render`, `ss-native` and `ss-web`. Together they hold about 2,000 lines and two dozen tests (four in `hkx`, the rest in
`ss-engine`); the counts grew while this review was written, which is why the check bounds them instead of pinning them. `ss-engine` holds the
`Storage` trait, the original input pipeline (`input.rs`) and the field-of-view and projection arithmetic of chapter 4 (`view.rs`).

```mermaid
flowchart TD
    native["ss-native<br/>winit window, file storage"] --> engine
    native --> render
    web["ss-web<br/>wasm-bindgen, canvas, Blob storage"] --> engine
    web --> render
    engine["ss-engine<br/>traits Storage / Input, dead zone"] --> ssark["ssark<br/>.ark formats, no I/O"]
    render["ss-render<br/>wgpu 30, WGSL"]
    hkx["hkx<br/>Havok packfile reader"]
    classDef core fill:#e8f4ea,stroke:#3a7d44
    class engine,render,ssark,hkx core
```

What the readers do on the real data: `ssark` decodes every entry of the 42 archives (`check_ark_decode.py`); `hkx` reads the 193 Havok
packfiles, 102,058 objects, with no error (`docs/16`). The renderer draws a hard-coded triangle: no pixel from game data has been
produced, and even the triangle was verified only as "30 frames submitted without error" under a software GPU (`docs/18`, §6).

### 1.2 The rule
**[obs]** `#![forbid(unsafe_code)]` stands at the root of every crate, binaries included, and the sources contain no `unsafe` keyword
(`check_no_unsafe.py`). The check also contains a **negative test**: it injects an `unsafe` block in a scratch copy of a crate and requires the
build to fail, because a build that merely finishes does not prove the attribute is active. **[obs]** `ss-web`, which uses the `wasm-bindgen`
macros, compiles under the rule for the wasm target.

What the rule does *not* cover is stated in `docs/20`: the dependencies (`wgpu`, `winit`, `wasm-bindgen`) have their own `unsafe`, and measuring it
would need a tool that was not installed without the human's agreement. **[inf]** The rule's practical effect is on the readers: without raw pointers,
a corrupted file has to become an error value rather than an out-of-bounds access, which matters in a browser. The two readers return errors; whether a
fuzzed file would trigger a panic instead was not tried: **[?]**.

### 1.3 What the rule cost
Nothing measurable so far: no function of the readers needed `unsafe`, because they parse byte slices. **[inf]** The cost will appear when the engine
needs shared mutable state across the physics and audio threads of the original (chapters 5 and 9); the port plans a single-threaded loop with
asynchronous I/O for the browser (§2), so the question is deferred, not answered.

---

## 2. The browser as a design constraint

The decision to compile to wasm was taken at the start (`docs/11`) and shaped the code before there was code.

| Decision | Reason | State |
|---|---|---|
| Core crates do no I/O: files, threads and clocks are traits supplied by the host | the browser has none of them in the native form | enforced by a text search [obs], see below |
| Archives are read by ranges (`stored_range` plus `decode`) | `resident.ark` is 833 MB and a wasm32 address space is 4 GB | implemented in `ssark` (`stored_range`, `decode`) |
| Game data is never embedded | the game belongs to the user; the browser reads local files | by design |
| One `Storage` trait, asynchronous only | a synchronous trait would need a worker (`docs/21`, C1) | decided (`docs/21`, C1) |
| Physics, audio and shaders rewritten (`rapier`-like, Web Audio, WGSL) | Havok, FMOD and D3D9 bytecode do not run in a browser | [inf] plan |

**[obs]** The enforcement is a text search over the two core crates (`ss-engine/src`, `ss-render/src`) for `std::fs`, `std::thread`,
`Instant::now` and `SystemTime`, which finds nothing (the new check). **[obs]** `ss-render` does not depend on `ssark`:
`docs/21` (C5) puts an asset crate between them once the renderer consumes game data.

> **Update (phase 2).** The browser build has run: headless Chromium starts it and reports a clean error without a WebGPU adapter; Chrome 155 on a Windows laptop runs the first lap of downtown in a module worker (docs/45).
> Details are in section 10.2 (headless Chromium loads it and starts with a software WebGPU adapter). The text below is the state of the first draft: the `wasm-bindgen` command-line tool was installed inside the project (`ss/.tools/`, decision C2 in
> `docs/21`) and the web crate was verified at compile time only.

---

## 3. Checks before code

### 3.1 The loop
The rule (`docs/20`, `specs/README.md`): state the claim in one sentence, write a check that measures it on all the relevant data, run it, and write
the text or the code only if it holds; when it fails, correct the hypothesis and keep the history in the check's docstring.

### 3.2 What it caught
The cases below are measured, with the figures of the documents that recorded them.

| Case | What the check showed | Where |
|---|---|---|
| `.params` grammar | the first grammar failed on 17,009 of 492,992 lines; four refinements, each found by a rerun, not by reading files | `check_params_format.py`, `docs/20`, mistake 42 |
| `.stream.ark` sizes | the table never gives the decompressed size in these archives; the 4-byte prefix does | `check_ark_header.py`, mistake 20 |
| Vehicle registry | the first match on names alone gave 3,033 occurrences; matching on (group, name) gives 2,053 | `check_vehicle_registry.py`, mistake 64 |
| Vehicle kit | assumed active from shared member names; a reachability test showed 14 classes linked and never built | `check_havok_usage.py`, mistake 126 |
| First-draft counts | 21 actions, 6 contexts, 54 groups written from memory; measured 17, 7 and 48 plus 6 | `check_ai.py`, mistake 94 |
| Shader count | the notes of four early documents say 931; the corpus has 1,271 | `check_cxf_links.py`, chapter 15 |
| Tone mapper sign | the previous-texel model had the wrong sign; the check failed, the hypothesis changed | `check_render_chain.py`, mistake 69 |

### 3.3 Code tied to the executable by a check
The input module is the clearest case of the loop applied to Rust. `check_input.py` first measures how the original reads pads (DirectInput 8 setup, the
half-axis normalisation at `0x410af0`, a dead-zone default of 0, a press threshold of 0.5, the product table and the 15 default binding tables of 57 rows),
then compares the constants and the default Xbox 360 rows of `ss-engine/src/input.rs` with the rows read from the executable. The port's options that
differ from the original (the radial dead zone of 0.15, the event-folded `Input`) are kept off by default, following the project rule of reproducing the
original first. **[obs]** (update) The binding to a host gamepad API now exists: the `ss-pad` crate adapts `gilrs`, with default filters off, and `check_input.py` holds 50 assertions; a pad `gilrs` has no layout for goes through a learned profile (section 10.3).

### 3.4 What it did not catch
- **Claims stronger than their evidence.** Fourteen mistakes (family F4 in chapter 17) are claims or labels that promised more than the check or the
  evidence behind them; most are checks whose *label* promised more than their *assertion* tested: tautological assertions (`... or True`), a docstring that promised a property the code never asserted, a function of the project itself evaluated
  instead of the executable. The method catches a failing check; it does not catch a check that cannot fail. The remedy that worked was a
  review of each check for assertions that could not fail, and the habit of labelling a line "illustration" when it is.
- **The common-mode error.** Checks and text have one author (chapter 0, §5). An assumption shared by both survives.
- **Checks have gaps by construction.** `specs/README.md` lists fewer checks than the folder holds; the annex of chapter 17 lists all of them.

### 3.5 Cost
The suite (`specs/run.sh`: checks, the wasm builds, the Rust tests) ended with `ALL SPECS PASS` when last run for this chapter. `specs/README.md` gives about a minute
and a half on an idle machine; the same run took several minutes while other agents were working. **[inf]** The expense was mostly
in writing: a check needs the measurement scaffolding that a quick look would skip, and the early checks were written one per chapter, which kept
each of them readable. Several large checks (`check_physics_rest.py`, `check_memory.py`) hold 100 or more assertions in a single file; they are
cheap to run and harder to maintain.

---

## 4. The decision registry

`docs/21` records the answers to the questions the agents raised (six from the Rust agent, six from the formats agent, plus decisions of the user and of the implementing agents). **[obs]** The table has **18** entries (C1 to C12, B1 to B6); the first draft of this chapter counted 16.

| Status | Entries | Count |
|---|---|---|
| decided | C1 (no synchronous `Storage`), C3 (colour chain, values to finish), C4 (FOV), C5 (no direct `ss-render` to `ssark` link), C7 (accept as many pads as possible), C8 (virtual controller on touch devices), C9 (display rates above 30 fps), C10 (graphics adapter selection), C11 (settings in `split-second-port.ini`) and C12 (a native settings screen), the last two decided by the implementing agent and **to be confirmed by the user** | 10 |
| in progress | C2 (browser test, `wasm-bindgen`) | 1 |
| result | C6 (gamepads) | 1 |
| inferred | B2 (×4 offsets and word-swapped `u64`) | 1 |
| resolved | B1 (the pass keys are CRC-32 hashes of pass names; IRDS and material keys not found), B3 (`r0108` variant B), B4 (orphan `.bin` = streamed textures), B5 (empty `SRDS`), B6 (half-float meshes, 8 meshes left) | 5 |

Three of these entries **reversed a plan**:

- **C6, gamepads.** The plan assumed the game used XInput, which the import table seemed to say (`docs/15`: "XInput 1.3, already imported"). The imports show
  a **single** XInput function, `XInputSetState` (vibration); the game reads pads through DirectInput 8 (`docs/21`, C6; `digs.md`, E9). The port's plan became
  "emulate the DirectInput model with recent pads" rather than "read XInput", and `ss-engine/src/input.rs` implements that model. Mistake 60 records the habit that would have caught it: the import table first,
  the constants second.
- **C4, field of view.** A formula that looked like a fixed horizontal convention almost overturned the vertical one; reading the neighbouring functions
  bounded the verdict (mistake 66, chapter 4).
- **B5, the empty shader sections.** The `SRDS` sections of the `RDHS` files are always empty because the bytecode lives in separate `.cxf` files; the
  matching is 1,271 of 1,271 (`check_cxf_links.py`).

**[inf]** The registry's value was less in the answers than in the form: each entry gives a question, evidence and a certainty level, so that an agent
reading it later can tell a decision from an inference. The entries that stayed open for a long time (B1, B3, B4, B6) were closed only when a check could measure the answer.

---

## 5. What worked and what failed

The log of mistakes (`docs/mistakes.md`) had **135 entries** when this chapter was written. Chapter 17 sorts them into six families; the counts below are those of that classification
(`specs/mistake_families.tsv`), one family per entry.

```mermaid
pie showData
    title Mistakes by family (135 entries)
    "F3 wrong place, shape or reading" : 41
    "F6 tooling, environment, process" : 35
    "F1 hypothesis too narrow" : 21
    "F2 absence taken for proof" : 15
    "F4 claim stronger than its check" : 14
    "F5 numbers carried without recounting" : 9
```

### 5.1 What worked
- **Whole-corpus measurement.** Every format parser was written against all the files, with the invariant printed as a count (IRDS 3,899 of 3,899, RDHS
  1,274 of 1,274, `r0108` variant A 11,385 of 12,346). A sample that looks representative misled the work four times on the `.params` grammar alone.
- **Replaying instead of reading.** Where a table is filled at run time (the 32 × 32 collision matrix, filled by `0x7d9b20`), the check replays the filling
  function and compares the result with the analysis file, instead of reading bytes that are not in the file (mistake 38).
- **A measured negative.** The statements that something is *absent* were, in the end, the best-checked ones: each needed an explicit scope (the
  right file, the right prefix, the raw `rel32` scan, the pointer search) and the checks now name that scope (mistakes 62, 89, 97, 119).
- **Parallel agents on separate chapters.** Ten chapters were written by agents working side by side with a supervisor merging; the failures were
  small and recorded (a shared scratch directory overwritten, mistake 105; conflicting module names, mistake 56).
- **Keeping the dead ends.** Several leads (signatures as constants in the executable, classic hashes, the SecuROM detour) were abandoned and kept in the
  documents; they saved later repetition.

### 5.2 What failed, by family
| Family | What happened, in one line | Lesson that stuck |
|---|---|---|
| F1 hypothesis too narrow (21) | formats were first read with a rule that held on the examples seen | refine by rerunning the check on everything |
| F2 absence taken for proof (15) | "unused" or "not there" concluded from a call table blind to tail jumps, callbacks and vtable slices, or from the wrong file | name the scope of every absence |
| F3 wrong place, shape or reading (41) | `.bss` read as `.data`, bytes read as words, decompiler type taken for the binary, a disassembly window cut short | disassemble before writing a check; bound reads by the section's raw size |
| F4 claim stronger than its check (14) | tautologies, labels beyond the assertion | word the label exactly as the assertion |
| F5 numbers carried without recounting (9) | totals copied from notes or written from memory | a count is recomputed by the check that quotes it |
| F6 tooling, environment, process (35) | timeouts, output volume, invented timestamps (twice), a process pattern that matched itself | read the clock, bound the output, use a unique scratch folder |

**[obs]** The largest family is not the subtlest: more than a quarter of all entries (F3, 41) are misreadings of where or how a value is stored, and
nearly every one was caught by a second look at the disassembly or by a check failing on a cross-count. **[inf]** The expensive mistakes were not the
numerous ones: an inverted method direction (no. 24), a ring size read with swapped arguments (no. 25), and a vehicle file matched by resemblance (no. 61)
each propagated into several documents before a check or a second reading removed them.

### 5.3 Plans that did not get delivered
At the time of first writing, the backlog still held as undone (`SUPERVISOR.md`): the host binding of the input pipeline (`gilrs`), the full set of
resolution-independent render targets (only the depth target follows the surface so far), the middleware usage analysis (`docs/22` is a plan), the physics and audio rewrites, the level editor, and any rendering of game data. The
web crate had not run in a browser, the native window start was intermittent under WSLg, and no screenshot of a drawn frame existed. These were the honest limits of
the claim "the port learned" in the title: the port had learned from the *analysis* much more than the analysis from the port, the input module being the exception.
**Phase 2 changed that balance** (section 10): the host binding, the browser run, the middleware usage analysis (chapter 14), the physics and audio rewrites and the rendering of game data were all delivered in some form. No level editor crate exists.

---

## 6. What the work leaves for the next phase
1. **Finish the controller path.** The input model is the one with the clearest evidence (DirectInput 8, one vibration call) and its core now exists and is tied to
   the executable by a check (§3.3); what remains is the host binding on native and in the browser, which exercises the `Input` trait and the platform split end
   to end (`docs/18`, §7.1).
2. **A browser run.** Close decision C2: serve the wasm build, load a local archive through the File API, read one entry. Until then, the wasm target is a
   compile-time promise.
3. **The first real pixels.** Draw one decoded `r0108` model with one `IRDS` material (chapter 4 and `docs/17`), with the projection of chapter 4.
4. **Keep the rule that made the review possible.** Each new reader gets a check over the whole corpus before it gets a test on one sample.
5. **Plan the `unsafe`-free threading question** (§1.3) before the first multi-threaded subsystem, rather than after.

---

> **Update (phase 2).** Items 1 to 3 above were done: the controller path (`ss-pad`, `ss-settings`), a browser run (docs/45) and real pixels (the lit first lap, `docs/39`, `docs/40`). Items 4 and 5 stood: every reader since has a whole-corpus check, and the single-threaded loop with an audio callback and a browser worker has not forced the `unsafe` question.

## 7. What is not known yet
- **[?]** Whether the readers are robust to damaged input: neither was fuzzed.
- **[?]** The `unsafe` content of the dependency chain; the tool that would measure it was not installed.
- ~~**[?]** Whether the browser path performs: no browser run, no memory or time measurement.~~ — measured in `docs/45`: 11.5 fps before the sector rule, 116.8 fps after; wasm heap 286 MB; see chapter 15 §9b.
- **[?]** The share of mistakes that neither the checks nor the second readings caught (chapter 0, §7).
- **[?]** How much of the physics behaviour the rewrite reproduces: `ss-physics` replays tables from the executable and the vehicle model is replayed bit for bit on an x86 interpreter, but **no run of the original was compared with a run of the port on the same input** (section 10.4).
- **[?]** The remainders of the registry: the IRDS and material keys (B1), the reader of the variant B prefix (B3), 8 float16-outlier meshes (B6).

## 8. Checks that lock this chapter's numbers
[`specs/checks/check_chapters_0_15_16_17.py`](../../specs/checks/check_chapters_0_15_16_17.py) (port section): the six original crates and their line and test
counts, `forbid(unsafe_code)` at every crate root, the absence of `std::fs`, `std::thread`, `Instant::now` and `SystemTime` in the two core crates, the 12
entries and statuses of the decision registry, the family partition of the 135 entries and its counts (the table in §5.2 and the pie chart), and the
existence of every check and document the text names. Reused without re-measuring: `check_no_unsafe.py` (the rule and its negative test),
`check_ark_decode.py`, `check_params_format.py`, `check_vehicle_registry.py`, `check_havok_usage.py`, `check_ai.py`, `check_render_chain.py`,
`check_cxf_links.py`. The classification of each mistake into a family is a judgement and has no check beyond the partition; the browser, the
rendered triangle and the plans of §5.3 are not locked.

## 9. Mistakes made on the way
See `docs/mistakes.md` and chapter 17. Entries for the supervisor to log: the plan that rested on an import table read too quickly (XInput) is mistake 60;
this chapter's own first draft quoted "about 1,500 lines" before the line count was measured, so the check bounds it.

## 10. What phase 2 added

Everything above is the state of the first draft, written after the analysis and before the implementation had gone far. This section records, subsystem by subsystem, what the implementation settled since. Sources are the numbered documents (`docs/25` to `docs/49`) and `SUPERVISOR.md`; every figure below is quoted from them and from the checks they name. The author of this review is an AI and so were the agents that wrote the code and the checks (chapter 0 §5): the common-mode risk stated in §3.4 applies to everything in this section.

### 10.1 The workspace

| Group | Members (29 in `ss/Cargo.toml`) |
|---|---|
| host and platform | `ss-engine` (traits, input, view), `ss-pad` (`gilrs` adapter), `ss-render`, `ss-native` (winit, `cpal`), `ss-web` (wasm-bindgen, worker), `ss-display` (rate plan, adapter ranking) |
| loop and state | `ss-game` (loop, state machine, `DisplayLoop`), `ss-rewind` |
| data | `ss-assets`, `ss-materials`, `ss-level`, `ss-shader`, `ss-audio-formats`, `ss-gfx-formats` |
| simulation | `ss-physics`, `ss-vehicle`, `ss-driving`, `ss-ai`, `ss-powerplay`, `ss-career` |
| presentation | `ss-scene`, `ss-camera`, `ss-particles`, `ss-gfx-vm`, `ss-hud`, `ss-frontend`, `ss-settings`, `ss-audio` |
| integration | `ss-sandbox` (the first-lap slice) |

`ssark` and `hkx` stay outside the workspace. The role of each member is a row in `docs/18` section 2, and `check_workspace_crates.py` fails when a member has none. **[obs]** `#![forbid(unsafe_code)]` still stands at every crate root (`check_no_unsafe.py`).

### 10.2 What runs, and where

**[obs]** The first lap of downtown runs natively (window, offscreen PNG, deterministic replay) and in a browser; the slice has a collision world of 157,303 triangles at about 3 ms per tick, a car on its authored start slot, the real chase camera, a race state (3 s countdown, laps, rewind), a lit picture (sun and sky, cascaded shadows, the post chain, wheels), particles
behind a flag, powerplays behind a flag, sound, a menu and a settings screen. **[obs]** The simulation runs at 60 ticks per second at every display rate and the replay file of a scripted drive is byte-identical at 30, 60, 144, 240 Hz and uncapped (`docs/39`, `docs/32`). **[obs]** Pictures were *looked at* and compared by eye with original screenshots (`docs/40`, `docs/43`, `docs/47`); no pixel-level comparison between the port and the original exists
except the position fit of the HUD (a fit on one screenshot, not an independent check). The sandbox is a slice, not a game: AI, powerplays and particles are off by default and the replay files are unchanged without them.

### 10.3 Input, settings and the user's own hardware

**[obs]** The input model of the original is reproduced (DirectInput-style half-axes, a dead zone of 0 and a press threshold of 0.5 by default); a pad `gilrs` has no layout for, or one with a learned profile, is a "custom" pad whose raw events go through its profile. The settings screen persists to `split-second-port.ini` (decisions C11, C12, **to be confirmed by the user**).
A pad audit found that the first-lap picture had been **mirrored left to right** (a plain left-handed look-at; the original has the red arch on the left) and that the stick sign had been fitted to the mirror; the view row was negated and the stick maps straight to steering. Whether `+steer` is "right" in the original's own input value stays **[?]**.
Several results rest on the user's single laptop and have not been seen elsewhere: the hybrid GPU policy, the 240 Hz panel, the browser on an Intel GPU (chapter 15 §9b).

### 10.4 Fidelity by replay, not by reading

The method that gave the strongest results is not "read the decompiler" but **run the executable's own code on an interpreter and compare**. `tools/vehicle/emu.py` is an x86/SSE/x87 interpreter used as an oracle: the vehicle update (27 steps), the suspension, the collision callback, the crash-state machine, the camera maths and the AI chain were transcribed to Rust and replayed against it bit for bit on recorded inputs. Examples with their counts **[obs]**: the AI steering chain on 180 rows; the car locator on 300 rows each of four functions; the route planner on 7,500 updates over 5 tracks (596 link changes, 37 extensions); the lane geometry on 750 rows plus 200 advances; the crash handlers on 360 to 520 cases each; the chase camera on 12 scenarios with state words bit exact and outputs within 3e-5.
The method also found where the oracle itself was wrong: Ghidra's x87 output was unreliable, so every transcription used the disassembly. The x87 transcendentals were measured on real hardware (24,155 vectors on an Intel i7-12700H): a value stored at once matches `libm` rounded to `f32` (0 differences in 20 million), one kept on the stack for the next multiplication differs in 23 % of results, and the exponential of the nudge differs in 67 % by up to 6 ulp.
The port therefore carries a double-double x87 (`ss-vehicle::x87`) at all trigonometric sites; the replays changed on 29 of 60 `drive` rows and 65 of 420 `crashroll` rows (fewer in the other families) when it was applied. **Not claimed:** that the port equals the original on a live run; the oracle is the executable's code on the port's inputs, not the game running.

### 10.5 What failed in phase 2

The mistakes log grew from 135 to 571 entries; the families of §5 still describe the new ones (they are not classified). Examples that changed the story, with the document that holds each:

| Claim | What the data said | Where |
|---|---|---|
| The engine recordings are not in the install; 9 car bundles | 60 files, 30 cars, in `resident.ark` under a path that had not been hashed (mistake 562) | chapter 9 §6, `docs/42` |
| The HUD pixels are in no archive entry | they are in `hud.streamtex`, which had been extracted all along | chapter 10 §11.2 |
| A "grid camera" exists | there is none; the start is a 5.0 s scripted letterboxed sequence | `docs/27` §9.5 |
| The first "lit" picture was lit | it was the unlit branch (a zero flag byte, `MotionID` and reflection constants never fed) | `docs/40` |
| Everything drawn was the level | six light rigs were stacked: the z-fighting and the black docks asphalt came from drawing all of them | `docs/37` §8 |
| The first-lap picture is correct | it was mirrored | section 10.3 |
| `names.json` was intact | a legacy script wiped it to `{}`; `check_ai` failed (mistake 420) | SUPERVISOR 18:50 |
| `World::step` terminates | with a car at rest on two levels it did not: an EPA polytope with an open horizon multiplied its faces (4 at iteration 0, 10^3 at 23, 7 x 10^5 at 45) | `docs/44` §6, `rest_ticks_return` |

### 10.6 AI drivers

Chapter 8 left the computation of the AI as **[?]**; the port answered most of the chain, documented in [`docs/30`](../30-ai-crate.md) and [`docs/44`](../44-ai-drivers.md), and chapter 8 itself is unchanged.
**[obs]** The steering demand `0x5243e0`, pedals `0x524710` and PI steering `0x524870` are transcribed from disassembly and replayed bit for bit; the rubber banding (`0x5276b0`, `0x527140`, `0x527470`) uses the player's place with a 200 m buffer; the `.lip` lane geometry is decoded in full (layout from `0x24`; nodes, links, sections and their extras; edge lengths match for 4,084 of 4,084 links, section chains for 344 of 344, the node frame agrees with the successor direction on 3,952 of 3,953 nodes);
the car locator (search `0xa1aab0`: candidates are the links whose box overlaps a 10 m cube), the route planner (update `0x52dcc0`, hypotheses, an 8-section route queue extended under 100 m) and the follower `0x522510` (25 predicted points, aim, speed) are transcribed and replayed. Findings that corrected earlier readings: the racers' locator is `0x52dd90`, not the base class's `0xa47f10`; the speed limit `car+0x160c` is the tweak `HighSpeedEffects/mHighSpeedMPH` = 100 mph; the table of the other cars' routes is never filled, so the crowd term of the planner weight is the constant 1.6.
**[obs]** Eight AI cars alone, one lap, skill 0.8, rubber banding on (`cargo test -p ss-sandbox --test ai probe`): first finisher 108.8 s on graveyard (4,244 m), 114.3 s on docks, 121.0 s on powerplant (with 44 respawns caused by gaps in the ground of optional branches), 129.9 s on downtown (5,038 m), 125.8 s on airport_test_03 before the obstacle code (110.1, 116.9, 108.2, 130.1 and 133.4 s with it); `end_sequence` cannot be raced (60 of 103 links without ground). The earlier stand-in follower's 144.8 s on graveyard is superseded: the real one holds 85 to 100 mph, so laps are about 25 % shorter.
**Obstacles [obs]:** the other cars as boxes, the 10 x 15 lane grid, the free lanes, the side to pass on and the yield to the players ahead (`0x520f20`, `0x520a30`, `0x521c50`, `0x528cb0`, `0x528d10`, `0x529000` to `0x529530`, `0x578450`, `0xa1a860`) are transcribed and replayed bit for bit against the interpreter ([`docs/44`](../44-ai-drivers.md) section 3b); with them the cars avoid each other, the last car of a lap loses 3.0 to 13.5 s (2.4 to 44.1 s without the keep-lane rule of the race setup) and the start of the race costs respawns (section 5 of docs/44).
**Not done [obs]:** drift, hold-formation and turn-around actions, powerplay actions, the other states of the stuck monitor, the per-level `AI_<level>.params`. The respawn rule (2 m in 2.0 s, put back 15 m along the line) and the closing of groundless branches are **[inf]**.

### 10.7 Powerplays and effects

[`docs/46`](../46-powerplays.md) and [`docs/48`](../48-effects.md); chapter 7 is unchanged.
**[obs]** A powerplay is data: a definition (`.powerplays`), timelines (XML) and a Havok packfile (`.hkpps`) of animations, keyframed bodies, trigger boxes and areas of effect. The 19 packfiles hold 2,742 animated systems, 2,721 `hkaSplineSkeletalAnimation` clips (2,534 with data, 187 empty) and 2,570 keyframed bodies. `ss-powerplay` is the first decoder of the spline blob in this project: every block of the 2,534 clips closes on its last byte, and the 1,334 spline objects satisfy the header relations (frame rates 30 and 24 per second).
The clock is an integer tick of 1/60 s (constant `0xc4af94`, timeline update `0xa1fc00`); an entry is active when `start <= t < end`, an entry with `End < Start` never fires (153 of the 2,167 entries reached from downtown A), and a type-5 entry only *starts* the clip, which then runs at rate `1 / Effect_Stretch` (206 of 221 type-5 entries of downtown have window = duration x stretch). Skinning is by a bone-matrix texture, three texels per bone. **[inf]** The matrix is the bone's model-space pose with no inverse bind.
The effect types of a timeline entry are 0 standard particle, 1 light, 3 geometry, 14 lens flare, 15 screen; the first table (docs/46) had 1, 3, 14 swapped, and docs/48 corrected it. The particle data is 29 vehicle classes (896-byte records) and 70 level files (736-byte records), 2,606 records in all; the exe's own visitors name 161 fields, and 316,486 values lie inside their declared ranges except 12 distance settings of three graveyard classes.
Of the post effects, camera motion blur and depth of field are ported from their shader bytecode; **the lens flare is drawn from its shaders, constants and defaults (docs/48 §6.3, task X1), the light shafts are dead library code** (no string in the exe names them), and the tiled-lighting constants are declared by 144 light pixel shaders and read by none **[obs]**. All the feeds of these effects are stand-ins marked as such in docs/48 §9.
**Not done:** the trigger decision logic (the exe's rules for power cost and button are read as names only), the link from bone to body, `ModelOffset`, delta-compressed animations, hiding the level's own copy of a collapsing building, danger zones, camera helpers, audio and lights of the entries, and the window mode, which was not run on a display.

### 10.8 Career and saves

[`docs/49`](../49-career-and-saves.md). **[obs]** The original profile is `Documents/Disney Interactive Studios/Split Second/_<hex of the name>.sav`: a tagged tree of 232 nodes (CRC-32 name hash, no type tags) behind a position-keyed xor, `byte ^ (i & 0xff) ^ KEY[i & 3]` with `KEY = 2a 91 24 4c`, whose key was recovered by known plaintext from the 65-byte `config_ss.cfg` (the same tree, unscrambled). On the one 57,536-byte sample all 232 begin and end markers balance, all 145 node names resolve and 1,072 typed fields decode; the only opaque bytes are the 45,180-byte controls table.
The career is data (`ui/logic/season.xml`: 12 episodes of 6 events, 48 qualifiers, 12 extras, 12 championship events; 3 initial, 20 basic, 4 elite and 17 DLC cars; there are no stars) plus rules read in the exe: credits are derived and never stored, an event lock test is `0x779d00`, the play order is `0x7755b0`, car thresholds `0xa05fe0`.
**[?]** The key on a second profile (one profile exists); the protection layer's own code (not read, by rule); the mapping of `Settings/Difficulty` to the modifier files; which counter raises which of the 48 achievements; the "choose the next episode" weeks. The port imports a `.sav` read-only (`SS_IMPORT_SAVE`) and writes its own text profile; nothing ends a race with a position in the sandbox yet, so no career result is recorded by play.

### 10.9 What the work leaves

- The comparison that matters is still missing: the same input on the original and on the port, frame against frame. The tooling to observe the original from outside exists (`tools/ref`, `docs/38`) and was used for the 30 Hz cadence, the screen flow and the HUD fit; the measurements that need a run (a calibrated launch for speed, a restart) wait for a time slot (guardrail 1b).
- Sound has never been heard by the author or the agents: every statement about it is a number measured on a rendered file.
- The engine recordings are decoded and a grain engine exists, but the slice still plays a stand-in engine; the player's `.tonic` file is not yet loaded.
- The AI does not avoid other cars; and in the crash machine no state exits by itself (only the reset `0x8c9270` or the rewind restore `0x8c8490` leave it), which is read from the code and has not been compared with a live crash (`docs/36`, chapter 6b).
- The user must confirm decisions C11 and C12, and run the cases that need real hardware: a 144 Hz monitor, a hybrid laptop, a real pad on the settings screen, a touch device.
