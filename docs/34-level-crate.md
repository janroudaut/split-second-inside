# 34 — The level crate: what a level is made of, and how to read it without the loader (`ss-level`)

**The question.** A level is not one file. It is a streaming layout, up to four subtracks, a start grid, triggers, 1,663 powerplay definitions, 793 timelines, collision packfiles, an AI track, light rigs and thousands of streamed textures, scattered over eleven archives and found only by the paths the executable formats at run time. The earlier chapters left two pieces open: where the AI track data is, and what `.sectorInfo` contains. **Can a level be assembled from bytes alone, which parts of it can be checked against an independent source, and which references simply do not resolve?** The answer has to survive a hard constraint: there is no manifest, and the only index is the set of path strings and hashes in the exe.

> Provenance: written by Claude under human direction. Task P1c (phase 2). Code in `ss/ss-level/`, check `specs/checks/check_level_crate.py`, names in `analysis/ark-names-levels.tsv` (script `tools/names/levels.py`). Tags: **[obs]** measured by the check or by a test on the game data; **[inf]** deduced; **[?]** not verified; **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). The exe addresses are those of the build in `analysis/`; "dump" means the text files stored beside the AI track in each level archive.

## 1. Result in one sentence: eleven levels assemble from bytes, with 59 figures recomputed independently

**[obs]** For the 11 levels, `LevelDescription::build` assembles from bytes the sector and stream-texture layout, 19 subtracks (start grid, triggers, visibility, powerplay definitions and their 793 timelines, collision packfile contents), the placed powerplay models, the moving assets, the respot boxes, the world collision mesh bounds and the AI track of the 18 subtracks that have one; 59 of its figures are recomputed in Python from the archive tables and compared with the Rust tests, the others are frozen in the tests only (`check_level_crate.py`, 102 assertions), and the crate builds for `wasm32-unknown-unknown`, forbids `unsafe` and performs no I/O.

The two questions the earlier chapters left open are answered: the AI track data **is** in the level archives (section 5), and `.sectorInfo` **is** a file of the level archive whose layout is exact (section 3).

**[ctx]** The consoles this engine was written for had little memory: the Xbox 360 had 512 MB shared between the CPU and the GPU, and the PlayStation 3 had 256 MB of system memory plus 256 MB of video memory. **[inf]** A streaming layout of 1,268 sectors, with textures requested by distance and allocated from pools, is the kind of design that budget leads to; section 3 gives the measured rule.

## 2. Where a level lives: paths exist only as format strings in the exe

### 2.1 The mounts and the path rules

**[obs]** The exe's format strings carry a mount before `|`. `environment` is the level archive itself, `powerplays` is the set of `*powerplays.ark` (the nem_* arenas have none of their own; a name is found in at most one of the seven), `Resident` is `resident.ark`. Paths are lower-cased and relative to the archive; the hash is `h*31 + c` (docs/03). Each rule below is a format string of the exe; it is accepted only because its hash is an entry of the archive and the entry has the expected content kind.

| Rule (relative path) | Exe string | Hits over 11 levels | Content |
|---|---|---|---|
| `sectors/<level>.sectorinfo` | `0xc191e8` (suffix of the sector archive path) | 11 | streaming layout (section 3) |
| `physics/<level>.hkcoll` | `0xbcaeac` | 11 | world collision mesh |
| `physics/<level>.hkrbxs` | `0xbcae44` | 10 (not end_sequence) | respot boxes |
| `physics/<level>.hkhbxs` | `0xbcae24` | 0 | never present |
| `subtracks/<s>/tl.hkcoll` | `0xbcae00` | 17 | track-level collision of a subtrack |
| `subtracks/<s>/<level>.hkpps` | `0xbcae64` | 19 | powerplay bodies, trigger phantoms, areas of effect |
| `subtracks/<s>/<level>.hkrbs` | `0xbcae88` | 19 | dynamic props |
| `subtracks/<s>/<level>.entities` | `0xc650b4` | 19 | start grid |
| `subtracks/<s>/<level>.triggers` | `0xbb8c74` | 19 | powerplay triggers |
| `subtracks/<s>/sectorvisibility.xml` | `0xc1902c` | 19 | sector visibility matrix |
| `event/racing/tracklogic/<s>/track.{lip,linkorigins,checkpoints,logicinfo,nis}` | `0xbb4714`..`0xbb46ec`, event literal `0xba9a68` | 18 each | AI track (section 5) |
| `lightrigs/<rig>/<rig>.gbx` | `0xbb6038` | 31 (28 uses) | light rig (section 8) |
| `params/fogboxes_<rig>.params`, `params/ambientlightboxes_<rig>.params` | `0xc15fdc`, `0xc30c3c` | in the names table | fog and ambient boxes |
| `params/pp_drawdists_<level>_<s>.params`, `params/powerplaydrawdists.params` | `0xbcb5e0`, `0xbcb5a7` | 9 / all | powerplay draw distances |
| `<level>.highlighttags`, `moving_assets.xml`, `params/citylod.params` | `0xc17f2c`, `0xc17e5c`, `0xc19000` | 11 / 9 / 10 | map tags, moving assets, LOD distances |
| `environments/levels/<level>/<level>_powerplayinfo.dat` (powerplays) | `0xbb90ec` | 6 | placed powerplay models |
| `environments/levels/<level>/subtracks/<s>/<level>.powerplays` (powerplays) | `0xbcbc70` | 13 | powerplay definitions |
| `environments/levels/<level>/<level>_collision_tl.xml`, `.../moving_assets.xml` (powerplays) | `0xbd41c0` | 6 / 5 | collision timelines, moving assets |
| `<level>.streamtex.NNN` (stream archive) | `0xc191b0`, `0xc18e54` | 5,409 | streamed texture NNN |
| `subtracks/<s>/tl.xml` | none | 17 | authoring export, not read by the exe (section 6) |

**[obs]** Subtracks: airport_test_03, end_sequence and the five nem_* arenas except nem_graveyard have A; docks A to D; downtown A to C; graveyard, powerplant and nem_graveyard A and B (19 in all). Docks D has entities, triggers, visibility, `hkpps` and `hkrbs` but no AI track, no `tl.xml`, no `tl.hkcoll`: every part of a subtrack is optional in the crate.

**[obs]** The AI-track path is `Event/%s/TrackLogic/%s` (`0xbb4714`); `0x49d850` fills the first `%s` with the string at `0xba9a68`, which is `RACING`, and the second with the subtrack letter. Chapter 8 section 7 searched with the event names of the powerplay data and found nothing.

**[obs]** `environment|Physics/%s.hkHBXs` is built by the loader `0x53d910` and never matches an entry: the file does not ship.

### 2.2 The pieces refer to each other by CRC, name and index

```mermaid
flowchart LR
  SI["sectors/level.sectorinfo"] -->|"resource index"| ST["level.stream.ark<br/>level.streamtex.NNN"]
  SI -->|"sector footprints"| SV["SectorVisibility.xml"]
  TR["level.triggers<br/>424 spheres"] -->|"idCRC"| PD["level.powerplays<br/>1,663 definitions"]
  HT["level.highlighttags"] -->|"idCRC"| PD
  PD -->|"Timeline name"| TL["powerplays/timelines/**<br/>793 timelines"]
  PD -->|"Route CRC"| NIS["track.nis<br/>175 routes"]
  PH["level.hkpps<br/>trigger phantoms"] -->|"eventName = trigger id"| TR
  PI["level_powerplayinfo.dat<br/>340 placed models"] --> PD
  EN["level.entities<br/>start grid"] --> W["physics/level.hkcoll<br/>world mesh bounds"]
  AI["track.lip, linkorigins<br/>checkpoints, logicinfo"] --> NIS
```

## 3. The streaming layout is a 532-byte record per sector, in an exact format: `sectors/<level>.sectorinfo`

### 3.1 Format (reader `0xae72a0`, called from the level loader `0x7c6140`)

```text
 +0x00  f32 2.1      version (not printed by the exe)
 +0x04  f32 300.0    "Sector size"
 +0x08  u32          "Sector count"
 +0x0c  count x 532-byte record
          +0x00  char[64]   name "qNNN"; the bytes after the NUL are uninitialised exporter memory (they differ between records)
          +0x40  f32 x3     0 in all 11 levels
          +0x4c  f32 x8     quad A: 4 points (x, z)
          +0x6c  f32 x8     quad B: 4 points (x, z)
          +0x8c  u32 first, u32 count        range in the index list below
          +0x94  16 x { u32 x4 flags (non-zero = true), u32 n, u32 value }     only the first 6 are used
 then   u32 n1, n1 x u32     resource indices; the (first, count) ranges tile this list in order
 then   u32 n2, n2 x u32     one value per streamed texture
```

**[obs]** The read order is the exe's: the deserialiser calls the stream reader for each field (vtable slots `0x2c` u32, `0x30` f32, `0x20` bytes), the record is 344 bytes in memory and 532 in the file. All 11 files end exactly at the last byte, version 2.1 and size 300.0 everywhere, `first/count` tile the list, every index is below `n2`. Sector names are `qNNN` with gaps (the ids of the whole level numbering) and are a subset of the names of `SectorVisibility.xml` (tags and attributes); end_sequence's file has no attribute.

### 3.2 What the tables mean

- **[obs]** `n2` equals the number of `<level>.streamtex.NNN` entries of the stream archive (5,409 over the 11 levels), `NNN` from 000 with no gap; the hash of that name rises with `NNN`. The k-th streaming half of the `SXET` containers pairs with `<level>.streamtex.k` for all 5,409 pairs, which settles the order rule of docs/17 section 6.6 (the exe addresses the textures by this index).
- **[obs]** The value `n2[i]` is a multiple of 4,096 for all 5,409 textures and is never below the DDS payload of texture `i` (nor below its file size). It is a pool allocation size; the rounding rule is **[?]**. The pool of the data stream manager is the allocation model of docs/review/12 section 5.1.
- **[obs]** A sector lists 7 to 90 textures (38,163 entries for 1,268 sectors); its six `value` slots are of the order of 1 MB, their meaning (sizes of model stream sets per view?) is **[?]**.
- **[obs]** The two quads are convex (area above 1 square unit for all 2,536) with 4 points in the (x, z) plane. Quad A has its longest edge within the sector size in 1,116 of 1,268 sectors and lies inside quad B in 742; quad B inside A in 10. Every one of the 8,424 static models of the level archives has its box centre inside a quad. **[inf]** A is the core footprint of the sector, B an enlarged one; which of them the exe feeds to the camera-distance function `0x82d4e0` (four edge planes, distance 0 inside) is **[?]**.
- **[obs]** The streaming rule of the exe, from `0x7c2750`: a sector farther than `Sectors/Streaming/e; Max Sector Stream Dist` (400) is not requested, and the priority starts at `100000 - distance`. The crate carries both constants (`sectors.rs`).
- **[inf]** The static models are stored in world space (docs/23 section 7): a placement therefore needs no instance matrix, and the sector of a model is found by position. The name of a static model is `<sector>_rig<k>{l,md}.model` (R1 rules of `docs/03`: all 3,182 static hashes are named, k = 0..5, `l` the low and `md` the mid level of detail), and the sector of a name is its `qNNN` prefix, so the mapping from sectors to models is by name as well as by position.

| Level | Sectors | Streamed textures | Subtracks | Triggers | Placed models | Respot boxes | AI tracks | Track nodes | World triangles | World box (x by z) |
|---|---:|---:|---|---:|---:|---:|---:|---:|---:|---|
| `airport_test_03` | 292 | 567 | A | 40 | 38 | 2 | 1 | 457 | 100,933 | 1565 x 1651 |
| `docks` | 149 | 914 | ABCD | 120 | 86 | 26 | 3 | 707 | 122,416 | 2218 x 1786 |
| `downtown` | 126 | 849 | ABC | 109 | 96 | 8 | 3 | 827 | 153,902 | 2163 x 2239 |
| `end_sequence` | 23 | 322 | A | 1 | 0 | 0 | 1 | 101 | 21,196 | 716 x 622 |
| `graveyard` | 142 | 739 | AB | 69 | 69 | 67 | 2 | 671 | 92,067 | 1943 x 2090 |
| `nem_downtown` | 38 | 336 | A | 0 | 0 | 1 | 1 | 101 | 25,414 | 719 x 398 |
| `nem_graveyard` | 39 | 267 | AB | 0 | 0 | 1 | 2 | 150 | 34,318 | 780 x 837 |
| `nem_storm` | 45 | 168 | A | 0 | 0 | 1 | 1 | 73 | 38,418 | 851 x 316 |
| `nem_training` | 43 | 333 | A | 7 | 0 | 1 | 1 | 67 | 26,223 | 603 x 641 |
| `nem_warehouse` | 56 | 275 | A | 0 | 0 | 1 | 1 | 107 | 23,277 | 732 x 857 |
| `powerplant` | 315 | 639 | AB | 78 | 51 | 10 | 2 | 693 | 81,649 | 1753 x 1681 |

## 4. Placement data of a subtrack: grid, triggers, visibility, powerplays, models, timelines

### 4.1 Start grid: `.entities`

```text
 "ENTS"  u32 0  u32 3  u32 count (8)     16 zero bytes
 count x { name NUL-terminated | u32 64 | f32 x3 position | f32 x3 scale (1.0) | f32 x9 matrix, row-major | f32 slot }
```

**[obs]** 19 files of 808 bytes, 8 entities each, `Entity_StartPosition_PlayerN` (arenas) or `Entity_StartPositions_Player` (tracks); the slot is the trailing float and is a permutation of 1 to 8 in every file, so the grid order is the slot, not the file order. The matrix rows are unit vectors (determinant -1: a mirrored frame **[inf]**). All 152 positions lie inside the box of the world mesh. The file is written by a reflective serialiser (`0xae9330`); the other entity types it can carry do not occur.

### 4.2 Triggers: `.triggers`

**[obs]** 424 `Trigger` elements in 19 files: sphere (`posAndScale` X Y Z centre, W radius), seven flags, a `Powerplay` reference and the timelines to run. `idCRC` is the CRC-32 of `id` with initial value `0xffffffff` and no final xor (the exe's idCRC, docs/review/07 section 3.2) for all 424. 409 triggers name a powerplay defined in the `.powerplays` file of their own subtrack; 15 do not (7 in nem_training, whose level has no `.powerplays` file at all, 8 elsewhere: authoring leftovers, none disabled). Of their 502 timeline references 494 are `Timeline` elements of the powerplay, 7 appear only in event id strings and 1 is nowhere. The Havok trigger phantoms of the `hkpps` file (439 boxes) are named after the trigger id: 424 of 439 match an XML trigger.

### 4.3 Visibility: `SectorVisibility.xml`

**[obs]** 1,324 rows (one element `qNNN` per sector) and 207,338 attributes `qMMM = off | low | mid` (163,891 off, 39,237 low, 4,210 mid). The direction of the relation and its use by the renderer are **[?]**; the crate keeps the rows in file order.

**[obs]** (P15, docs/37 section 8) Direction and use are read: in the loader `0x7c3b00` the element is the sector the camera is in and each attribute names a target sector (`row[c][s]`, `off` 0, `low` 1, `mid` 2, the enum has a fourth value `detail` = 3 that no file uses and that is the default of every unlisted pair); the renderer takes `min(level by distance, row[c][s])` with `c` the sector whose quad A contains the eye. Quad A is therefore the camera footprint and quad B (extruded over the models' height) the frustum volume; every model centre lies inside quad B of its sector in the 11 levels.

### 4.4 Powerplay definitions: `<level>.powerplays`

**[obs]** 1,663 `Powerplay` elements in 13 files: flags (`Repeatable`, `AICanTrigger`, `RouteChanging`, `OpenShortcut`, `TotallyUndriveable`), levels (`MasterMaterial`, `PowerLevel`, `RubberneckRestriction`, `CrashIsMessy`), a world matrix, `EventParams` (3,898 events carrying 3,938 typed parameters: type 1 integer, 2 float, 5 and 6 a CRC), `Timeline` references with a transform and an `<Ambient>` scene graph. `Route` parameters (type 5) hold the CRC-32 of a route name of the AI track: 217 of 243 resolve (section 5). The 793 distinct timeline names (per subtrack) resolve to `powerplays/timelines/**` files, except `Powerplays\Timelines\barrel_water_T.xml`, which exists in no archive (a dangling reference in docks and graveyard, 6 definitions).

### 4.5 Placed models: `<level>_powerplayInfo.dat`

```text
 u32 count (LE)
 count x { u32 id = crc32(name)  u32 len  name[len] ("rca2_listing_ship3_mpr.cat")
           f32 x12 BIG-ENDIAN: 3x3 matrix row-major, then position
           u32 pre   u32 subtrack mask }
```

**[obs]** 340 models in 6 files (86 in docks). The floats are big-endian while the integers are little-endian (the file keeps the byte order of a console exporter **[inf]**). `pre` is 1 for `_mpr`/`_pre` models (visible before the powerplay), 0 for `_mpo`/`post` (340 of 340). The mask has bit i for subtrack `a + i`; bits of subtracks that do not ship occur (graveyard has masks 4 to 6), so it is a subtrack bit set of the authoring data, not bounded by the shipped subtracks. The authored name ends in `.cat` (the asset); the archive entry `<stem>.model` resolves for few records (section 4.8); `<stem><k>.model`, `k` the light rig index, resolves 223 more (docs/46 section 5.9).

### 4.6 Timelines

**[obs]** 605 timeline XML files exist in the seven powerplay archives (350 distinct), 587 outside the front end, holding 15,231 `TimeLine_Effect` entries (docs/review/07 section 2). The crate keeps each entry's name, type, transform, `Timer_Start/End/Stretch`, the other attributes and the child elements (`ModelOffset`, `Size`, `HalfExtents`, `Audio`, `Event`). The type names below come from the `Effect_Name` the data carries (the exe's 26 entry classes are in docs/review/07); counts are over the 793 timelines referenced by the subtracks (16,961 entries):

| Type | Count | Name in the data | `EffectKind` |
|---:|---:|---|---|
| 0 | 8,642 | `...\Effects\Particles\<group>\X.cat` | particle emitter |
| 1 | 808 | `...\Effects\Lights\X.cat` | light |
| 3 | 228 | `...\Effects\Particles\Geometry\X.cat` | geometry particle |
| 4 | 1,797 | `Powerplays\Timelines\X_T` | nested timeline |
| 5 | 1,228 | `Powerplays\Animations\<level>\<powerplay>\X` | animated model |
| 7 | 1,229 | `instance|box.cat` or empty | moving asset or box |
| 8 | 2,090 | `AudioEvent '<name>'` | audio |
| 9 | 429 | `AreaOfEffect` | area of effect |
| 11 | 40 | `ActionZone` | action zone |
| 12 | 116 | `CameraHelper` | camera helper (rewind marker, docs/review/07) |
| 13 | 172 | `DangerZone` | danger zone |
| 14 | 168 | `...\Effects\LensFlare\X.cat` | lens flare |
| 15 | 14 | `...\Effects\Particles\Screen\X.cat` | screen particle |

**[obs]** The particle emitters and lights of a level are therefore these entries: their position is the entry transform, their life the timer window. 889 entries have `Timer_Start` above `Timer_End` (no negative start): the exe's handling is **[?]**. The `<level>_collision_tl.xml` files (249 timelines in 6 files) give, per object name, the timeline that a collision starts (flags and `collisionMagnitude`).

### 4.7 Moving assets

**[obs]** `moving_assets.xml` (level archive, 9 files, 441 nodes, 252 instances) and the powerplay copies (5 files, 281 nodes, 156 instances) are `NODE_FACTORY` scene graphs: static positions, spline positioners (control point matrices, speed), rotation and oscillation positioners, and `INSTANCE Name Path Id Flags` leaves naming a model such as `Powerplays\Animations\AA\AA_car_van_black` (ambient traffic). The same graph is the `<Ambient>` of powerplay definitions. 24 of the 252 instance models resolve as `<path><name>.model` in a powerplay archive; the other 228 and the 32-bit `Id` (not an archive hash, not the CRC of any name tried) are **[?]**.

### 4.8 Do the references resolve? Often not, and the counts are frozen

**[obs]** The task asks that every instance references an existing model. It does not hold for the model references of the placement data, and the crate states the counts instead (`LevelArchives::exists`, frozen in `tests/levels.rs`, recomputed in `check_level_crate.py`). The convention of the 1,050 resolved names is `powerplays/animations/<level>/<powerplay>/<name>.model` (and `.../<level>/{pre,post}/<stem>.model` for 7 of them); a model path is `normalize(<authored path>) + ".model"`.

| Source | References | Resolve in a powerplay archive |
|---|---:|---:|
| Placed models of `_powerplayInfo.dat` (`pre`/`post` directory of the level, then the level directory) | 340 | 35 |
| Animated-model timeline entries (type 5, `Effect_Name` + `.model`), per subtrack, distinct timelines | 1,228 | 620 |
| `INSTANCE` leaves of the level `moving_assets.xml` | 252 | 24 |
| `INSTANCE` leaves of the powerplay `moving_assets.xml` | 156 | 24 |
| `tl.xml` instances (all suffixes, prefixes, cases) | 4,353 | 0 |
| Triggers naming a powerplay of their subtrack | 424 | 409 |
| Highlight tags naming a powerplay of their level | 107 | 98 |
| Timeline references of the powerplay definitions (distinct per subtrack) | 799 | 793 (the missing one is `barrel_water_T.xml`, referenced by 6 subtracks) |
| Streamed textures of the sector info | 5,409 | 5,409 |

**[obs]** The powerplay archives hold 2,646 model entries of which 2,636 have a recovered name (2,621 before the J24 rules, 1,031 before the R1 rules of `docs/03`, which found the `<level>/generic/` copies, the `aa/` ambient models and the part-numbered pre/post models `_mpr0..5`, `_mpo0..5`); among the type-5 names that do not resolve are the collision proxies ending in `_i` (`rca00_coll_walls3_i`), which name physics objects, not models **[inf]**. The remaining names stay **[?]**; no loader string builds them (`0x7a7b30` formats `%s%s%cGeneric%c%s%c%s` and `%s%s%c%s%c%s`, arguments not traced).

## 5. The AI track is in the level archives, and the `.lip` file is fully decoded

**[obs]** Loader `0x49d850` (caller `0x4a8f90`). The five files of a subtrack, 18 sets in all (docks D has none):

```text
 .lip         u32 x6 record sizes (0x50 node, 0x100 link, 0x34 section, 0x30 node extra, 8 link extra, 0x10 section extra)   u32 x3 counts (nodes, links, sections)
              from file offset 0x24, with no gap:  n x 0x50 nodes | l x 0x100 links | c x 0x34 sections | n x 0x30 node extras | l x 8 link extras | c x 0x10 section extras
              node    +0 quat x y z w | +0x10 position | +0x20 in-links x4 | +0x30 out-links x4 | +0x40 width | +0x44 u8 n_in, n_out | +0x48 own index
              link    +0 start node | +4 end node | +8 box min, +0x18 box max (vec4, w=1) | +0x30 quat | +0x40/+0x50/+0x60/+0x70 start, end, left, right plane normals
                      +0x80.. flattened copy | +0xc0 left, right, centre length | +0xcc section | +0xd0 prev links x4 | +0xe0 next links x4 | +0xf0 u8 counts | +0xf4 distance | +0xf8 own index
              section +0 first link | +4 last link | +8 length | +0xc u8 n_prev, n_next, u16 link count | +0x10 prev sections x4 | +0x20 next sections x4 | +0x30 own index
 .linkorigins u32 n   n x f32      one per link (distance along the lap)
 .logicinfo   serialised struct (below): mFirstLink mFirstCheckpoint mLapCheckpoint mCircuitLength mStartingOffset mFirstLapLength mSecondLapLength mLapLinkToCPLength StartPositions
 .checkpoints serialised struct: Location{ Pos, Row0, Row1, Row2 }  Size  AILink{ mLinkIndex, mHitFraction }  NextCP{ mpCheckpoint, mLinkIndex }
 .nis         'i' (0x69)  u8 count  count x { u16 id, name NUL-terminated, u8 flag }
 serialised   u32 0x00030000  chunk;  chunk := u32 0xCDAB0DF0, u32 size, body;  field := u32 crc32(name), value;  footer word 0xBADCADDE in the size
```

**[obs]** Validation against the text dumps stored in the same archives (`Track =====` with `Node [i] Pos (x, y, z)`, `Link [i] Node A [a] Node B [b]`, `SECTION n BEGIN/END`; `Total Links = N` with sideways links): each of the 18 tracks pairs with exactly one dump; the 3,954 node positions agree (integer part), the 4,084 link end nodes and start nodes agree (the start node of a link is the node whose `out_links` holds it), the 344 section counts agree. The 4,084 sideways-link lists of the second dump are in the data but their place in the `.lip` is **[?]**.

**[obs]** `.logicinfo` is 288 bytes in all 18 files with one layout; `mStartingOffset` equals `linkorigins[mFirstLink]` and `mFirstLapLength = mCircuitLength - mStartingOffset + mLapLinkToCPLength` (within 0.2) for all 18; `mSecondLapLength` equals the circuit length; first link, first and lap checkpoint are 0 and `StartPositions` is empty (the grid is in `.entities`). `.checkpoints` is 348 bytes in all 18 files: one checkpoint, the lap checkpoint, with an orthonormal frame and an `AILink` below the link count. The field names are CRC-32 of the reflected names read from the exe (`mFirstLink`..., `Location`, `Pos`, `Row0`..`Row2`, `X`, `Y`, `Z`).

**[obs]** Route names: 175 routes in 18 files. Powerplay events open and close routes by the CRC-32 of the route name (`Timeline tried to open/close a route ... (CRC...)`, `0x49d260`): 217 of the 243 `Route` parameters match a name of their own subtrack's `.nis` (the others name routes of empty entries or of another subtrack). This confirms the statement of docs/review/08 section 7.

**[obs]** The `.lip` is the lane geometry (class `SSAITrack::cTrack`, read by `0xae8520`, fixups `0xae8ea0` node, `0x49d000` link, `0xae9010` section; accessors `0xa1b9e0`..`0xa1df40`), fully decoded (`ss_level::track`, `specs/checks/check_ai_lane.py`, `ss-level/tests/lane.rs`, 29 assertions). The earlier reading of the layout was off by four bytes (the "header word 9" is the first float of node 0), which hid the structure: the first record block starts at `0x24`, the blocks follow with no gap, and the file length is exactly `0x24 + n*0x50 + l*0x100 + c*0x34 + n*0x30 + l*8 + c*0x10` in all 18 files. The "13-word link table" is the **section** block (344 sections in all, the same figure as the dumps) and the old "sections and 1,408-byte tail" are the three extras.

| Record | Decoded content (all 18 tracks) |
|---|---|
| node (3,954) | orientation quaternion (x, y, z, w; 3,943 within 2 % of unit length, 1,442 pitched), position, up to 4 in-links and 4 out-links, **width** of the road (3.0 to 70 m), own index; `+0x1c` and `+0x4c` are zero. The lateral axis of the frame is the quaternion applied to (1, 0, 0), the direction of travel the quaternion applied to (0, 0, 1) (`0x5010f0`: two Hamilton products `q * v * conj(q)`, **without normalising**: 52 of 52 cases bit-close on the interpreter, `tools/ai/golden_lane.py`; 11 nodes have a non-unit quaternion) |
| node extra (3,954 x 12 words) | word 3 = **racing-line fraction** across the width from the `-side` edge (0.5 = centre in 2,124 nodes; the racing point is `edge(-1) + fraction * (edge(+1) - edge(-1))` with `edge(k) = position + side * width * k / 2`, `0xa1db10`); word 9 = the "Respot Speed Overwrite" of the text dumps (16 nodes); bytes of word 10 = Can respot (byte 0), Crash zone (byte 2), DropZone (byte 3; 778 nodes), checked on all 3,954 against the dumps; `TriggerZone` is False in every node. Words 1, 2 (`-1.0` unless set to 75..100 / 10..40), 4, 5 (1.0 unless 0.3..0.7 / 5), 7, 8, 11 stay unnamed **[?]** |
| link (4,084) | start node, end node (every node lists the link in its out/in list), box of the four edge corners (about 2 m sideways, 15 m up and down; contains the four corners in 4,035 links), orientation of the link, four **plane normals**: start plane = forward of the start node, end plane = backward of the end node (equal within 0.01 in 2,500 / 2,501 links; in the others the normal takes the slope of the link in y, the rule is **[?]**: the exe reads the stored normals, so nothing depends on it), left plane and right plane = the normals of the left and right edge lines in the horizontal plane (unit length in 3,978 links), a flattened copy of the four at `+0x80`, **lengths** of the left edge, right edge and centre line (3-D lengths of the edges of the node frames, within 0.05 in all 4,084 links), section index, up to 4 previous and 4 next links (equal to the in-list of the start node and the out-list of the end node in all 4,084), the distance of the link start from the start of its section at `+0xf4` (0 for the first link of each of the 344 sections; the step to the next link lies between the left and right edge lengths in all 3,740 steps) and the own index. The link extra is two floats (cumulative distance from the lap origin and the distance left) |
| section (344) | first link, last link, length (about the racing-line length, `+0xf4` of the last link plus its length minus that of the first within 1 % in 240 sections), previous/next section lists, link count (344 of 344 equal to the links naming the section, which chain from first to last) |

The two vec4 of a link are therefore a bounding box and the "Bezier handles" idea of the earlier docs was wrong (mistake in docs/44 section 7). The exe uses the planes as follows (`0xa1ba70`, `0xa1bd40`): the along coordinate of a point `p` is `n_start . (p - A_left) / (n_start . (p - A_left) + n_end . (p - B_right))` and the lateral coordinate `n_left . (p - A_left) / (n_left . (p - A_left) + n_right . (p - B_right))` (`A_left`, `B_right` = `edge(-1)` of the start node and `edge(+1)` of the end node), both in [0, 1] inside the link. The sideways-link lists of the second text dump are **not** in the `.lip` (every word of the link record is accounted for; the zero words are `+0x28`, `+0x2c`, `+0x4c`, `+0x5c`, `+0xfc`): they are tool output, not read by the exe.

## 6. Authored files the exe never reads

**[obs]** `subtracks/<s>/tl.xml` (17 files, 4,353 instances `InstanceData_Name` plus a 4x3 matrix): the strings `InstanceData`, `NumberInstances`, `TL_Instances` and `tl.xml` occur nowhere in the exe, and no loader builds this path (the loader `0x53d910` builds `tl.hkColl` for the collision of the same subtrack). The header count equals the number of instances in all 17 files. The model names (`Environments/Objects/TL_Instances/x/x`, 107 distinct in docks) match no entry under any suffix, prefix or case tried, so the task's "every instance references an existing model" cannot be checked for them, and the unreadable-by-the-exe fact explains why: **[inf]** the file is an export of the track-layout tool, whose objects are baked into the sector models and the `tl.hkColl` mesh. The crate parses it for completeness.

## 7. Collision and physics packfiles: counted, not followed

Read with the `hkx` crate (docs/16); the crate stores class counts and the few values below, not the geometry.

| File | **[obs]** content |
|---|---|
| `physics/<level>.hkcoll` | one `hkpExtendedMeshShape` (subparts, 719,813 triangles over 11 levels, box centre and half extents) and one `hkpMoppBvTreeShape`, `cHavokMeshMaterial` x N |
| `subtracks/<s>/tl.hkcoll` | same layout; the file is byte-identical in every level that has subtrack A (hash `ebff99b0`) |
| `physics/<level>.hkrbxs` | 118 respot boxes in 10 files (`HavokRespotBoxExportUserData`: rigid body with a box, `forceCrash` set on 80); 117 lie inside the world box |
| `subtracks/<s>/<level>.hkrbs` | 372 prop groups (`SingleBody_UD`, `CompoundBody_UD`) naming 9,065 bodies by `instanceName` (`wooden_crate_small`...); rigid bodies are templates near the origin, the instances are `hkpConvexTransformShape` objects (1,883 in docks A) |
| `subtracks/<s>/<level>.hkpps` | 439 trigger phantoms (boxes, `eventName` = XML trigger id), 1,450 areas of effect (event name `powerplay id, timeline id, event id`: 1,150 name a powerplay and a timeline of their subtrack), 2,742 animated systems (`fileName`, `eventName`, id), 2,570 animated rigid bodies |

**[?]** The link from `bodyIds` and shape keys to the instance transforms of the props, and the pose of animated bodies (hkaAnimation containers, spline and delta-compressed animations), are not followed.

## 8. Lights, particles, cameras: partly decoded

- **Light rigs.** **[obs]** `resident.ark` holds `environments/subtracklightrigs.txt` (`level:SUBTRACK:rig`, 12 distinct rigs, 28 uses over the 11 levels, the table the exe prints as "subtrack/lightrig combos"); the 28 rigs exist as `lightrigs/<rig>/<rig>.gbx` in the level archives (sizes 457 bytes and up) together with `fogboxes_<rig>.params` and `ambientlightboxes_<rig>.params`. **[?]** The `.gbx` content is not decoded: it starts with `u32 count (5)` then entries `{u32 crc(class) | u32 len | class | u32 crc(name) | u32 len | instance name | payload}` with classes such as `Prop Draw Distance` and `Ambient Light`, whose payload packs floats on non-aligned offsets. The placed lights of the timelines are section 4.6.
- **Particle emitters.** **[obs]** The emitters placed by a powerplay are the type-0 entries of section 4.6 (8,642). The ambient emitters loaded from `Subtracks/%s/Particles/TimelineParticles/%s/%s` (`0xc14ddc`) were not found in any archive under the names tried **[?]**.
- **Camera splines.** **[obs]** `cameras/camerasplines.xml` of each level archive (183 splines, 485 control points over 6 levels): `Spline ID Length`, a transform, `Control_Point ID SegmentLength` with a transform. The `SplineID` values of camera data are signed in `.params` and unsigned here (compare as `u32`). 166 of the 183 `Length` values equal the sum of the segment lengths within 1%. The AI track does not use these splines; whether any AI file refers to a `SplineID` is **[?]**.

## 9. Crate: pure, byte-based, every part optional

| Module | Content |
|---|---|
| `names` | the path rules of section 2, `crc32`, the `<level>.streamtex.NNN` name, the rig file parser |
| `read`, `xml`, `serial` | bounds-checked cursor; minimal XML tree (attributes only, entities, 64 levels); chunked serialisation |
| `sectors` | `SectorInfo`, `Sector::{resources, bounds_xz}`, streaming constants |
| `entities`, `triggers`, `visibility`, `tl`, `highlights`, `splines`, `moving` | one parser each |
| `powerplay` | definitions, placed models, timelines with `EffectKind`, collision timelines |
| `collision` | `summarize`, `world_mesh`, `respot_boxes`, `props`, `powerplay_parts` |
| `track` | the five AI track files |
| `description` | `LevelArchives` (borrows `ArkSource`s) and `LevelDescription::build` |

Design: pure and byte-based (callers hand over archives through `ss_assets::ark::ArkSource`); every part of a level is optional and failures are collected in `LevelDescription::failed` and `absent` instead of aborting; no panic on damaged input (truncation and byte flips of real files, `tests/robust.rs`). Dependencies: `ss-assets`, `ssark`, `hkx` (a path dependency of this crate only).

| Test | Claim |
|---|---|
| unit tests (`src/`) | XML tree and rejects, CRC, ENTS and sector info records, `.powerplayInfo` record layout, chunk nesting, route file, truncations |
| `tests/levels.rs` | about 80 frozen figures of the 11 levels (counts, CRC checks, reference resolution, bounds inside the world mesh, effect kinds) |
| `tests/track.rs` | the 18 tracks against their dumps (nodes, links, sections, identities of `.logicinfo`, checkpoint frames, routes) |
| `tests/streaming.rs` | sector info against the `ss-assets` manifest: pairs named by index, pool sizes, quads |
| `tests/robust.rs` | damaged input never panics |

`check_level_crate.py` reads the archive tables from the game folder, not from `out/`, applies the rules of section 2, recomputes with `ElementTree` and plain struct reads every count that the Rust tests print (59 compared), counts the Havok object classes with the `hkx` reader, checks the new names, runs `cargo test --release -p ss-level` and the wasm32 build.

## 10. Names recovered: 5,520 new, all hash-validated

**[obs]** `tools/names/levels.py` applies the rules of section 2 and writes `analysis/ark-names-levels.tsv`: 5,520 new names, all hash-validated and content-typed (5,405 stream textures `<level>.streamtex.NNN`, 115 level and powerplay files), 286 rows already in `ark-names.tsv`. Eight rows contradict grade C rows of `ark-names.tsv` (chance hits of the wide stages) and are kept out of the file: `params/pp_drawdists_powerplant_a.params`, `subtracks/a/powerplant.triggers`, `physics/downtown.hkcoll`, `physics/downtown.hkrbxs`, `graveyard.streamtex.166`, `downtown.streamtex.307`, `downtown.streamtex.512`, `nem_graveyard.streamtex.059`. The table is merged into `ark-names.tsv` and `ssark/names.tsv` (`tools/names/merge_levels.py`): 8,114 names, stream group 8 -> 5,413 (corrected: this line said the merge was pending). Three of the eight conflicts were settled afterwards: the P11 template rule replaced those grade C rows by the level paths (5 conflicts remain). The P11 rules of `docs/03` then raised the table to 9,119 names (the level rows rose from 367 to 480, takedown-sequence params and the light-rig files among them), and the P18 rules of `docs/03` to 9,132 (13 resident names).

## 11. Not decoded or not done

- ~~Static model names~~ named by the R1 rules (`docs/03`): `<sector>_rig<k>{l,md}.model`, with `<sector>_rig<k>md.model.stream` in the stream archives. **[obs]**
- **Model references** that do not resolve (section 4.8): 305 of 340 placed models, 608 of 1,228 type-5 entries, 228 of 252 moving-asset instances.  **[?]**
- **`tl.xml` model names** (section 6) and **ambient particle files**.
- **`.gbx` light rigs** (section 8) and the **positions** of fog and ambient light boxes (the `.params` give colours and fade distances only).
- **AI track internals** listed at the end of section 5; **sideways link lists**.
- **Prop instance transforms** and animated body poses (section 7); `hkHBXs`.
- **Sector item slots** (the six `value` words and the 16-slot flags), the exact feed of the distance function, the rounding rule of the pool sizes, the direction of `SectorVisibility`.
- **Subtrack mask** semantics beyond "bit i = subtrack a + i", timelines whose start is after their end (889), and the trigger and highlight references that dangle (15 and 9).
- **Camera director data** found among the unnamed level entries (`!directory: /CameraDirector/...`, `/Cameras/Data/<id>.params`): belongs to `ss-camera`; their archive names were not recovered.

## 12. Corrections for earlier chapters

- `docs/review/08` section 7: the AI track is found (section 5); a note was added there. `docs/mistakes.md` entry 97 ("not found under these patterns") is superseded.
- `docs/review/12` section 5.3: `.sectorInfo` is read, not inferred; a note was added.
- `docs/23` sections 7 and 9: placements and the streamed texture order are settled here; notes added.
- `docs/review/07` section 2: 605 timeline files are present (587 outside the front end), 15,231 entries outside the front end, both reproduced by the check.
- The names of the stream archive (`ark-names.tsv`: 8 resolved of 6,998) rise by 5,405 with the table of section 10 (merged: 5,413 resolved of 6,998).

## 13. Reproducing

```bash
cd ss && cargo test --release -p ss-level -- --nocapture          # prints the FIG lines
cargo check --target wasm32-unknown-unknown -p ss-level
python3 specs/checks/check_level_crate.py                          # all assertions, about 4 minutes
python3 tools/names/levels.py                                      # rewrites analysis/ark-names-levels.tsv
```

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Is the AI track data in the level archives? | yes: five files per subtrack, 18 sets, path `Event/RACING/TrackLogic/<s>` | **[obs]** |
| Is `.sectorInfo` a file with an exact layout? | yes: 11 files, each ending at its last byte, `first/count` tiling the index list | **[obs]** |
| How many streamed textures pair with the `SXET` containers? | 5,409 of 5,409 | **[obs]** |
| Is the `.lip` decoded? | yes: nodes, links, sections and their extras, 18 of 18 files sized exactly | **[obs]** |
| What do the sector visibility rows mean? | the element is the camera's sector, each attribute a target sector; the renderer takes the minimum with the distance level | **[obs]** |
| Do the model references resolve? | no: 35 of 340 placed models, 620 of 1,228 type-5 entries, 24 of 252 moving-asset instances | **[obs]** |
| Does the exe read `tl.xml`? | no: none of its strings occurs | **[obs]** |
| How many names did this task recover? | 5,520 new, hash-validated and content-typed | **[obs]** |

**What is not known yet.** The rounding rule of the pool sizes, the meaning of the six per-sector `value` words, which quad feeds `0x82d4e0`, the model names that no loader string builds, the contents of the `.gbx` light rigs, the prop instance transforms, and the sideways-link lists of the AI dumps. Section 11 keeps the full list.
