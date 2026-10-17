# 03 — Hashes and file names

## The name table
`frontendpowerplays.ark`: the entry placed right after the table is a list of paths (one per line); it
decompresses fine. All 19 names are readable (`ui/frontend/powerplays/timelines/fe_*_t.xml`…).

## The hash function
A battery of classic hashes (CRC32 and variants, FNV-1/1a, djb2, sdbm, one-at-a-time, murmur2, multiplicative
ones) was tested against the 20 known hashes, over several normalizations (case, `/` vs `\`, prefix).
- First round (CRC/FNV/djb2…): **no result**.
- Second round with `h*m + c` families and seeds: **`h = h*31 + c` (u32, seed 0)**, 19 names out of 19 [obs: `specs/checks/check_ark_hash.py`].
  That is Java's `String.hashCode()`, applied to the path as is.

## The other `.ark` files have no name table
An earlier reading assumed that "the entry at the minimum offset" was always the name list. On the 8 other
archives it is not: it is an arbitrary data file, and the empty entries have offset 0, so they must be excluded.
Every path of those archives therefore has to be recovered from outside the archives.

## Size of the problem [obs]
`specs/checks/check_names.py` counts the distinct hashes of non-empty entries over all archives: **26,665**
(an earlier note of this chapter said 15,199; that figure is not reproduced by any count of the tables and is
dropped). A hash that appears in several archives is one path.

| group | distinct hashes | resolved |
|---|---:|---:|
| powerplays | 8,330 | 1,437 |
| resident | 6,826 | 891 |
| stream | 6,998 | 5,413 |
| static | 3,182 | 6 |
| level | 1,313 | 367 |
| seclusion | 16 | 0 |

(Grouping by the first group of each hash; the distinct-hash column counts a hash in every group that holds it, so
it does not add up exactly, while the resolved column does: 8,114. Full list: `analysis/ark-names.tsv`.)

> Corrected: the resolved column read 1,431 / 891 / 8 / 6 / 258 (2,594 in all) before the level rules were merged; the stream group rose from 8 to 5,413 (5,405 streamed textures, `docs/34` section 10).

## Method: candidates, accepted only by hash match
Nothing is accepted on plausibility; a candidate path is a hit if and only if its hash is the hash of an
entry. Three further filters remove hits that the hash alone cannot rule out (`tools/names/resolve.py`, `R.ok`):
1. the extension must agree with the sniffed type of the entry: `.model` names an `r0108` entry, `.model.stream`
   a `bin`, `.shaderinst` an `IRDS`, `.shaders` an `RDHS`, `.fxc` a `CXF`, `.textures` a `SXET`; any other
   extension must not name one of those typed entries (2,438 then 4,496 candidates rejected in the successive runs);
2. text extensions (`.params`, `.xml`, `.fsb`, `.fev`) must match the first bytes of the payload (38 rejected);
3. a path that names a level must hold only in the archives of that level or in `resident.ark` (4 rejected).

A 32-bit hash against 26,665 entries gives a chance hit with probability about 6e-6 per candidate. Every stage
therefore reports its candidate count and the bound `candidates x targets / 2^32`
(`analysis/ark-names-stages.tsv`). A stage is graded **A** under 0.05 expected chance hits, **B** under 1, **C**
above; grade L is the table inherited from the first round (all its rows hash-match). Grade C rows are kept in
`analysis/ark-names.tsv` but NOT exported to `ssark/names.tsv`. The bound is loose, since it ignores the
type filter; the C rows still contain visible chance hits (`x54f64a31_backdrop70`, `musclecar_16lightrigs/c/downtown.lights`).

```mermaid
flowchart LR
  A[exe strings<br/>analysis/strings.tsv] --> T[format strings<br/>%s / %d slots]
  V[vocabularies<br/>levels, 71 vehicle ids,<br/>subtracks, directory.txt] --> T
  D[paths read in the<br/>extracted data] --> X[x resource extensions]
  T --> H{hash in the<br/>entry tables?}
  X --> H
  H -- yes --> F{type, content,<br/>level filters}
  F -- pass --> N[ark-names.tsv]
  N --> S[sibling extensions]
  S --> H
```

### Stages and yields
| stage | new names | grade |
|---|---:|---|
| legacy table (kept only when it has a path shape and a letter in the file name) | 528 | L |
| literals of the executable (`strings.tsv`, glued length bytes stripped) | 6 | B |
| path-list files shipped in the archives | 18 | A |
| paths found in the data x resource extensions | 1,030 `.model`, ~55 others | A/B |
| `directory.txt` listings (resident params directory sections) | 78 | A |
| format strings of the exe with role vocabularies | 630 | A/B/C per template |
| level `dirlist` names x known directories x extensions | 49 | C |
| sibling extensions of resolved stems | 199 | B |
| level rules (`tools/names/levels.py`, merged into the table afterwards; `docs/34`) | 5,520 (5,405 `streamtex`) | A |

The format-string stage is the one that scales: the exe holds strings such as `vehicles/bodies/%s/%s.maincoll`,
`vehicles/bodies/%s/surfacedamage.params`, `vehicles/lights/%s_lights.params`,
`ui/ingame/carunlock/%s/carunlock_%s.gfx`, `audio/tonic/_stateengine/%s.xml`, expanded with the vehicle
directory (50 bodies), levels (11), subtracks, and for a single free slot the vocabulary of 75,871 identifiers
harvested from the strings and the text assets. Targeted templates (one slot, 50 vehicle ids) are grade A with zero
expected chance hits: e.g. `deformationcontrol.params` 44, `surfacedamage.params` 45,
`vehicles/frontend/bodies/%s/chassisname.txt` 40.

```mermaid
pie showData title Hashes by status (26,665)
  "Grade A" : 6020
  "Grade B" : 1352
  "Grade L (first round)" : 528
  "Grade C (not exported)" : 214
  "Still anonymous" : 18551
```

## What stays anonymous [obs]
Resolved: **8,114 / 26,665 (30.4 %)**, against 2,594 before the level rules and 594 in the first round. The unresolved bulk is regular:

| unresolved group | entries | content type |
|---|---:|---|
| stream archives | ~1,585 | model streams (`bin`) |
| static archives | ~3,176 | models (`r0108`) |
| powerplays | 2,646 / 2,601 / 1,615 | `irds` / `bin` / `r0108` |
| resident and seclusion | 1,026 / 930 / 930 / 926 / 923 / 602 / 546 | text / `rdhs` / `cxf` / `irds` / `r0108` / `sxet` / `bin` |

> Corrected: the stream row was ~6,990 before the streamed textures were named (5,405 names, `docs/34`), the powerplays `bin` count was 2,607 before six powerplay files were named, and the earlier powerplays counts were 2,635 / 2,590 / 1,605 and the resident row "~1,200 each"; the sniffed counts of `check_chapter2.py` supersede them (the 2,635 of `docs/17` counts extracted files).

[inf] These are per-level meshes, shader instances and textures whose paths are built from artist file names
that occur neither in the executable nor in the shipped text: the only exe format strings that reach them
(`.model`, `.textures`, `.shaderinst`) are expanded from names held in the data, and a model's own path is not
stored inside its `r0108` payload. Sibling extensions help only when one member of the family is already known
(`.model.stream` from `.model`: 2 hits out of 1,064 models, so streams are rarely named like their model).

## Not determined yet
- [?] Paths of the ~1,585 remaining stream and ~3,176 static entries (levels' model geometry). A vocabulary of the
  artists' file names is missing; per-level lists in `resident` (`dirlist` files, 47 names) cover only params.
- [?] Whether shaders and textures are addressed by a path hash that includes a prefix other than the plain path
  (the hit rate of `.shaderinst`/`.shaders`/`.fxc`/`.textures` is 3 to 11 against thousands of entries).
- [?] The exact origin of the 15,199 figure in earlier notes.
- [?] Audio: `.fev`/`.fsb` candidates from 272,583 FMOD identifiers gave no hit, so audio banks are probably
  not addressed through `audio/<name>.fev` in the archives.

## What the port must reproduce
Names are not needed to run: the engine hashes the path it wants and finds the entry (`h*31 + c` over the
path as written, case kept; the resolver lower-cases and uses `/`, [inf] as the exe's own paths do). A port
that reads the original archives needs only the hash function; `ssark/names.tsv` is a debugging aid.

Method code: `tools/names/` (`lib.py` hash universe and vectorised finder, `vocab.py`, `templates.py`,
`closure.py`, `resolve.py`). Check: `specs/checks/check_names.py`. Tables: `analysis/ark-names.tsv`,
`analysis/ark-names-stages.tsv`, `ssark/names.tsv` (grade C excluded).
