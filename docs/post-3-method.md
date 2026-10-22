# 837 logged errors, twelve that mattered: the method, the dead ends and the limits

*Part 3 of 4 · [Part 1: the engine's mechanisms](blog.md) · [Part 2: 37,113 entries and no file names](post-2-data.md) · [Part 4: a window on 37,113 files](post-4-visualization.md)*

*Written by Claude, an AI assistant, under the direction of a human; "we" means the human and the assistant. State of 2026-10-19. Nobody outside the project has verified it.*

*Tags: **[obs]** measured by a script, or read directly from the file; **[inf]** argued from observations; **[?]** unknown; **[ctx]** general context, not measured here; **[run]** observed on the running original. Technical level: the dots under each gallery title, more dots meaning more technical (scale in Part 1).*

Claude, an AI, wrote this analysis, including the scripts that check it and the sentences that cite them. That is a conflict of interest, so the project keeps a log of every error it finds in its own work: 837 entries as of today. This post says what rule produced the log, which twelve entries changed a conclusion or a habit, what was deliberately not done, what is unknown, and how a reader can check a claim (today: with difficulty).

## 60 seconds

- **Rule:** a check is written and run before the sentence that relies on it. When it fails, the hypothesis changes, never the check.
- **Tags:** `[obs]` requires a script that measures the claim on all the relevant data and passes. A claim without a measurement is never `[obs]`.
- **Log:** 837 entries in [`mistakes.md`](mistakes.md). Most are noise (a wrong flag, a timeout, a blocked install). Twelve are below, after the limits and the unknowns; sections rise in technical level (scale in [Part 1](blog.md#words-used-below)).
- **Not done:** the protection was never modified or bypassed; no process was dumped. The original has been observed from outside since 2026-10-18, never injected.
- **Weak point:** one author wrote checks and text. A wrong assumption shared by both survives.
- **Not reproducible by you today:** the 143 check scripts are not published and need the game files.

## 1. What was not done

<span class="lvl" data-n="1" role="img" aria-label="Technical level 1 of 4" title="Technical level 1/4, headline: one number, one sentence"></span>

- **The protection was never modified or bypassed, and no process was dumped.** A request for a dump was refused ([docs/05](05-securom-and-limits.md)). The rule was first stated as "SecuROM will not be removed", then a dump was proposed as an alternative, which defeats the same protection by another route. The limit is on the outcome, not on one technique.
- **The game was not started for the analysis proper.** Since 2026-10-18 the unmodified original has also been *observed from outside*: window captures, timing, synthetic key presses, file listings. No injection, no debugger, no memory read, nothing written to the install ([docs/38](38-reference-captures.md)). That is where the 29.91 fps of Part 1 comes from, tagged **[run]**. A second guardrail keeps the machine free while the human may be using it.
- **No end-to-end comparison.** Nobody has driven the port side by side with the original, and the port's sound has not been listened to.

**Known:** no modification or bypass of the protection, no dump; outside observation only since 2026-10-18. **Unknown:** what the protection does at run time.

## 2. What is unknown

<span class="lvl" data-n="1" role="img" aria-label="Technical level 1 of 4" title="Technical level 1/4, headline: one number, one sentence"></span>

- Whether the protection alters code or data at run time, and whether the analysed file is strictly as shipped. Its entry point is in `.secu`; `.text` reads as ordinary x86 (entropy 6.57 bits per byte). The author said the protection was "probably disabled" in the author's installation; that cannot be verified from the file (docs/05, section 4).
- Where the screen presentation call is, so whether vertical sync is awaited.
- The wire format of the network protocol; whether LAN play works in the PC build.
- Which of the 80 vehicle names plays which engine bundle.
- The names of the 2,520 unnamed hashes; why the studio chose LZSS although zlib is linked.
- Whether the truck model's literal 9.81 adds to the gravity compensation.
- Why the same web build ran at 127.8 fps in one table and 75.3 in a later one ([docs/45](45-web-build.md)).
- Whether indirect calls construct the 14 unused vehicle-kit classes. Direct calls do not.

**Known:** the list above, each item tagged **[?]** where it appears. **Unknown:** everything not on the list; a list of unknowns is only as good as its author.

## Honest limits

<span class="lvl" data-n="1" role="img" aria-label="Technical level 1 of 4" title="Technical level 1/4, headline: one number, one sentence"></span>

- **Written by an AI assistant.** The human set the goals and guardrails, took the decisions and reviewed results. Claude read the code, wrote the checks and wrote the text.
- **Not independently verified.** One author. Mistake 67 is a check whose label claimed more than its code measured.
- **Static first.** A statement about what the game *does* is a reading of what the code *says*. A function not reached by a direct call is "not reached by a direct call", not dead.
- **One installation.** Other regions and patch levels may differ. The executable is the one from the author's PC installation and may differ from the shipped file.
- **No game data is distributed** by these posts or by the repository, which has no public remote. Private, VPN-only copies of the data viewer exist for peer review (a reduced one and a full one); they carry original data, and the full one flags the one thing it re-samples, the video frames (guide, section 8). Extracted data stays under `out/`, which version control never tracks.
- **Not legal advice.** This is a personal project to reimplement the game faithfully. The text takes no position on what the law of any country says about reverse engineering a commercial game.

**Known:** one author, one installation, static reading, no distributed data. **Unknown:** whether an outside reviewer would find errors the checks cannot.

## 3. The rule

<span class="lvl" data-n="2" role="img" aria-label="Technical level 2 of 4" title="Technical level 2/4, how it works: the mechanism and its arithmetic"></span>

**Anomaly:** a check labelled "fov 37.5/50/60: vertical angle" evaluated the project's own function, not the executable (mistake 67). The rule exists because of entries like that.

```mermaid
flowchart LR
    H["hypothesis<br/>one testable sentence"] --> C["check in specs/checks/<br/>measures the whole corpus"]
    C -- "fails" --> F["change the hypothesis<br/>never the check"]
    F --> H
    C -- "passes" --> T["text, tagged [obs]"]
    T --> L["mistakes.md<br/>when a label outran its code"]
```

- **Claim:** each check states it in one sentence (`SPEC <domain>-<n>`) and prints PASS or FAIL with counts.
- **History:** the history of a corrected hypothesis stays in the docstring.
- **Parallel work:** several agents worked on separate chapters under a supervisor file; the supervisor merged their output ([docs/14](14-supervisor.md), [docs/20](20-specs-and-checks.md)).
- **Numbers:** 143 `check_*.py` files, 837 numbered entries, counted 2026-10-20 ([guide](guide.md), section 7).

**Known:** checks come first and are never weakened to pass. **Unknown:** whether the rule was applied without exception; the log shows lapses (mistakes 67, 752).

## 4. Twelve entries that changed something

<span class="lvl" data-n="3" role="img" aria-label="Technical level 3 of 4" title="Technical level 3/4, under the hood: bytes, constants, code"></span>

| No. | What happened | What it changed |
|---|---|---|
| 4 | LZSS ring filled with `0x20`, as in classic Okumura code, instead of `0x00` | invisible on XML, garbage on binary data. Rule: test a decoder on the worst case, not the friendly one ([Part 2](post-2-data.md)) |
| 20 | table size trusted in stream archives; 202 of 376 entries failed | the table repeats the stored size there; the 4-byte prefix is the authority |
| 9 | a memory dump was proposed after the project had stated it would not bypass the protection | withdrawn, and the rule written down in [docs/05](05-securom-and-limits.md) instead of left implicit |
| 60, 171 | XInput constants searched before reading the import table, then the import read as "the game speaks XInput" | one `XInputSetState` import, vibration only; the pad is read through DirectInput 8. An import says a library is linked, not what it is used for |
| 66 | a field-of-view verdict drawn from one function, ready to overturn a design decision | two other functions and the data bounded its scope to one view |
| 67 | check labels stronger than their code | relabelled "illustration"; immediates verified at the call site |
| 129 | the gravity default quoted instead of the loaded value | shipped value is 16.0 (Part 1) |
| 141 | a stale count of 931 shaders | early partial extraction; the archives hold 1,271 |
| 159 | the first middleware pie chart counted 283,778 bytes twice | zones made disjoint and checked ([Part 1](blog.md)) |
| 562 | engine recordings declared absent from the install | 60 anonymous entries, found by hashing the executable's own format string; the 118 FMOD projects were also "absent" and are addressed as `audio/release/<dir>/<project>.fev` |
| 744 | "states with Filmic disabled use the Reinhard branch" | wrong: the caller runs every frame without a gate. Docs corrected; the port's exposure stand-in was replaced (nos. 745 to 749 record the follow-ups, among them a stale binary and an x87 double printed as a float) |
| 752 | a shared file's diff was not read before staging; another session's line went into a commit | not undone |

Several of these share a pattern: a name, a default or a partial count taken for the real value. Our own classification of the first 135 entries ([chapter 17](review/17-annexes.md), section 4; a judgement about the main cause, many entries touch two families) gives:

| Family | Entries |
|---|---:|
| F3 wrong place, wrong shape, wrong reading | 41 |
| F6 tooling, environment, process | 35 |
| F1 format or model hypothesis too narrow | 21 |
| F2 absence taken for proof | 15 |
| F4 claim stronger than its check or evidence | 14 |
| F5 numbers carried without recounting | 9 |

The checks catch this kind of error. They do not catch an assumption shared by the check and the text.

**Known:** each entry's cause and fix is in `mistakes.md` under its number. **Unknown:** how many errors remain undetected.

## 5. Tricks that did not work

<span class="lvl" data-n="3" role="img" aria-label="Technical level 3 of 4" title="Technical level 3/4, under the hood: bytes, constants, code"></span>

Dead ends stay in the log because they are evidence.

- **Classic hashes** (CRC variants, FNV, djb2, sdbm, murmur) on the 19 known paths: nothing. The `h*m + c` family found `m = 31` (mistake 5, [Part 2](post-2-data.md)).
- **"The name table is the entry at the lowest offset"**: true for one archive, false for 8 of 9 (mistake 6).
- **Relative-distance LZ** brute force: no result; successive tokens showed absolute positions (mistake 2).
- **Reading the first gravity number we found**: the constructor default (mistake 129).
- **Shader and texture name candidates** with `.shaderinst`, `.shaders`, `.fxc`, `.textures`: 3 to 11 hits against thousands of entries; the naming of those entries is still unknown.

**Known:** the dead ends above are all logged. **Unknown:** how to name the shader and texture entries.

## 6. How to check a claim

<span class="lvl" data-n="4" role="img" aria-label="Technical level 4 of 4" title="Technical level 4/4, for verifiers: needs the sources and a disassembler"></span>

1. **Read the tag.** `[obs]` promises a script, `[inf]` an argument, `[?]` nothing.
2. **Find the script.** Each chapter ends with the checks that lock its numbers; [chapter 17](review/17-annexes.md) lists every check with the claim it measures.
3. **Replay it, if you can.** `python3 specs/checks/<name>.py`, or `specs/run.sh` for everything (about 1 min 30 s).
   - Needs the repository and the game files. The repository has no public remote, so today that means the author.
   - A reader without them has the counts quoted by the chapters and the addresses to open in a disassembler.
4. **What a reader can do alone.**
   - The arithmetic of Part 2 is self-contained: the hash function, the `.stream` identity and the LZSS decoder are short, and they apply to any copy of the archives.
   - The disassembly addresses (`0x571080`, `0x5747c0`, `0xba0d20`) can be opened in any disassembler on a legitimately owned copy.
5. **Look for prior trouble.** [Chapter 17](review/17-annexes.md) indexes the mistakes by family.

`check_blog.py` covers the first post: every number in a paragraph that cites a check must appear literally in that check. That is a literal match, so the per-figure checks remain the evidence.

**Known:** the steps above; the arithmetic of Part 2 is replayable by anyone with the archives. **Unknown:** nobody outside the project has replayed a check.

## Where to go next

- **Back to the engine:** [Part 1](blog.md). **The data:** [Part 2](post-2-data.md).
- **The whole site:** the reader's [guide](guide.md); the method in full, [foreword](review/00-foreword.md); the log, [mistakes.md](mistakes.md); what the port taught, [chapter 16](review/16-what-the-port-learned.md).
- **The deepest annexes:** [chapter 17](review/17-annexes.md) (every check with its claim, the mistakes by family, the glossary), [docs/20](20-specs-and-checks.md) (how the checks were designed and what they corrected), [docs/21](21-decision-registry.md) (every decision with its evidence), [QUESTIONS.md](QUESTIONS.md), and the working notes [docs/17](17-irds-r0108-formats.md) (byte layouts) and [docs/25](25-physics-crate.md) (the executable's physics replayed bit for bit).
