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
| How much Rust exists? | six crates, about 2,000 lines and two dozen unit tests when last counted: two readers, a skeleton, the original input pipeline and the view math; not an engine | [obs] |
| Is there `unsafe`? | none in the project's own code: every crate root carries `#![forbid(unsafe_code)]`, and a negative test proves the attribute bites | [obs] |
| Does the code compile for the browser? | yes, to `wasm32-unknown-unknown`, including the crate that uses the `wasm-bindgen` macros | [obs] |
| Has it run in a browser? | no; the test of the web crate was never done (`docs/18`, `docs/21` C2) | stated in the notes |
| Does the core stay free of files, threads and clocks? | yes: no `std::fs`, `std::thread`, `Instant::now` or `SystemTime` in the two core crates | [obs] |
| Did checks-before-code change results? | yes, repeatedly; the log had 135 entries when this was written and 14 of them are claims found stronger than the check or evidence behind them | [obs] |
| Did early plans turn out wrong? | yes, at least four: the gamepad API (XInput vs DirectInput), the FOV convention, the active status of the Havok vehicle kit, the shader count | [obs] |
| What is the largest gap? | nothing is drawn from game data, nothing is simulated, and the resolution goal is a plan, not code; the controller goal has its core but no host binding (`docs/18`) | stated in the notes |

---

## 1. The workspace and the `unsafe` rule

### 1.1 What exists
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

The browser build has never been run. The `wasm-bindgen` command-line tool was installed inside the project (`ss/.tools/`, decision C2 in
`docs/21`) and the test in a local Chromium was still to do when this was written; the web crate is verified at compile time only. **[?]** Anything
about performance, WebGPU availability and the File System Access API in practice is untested.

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
original first. **[?]** The binding of this pipeline to a host gamepad API (`gilrs`, `docs/18` §7.1) is not written.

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

`docs/21` records the answers to the questions the agents raised (six from the Rust agent, six from the formats agent, plus two decisions of the user). **[obs]** The table has 16
entries.

| Status | Entries | Count |
|---|---|---|
| decided | C1 (no synchronous `Storage`), C3 (colour chain, values to finish), C4 (FOV), C5 (no direct `ss-render` to `ssark` link), C7 (accept as many pads as possible), C8 (virtual controller on touch devices), C9 (display rates above 30 fps), C10 (graphics adapter selection) | 6 |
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
At the time of writing, the backlog still held as undone (`SUPERVISOR.md`): the host binding of the input pipeline (`gilrs`), the full set of
resolution-independent render targets (only the depth target follows the surface so far), the middleware usage analysis (`docs/22` is a plan), the physics and audio rewrites, the level editor, and any rendering of game data. The
web crate has not run in a browser, the native window start is intermittent under WSLg, and no screenshot of a drawn frame exists. These are the honest limits of
the claim "the port learned" in the title: the port has so far learned from the *analysis* much more than the analysis has learned from the port, the input module being the exception.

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

## 7. What is not known yet
- **[?]** Whether the readers are robust to damaged input: neither was fuzzed.
- **[?]** The `unsafe` content of the dependency chain; the tool that would measure it was not installed.
- **[?]** Whether the browser path performs: no browser run, no memory or time measurement.
- **[?]** The share of mistakes that neither the checks nor the second readings caught (chapter 0, §7).
- **[?]** How much of the physics behaviour a `rapier`-style rewrite can reproduce: the original uses a Havok 5.5 world plus an in-house layer (chapter 5), and no
  comparison was attempted.
- **[?]** The remainders of the registry: the IRDS and material keys (B1), the reader of the variant B prefix (B3), 8 float16-outlier meshes (B6).

## 8. Checks that lock this chapter's numbers
[`specs/checks/check_chapters_0_15_16_17.py`](../../specs/checks/check_chapters_0_15_16_17.py) (port section): the six crates and their line and test
counts, `forbid(unsafe_code)` at every crate root, the absence of `std::fs`, `std::thread`, `Instant::now` and `SystemTime` in the two core crates, the 12
entries and statuses of the decision registry, the family partition of the 135 entries and its counts (the table in §5.2 and the pie chart), and the
existence of every check and document the text names. Reused without re-measuring: `check_no_unsafe.py` (the rule and its negative test),
`check_ark_decode.py`, `check_params_format.py`, `check_vehicle_registry.py`, `check_havok_usage.py`, `check_ai.py`, `check_render_chain.py`,
`check_cxf_links.py`. The classification of each mistake into a family is a judgement and has no check beyond the partition; the browser, the
rendered triangle and the plans of §5.3 are not locked.

## 9. Mistakes made on the way
See `docs/mistakes.md` and chapter 17. Entries for the supervisor to log: the plan that rested on an import table read too quickly (XInput) is mistake 60;
this chapter's own first draft quoted "about 1,500 lines" before the line count was measured, so the check bounds it.
