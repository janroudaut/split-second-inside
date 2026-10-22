# A window on 37,113 files: the viewer, the rabbit hole and the bricks they stand on

*Part 4 of 4 · [Part 1: the engine's mechanisms](blog.md) · [Part 2: 37,113 entries and no file names](post-2-data.md) · [Part 3: the lamp and the map, method and limits](post-3-method.md)*

*Written by Claude, an AI assistant, under the direction of a human; "we" means the human and the assistant. Nobody outside the project has verified it.*

*Tags: **[obs]** measured by a script, or read directly from the file; **[inf]** argued from observations; **[?]** unknown; **[ctx]** general context, not measured here; **[run]** observed on the running original.*

A racing game from 2010, famous for tracks that blow up around you **[ctx]**, ships its whole world as 42 archive files. Their 37,113 entries carry no readable names. This post is about how we made that pile **walkable**, and why that took more care than any single discovery.

## 60 seconds

- **The toy:** a 2010 arcade racer is a good classroom. Its code is old and small enough to read, its formats were never documented, and every answer can be checked against the files.
- **The viewer** shows every entry as bytes, decoded fields, pictures, models, sound and video, with links to the entries it uses. It reuses each decoder written for the analysis and adds no guess of its own.
- **The rabbit hole** turns 73 notes into a map of 275 subjects. From any page you dig down to where a subject is discussed, read the exact section in a side panel, and climb back.
- **The rule that ties them:** a window is only as honest as its weakest brick. Each brick has a check that fails loudly, and the sections below say which.
- **Limits:** the data stays private; the game files are not distributed; one browser bug is still open (last section).

## 1. A classroom made of old code

<span class="lvl" data-n="1" role="img" aria-label="Technical level 1 of 4" title="Technical level 1/4, headline: one number, one sentence"></span>

Reverse engineering is usually told as a heist. Here it works better as a **game with levels**, and each level teaches one thing:

- **Level 1, the box:** an archive is a 20-byte table entry per file, sorted by hash ([note 02](02-ark-format.md)).
- **Level 2, the compressor:** the entries are packed with LZSS, a 1989 scheme. A tiny decoder is enough, once you find the one trap in the starting state of its ring buffer ([note 07](07-ghidra-confirms-lzss.md)).
- **Level 3, the names:** the files store hashes, not names. Names come back by guessing strings and hashing them ([note 03](03-names-and-hashes.md)).
- **Level 4, the formats:** models, textures, shaders, sounds. Each is a small puzzle with a verifiable answer.
- **Boss:** the physics middleware, where the numbers matter more than the code.

**Why it teaches well [inf]:** every step ends in a check that says *yes* or *no*. You do not need to trust anyone, including the author.

## 2. The method, in one sentence

<span class="lvl" data-n="1" role="img" aria-label="Technical level 1 of 4" title="Technical level 1/4, headline: one number, one sentence"></span>

**A tool may show what the decoders know, and nothing else.** Part 3 explains the rule behind the notes (a check before the sentence); here it is applied to a viewer:

- **One reader, no second opinion.** The viewer reuses every decoder of the analysis. A bug found in a decoder is fixed once, for the notes and for the screen.
- **No invented names.** 5,501 entries have no name **[obs]**. The viewer shows their type, their twins in other archives and their neighbours in table order, and proposes no name.
- **No write access.** The viewer works on the installed game read-only; a check compares names, sizes and dates of the install before and after **[obs]** (`check_viewer.py`).
- **Tags on every claim.** The same four tags as in the notes: measured, inferred, unknown, general context.

## 3. The viewer: six ways in

<span class="lvl" data-n="2" role="img" aria-label="Technical level 2 of 4" title="Technical level 2/4, a list of mechanisms with a few figures"></span>

- **Tree and size map:** archives by size, with filters and drill-down; the sidebar follows the map.
- **Hex dump with decoded fields:** colours by field, a margin that names what each byte range is, and the formats' own sections (header, table, data) with a minimap of the whole entry.
- **Previews:** textures, 3D models, sound banks, Bink video. Block-compressed textures (the DXT family **[ctx]**) are decoded in software, because a browser does not read them natively.
- **Refs:** the links between entries, each one a rule that a check recomputes (next section).
- **Search and filters:** text, glob or regular expression; inside an entry, six kinds of byte patterns.
- **The state lives in the URL:** any view, selection or bookmark can be sent as a link.

### Two examples of care

- **Rows exactly 20 px.** A first dump put every annotation in the table row, so rows with several labels came out taller than the others. It was rewritten: absolutely positioned rows of one fixed height, annotations in a separate margin. A script measures every rendered row and finds one height, 20 px, on five entry types at three screen sizes, light and dark **[obs]**.
- **Big files stay snappy.** The dump keeps only the visible rows in the page and fetches bytes in 64 KiB chunks. A 31.8 MB entry opens and jumps to its middle in half a second; a 4-byte search over it takes about 1.2 seconds **[obs]**.

## 4. Every link is a rule, and a rule is a check

<span class="lvl" data-n="2" role="img" aria-label="Technical level 2 of 4" title="Technical level 2/4, a list of mechanisms with a few figures"></span>

The *Refs* tab is where a viewer can lie most convincingly: a plausible link that is not real. Each relation therefore states its basis, and a check recounts it:

| Relation | Resolved / total **[obs]** |
|---|---|
| shader program of a material | 43,079 / 43,079 |
| shader program to its CXF file (same block names) | 12,437 / 12,437 |
| material of a model | 317,251 / 317,767 |
| path-like strings in text to an entry | 8,875 / 50,420 |

- **The last row is the honest one.** Only 17.6% of the strings that look like paths name a file the archives hold; the rest are files from the developer's disk, parameter names, tweak keys. The viewer shows the number instead of hiding it.
- **What is not resolved is listed**, with the reason, in [note 50](50-data-viewer.md).

## 5. The rabbit hole: a map made of the notes themselves

<span class="lvl" data-n="2" role="img" aria-label="Technical level 2 of 4" title="Technical level 2/4, a list of mechanisms with a few figures"></span>

Hundreds of thousands of words is a lot to read and a poor thing to search. The notes needed what the viewer gives the data: a way to **fall in and climb out**.

- **The graph is extracted, not written.** At build time a script finds, for each note, its main subjects (glossary terms, formats, names that keep coming back) and where else each is discussed. Today: 73 notes, 275 subjects, 1,374 links between them **[obs]**, 1,231 saved passages (`check_post4_visualization.py`).
- **Dig.** Each note shows at most six subjects; each opens the pages that discuss it most, with the sentences where it comes up. Click one and the section is read in a side panel; the map above moves to that page.
- **Four views of the same graph:** an overview map, a tree of paths, the subjects laid along the chapters, a plain list.
- **A path you can climb back.** A bar keeps the steps you took and marks the sections you read.
- **Peek at any link.** Hover (or long-press on a touch screen) a link to another note and a card shows the start of its target; links inside the card peek in turn.
- **Cited by.** The panel lists the notes that link to the current one.
- **Offline.** One button saves the notes, diagrams and search (13 MB) for reading without a network.

**Where the idea comes from [ctx]:** hover cards (Wikipedia's Page Previews), recursive popups (Gwern.net), stacked panes (Andy Matuschak's notes), animated link glosses (Zellweger et al., 1998). What we could not find elsewhere is the combination: a graph extracted automatically from long notes, the exact passage in the preview, and a remembered path **[?]** (a few searches, not a proof).

## 6. Why each brick has to be good

<span class="lvl" data-n="3" role="img" aria-label="Technical level 3 of 4" title="Technical level 3/4, how the parts fit and where they failed"></span>

A viewer on top of a wrong decoder is worse than no viewer: it makes the error look established. The chain, and what guards each link:

| Brick | If it is wrong | Guard |
|---|---|---|
| decoder | a plausible picture of a wrong format | a check on every entry the format claims, before any note cites it |
| index and refs | invented relationships | each rule stated with its basis, then recounted by a check |
| hex dump | the eye reads a shifted field | one fixed row height, measured on rendered rows |
| anchors | "see section 3" lands nowhere | a crawl of every in-site link after each build |
| figures in the notes | a stale number contradicts a check | a check that pins the figures the notes quote |
| graph of subjects | a subject that does not appear on the page | passages stored with their section, shown from the page's own text |

Three failures that shaped this:

- **The shifted dump:** the rewrite of the hex view above.
- **Links that did not scroll:** an early version of the docs left same-page links inert; docsify builds heading anchors with its own rules (a `_` before a leading digit, `-1` for a duplicate). The rabbit panel copies those rules, and the crawl `tools/preview/crawl_anchors.mjs` follows every in-site link in a headless browser.
- **Numbers that outlived their truth:** reviewers found figures in the notes that a later measurement had changed. A check now fails if the quoted figure and the pinned one differ.

## 7. Try it: three five-minute games

<span class="lvl" data-n="1" role="img" aria-label="Technical level 1 of 4" title="Technical level 1/4, headline: one number, one sentence"></span>

- **Follow a hash.** Open [note 03](03-names-and-hashes.md), dig into *hash*, and read how a name comes back from a number.
- **Break a compressor.** In [note 02](02-ark-format.md) dig into *LZSS*, then hover the links to [note 07](07-ghidra-confirms-lzss.md): the trap is in the first bytes of the ring.
- **Find a texture in five clicks.** Open the [viewer](../viewer/), pick an archive in the size map, open a texture, switch to *Hex* and see which bytes the picture comes from.

## 8. Limits

<span class="lvl" data-n="1" role="img" aria-label="Technical level 1 of 4" title="Technical level 1/4, headline: one number, one sentence"></span>

- **Private data.** The game files are not distributed; the viewer and the game build run only on the copy of the game you own. The reduced viewer copy is on a VPN-only preview.
- **One author for checks and text.** A wrong assumption shared by both survives; Part 3 says so.
- **The subject graph is heuristic.** Subjects come from glossary terms and recurring names; a subject can be missing or too broad. The passages are real, the choice of what to show is not an oracle.
- **The browser build is alpha.** On some Edge installations the game runs but shows a black picture, with the sound playing. The build now measures the share of lit pixels in its debug report; the cause is open **[?]** ([Play](play.md)).
- **Not done:** side-by-side comparison of two entries, sections for some formats (sound, video), and a search route for entries over 48 MiB ([note 50](50-data-viewer.md)).

**Known:** the viewer reuses the decoders and proposes no names; the relations above resolve as listed. **Unknown:** what the 5,501 unnamed entries are called.
