# Reader's guide: how to read this corpus

> Provenance: written by Claude (an AI assistant) under human direction. Figures marked *counted* were counted on the files on 2026-10-19 for this guide (checks, mistakes and diagrams recounted on 2026-10-20) and are **not** pinned by a check; every other figure is quoted with the page (and the tag) where it was established.

This site holds the documentation of a Rust reimplementation of *Split/Second* (2010, PC) and of the reverse engineering that made it possible. It is large: this page says what is in it, how the pieces answer each other, where to start, and how to check a claim.

> 🐰 **Don't know where to start? Go down the rabbit hole.** Open any note and scroll to its end: a map shows the subjects the page touches and the pages that discuss each one most, with the sentences where it comes up. Follow one, then another, and a path bar keeps your steps so you can climb back. [How it works](/guide.md#_3-reading-paths).

## 1. What this is

- **The goal** is a faithful and, above all, documented reimplementation in Rust, for personal use ([`review/00-foreword.md`](review/00-foreword.md) §5, [`21-decision-registry.md`](21-decision-registry.md)). The documentation is the other half of the product.
- **The evidence** is one Windows executable (`SplitSecond.exe`, 14,004,224 bytes, linked 2010-05-05 **[obs]**) and the data of the same install: 42 `.ark` archives holding 37,113 entries **[obs]**. There is no source code. The analysis never started the game; since 2026-10-18 the unmodified original has also been *observed from outside* ([`38-reference-captures.md`](38-reference-captures.md)).
- **Four layers, in the order they were built:**
  1. **Data and formats**: containers, compression, names, file formats ([`02`](02-ark-format.md) to [`10`](10-analysis-export.md), [`16`](16-havok-packfiles.md), [`17`](17-irds-r0108-formats.md)).
  2. **The architecture review**: a Sanglard-style reading of the engine from the inside, as 19 chapters ([`review/00-plan.md`](review/00-plan.md)).
  3. **The port**: working notes [`23`](23-assets-crate.md) to [`50`](50-data-viewer.md) on the Rust crates under `ss/`, and the measurements behind them.
  4. **The proofs**: executable checks in `specs/checks/`, which decide what a page may call *observed*.
- **Beside the text**, a <a href="../viewer/" target="_self">data viewer</a> shows the archives themselves, a [logbook](mistakes.md) records every error and a [register](21-decision-registry.md) records every decision.

## 2. Map of the corpus

```mermaid
flowchart LR
  subgraph ev["Evidence"]
    D[("Game data<br/>42 archives")] --> V["Data viewer"]
    X["Executable<br/>RTTI, disassembly"] --> AN["analysis/ tables"]
    CH["specs/checks<br/>executable proofs"]
  end
  subgraph tx["Text"]
    RV["Review<br/>chapters 0 to 17"]
    WN["Working notes<br/>docs 01 to 50"]
    EN["Entities index"]
  end
  subgraph pt["Port"]
    CR["Rust crates ss/*<br/>ssark, hkx"]
  end
  subgraph lg["Logbook"]
    MS["mistakes.md"]
    DR["Decision register"]
    QS["QUESTIONS.md"]
    SP["Supervisor"]
  end
  D --> CH
  AN --> CH
  CH -->|"locks every [obs]"| RV
  CH -->|"locks every [obs]"| WN
  RV <-->|"cross-links"| WN
  WN --> CR
  CR -->|"Port update sections"| RV
  RV -->|"names cited in the text"| EN
  EN -->|"open the entry"| V
  V -->|"chips: cited in chapter"| RV
  MS -->|"index by family: ch. 17"| RV
  SP --> WN
  DR --> CR
  QS --> DR
```

On this site a reader can follow four kinds of arrow:

| Arrow | Where it shows |
|---|---|
| chapter ↔ working note | links inside the pages; every chapter names the notes it rests on |
| text → viewer | an archive or entry name in a code span opens that resource in the viewer |
| viewer → text | an entry page lists the chapters that cite it ("cited in") |
| both ways | the [Entities](entities.md) page lists every archive and named entry cited in the text, with the chapters that cite it |

## 3. Reading paths

**In 20 minutes: what was found and how far to trust it**

1. [Foreword](review/00-foreword.md): the method, the limits, the tags (§3), and a map of the chapters. Read §2 and §3 and skip the rest.
2. [Overview](review/01-overview.md): the engine in one picture.
3. [Architecture of the original game](15-original-game-architecture.md): the diagrams, one per subsystem.
4. [What the port learned](review/16-what-the-port-learned.md): what the work taught, including where the first readings were wrong.
5. [The blog post](blog.md): the summary, for the narrative.

**In half a day: the engine, subsystem by subsystem**

The foreword's suggested order, with the data side first.

1. [Data and archives](review/02-data-and-archives.md): everything else reads these files. 42 containers, one hash, the names that were recovered.
2. [Startup and main loop](review/03-main-loop.md): the thread that ties the other chapters together.
3. [Physics](review/05-physics.md), [driving and collisions](review/06-driving-and-collisions.md), [powerplays and rewind](review/07-powerplays-and-rewind.md): the simulation.
4. [Rendering](review/04-rendering.md): what is drawn, from the shader schemas to the frame.
5. [Audio](review/09-audio.md), [interface](review/10-interface.md), [network](review/11-network.md), [memory and streaming](review/12-memory-and-streaming.md): the services around the loop.
6. [Internal tools](review/13-internal-tools.md), [platforms](review/15-platforms.md), [middlewares](review/14-middleware.md): what the studio's tooling and the consoles left behind.
7. Then the port: [first lap](39-first-lap.md), [web build](45-web-build.md), [camera crate](27-camera-crate.md).

**By curiosity: down the rabbit hole** (the quickest way in, no plan needed)

At the end of most notes, a 🐰 *Down the rabbit hole* block maps the subjects the page touches (a glossary term, a format, a name that keeps coming back) and where each is discussed most.

1. **Click the 🐰** (top bar, the *Go down* chips under the title, the sticky bar, or the line at the end of the note): a wide **panel** opens with the map of the page, **Overview** first (the page in the middle, its subjects around it, the two best pages for each, with the number of mentions on the right edge). **Paths** lays the same thing out in columns, with a `−` / `+n` badge to fold or unfold the extra pages.
2. **Hover a page** to see where the subject comes up there; in **Paths**, **click a page (its name or its counter)** to unfold it in place: the sections where the subject comes up and the other subjects of that page (click a subject name to unfold all its pages). Click again to fold. Elsewhere, click a page (section titles and the sentence around it). **Click one of those**: the section is read in the lower half of the panel, and the map above moves to that page, so you can pick the next subject and keep digging, without leaving your note. The ← button and the path at the top step back; *Open the page ↗* goes there for real.
3. **By chapter** lays the same subjects along the chapter numbers, to see when in the story a subject appears; **List** is the plain version. Both open the same card.
4. **The path**: a small bar at the bottom right keeps what you went through (👁 marks a section read in the panel, the others are pages); click an earlier step to climb back up, or *End* to stop. Climbing back **keeps the branch you left**: the 🌳 button (panel header or path bar) shows every step of the dive as a tree, and a second dig from an earlier step opens a sibling branch.
5. **Peek at any link without leaving the page**: hover a link to another note (mouse), or **long-press** it (phone, tablet), and a card shows the start of the target section; links inside the card peek in turn. *Open ↗* follows the link, *Dig deeper* continues in the panel. The panel header switches previews on and off.
6. **Cited by** (panel footer) lists the notes that link to the one you are reading; the pills in the sticky bar name the subjects of the section on screen.
7. **Offline**: the *Offline* button in the top bar saves the notes, diagrams and search (about 13 MB) so you can read on a train; the viewer and the game are not part of it.

**To audit one claim**

1. Read the tag on the sentence (section 4). `[obs]` promises a measurement (a named check, or an observation read directly in the file or in a command output, which the note says); `[inf]` promises an argument; `[?]` promises nothing.
2. Find the check: each chapter ends with "Checks that lock this chapter's numbers", and [chapter 17 §3](review/17-annexes.md) lists every check with the claim it measures.
3. Open the data in the <a href="../viewer/" target="_self">viewer</a>: from the [Entities](entities.md) page, or by searching a name or a hash.
4. Look for prior trouble in the same area: [chapter 17 §4](review/17-annexes.md) indexes the mistakes by family, and [`mistakes.md`](mistakes.md) has the full log.

## 4. Certainty tags

The tags are defined in [`review/00-foreword.md`](review/00-foreword.md) §3. The rule that holds the whole corpus together: **a statement is `[obs]` only if it was measured: by a check in `specs/checks/` that passes on all the relevant data (the check is named), or observed directly in the file or in a command output (the working note then says so). A claim without a measurement is never `[obs]`.**

| Tag | Meaning | What it requires |
|---|---|---|
| **[obs]** | measured | a named check in `specs/checks/` that passes on all the relevant data, or a direct observation the note identifies as such |
| **[inf]** | inferred | an argument from observations, stated, with the observations cited |
| **[?]** | unknown | listed again in the chapter's "What is not known yet" |
| **[run]** | observed | the unmodified original was run and observed from outside; used for the reference measurements of [`38`](38-reference-captures.md) and the pages that quote them |
| **[ctx]** | context | general historical knowledge, never measured here; **[ctx?]** when uncertain; only in the period sidebars ([`review/digs.md`](review/digs.md)) |

Counted in `docs/**/*.md` (including the logbook): **[obs]** 2,132, **[inf]** 962, **[?]** 755, **[ctx]** 34, **[ctx?]** 14. A comma or a slash narrows a tag to what it covers: `[obs, replayed]` is observed for the function replayed, `[obs/inf]` splits a sentence between a measured part and an inferred one, `[obs on the strings]` limits the claim to a string scan. Read the first word as the tag and the rest as its scope.

The tags have a limit the foreword states plainly: the checks were written by the same author as the text, so a shared wrong assumption would survive; the log of mistakes shows it has happened ([`review/00-foreword.md`](review/00-foreword.md) §5).

## 5. How to verify a claim

```mermaid
flowchart LR
  S["A sentence tagged [obs]"] --> N["The check named<br/>next to it or at the chapter's end"]
  N --> A["Its docstring:<br/>SPEC domain-n, one sentence"]
  A --> R["It prints PASS/FAIL<br/>with the counts"]
  R --> D["The same data<br/>in the viewer"]
```

- **Names.** Checks are `specs/checks/check_<topic>.py`. A chapter's own check carries its name (`check_chapter2.py` for chapter 2, about 40 s). Each check states its claim in one sentence at the top, `SPEC <domain>-<n>: …`, measures all the relevant data, and prints the counts.
- **Where they are listed.** [Chapter 17 §3](review/17-annexes.md) lists the checks, each with the claim it measures and the chapter it serves (124 files when it was built; 143 `check_*.py` files counted since). [`20-specs-and-checks.md`](20-specs-and-checks.md) describes the method and what the checks corrected.
- **How they run.** Together by `specs/run.sh` (checks, wasm builds, Rust tests, about 1 min 30 s), or one at a time with `python3 specs/checks/<name>.py`. **They cannot run from this site**: they need the game install and the build outputs, which are not published. They are named and described so a claim can be located, not replayed here.
- **A failing check corrects the text, not the other way round.** The checks are never weakened to pass; the history of a corrected hypothesis stays in the docstring ([`20`](20-specs-and-checks.md)).
- **In the viewer.** Most counts can be seen on the data: type counts per archive, the size map, a name or a hash in the search box.

## 6. Vocabulary

Only terms the pages define; the link is the page that establishes each one. A longer glossary is in [chapter 17 §1](review/17-annexes.md).

| Term | In one line | Established in |
|---|---|---|
| **ark** | the game's archive container: 42 files, 4.3 GiB, no file names inside | [`review/02`](review/02-data-and-archives.md) §1–2, [`02`](02-ark-format.md) |
| **path hash** | 32-bit hash of the lower-cased path (`h*31 + c`); the only key an entry has | [`03`](03-names-and-hashes.md), [`review/02`](review/02-data-and-archives.md) §4 |
| **LZSS** | the compression of the entries: byte-oriented, 4,096-byte ring, 12-bit position, 4-bit length | [`review/02`](review/02-data-and-archives.md) §3, [`07`](07-ghidra-confirms-lzss.md) |
| **name recovery** | rebuilding paths from hashes by rules; 24,145 of 26,665 hashes are named | [`review/02`](review/02-data-and-archives.md) §5 |
| **static / stream archives** | static: stored models only; stream (`.stream.ark`): 11 files of streamed data without any magic number | [`review/02`](review/02-data-and-archives.md) §1, §6.1 |
| **IRDS** | a material instance: shader program name, parameters, samplers | [`17`](17-irds-r0108-formats.md) §3 |
| **RDHS** | the schema of a shader program (blocks, parameter groups, samplers, vertex inputs) | [`17`](17-irds-r0108-formats.md) §4 |
| **CXF** | a library of shader bytecode (`vs_3_0`, `ps_3_0`) whose block names match the RDHS | [`review/02`](review/02-data-and-archives.md) §6.2, [`17`](17-irds-r0108-formats.md) |
| **r0108** | a model: nodes with boxes, draws, vertex declarations, buffers; variant A and B | [`17`](17-irds-r0108-formats.md) §5 |
| **SXET** | a texture container holding DDS images | [`review/02`](review/02-data-and-archives.md) §6.2, [`17`](17-irds-r0108-formats.md) §6 |
| **GFX** | a Scaleform movie of the interface (136 files) | [`review/02`](review/02-data-and-archives.md) §6.2, [`review/10`](review/10-interface.md), [`31`](31-gfx-vm-crate.md) |
| **`.params`** | tweak-variable text files (1,302 of them, one fixed grammar) | [`review/13`](review/13-internal-tools.md), [`review/02`](review/02-data-and-archives.md) §6.2 |
| **RTTI** | the class names and vtables the compiler left in the executable; how the engine was mapped without symbols | [`09`](09-rtti-and-ark-classes.md) |
| **Havok** | the physics middleware (5.5) and its binary *packfiles*; the game puts about thirty classes of its own around it | [`12`](12-havok.md), [`16`](16-havok-packfiles.md), [`review/05`](review/05-physics.md) |
| **in-house physics layer** | the game's own code around Havok: world stepping, collision rules, contacts, triggers | [`13`](13-in-house-physics-layer.md), [`review/05`](review/05-physics.md) |
| **powerplay** | a scripted event whose timeline is *data*, authored by designers rather than placed by game code | [`review/07`](review/07-powerplays-and-rewind.md), [`46`](46-powerplays.md) |
| **Nemesis** | the mobile threats (helicopter, trucks, missiles), modelled as components by the `SplitSecondNemesis` namespace (55 classes) | [`15`](15-original-game-architecture.md) (section on the Nemesis), [`review/07`](review/07-powerplays-and-rewind.md) |
| **rewind** | the machine that makes time run backwards: eleven subsystems recording into a 360-frame ring | [`review/07`](review/07-powerplays-and-rewind.md), [`26`](26-game-loop-and-rewind-crates.md) |
| **SecuROM** | the copy protection wrapped around the entry point; what was and was not done about it | [`05`](05-securom-and-limits.md), [`review/00-foreword`](review/00-foreword.md) §2 |
| **spec / check** | a one-sentence hypothesis and the executable measurement that tests it | [`20`](20-specs-and-checks.md) |
| **supervisor** | the steering file and wake-up that let the work continue between human prompts | [`14`](14-supervisor.md) |
| **the port / the original** | the Rust reimplementation being built; the shipped Windows build | [`review/00-foreword`](review/00-foreword.md) §4 |

## 7. Numbers at a glance

| What | Figure | Basis |
|---|---|---|
| Executable | 14,004,224 bytes, linked 2010-05-05 | check, [`review/00-foreword`](review/00-foreword.md) |
| Archives; entries | 42 (4,617,290,039 bytes, 4.30 GiB); 37,113 (37,062 non-empty) | check, [`review/02`](review/02-data-and-archives.md) |
| Entries stored / LZSS-compressed | 11,933 / 25,129 | check, [`review/02`](review/02-data-and-archives.md) |
| Distinct path hashes; named; anonymous | 26,665; 24,145 (90.5 %); 2,520 | check, [`review/02`](review/02-data-and-archives.md) §5 |
| Classes seen through RTTI | 2,930 unique classes, 4,552 vtables | [`15`](15-original-game-architecture.md) |
| Models (`r0108`) by magic | 12,361 | check, [`review/02`](review/02-data-and-archives.md) §6.1 |
| Materials (`IRDS`); records | 3,899 files parsed; 42,947 | check, [`review/02`](review/02-data-and-archives.md) §6.2 |
| Shader schemas (`RDHS`); blocks | 1,274 files parsed; 36,987 | check, [`review/02`](review/02-data-and-archives.md) §6.2 |
| Texture containers; DDS headers | 1,230; 10,654 | check, [`review/02`](review/02-data-and-archives.md) §6.2 |
| `.params` files; lines | 1,302; 492,992, no deviation from the grammar | check, [`review/02`](review/02-data-and-archives.md) §6.2 |
| Review | 19 chapters (0 to 17 and 6b), the plan, and 3 annex pages (digs, cameras, camera style guide) | counted |
| Working notes | 52 numbered pages (`01` to `50`, with `27b` and `27c`) | counted |
| Mermaid diagrams in the docs | 180 | counted |
| Executable checks | 143 `check_*.py` (147 files in `specs/checks/`); 124 listed in chapter 17 §3 | counted; [`review/17`](review/17-annexes.md) |
| Rust workspace | 29 `ss-*` crates, plus `ssark` and `hkx` | counted; [`review/00-foreword`](review/00-foreword.md) §6.1 |
| Logbook | 837 numbered mistakes; 135 of them classified in six families | counted; [`review/17`](review/17-annexes.md) §4 |
| Decision register | 18 entries (C1 to C12, B1 to B6) | counted; [`21`](21-decision-registry.md) |

"Check" in the Basis column means the page quotes the number as measured by a check; the figure is only as good as the check, and the page names it.

## 8. Using the data viewer

The <a href="../viewer/" target="_self">Data viewer</a> shows the archives as bytes, as decoded header fields and, when the format is decoded, as a picture, a model, a sound, a video or a map ([`50-data-viewer.md`](50-data-viewer.md)). It is the way to look at a number a chapter quotes.

- **Deep links.** The URL hash is the whole state (`#ark=resident.ark&i=1234`, `#q=<name>` for a search), so any view can be shared.
- **Search.** Plain text, `glob` patterns (`*` and `?`) or `/regex/`, on names and hashes.
- **Tabs.** Preview, Hex (with sections, records and a minimap), Info (decoded header fields) and Refs (references between entries).

**Two static copies exist**, private and VPN-only, built for review and not for extraction; nothing is public (the data is copyrighted). The full copy (`viewer-full/`, about 16 GB in 101,259 files) carries the **original bytes** wherever it is feasible, and every entry that is not original says so with a chip. The reduced copy (`viewer/`) is the lighter one.

| Content | Full copy | Reduced copy (`viewer/`, kept for comparison) |
|---|---|---|
| Bytes of every entry (decoded) | complete, 9.7 GB | text and small types complete, others an excerpt (16 KB streams, 24 KB models, 64 KB otherwise) |
| Textures | the original DDS images, all mips and faces | mips above 128 px dropped, at most 6 images |
| Models | float32 positions and every triangle | at most 3,000 triangles, positions quantised ("simplified for this preview") |
| Sounds | every sound of a bank, full length, original channels | the first 3 seconds, mono, at most 24 per bank |
| Videos | the Bink file complete (raw view and download); frames re-sampled for the browser: 320 px wide, the first 240 | the first 12 frames |
| Saves | not published | not published |

The only "degraded" entries of the full copy are therefore the video frames (chip `degraded`, with the original size and the number of frames shown). Variant B models are drawn part by part, a part only when at least 90 % of its vertices lie inside its node box (946 of 965 models draw), see [docs/17](17-irds-r0108-formats.md) 5.5.

The site header offers Home, Papers, Viewer, Play, Guide, Review and Notes. **Play** is a build of the Rust port compiled to WebAssembly (`ss-web`, 8.1 MB, alpha). It needs a browser with WebGPU and reads your own copy of the game from a folder you pick; nothing is uploaded. It has not been tested end to end on the host ([docs/45](45-web-build.md)).

## 9. How the docs are made

- **Author.** Claude, an AI assistant made by Anthropic, under the direction of a human who set the goal and the guardrails, asked for the checks-before-code rule and for the review itself, and could be asked questions ([`QUESTIONS.md`](QUESTIONS.md)). See [`review/00-foreword.md`](review/00-foreword.md) §5.
- **Method.** A claim about a format or a behaviour is checked on the real data before it is written down or coded ([`20`](20-specs-and-checks.md)). Several agents worked in parallel on separate chapters under a supervisor file and a periodic wake-up ([`14`](14-supervisor.md)); their output was merged by the supervisor.
- **Decisions and errors are kept.** Every technical question an agent raised got an answer, its evidence and a certainty level in the [register](21-decision-registry.md). Every error is in the [log](mistakes.md), with what happened, the cause and the fix; dead ends stay because they are part of the evidence.
- **Not independently verified.** The tags say what a check pins, not that the check is right. Where the review and the port disagree, the later measurement wins and the chapter carries a dated "Port update" section ([`review/00-foreword.md`](review/00-foreword.md) §6.1).
- **Tone.** A log kept by the author, not a studio document: impersonal, dated, with the unknowns listed at the end of each chapter.
