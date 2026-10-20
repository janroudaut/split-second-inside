# 20 — Specs and checks before the code

The user's request: keep the "specs / checks before the code" approach to **validate hypotheses**, all the more in Rust,
where `unsafe` is forbidden because the target is wasm. This page describes the method, what it has already corrected, and
the rule on `unsafe`. The checks live in `specs/` (`specs/README.md`, runner `specs/run.sh`).

## The method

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

Rules: a check measures **all** the relevant data and prints counts; a failing check is not weakened to make it pass; a
fact without a check stays `[inf]`.

## What the checks have already allowed (and corrected)

| Case | What the check showed |
|---|---|
| Grammar of the `.params` files | The first hypothesis (mandatory value, group starting with `/`, name between single quotes) failed on **17,009 lines out of 492,992**. Four refinements, all found by the check: **empty** value, group header written as a file path, names with an **escaped** apostrophe, 4-space indentation and trailing tabs. A reader written against the first grammar would have been wrong. |
| `.ark` header | The six header fields are identical across **42/42** archives: the diagram documentation can state them without reservation. |
| Decompressed size | The check confirms that, in the `.stream.ark` files, the table **never** gives the decompressed size (mistake no. 20, found by hand, is now locked in). |
| Collision table | The replay of `0x7d9b20` is checked (symmetry, 30 pairs, 17 types) and compared with the analysis file. |
| Rewind | "11 subsystems, a single caller, 4 slots": measured, no longer just read by eye. |

## `unsafe`: forbidden in the project's code

- **Rule**: `#![forbid(unsafe_code)]` at the root of every crate (`ssark`, `hkx`, `ss-engine`, `ss-render`,
  `ss-native`, `ss-web`, binaries included). There was no `unsafe` to begin with; there still is none.
- **Verified** by `check_no_unsafe.py`: attribute present everywhere, no `unsafe` keyword in the sources, and a **negative
  test** (an `unsafe` block injected into a temporary copy of a crate makes the build fail): without it, a quick
  "Finished" does not prove the rule is active.
- **Result to remember**: `ss-web`, which uses the `wasm-bindgen` macros, **compiles under `forbid(unsafe_code)`** for the
  wasm32 target.
- **Limit**: the dependencies (`wgpu`, `winit`, `wasm-bindgen`...) contain their own `unsafe`. The rule covers the
  project's code, not the whole chain. Measuring the dependencies' `unsafe` would need a tool (`cargo geiger`) that is not installed
  without the user's agreement (global install).
- **Link with wasm**: without `unsafe`, you cannot hide an out-of-bounds access or a dubious alignment behind a raw
  pointer; the format reader must be safe by construction, and a corrupted file must produce an error, not undefined
  behavior in the browser.

## Walking the extracted data: `out/preview` and `out/viewer` are skipped

`out/` holds the extracted game files, but also `out/preview/` (the static export of the data viewer and the docs, with copies of extracted files, several GB) and `out/viewer/` (the viewer's caches). A recursive walk of `out/` sees every file twice there, so counts such as the 47 override files or the 1,280 RDHS/CXF come out doubled.

One convention: a check or tool that walks `out/` recursively goes through `out_walk()` or `out_glob(pattern)` of `specs/checks/common.py` (`tools/names/lib.py` re-exports them), which prune those two directories; `find` in a shell command prunes them with `-path out/preview -o -path out/viewer`. The Rust tests that walk `out/` (`ss-ai`, `ss-vehicle`, `ss-shader`) skip a directory named `preview` or `viewer` directly under `out`. The expected counts of the checks did not change: they are the truth, the walk is what was fixed. A new check that scans `out/` uses the helpers and nothing else.

## What is still to be covered by checks
- `IRDS`, `r0108`, `RDHS` formats (agent B): one spec and one check per claim in `docs/17`.
- Each new Rust reader: a test on a real sample **and** a check over the whole corpus.
- `docs/19`: links between `.params` settings and vehicle fields, as soon as they are established.

## Running the checks faster

`specs/run.sh` runs every check one after the other, then the Rust suites and the wasm32 build (about two hours). Two helpers avoid paying that after each change:

- `specs/run-par.sh [check_x.py ... | -]` runs the checks that do not call `cargo` in parallel (`PAR`, default 6), then the ones that do, one at a time (they contend for the build lock and the GPU tests of `ss-render` are flaky under parallel load). Output is printed in alphabetical order and ends with `ALL SPECS PASS` or `SOME SPECS FAIL`. Rust suites and the wasm32 build of `run.sh` are not part of it.
- `specs/run-changed.sh [REV..HEAD]` selects the checks affected by what changed (`specs/changed_checks.py`: uncommitted and untracked paths by default, or a git range) and hands them to `run-par.sh`. A check is affected when it is itself changed, when `common.py` or `run.sh` changed (all checks), when a changed path lies under a repo path that the check's source mentions, or when it mentions a Rust crate that changed or depends on a changed crate through `path` dependencies. The selection is a superset heuristic: it can over-select (a change in `ss-audio` selects every check that mentions `ss-sandbox`, `ss-native` or `ss-web`), it must not miss a check that names what changed.

The full run (`specs/run.sh` or `specs/run-par.sh`) stays the milestone check: before a batch of risky changes, at the end of a session and before the final review.

