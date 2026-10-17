# Chapter 0 — Foreword: how this review was made, and how far it can be trusted

**The question.** A 2010 game engine is read from the inside, without its source code and without ever starting it. What does such a reading
consist of, what does it prove, what can it not prove, and how does a reader tell the two apart on every page that follows?

This chapter answers before the other chapters rely on the answer: the method (§1), the limits and the rules the work kept to (§2), the certainty
tags and the way a number earns one (§3), the conventions of the text (§4), provenance (§5), a map of the chapters (§6), then what is not known
about the method itself (§7). **[obs]** marks point to
[`specs/checks/check_chapters_0_15_16_17.py`](../../specs/checks/check_chapters_0_15_16_17.py) or to the checks that chapter 17 lists; **[inf]**
is an inference; **[?]** an unknown; **[ctx]** is general historical knowledge, never measured here.

## Summary

| Question | Answer | Mark |
|---|---|---|
| What was analysed? | one Windows executable (`SplitSecond.exe`, 14,004,224 bytes, linked 2010-05-05) and the data files of the same installation | [obs] |
| How? | by reading the file on disk: tables exported from a disassembler, a byte-level scan of the code, parsers for the data formats; the game was **never started** | provenance |
| Is the code readable as shipped? | yes: `.text` has an entropy of about 6.6 bits per byte, ordinary x86 code; the protection wraps the entry point but does not encrypt the code section | [obs] |
| What makes a statement `[obs]`? | a check in `specs/checks/` that measures it on the whole corpus and passes | rule |
| What is the text *not*? | not the original source, not a record of run-time behaviour, not a statement about what the studio intended | rule |
| Who wrote it? | Claude, an AI assistant, under the direction of a human who set the goals, took the decisions and reviewed the results | provenance |

---

## 1. The method

Three sources feed every chapter, in this order of trust.

1. **The bytes.** The executable and the 42 archives (`.ark`) are read directly. The archives are decoded by a Rust reader (`ssark`); the formats inside
   (`IRDS`, `RDHS`, `r0108`, Havok packfiles, `.params`) by parsers that are themselves checked against the whole corpus.
2. **Exports from a disassembler.** One analysis session produced tables kept under `analysis/`: 45,679 functions (`functions.tsv`), 100,414 call edges
   (`calls.tsv`), 25,005 strings with their reference sites (`strings.tsv`) and the run-time type information (`rtti-all.txt`). These tables are a
   *starting point*: they are blind to tail jumps, to code outside the function list, and to calls through virtual tables (chapter 17, family 2 of the
   mistakes).
3. **Targeted reading.** A function that matters is read as disassembly (never only as decompiler output) and, when needed, replayed in a check.

```mermaid
flowchart LR
    EXE["SplitSecond.exe<br/>and the .ark archives"] --> EXP["Exports<br/>functions, calls, strings, RTTI"]
    EXE --> RAW["Raw reads<br/>byte scans, disassembly windows"]
    EXP --> H["Hypothesis<br/>one testable sentence"]
    RAW --> H
    H --> CH["Check in specs/checks/<br/>measures the whole corpus"]
    CH -->|"fails"| FIX["Correct the hypothesis<br/>never the check"]
    FIX --> H
    CH -->|"passes"| DOC["Chapter text<br/>claim tagged [obs]"]
    DOC --> MIS["Mistakes log<br/>docs/mistakes.md"]
```

The working rule is the one of `docs/20` and `specs/README.md`: **a check is written first and run, and the text that relies on it comes after**. A
check that fails is information; it corrects the hypothesis. Weakening a check to make it pass is the one move the method forbids, and the log of mistakes
(chapter 17) records every time a label was found stronger than the code behind it.

## 2. Limits, and the rules the work kept to

### 2.1 Static analysis only
The game was never launched during this work, and no process of the game was inspected, dumped or debugged. Everything stated about run-time
behaviour is therefore an inference from code and data. Typical consequences, all visible in the chapters: a value read from a heap object at run time
is **[?]**; a function that appears never to be called is "not reached by a direct call" and nothing stronger (chapters 9 and 12 each found a function
reached only through a tail jump or a callback); a data file that the code never names may still be loaded under a name built at run time.

### 2.2 The protection
**[obs]** The executable has a `.secu` section of 0x4a90 bytes and its entry point (`0x118f150`) lies inside it: the file is wrapped in SecuROM. The
`.text` section, by contrast, has an entropy of 6.57 bits per byte, which is the range of ordinary compiled x86 code, and it is disassembled as is. The
work **did not remove the protection and did not dump a running process** to recover code (a rule; `docs/05` records a proposal that was withdrawn). Whether the
protection patches the code at run time cannot be known from the file on disk: **[?]**. The entry point of the shipped file is therefore not the entry
point of the game code (`digs.md`, E12).

### 2.3 Scope and handling
- The installation is read-only for the work (a rule, not measured). **[obs]** Extracted data stays under `out/`, which the version-control repository never
  tracks, and the repository has no remote (`check_git_safety.py`). Nothing from the game is published by this project.
- Only the executable and the data are analysed. The middleware libraries (Havok, FMOD, Scaleform, Quazal, Bink) are examined as they appear
  *inside* the executable or as files in the installation; their sources were not consulted.
- The tools are a disassembler session driven through an MCP server, `objdump`, a Python disassembly library, the project's own scripts and a Rust
  workspace. They were set up by the human before the analysis started (`docs/06`).

### 2.4 What a chapter cannot give
A static reading does not tell **why** the studio chose something, and it does not tell **how well** something works. When a chapter says "the original
does X", it means "the shipped code, read as written, does X", and the sentence stays at `[obs]` only if a check pins it. Intent is `[inf]` at best.

## 3. Certainty tags

| Tag | Meaning | What it requires |
|---|---|---|
| **[obs]** | measured | a check in `specs/checks/` that passes and measures the claim on all the relevant data |
| **[inf]** | inferred | an argument from observations, stated, with the observations cited |
| **[?]** | unknown | listed again in the chapter's "What is not known yet" |
| **[ctx]** | context | general historical knowledge, never measured here; **[ctx?]** when uncertain; used only in period sidebars |

Two practices keep the tags honest. First, a chapter's check is named in its "Checks that lock this chapter's numbers" section, and the last
sentence of that section lists what has *no* check. Second, a number is always accompanied by its scope: a count from `strings.tsv` is a count of the
string list, not of the file, and a reachability result is a bound, not a fact (mistakes 109, 119).

## 4. Conventions of the text

- **Addresses** are virtual addresses in the loaded image (image base `0x400000`) written `0x4b2670`. `FUN_xxxxxxxx` names are the names the disassembler
  invented; a real name appears only when run-time type information or a message string gives one.
- **Excerpts** of code are labelled *disassembler output* or *decompiler output*: they are never the original source.
- **Numbers** use a comma for thousands (`37,113`); ranges and sizes are in hexadecimal when they are addresses or offsets.
- **Chapters** are `docs/review/NN-name.md`; `docs/NN-name.md` are the working notes of the project (the numbering is independent). A reference such as
  "chapter 9, §4" is a section of a chapter; "`docs/21` (C6)" is an entry of the decision registry.
- **Checks** are named `check_<topic>.py`; the run is `specs/run.sh`.
- **Period sidebars** ("Dig") are off the main thread: one measured dated fact plus at most one sentence of context (`docs/review/digs.md`).
- **The port** means the Rust reimplementation being built beside the analysis; "the original" means the shipped Windows build.
- **Voice**: impersonal. Where an actor matters, the text writes "the analysis", "the agent" or "Claude".

## 5. Provenance

This review is written by Claude, an AI assistant made by Anthropic, under the direction of a human. The human set the goal (a faithful and documented
reimplementation of Split/Second in Rust, for personal use, with recent controllers, arbitrary resolutions, a level editor and a browser build), fixed
the guardrails of §2, asked for the checks-before-code rule and for the review itself, and could be asked questions (`docs/QUESTIONS.md`). The
decisions taken along the way are recorded in the decision registry (`docs/21`). Claude carried out the analysis, wrote the checks and the text, and kept the log of its own errors. Several agents worked in parallel on
separate chapters under a supervisor file (`SUPERVISOR.md`); their chapters were merged by the supervisor.

Two consequences follow for a reader.

- **The text has not been independently verified.** Every `[obs]` is backed by a check, but the checks were written by the same author as the text; an
  assumption shared by both would survive. The log of mistakes shows that this has happened: figures written from memory, labels stronger than their
  code, a window of disassembly cut short. The method catches these by cross-checking, not by external review.
- **The tone is that of a log kept by the author**, not that of a studio document. Dead ends are kept because they are part of the evidence.

## 6. Map of the chapters

| No. | Chapter | State when this was written |
|---|---|---|
| 0 | this foreword | written |
| 1 | [Overview](01-overview.md) | written |
| 2 | [Data and archives](02-data-and-archives.md) | written |
| 3 | [Startup and main loop](03-main-loop.md) | written |
| 4 | [Rendering](04-rendering.md) | written |
| 5 | [Physics: Havok and its layer](05-physics.md) | written |
| 6 | [Driving and collisions](06-driving-and-collisions.md) | written |
| 7 | [Powerplays, Nemesis and rewind](07-powerplays-and-rewind.md) | written |
| 8 | [Artificial intelligence](08-ai.md) | written |
| 9 | [Audio](09-audio.md) | written |
| 10 | [Interface](10-interface.md) | written |
| 11 | [Network](11-network.md) | written |
| 12 | [Memory, tasks and streams](12-memory-and-streaming.md) | written |
| 13 | [Internal tools](13-internal-tools.md) | written |
| 14 | [The middlewares](14-middleware.md) | written |
| 15 | [Platforms and console legacy](15-platforms.md) | written |
| 16 | [What the port learned](16-what-the-port-learned.md) | written |
| 17 | [Annexes](17-annexes.md) | written |

All eighteen chapters are written. An editorial pass over the whole set (chapters 0 to 17) reconciled the figures that two chapters measured differently (the Scaleform and Quazal zones of chapters 10 and 11 now point to chapter 14, which holds the disjoint zones), closed the open questions of chapter 3 that later chapters answered, and added `check_review_links.py` for the links and the chapter map.

Suggested order: chapter 3 first (the thread that ties the others together), then 5 and 7 (the simulation), 4 (what is drawn), 9, 10, 11 and 12
(the services around the loop), 13 (the tuning data), 15 (what the platforms left behind) and 16 (what the work taught). Chapter 17 is for
reference.

## 7. What is not known yet
- **[?]** Whether the protection alters the code or the data at run time; the work cannot tell from the file.
- **[?]** The behaviour of any path that depends on a value only the running game holds: heap contents, thread timing, the machine configuration.
- **[?]** The residual share of errors shared by a check and its text (§5). The mistakes log measures the errors that were caught, not those that were not.
- **[?]** Whether the other installation layouts (other regions, other patch levels) differ from this one: a single installation was analysed.
- **[?]** The editorial pass found two figures that stay unreconciled between chapters: 66 % (chapter 10) against 70 % (chapter 14) for the reached share of Scaleform, and 272 against 288 Havok classes (chapters 5 and 14). Both come from different counting rules and the gap is not itemised.

## 8. Checks that lock this chapter's numbers
[`specs/checks/check_chapters_0_15_16_17.py`](../../specs/checks/check_chapters_0_15_16_17.py) (foreword section): the size of the executable and its
six sections, the entry point inside `.secu`, the entropy of `.text`, the row counts of the three export tables, the 42 archives, and the existence of
every chapter and check the text names. The link date and the git-safety facts are locked by `check_dating.py` and `check_git_safety.py`. The
description of who wrote the review, the guardrails of §2.3 and everything marked **[inf]** or **[?]** have no check.

## 9. Mistakes made on the way
See `docs/mistakes.md` and chapter 17 (the mistakes index by family). No mistake specific to this chapter was logged.
