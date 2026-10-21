# 03 — Hashes and file names: recovering 24,145 paths from a table that stores none

**The question.** The `.ark` table of [02](02-ark-format.md) identifies each entry by a 32-bit hash and nothing else. The engine does not need names: it hashes the path it wants and looks the hash up. A port that reads the original archives can do the same, but anyone who wants to read, edit or document the data needs the paths back. Without source code, a name list or the build tools of the studio, the only oracle is the hash itself: a guessed path is right if and only if its hash is the hash of an entry. This note records how far that oracle goes, round by round, and where it stops.

> Provenance: written by Claude under human direction. Tags: **[obs]** measured (a check is named), **[inf]** inferred, **[?]** unknown, **[ctx]** general historical knowledge, never measured here. Sections added later (P11, P18, R1, R7, W3) are rounds of the same method; the corrections they brought to earlier figures are kept as dated notes. Method code is in `tools/names/`; the review chapter is [chapter 2](review/02-data-and-archives.md).

## The name table: one archive names its own entries
`frontendpowerplays.ark`: the entry placed right after the table is a list of paths (one per line); it
decompresses fine. All 19 names are readable (`ui/frontend/powerplays/timelines/fe_*_t.xml`…).

## The hash function is `h = h*31 + c`
A battery of classic hashes (CRC32 and variants, FNV-1/1a, djb2, sdbm, one-at-a-time, murmur2, multiplicative
ones) was tested against the 20 known hashes, over several normalizations (case, `/` vs `\`, prefix).
- First round (CRC/FNV/djb2…): **no result**.
- Second round with `h*m + c` families and seeds: **`h = h*31 + c` (u32, seed 0)**, 19 names out of 19 [obs: `specs/checks/check_ark_hash.py`].
  That is Java's `String.hashCode()`, applied to the path as is. **[ctx]** `h = 31*h + c` over a string is the recurrence that defines Java's `String.hashCode()`. **[inf]** The hash is linear in the path, which the R1 round exploits: the hash of a stem fixes the hash of every `stem.ext`.

**Try it.** Type a path: the hash is recomputed byte by byte, and the link looks it up in the viewer (an entry of the real archives exists for every path that was recovered).

<div data-widget="hash"></div>

## The other `.ark` files have no name table
An earlier reading assumed that "the entry at the minimum offset" was always the name list. On the 8 other
archives it is not: it is an arbitrary data file, and the empty entries have offset 0, so they must be excluded.
Every path of those archives therefore has to be recovered from outside the archives.

## The problem: 26,665 distinct hashes and no names [obs]
`specs/checks/check_names.py` counts the distinct hashes of non-empty entries over all archives: **26,665**
(an earlier note of this chapter said 15,199; that figure is not reproduced by any count of the tables and is
dropped). A hash that appears in several archives is one path.

| group | distinct hashes | resolved |
|---|---:|---:|
| powerplays | 8,330 | 8,296 |
| resident | 6,826 | 4,899 |
| stream | 6,998 | 6,998 |
| static | 3,182 | 3,182 |
| level | 1,313 | 754 |
| seclusion | 16 | 16 |

(Grouping by the first group of each hash; the distinct-hash column counts a hash in every group that holds it, so
it does not add up exactly, while the resolved column does: 24,145. Full list: `analysis/ark-names.tsv`.)

> Corrected: the resolved column read 8,218 / 3,690 / 6,998 / 3,182 / 604 / 0 (22,692 in all) before the J24 rules (section "J24") were merged.

> Corrected: the resolved column read 8,195 / 3,417 / 6,998 / 3,182 / 496 (22,288 in all) before the R7 names and the W3 rules (section "W3") were merged.

> Corrected: the resolved column read 1,437 / 1,796 / 5,413 / 6 / 480 (9,132 in all) before the R1 rules (section "Sector parts, wheels, powerplay packages and props (R1)") were merged.

> Corrected: the resolved column read 1,431 / 891 / 8 / 6 / 258 (2,594 in all) before the level rules were merged; the stream group rose from 8 to 5,413 (5,405 streamed textures, `docs/34` section 10).

> Corrected: the resident and level resolved cells read 891 and 367 (8,114 in all) before the P11 rules of the section "Rules from the vehicle database" were merged.

> Corrected: the resident resolved cell read 1,783 (9,119 in all) before the P18 rules (nine camera files and four shader-combo files, section "Camera files and exe path strings (P18)") were merged.

## Method: a candidate is a hit only if its hash is the hash of an entry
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
| P11 rules (`tools/names/p11.py`, section below; `analysis/ark-names-p11-stages.tsv`) | 1,134 (1,129 A, 5 B) | A/B |
| R1 rules (`tools/names/r1.py`, section "R1" below; `analysis/ark-names-r1-stages.tsv`) | 13,156 (all A) | A |
| J24 rules (`tools/names/j24.py`, section "J24" below; `analysis/ark-names-j24-stages.tsv`) | 1,453 (1,424 A, 29 B) | A/B |
| R7 names (Tonic engine files and FMOD projects, addendum below) | 205 added, 6 replaced (all A) | A |
| W3 rules (`tools/names/w3.py`, section "W3" below; `analysis/ark-names-w3-stages.tsv`) | 199 (59 A, 140 B) | A/B |

The format-string stage is the one that scales: the exe holds strings such as `vehicles/bodies/%s/%s.maincoll`,
`vehicles/bodies/%s/surfacedamage.params`, `vehicles/lights/%s_lights.params`,
`ui/ingame/carunlock/%s/carunlock_%s.gfx`, `audio/tonic/_stateengine/%s.xml`, expanded with the vehicle
directory (50 bodies), levels (11), subtracks, and for a single free slot the vocabulary of 75,871 identifiers
harvested from the strings and the text assets. Targeted templates (one slot, 50 vehicle ids) are grade A with zero
expected chance hits: e.g. `deformationcontrol.params` 44, `surfacedamage.params` 45,
`vehicles/frontend/bodies/%s/chassisname.txt` 40.

```mermaid
pie showData title Hashes by status (26,665)
  "Grade A" : 22011
  "Grade B" : 1425
  "Grade L (first round)" : 528
  "Grade C (not exported)" : 181
  "Still anonymous" : 2520
```

## Rules from the vehicle database, the light rigs and the sibling families (P11)
`tools/names/p11.py` adds rules that need no new vocabulary beyond what the data already states; it writes `analysis/ark-names-p11.tsv`
and `analysis/ark-names-p11-stages.tsv`, merged by `tools/names/merge_levels.py analysis/ark-names-p11.tsv --apply` (idempotent; a lower-grade
row is replaced by a higher one, the 33 replaced rows being 28 grade C and 5 grade B chance hits, and 96 grade B rows with the same path
are upgraded). Check: `specs/checks/check_names_p11.py`. Each rule below is graded by its own chance-hit bound (candidates x targets / 2^32;
the entry-targeted rules compare a candidate only with the one entry it was derived from).

| Rule | Source of the vocabulary | Hits / candidates | Bound |
|---|---|---:|---:|
| `vehicles/cameras/chasecameras/<ChaseCamFile>.params` | `ChaseCamFile` of `vehicledatabase.xml` (9 values) | 9 / 9 | 0 |
| `vehicles/bodies/<car>/<car>_{high,low}.model` | 84 ids and model files of the database | 96 / 168 | 0.0003 |
| `vehicles/frontend/bodies/<car>/<car>.model` | same | 47 / 84 | 0.0001 |
| `vehicles/handling/configs/<name>.params` and `.rdata` | `HumanPhysicsFile`/`AIPhysicsFile` (69 names) | 67 / 69 and 39 / 69 | 0 |
| `vehicles/bodies/<car>/coronas.params` | ids of the database | 30 / 109 | 0 |
| `vehicles/crashstate/generic.params` | exe string `%sGeneric.params` | 1 / 1 | 0 |
| `skydome/<Filename>.model` | `Filename = ...;` of the light-rig params (11 values) | 11 / 11 | 0 |
| `lightrigs/<rig>/<rig>.params` | `subtracklightrigs.txt` (12 names) | 10 / 12 | 0 |
| sibling extensions of the stems above (`.model.stream`, `.shaderinst`, `.shaders`, `.fxc`, `.textures`) | resolved stems | 605 / 5 x 438 | 0.0012 |
| template propagation (car id or level replaced by a slot in a resolved path) | 1,090 + 2,943 + 10,593 candidates | 61 + 5 | 0.09 |
| directory header x known directories x header stems | the `!directory: /A/B/name` first line of the params entries (472 headed entries remain anonymous) | 152 / 21,513,152 | 0.005 |

The sibling rule is the strongest: a resolved car stem such as `vehicles/frontend/bodies/unique_04/unique_04` names five entries at once
(model stream, shader instance, shader set, shader code, textures). The directory-header rule works because a params entry states its own
node path: `/CameraDirector/TakeDownSequences/pp16_rollingsilo` is the file `environments/levels/powerplant/cameras/takedownsequences/pp16_rollingsilo.params`
once the directory is known from a sibling. The `.rdata` rows are accepted although `bin` is also the type of `.model.stream` (an
explicit exception in `p11.py`: the exe names them, `%s%s.rdata` and `Vehicles/Handling/Configs/`).

Rules measured and rejected:
- **Colour palettes** `Vehicles/ColorPalettes/<car>/<nn>` (exe `0x41e810`): 0 of 4,308 paths hash to an entry; they are parameter-tree nodes of `vehicles/vehiclecolors.params`, not files.
- **Kernel open order** (`tools/ref/open-order.tsv`, 274 paths of the original's start-up): 94 `.bik`, 42 `.ark`, 22 FMOD banks and 4 shader files are loose files read from disk; only `shaders/deform.ops`, `.ovs`, `skin.ops` and `.ovs` are also archive entries, and they were already named. It confirms the archive names, not the entry names: 0 new names.
- **Format strings re-expanded** with the 146 identifiers of the vehicle database instead of the 50 body directories: about 430 hits, all of grade C (a bound of 1 to 66 chance hits per template, e.g. `vehicles/bodies/musclecar_02/joy_button_8.rdata`), dropped.
- **Per-car `Handling/<car>` (32) and `SSAI/PerCarInfo/<car>` (44) entries** still anonymous (the `Config/<car>` trees are the `vehicles/handling/configs/<name>.params` files above): 8.4e9 candidates built from the header segments and 15 role words give 5 hits of the form `default/percarinfo/coronas/mods/musclecar_12_percarinfo.txt`, i.e. chance. The files that carry these trees are not named by their header.
- **Part names of `DynamicParts`** (`BODY`, `DOOR_L`, `DISC_FL`...) as file names under the car directories: 0 hits.

## Camera files and exe path strings (P18)
`tools/names/p18.py` writes `analysis/ark-names-p18.tsv` and `analysis/ark-names-p18-stages.tsv`; `merge_levels.py analysis/ark-names-p18.tsv --apply` merges it (idempotent: a second run adds 0). Two stages, 13 names, all grade A and all resident:
- **`BonnetCamFile` and `BumperCamFile` of `vehicledatabase.xml`** (3 and 6 values) as `vehicles/cameras/bonnetcameras/<name>.params` and `vehicles/cameras/bumpercameras/<name>.params`, the pattern of the nine chase files of P11 (`docs/27b`): 18 candidates (every value in both directories), 9 hits, chance-hit bound 0.0001.
- **Paths written in the exe's strings** (`analysis/strings.tsv` with the `Resident|`, `data|` and `(noassert)|` prefixes removed, back-slashes turned into `/`, lower case): 7,361 candidates, 4 hits not already named, the four `global_shader_combos/global_{light_,}shader_combos.{fxc,shaders}` files (their magic is `CXF` and `RDHS`; the extracted folder already carried the names): bound 0.0457, under the 0.05 of grade A.

## Sector parts, wheels, powerplay packages and props (R1)
`tools/names/r1.py` writes `analysis/ark-names-r1.tsv` and `analysis/ark-names-r1-stages.tsv`; `merge_levels.py analysis/ark-names-r1.tsv --apply` merges it (idempotent). 13,156 names, all grade A. Check: `specs/checks/check_names_r1.py`.
Two facts made the round possible. First, a resource is a *package* of files that share one stem (`<stem>.model`, `.shaderinst`, `.shaders`, `.fxc`, `.textures`), so the hash of the stem, `(h - hash(ext)) x 31^-len(ext)`, is the same for every member: a stem candidate is tested once against about 900 packages instead of once per file, and a stem is accepted only when at least two members hash into unresolved entries (joint bound below). Second, the archive tables list entries in the packer's traversal order, not in hash order, so unresolved entries sit between named neighbours and arrive in series.

| Rule | Evidence | Hits / candidates | Bound |
|---|---|---:|---:|
| `<sector>_rig<k>{l,md}.model` in the 11 `.static` archives and `<sector>_rig<k>md.model.stream` in the `.stream` ones, sector = `qNNN` of `sectors/<level>.sectorinfo`, k = 0..9 | exe `CityStatic\|%s_rig%d` (`0x7c6140`), `%sMD.model.stream`, `L.model` and `MD` (`0x82cf30`, `0x82eda0`) | 3,176 + 1,585 / 6,640 + 3,320 | 0.011, 0.008 |
| `vehicles/bodies/<car>/<car>_{fw,bw}_{high,mid,low}.{model,shaders,fxc,shaderinst}`, `<car>_whls.textures` | exe `Resident(noassert)\|Vehicles/Bodies/%s/%s_%s`, `%s_%s.model` (`0xac92b0`) | 1,177 / 2,100 | 0.013 |
| powerplay models `powerplays/animations/<level>[/generic]/<dir>/<name>.model` with `.mcl` (IRDS) and `.tex.crcs` (bin); names from timeline `Effect_Name`, `fileName` strings of the `.hkpps`, `moving_assets.xml` `INSTANCE` leaves | exe `mcl` and `%s.tex.crcs` (`0x7d7110`, `0xc1b3c0`); the `<level>/generic/` copy of the shared `pg*` powerplays | 2,664 / 19,032 | joint, under 0.001 |
| the same names with a part digit, `<name>0` .. `<name>9` (pre/post models `_mpr0..5`, `_mpo0..5`) | series of consecutive stems (+1 on the last character) in the archive order | 4,082 / 190,320 | joint, under 0.001 |
| `environments/objects/physicsinstances/<n>/<n>` (model, shaderinst, shaders, fxc), n = instance names of the level `.hkrbs` | exe `Resident\|Environments/Objects/PhysicsInstances/%s/%s` | 444 / 4,665 | joint, under 0.001 |
| `physicsdebris/{materials.*,backed.hk,nonbacked.hk}`, `lightrigs/<rig>/<rig>.lights`, `powerplays/animations/<level>/<level>_pps.{fxc,shaders}` | exe `/materials.shaders`, `Powerplays/Animations/%s/%s_pps` | 6, 10, 12 | under 0.001 |

The joint bound is `candidates x (primary / 2^32) x (other members x primary / 2^32)`, since two independent files must match. The part digits 0..9 were chosen as a decimal digit range; the data then showed 0..5.
Findings. The powerplay material instance is `<stem>.mcl`, not `.shaderinst` (the exe passes the literal `mcl`), which explains why the sibling rule of P11 found no powerplay IRDS: the relation `B = A x 31^2 + 0x56313` of docs/17 section 6.3 is `.mcl` (4 characters) against `.model` (6). The `.model` rows rose from 1,221 to 6,380; every static and stream sector model is now named.

## What stays anonymous [obs]
Resolved: **24,145 / 26,665 (90.5 %)**, against 22,692 before the J24 rules, 22,288 before the R7 names and the W3 rules, 9,132 before the R1 rules, 9,119 before the P18 rules, 8,114 before the P11 rules, 2,594 before the level rules and 594 in the first round. The unresolved bulk is regular:

| unresolved group | entries | content type |
|---|---:|---|
| stream, static archives | 0 | every sector part is named |
| powerplays | 24 / 10 | text / no magic |
| resident and seclusion | 789 / 216 / 217 / 214 / 215 / 153 / 79 (+ 22 `gfx`, 22 without payload) | text / `cxf` / `rdhs` / `irds` / `r0108` / `sxet` / `bin` |
| level archives | 140 / 149 / 59 / 39 / 57 / 57 / 57 | text / `bin` / `sxet` / `r0108` / `cxf` / `irds` / `rdhs` |

> Corrected: before the J24 rules the rows read powerplays 48 / 20 / 25 / 19, resident 800 / 379 / 376 / 375 / 372 / 502 / 280 and level 278 / 149 / 71 / 39 / 57 / 57 / 57. Section "J24" classifies the 2,520 left by the kind of the extracted file.

> Corrected: the stream row was ~6,990 before the streamed textures were named (5,405 names, `docs/34`), the powerplays `bin` count was 2,607 before six powerplay files were named, and the earlier powerplays counts were 2,635 / 2,590 / 1,605 and the resident row "~1,200 each"; the sniffed counts of `check_chapter2.py` supersede them (the 2,635 of `docs/17` counts extracted files). The resident row read 1,026 / 930 / 930 / 926 / 923 / 602 / 546 before the P11 rules (the car-model families are now named). Before the R7 names and the W3 rules the table read powerplays 59 / 32 / 25, resident 835 / 394 / 392 / 391 / 387 / 506 / 452 and level 278 / 149 / 92 / 90 / 69 / 69 / 69 (the powerplays text column, 19, was not listed). Before the R1 rules the table read stream ~1,585, static ~3,176, powerplays 2,646 / 2,601 / 1,615 and resident 835 / 786 / 787 / 784 / 780 / 554 / 452.

[inf] What is left is the resident props and particle packages (about 220 packages, `UI/Frontend/Models` excepted), 153 resident texture sets whose stems are not those of their models, 789 resident and 140 level text entries (settings trees whose file name is not their `!directory` header, and empty placeholders), the 149 level `bin` entries (light-rig side files and similar), the backdrop and debris packages of the level archives (57 each) and 34 powerplay leftovers. Their stems occur neither in the exe nor in the shipped text; the archive order shows only the neighbouring directory.

## R7 addendum: the Tonic engine files and the FMOD projects of `resident.ark` [obs]
The exe builds `Audio/Tonic/_OutputFiles/%s.%s` (`tonic`, `tonic2`), `Audio/Tonic/_StateEngine/%s.xml` and, inside the bundle, `_CarSpecific/<car>_Specific.xml` and `_CarTypeSpecific/<type>_States.xml`
([docs/42](42-audio.md) section 6), and `Audio(noassert)|Audio/%s/%s.fev` / `%s.fsb` for the FMOD projects. With the 30 car names of `_StateEngine/`, the 5 type names, the project names read from the 63 `FEV1` headers and
the directory layout of the disk (`audio/release/<dir>/<project>`), **211 hashes resolve** (grade A, all resident), in `analysis/ark-names-r7.tsv`:

| rows | path | content |
|---:|---|---|
| 60 | `audio/tonic/_outputfiles/<car>.tonic`, `.tonic2` | the grain banks (type `bin`) |
| 28 + 5 | `audio/tonic/_carspecific/<car>_specific.xml`, `_cartypespecific/<type>_states.xml` | engine settings (incl. `engine_states.xml`, `6c69a975`) |
| 60 | `audio/release/vehicles/cpu/<car>.fev`, `.fsb` | one event `Tonic/<car>` and one recording `tonic_source/<car>_<model>.wav` per car |
| 32 | `audio/release/locales/<level>/<project>.fev`, `.fsb` | the per-level projects (ambience, powerplay debug, `nem_*`) |
| 26 | `audio/release/{tonic,vehicles/generic,global,menu,collision,swooshes,scrapes,surface,particles,debug,genericpowerplays}/...` | the projects the code loads at start (`Tonic/Tonic`, `Vehicles/Generic/Generic`, ...) |

Six of the 211 hashes already carried a name in `ark-names.tsv` (five grade C template guesses such as `x20416af4/test23`, and the grade A `cameras/data/plane_nose_drop/splineid` for `85c51587`); the entries are
FEV/FSB files, so the new rows say they supersede them. The file is merged into `ark-names.tsv` / `ssark/names.tsv` (task W3, `tools/names/merge_levels.py`; the template guess of `85c51587`, a grade A row of equal rank, was removed first): 22,493 of 26,665 and 4,172 anonymous
before the W3 rules below. The note under "Not determined yet" that audio banks are probably not addressed through `audio/<name>.fev` was close: they are addressed as `audio/release/<dir>/<name>.fev`. Check: `specs/checks/check_tonic.py`.

## W3: variants of resolved paths and a controlled vocabulary sweep [obs]
Signatures of the 4,172 hashes still anonymous after the R7 merge (first bytes of the extracted payload): no `FEV1`, `FSB4`, `RIFF`, `DDS `, `BIK`, `OggS` or `TONIC` remains (the R7 names took the FMOD and Tonic files), 535 begin with `<Root`
and 2 with `<?xml` (XML), 463 with `!directory` (settings trees), no JSON; 90 more payloads are readable text and 3,031 are binary; 51 hashes have no extracted payload. `tools/names/w3.py` (`analysis/ark-names-w3.tsv`, merged by `merge_levels.py`; check
`specs/checks/check_names_w3.py`) derives paths only from names already resolved, and accepts a candidate only if its hash is the hash of an entry whose sniffed type fits (`R.ok`):

| rule | hits / candidates | bound | grade |
|---|---:|---:|---|
| digit variants: each digit run of a resolved path replaced by 0..39, one occurrence or all occurrences at once (`..._mpr1`, `pp12_cab_trailer_03_a.mcl`, `physicsinstances/rock_overhang_5_custom/rock_overhang_5_custom.*`, `vehicles/bodies/supercar_12/supercar_12.textures`) | 66 / 951,890 | 0.92 | B |
| sibling extensions: every resolved stem with each extension seen at least 50 times and without digit (`sectors/<level>.{fxc,shaderinst,shaders,textures}` for the 11 levels with a sector table, `pb05_exploding_silo_anim_mpr0..5.tex.crcs`) | 54 / 112,840 | 0.11 | B |
| vocabulary sweep, shape `<directory>/<stem><ext>` with at least 5 hits in one directory and extension (`physicsdebris/<xx>_deb_<material><nn>.model`, 50 models; `<level>_po.textures`, 9 files at the archive root) | 59 / 113,152,464 | 5e-11 | A |
| vocabulary sweep, a stem hitting at least 2 extensions and present in the exe strings or in resolved paths (`skydome/skydome`, `ui/frontend/models/{fe_good_clouds,placeholder,supercar_09}`: model, shaderinst, shaders, fxc, textures) | 20 / 113,152,464 | 0.84 | B |

The sweep crosses 43,254 readable stems (tokens of resolved paths, exe strings and every extracted text file) with the 436 directories that hold a resolved package file and the six package extensions. Its control is a decoy run: the same candidates are matched against the real targets
shifted by `0x9e3779b9`, so every shape has a measured false-hit count. The decoy gave 5 single hits, no stem hitting two extensions and no directory-extension pair with five hits, which is why only those two shapes are accepted; the 3 single hits left over
(`edge_mask.model.stream`, `lfo_1_amplitude.textures`, `vcmegabowlescontrollerparam.model.stream`) are no better than the decoy's 5 and are not added. The same run found `ubimv` hitting four extensions in `vehicles/frontend/bodies/musclecar_01/`: a stem that is not in the exe or in any resolved path
collides with the real stem (the hash of a stem fixes the hash of every `stem.ext`), so the pair is not evidence of the spelling and is not added.

Merged: 199 rows (59 A, 140 B), **22,692 of 26,665 (85.1 %)**, 3,973 anonymous, 22,511 exported to `ssark/names.tsv`; grades A 20,587, B 1,396, L 528, C 181. Resident 3,690, level 604, powerplays 8,218.

| anonymous after W3 | entries | by sniffed type |
|---|---:|---|
| resident and seclusion | 3,152 | text 800, `sxet` 502, `cxf` 379, `rdhs` 376, `irds` 375, `r0108` 372, `bin` 280, `w57` 46, `gfx` 22 |
| level archives | 709 | text 278, `bin` 149, `sxet` 71, `cxf` / `irds` / `rdhs` 57 each, `r0108` 39, `w57` 1 |
| powerplays | 112 | `irds` 48, `r0108` 25, `bin` 20, text 19 |

[inf] The remainder is stems that no source states: the resident props and front-end models, texture sets named after neither model nor level, and settings trees whose file name differs from their header. A package stem found by the sweep is evidence for the whole package (the five members share one stem hash),
so the readable-stem filter, not the hash, is the weak point: a grade A claim needs a cluster or an exe string behind the stem.

## J24: sibling extensions, car-body families, level cameras and parameters, text-file tokens [obs]
`tools/names/j24.py` runs against the 3,973 hashes anonymous after W3 and writes `analysis/ark-names-j24.tsv` and `analysis/ark-names-j24-stages.tsv`; `merge_levels.py analysis/ark-names-j24.tsv --apply` merges it (1,453 added, 0 replaced, a second run adds 0).
Check: `specs/checks/check_names_j24.py`. Result: **1,453 names (1,424 A, 29 B), 24,145 of 26,665 (90.5 %)**, 2,520 anonymous, 23,964 exported to `ssark/names.tsv`; resident 1,209, level 150, powerplays 78, seclusion 16.
A candidate is accepted when its hash is the hash of an entry that is anonymous in `analysis/ark-names.tsv`, when the sniffed type fits the extension (a typed extension never names an entry without extracted payload, as in `resolve.R.ok`), when a `.params` payload begins with `!directory` and a `.xml` payload with `<`, and when the level it names agrees with the archive.
The level test was widened by one case: `seclusion.ark` accepts a path that names a level, because the seclusion files are addressed `Environments/Levels/<level>/Subtracks/<k>/...` inside that archive. A rule derived from a resolved row inherits the weaker grade of its parents: a hit proves the hash of the parent, not its spelling (the W3 argument about `ubimv`), so 22 children of grade B rows are grade B (11 `.mcl`, 5 `.tex.crcs`, 6 repeated file names), and the 7 rows of the level-folder rule are grade B by their own bound. The main texture set `vehicles/bodies/<car>/<car>.textures` counts as grade A as a parent whatever its own row says: its stem is the instance of the exe template `Vehicles/Bodies/%s/%s` for each of the 50 directories.

| rule | rows | candidates | chance-hit bound | grade |
|---|---:|---:|---:|---|
| car-body families `<car>_mid`, `<car>_xlow` (fxc, model, shaders, shaderinst), `<car>_bodypaint`, `<car>_damagemap` (textures) | 468 | 800 | 2e-5 | A |
| sibling extensions of resolved stems: `.low.textures` 193, `.streamtex` 47, `.deform` 47, `.parts` 46, `.phys` 46, `.mcl` 22, `.tex.crcs` 5, `.rdata` 3 | 409 | 8,554 stems per extension (22 extensions tried) | 0.0002 to 0.0012 per extension | A (16 B by parent) |
| `cameras/takedownsequences/<powerplay of the level>[suffix].params` in the level archives | 81 | 5,825 | 1.6e-4 | A |
| `params/<prefix>[_<level>]_<time of day>[_nn].params` in the level archives | 45 | 80,325 | 3.7e-3 | A |
| directory x file name repeated in 5 directories (`chassisname.txt`, `camerazones.xml`...) | 57 | 40,768 | 0.038 | A (6 B by parent) |
| tokens of the extracted text files as package stems, 10 or more stems in one directory | 330 | 545,543,505 | 1.9e-4 | A |
| the same token as package stem in 3 or more directories | 40 | 545,543,505 | 1.1e-3 | A |
| `Seclusion(noassert)|Environments/Levels/%s/Subtracks/%s/%s_%s.seclusion` | 16 | 88 | 3e-7 | A |
| a resolved path with the `environments/levels/<level>/` folder added or removed | 7 | 261,505 | 0.24 | B |

The bound of a rule is candidates x typed targets / 2^32. The text-token sweep also has a decoy run, W3 style: the same candidates against the entry hashes shifted by `0x9e3779b9` give 0 false rows in both acceptance shapes **[obs]**.

**Sibling extensions.** The extension list is closed before the run, but it was chosen after a screen: 1,093 extensions (those of the resolved names, those in the exe's strings, the usual ones) against the 8,079 resolved stems of that time gave 259 hits, which is above chance for the whole screen (a bound of 8.2); only the extensions with a family behind them were kept. The exe holds (asserted by `check_names_j24.py`) the formats `%s/%s/%s.parts`, `%s/%s/%s.phys`, `%s/%s/%s.deform`, `%s(noassert)|%s/%s.streamtex`, `%s.low.textures`, `%s_%s.model`, `Vehicles/Bodies/%s/%s.rdata`, and the digit extensions `.013`... that the screen also hit are chance. The 47 `.streamtex` rows are the full-size pixels of `vehicles/frontend/bodies/<car>/<car>.textures` (`u32 size | DDS`, `docs/47` section 5.1); 40 anonymous `streamtex` entries remain, and the stem of each is the stem of an anonymous `.textures` set (40 of 40, `check_names_j24.py`). `.low.textures` is the low-resolution twin of a texture set: 193 rows for the car sets, the wheel sets (`<car>_whls.low.textures`), `bodypaint`, `damagemap` and the sky domes.

**The tail test and what it proves.** A suffix `Y` shared by all cars gives `h(prefix_car + Y) - h(prefix_car) x 31^|Y| = h(Y)` for every car, so counting the anonymous hashes for which `E - H(prefix_car) x 31^n` coincides for at least 15 cars finds the families without any vocabulary: 47 of the 50 body directories share each of `_mid`, `_xlow`, `_bodypaint`, `_damagemap` (and the sibling families above). The test proves a common tail hash and length, not its spelling: `xlow` came out with five unreadable collisions (`xlq9`, `xn39`, `xn1w`, `z039`, `z01w`). The grade A rests on the executable: the string table `XLow`, `Low`, `Mid`, `High` after the format `%s/%s_%s` (file offset `0x7a59a4`) and the format strings `%s/%s_bodyPaint` and `Vehicles/Bodies/%s/%s_damageMap` **[obs]**. The four families of texture sets with tails of 13, 18, 23 and 23 characters stayed unreadable until `.low.textures` was read in the exe: they are `<car>.low.textures`, `<car>_whls.low.textures`, `<car>_bodypaint.low.textures` and `<car>_damagemap.low.textures`.

**Text-file tokens.** W3 built its vocabulary from the extracted text files of `_unnamed/` only. The named file `ui/frontend/frontendmapv2.xml` lists 62 front-end model names in `fileName` attributes (`FE_glass_R_3_s`, `FE_Asset_Podium`, `FE_red_streak`...): `ui/frontend/models/<fileName>` with the five package extensions gives 62 stems and 308 rows (two members of two stems have no extracted payload and stay anonymous). The sweep now reads every extracted text file (named or not) of the resident, seclusion, level and powerplay folders, keeps tokens seen twice and tries the 139,347 readable ones as stems in the 435 directories that hold a resolved package; the second shape finds `powerplays/animations/<level>/generic/aa/aa_skycrane{,_rotor,_rotor_tail}_01` in 5 levels, and the first finds the 12 stems of `skydome/` and the 10 of `powerplays/animations/docks/pb05_exploding_silo/`.

**Level cameras and parameters.** The level archives hold `cameras/takedownsequences/<powerplay>.params` for the powerplays of their level (suffixes `_p`, `_p2`, `_1`.., 25 tried): 81 files, and the last segment of the `!directory:` header equals the file stem in all 81 (a candidate `pp12_road_explode_2_p` whose header says `pp12_road_explode_p` was refused). The parameter families follow the exe formats `Params/AmbientLightBoxes_%s`, `FogBoxes_%s`, `PP_DrawDists_%s_%s`: `postprocess_<level>_<time of day>`, `ppd_<level>_<time of day>` with `midday`, `sunrise`, `sunset`, `twilight`, `nighttime`, `morning`.
The `chassisname.txt` of the 45 body directories (`Coupe`, `Supercar`, `Truck`...), `camerazones.xml`, `cameragroups.xml`, `powerplaycameras.xml` and `powerplaycamerasubjects.xml` come from the repeated-file-name rule; the three directories under `.../cameras/gamemodes/.../` are named by grade B parents, which is why their rows are grade B.

**Negative results** (scratch runs, no check):
- `cameras/gamemodes/<x>/<y>/<z>/cameras.{xml,params}` and its per-level variant, slots from 135 words (gamemodes, cars, levels): 59,489,640 candidates, 65 hits against the anonymous text entries, about 55 expected by chance; rejected.
- Re-expansion of the exe's path-like format strings (130 templates, one to four slots filled from 130 or 203,573 words) with the 2,520 anonymous entries as the only targets: 3,675,397,100 candidates, 2,243 hits, about 2,160 expected by chance; none reads as a name.
- Front-end and HUD model names built from the GFX names x word list x 7 directories: 1,389,110 stems, 6 hits for about 2 expected, none readable.
- Gap probe: the stems of the sorted runs between two named neighbours (17,172,342 candidates from the corpus tokens): 2 hits, `fe_red_streak` and `fe_red_streak_title`, later found independently in `frontendmapv2.xml`.
- The 75 per-car settings trees (`SSAI/PerCarInfo/<car>` 44, `Vehicles/Handling/<car>` 31): a test of the form `<directory>/<car><extension>` (24 extensions, the directory left unknown by the suffix-slot trick) gave no cluster.
- **[inf]** The data order of an archive is not a sort of the names (scratch count before J24, over the non-C names): in `resident.ark` 2,082 adjacent pairs of named entries are in path order and 1,526 are not (the directory `environments/objects/physicsinstances/` is sorted by stem; the car folders follow a build order: textures, fxc, shaders, shaderinst, model). A gap between two named neighbours therefore gives a directory hint, not a lexicographic bound.

**What stays anonymous after J24** (2,520, classified by the kind of the extracted file, `check_names_j24.py`):

| group | entries | kinds |
|---|---:|---|
| resident (and seclusion: none left) | 1,927 | text 789, `sxet` 153, `cxf` 216, `rdhs` 217, `irds` 214, `r0108` 215, `bin` 79, `gfx` 22, no extracted payload 22 |
| level archives | 559 | text 140, `bin` 149, `sxet` 59, `cxf` / `irds` / `rdhs` 57 each, `r0108` 39, `w57` 1 |
| powerplays | 34 | text 24, no extracted payload 10 |

Of the 953 text entries 336 are settings trees (`!directory` header), 264 are XML, 254 are the same 33-byte empty `<Root FileVersion="0.1000000"/>` file (per-level camera placeholders **[inf]**, identical bytes under different names) and 99 are other text (name tables, `Total Links` dumps). Of the 228 `bin` entries 40 are `streamtex` payloads of anonymous texture sets. The package families that remain are 215 resident model packages (about 215 stems with `r0108`, `irds`, `rdhs`, `cxf`, and 153 `sxet`) and the 57 backdrop, debris and particle packages of the level archives. Entries whose content is generated or carries no name information (the 254 empty roots, the 40 `streamtex`, the 188 other `bin` entries) are 482, 19 % of the remainder; the 2,038 others are text trees and packages whose names no source states **[inf]**.

**Mistakes of the round.**
- The first tail test used a threshold of 5 cars and printed 126 KB of lattice noise (numbered car ids give hash differences that coincide by arithmetic); families need 15 cars or more, and a prefix that contains a path, not the bare id.
- The first sibling screen accepted `.NNN` digit extensions (chance) and entries without extracted payload for typed extensions; both are refused now (25 rows removed).
- A first version of the text-token rule accepted any directory with 3 hits and added a junk stem (`cyu1.low.textures`) to a real cluster; the acceptance shapes are now 10 stems in one directory or one token in 3 directories, both measured against a decoy.
- The first car rule labelled the `.deform`, `.parts` and `.phys` children of a grade B texture set grade B; the template argument above makes the parent grade A.

## Not determined yet
- [?] Particle, user-interface and truck-part models of the resident archive (215 `r0108`, 214 `irds` after J24): the car, wheel and prop families are named, the rest has no database that lists it.
- [?] The level backdrop packages (`backdrop/<name>_backdrop<N>`, 69 each): the prefix is not always a level name (`rcb2_truck02_a_backdrop37`).
- [?] Whether shaders and textures are addressed by a path hash that includes a prefix other than the plain path
  (the hit rate of `.shaderinst`/`.shaders`/`.fxc`/`.textures` is 3 to 11 against thousands of entries).
- [?] The exact origin of the 15,199 figure in earlier notes.
- [?] Audio: `.fev`/`.fsb` candidates from 272,583 FMOD identifiers gave no hit; resolved by the R7 addendum above (the paths are `audio/release/<dir>/<project>.fev`, with a directory the identifiers did not carry).

## What the port must reproduce
Names are not needed to run: the engine hashes the path it wants and finds the entry (`h*31 + c` over the
path as written, case kept; the resolver lower-cases and uses `/`, [inf] as the exe's own paths do). A port
that reads the original archives needs only the hash function; `ssark/names.tsv` is a debugging aid.

Method code: `tools/names/` (`lib.py` hash universe and vectorised finder, `vocab.py`, `templates.py`,
`closure.py`, `resolve.py`). Check: `specs/checks/check_names.py`. Tables: `analysis/ark-names.tsv`,
`analysis/ark-names-stages.tsv`, `ssark/names.tsv` (grade C excluded).

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| What is the hash function? | `h = h*31 + c` (u32, seed 0) over the path as written; 19 names out of 19 on `frontendpowerplays.ark` | **[obs]** (`check_ark_hash.py`) |
| How many distinct hashes of non-empty entries? | 26,665 (the earlier 15,199 is dropped) | **[obs]** (`check_names.py`) |
| How many are resolved? | 24,145 (90.5 %), 2,520 anonymous; grades A 22,011, B 1,425, L 528, C 181 | **[obs]** |
| Can a name be a chance hit? | yes: about 6e-6 per candidate, so every stage reports `candidates x targets / 2^32` and grade C rows are not exported | **[obs]** |
| What does the engine need? | the hash function only; `ssark/names.tsv` is a debugging aid | **[inf]** |
| Which groups are fully named? | stream and static archives (every sector part) | **[obs]** |

**What is not known yet.** The paths of 2,520 entries whose stems occur neither in the executable nor in the shipped text (resident props and particle packages, texture sets named after neither model nor level, settings trees whose file name differs from their header, empty camera placeholders, level backdrop and debris packages); whether shaders and textures are addressed by a prefix other than the plain path; the origin of the retired 15,199 figure. The list above ("Not determined yet") keeps each item with its tag.
