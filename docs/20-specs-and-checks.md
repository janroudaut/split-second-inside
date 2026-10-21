# 20 — Specs and checks before the code: when the only ground truth is the data

**The constraint.** There is no source code to compare against, only a 2010 executable and 6.9 GB of data. Every claim about a format or a behaviour is a hypothesis until something measures it, and a Rust reader written on an untested hypothesis fails late and quietly. The user asked to keep the "specs / checks before the code" approach to **validate hypotheses**, all the more in Rust, where `unsafe` is forbidden because the target is wasm. **How do you make a hypothesis cheap to kill, and what does that rule out?**

> Provenance: written by Claude under human direction. Tags: **[obs]** measured (a check is named), **[inf]** inferred, **[?]** unknown, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). The checks live in `specs/` (`specs/README.md`, runner `specs/run.sh`); the decisions they feed are in [21](21-decision-registry.md).

## 1. The method: one sentence, one check, one verdict

```mermaid
flowchart LR
    H["Hypothesis<br/>about a format or a behavior"] --> S["Spec: one testable sentence<br/>in a check's docstring"]
    S --> C["Executable check<br/>measures on all the data"]
    C --> R{"result"}
    R -->|"FAIL"| F["Fix the hypothesis<br/>record the history in the docstring"]
    F --> S
    R -->|"PASS"| M["Mark [obs] in the docs<br/>only then write or keep the code"]
    M --> T["Rust test on a real sample<br/>+ specs/run.sh before any merge"]
```

Three rules hold the method together. A check measures **all** the relevant data and prints counts. A failing check is not weakened to make it pass. A fact without a check stays `[inf]`. **[inf]** The third rule is what gives the **[obs]** tag its meaning in the other notes.

## 2. What the checks have already corrected

| Case | What the check showed |
|---|---|
| Grammar of the `.params` files | The first hypothesis (mandatory value, group starting with `/`, name between single quotes) failed on **17,009 lines out of 492,992**. Four refinements, all found by the check: **empty** value, group header written as a file path, names with an **escaped** apostrophe, 4-space indentation and trailing tabs. A reader written against the first grammar would have been wrong. |
| `.ark` header | The six header fields are identical across **42/42** archives: the diagram documentation can state them without reservation. |
| Decompressed size | The check confirms that, in the `.stream.ark` files, the table **never** gives the decompressed size (mistake no. 20, found by hand, is now locked in). |
| Collision table | The replay of `0x7d9b20` is checked (symmetry, 30 pairs, 17 types) and compared with the analysis file. |
| Rewind | "11 subsystems, a single caller, 4 slots": measured, no longer just read by eye. |

The first row is the argument for the method. A grammar that holds on the lines one looks at failed on 17,009 of 492,992 lines (about 3.5 %) **[obs]**. The fifth row shows another use of a check: turning a claim read in a disassembly into a counted one. The third row shows a third: a fact found by hand (mistake no. 20) is locked in so it cannot regress.

## 3. `unsafe` is forbidden in the project's code

- **Rule.** `#![forbid(unsafe_code)]` at the root of every crate (`ssark`, `hkx` and every crate of `ss/`, binaries included; the six first were the whole list when this note was written). There was no `unsafe` to begin with; there still is none.
- **Verified** by `check_no_unsafe.py`: the attribute is present everywhere, no `unsafe` keyword appears in the sources, and a **negative test** (an `unsafe` block injected into a temporary copy of a crate makes the build fail) shows the rule is active. Without it, a quick "Finished" does not prove the rule is active **[obs]**.
- **Result to remember.** `ss-web`, which uses the `wasm-bindgen` macros, **compiles under `forbid(unsafe_code)`** for the wasm32 target **[obs]**.
- **Limit.** The dependencies (`wgpu`, `winit`, `wasm-bindgen`...) contain their own `unsafe`. The rule covers the project's code, not the whole chain. Measuring the dependencies' `unsafe` would need a tool (`cargo geiger`) that is not installed without the user's agreement (global install).
- **Link with wasm.** Without `unsafe`, you cannot hide an out-of-bounds access or a dubious alignment behind a raw pointer. The format reader must be safe by construction, and a corrupted file must produce an error, not undefined behavior in the browser.

## 4. What is still to be covered by checks

- `IRDS`, `r0108` and `RDHS` formats: done, one check per claim in [17](17-irds-r0108-formats.md) § 9 (this item was open when the note was written).
- Each new Rust reader: a test on a real sample **and** a check over the whole corpus.
- [19](19-vehicle-collisions.md): links between `.params` settings and vehicle fields, as soon as they are established.

## 5. Walking the extracted data: `out/preview` and `out/viewer` are skipped

`out/` holds the extracted game files, but also `out/preview/` (the static exports of the docs and of the data viewer, `viewer/` reduced and `viewer-full/` full, with copies of extracted files, several GB) and `out/viewer/` (the viewer's caches). A recursive walk of `out/` sees every file twice there, so counts such as the 47 override files or the 1,280 RDHS/CXF come out doubled.

One convention: a check or tool that walks `out/` recursively goes through `out_walk()` or `out_glob(pattern)` of `specs/checks/common.py` (`tools/names/lib.py` re-exports them), which prune those two directories; `find` in a shell command prunes them with `-path out/preview -o -path out/viewer`. The Rust tests that walk `out/` (`ss-ai`, `ss-vehicle`, `ss-shader`) skip a directory named `preview` or `viewer` directly under `out`. The expected counts of the checks did not change: they are the truth, the walk is what was fixed. A new check that scans `out/` uses the helpers and nothing else.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| How is a hypothesis validated? | a one-sentence spec, an executable check over all the data, `[obs]` only on PASS | decision |
| Did the method change a result? | yes: the `.params` grammar failed on 17,009 of 492,992 lines | **[obs]** |
| Is `unsafe` really forbidden? | yes: `check_no_unsafe.py`, with a negative test | **[obs]** |
| Does the rule cover the dependencies? | no: `wgpu`, `winit`, `wasm-bindgen` contain `unsafe` | **[obs]** |

**What is not known yet.** How much `unsafe` the dependency chain contains (needs `cargo geiger`, not installed); the checks for the `IRDS`, `r0108` and `RDHS` claims that remain to be written; the links between `.params` settings and vehicle fields.
