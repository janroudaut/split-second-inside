# 16 — Havok 5.5 packfiles: a middleware format read without the middleware

**The question.** 195 entries in the archives start with the magic `57 E0 E0 57 10 C0 C0 10` ([04](04-resource-contents.md); 193 files once extracted, section 3), and the physics data of the game lives in them. Havok names such files `.hkx` **[ctx?]**; here they are `.w57`. The executable was not read for this task (the REA tools were not used). Can the collision and rigid-body data be decoded from the files alone, from the structure of Havok's packfile format known from memory, and how far can the decoding be checked? The test is internal consistency: if the reflection embedded in each file is read correctly, every one of the objects must decode to plausible values.

Task T4: a standalone Rust reader for Havok binary packfiles (`.w57` / `.hkx`), then an inventory of what the game files contain.
Code: crate `hkx/` (I/O-free lib + `hkx-dump` binary), scripts: `tools/hkx/`.

> Provenance: written by Claude under human direction. Legend: **[obs]** observed in the files (or by running the reader), **[inf]** inferred, **[?]** unknown / unverified, **[ctx]** general historical knowledge, never measured here. The Havok version (5.5.0) is one of the datable facts of [01](01-first-contact.md); the engine-side use of these files is in `docs/12` and `docs/13`.

No claim about the executable's code is made here: the REA tools were not used (session reserved).
Everything touching `cSSHavokBinaryPackfileReader` therefore remains **[?]**.

## 1. Method: the header from memory, every field revalidated over all 193 files

1. Count: `find out -name '*.w57' | wc -l` → **193** files [obs] (not ~295 as assumed at the start, see "Mistakes").
2. Hexdump of several files, comparison with the structure of the Havok 5.x `hkPackfileHeader` known from memory;
   **each field was then revalidated by a script over the 193 files** (`tools/hkx/invariants.py`).
3. Rust reader (`hkx/src/lib.rs`): header, sections, fixups, class names, objects (via virtual fixups).
4. Reflection (`hkx/src/reflect.rs`): decoding of the `hkClass` objects embedded in `__types__`, then generic decoding of every
   object of `__data__` from its class. All 193 files decode entirely (cf. §4).
5. Value consistency: extraction of all `hkpRigidBody` objects (`hkx-dump --bodies`) and cross-checking (masses, frictions, motion types).

## 2. Established format: 32-bit little-endian, three sections, a fixup for every pointer

### 2.1 File layout

```mermaid
flowchart TB
    H["0x40-byte header<br/>magic, version, layout, contents, text version"]
    T["Section table<br/>3 x 0x30 bytes"]
    S0["Section 0 __classnames__<br/>u32 signature, 0x09, name, 0x00"]
    S1["Section 1 __types__<br/>hkClass and hkClassEnum objects"]
    S2["Section 2 __data__<br/>content objects"]
    F["End of each section<br/>local, global, virtual fixups"]
    H --> T --> S0 --> S1 --> S2
    S1 -.-> F
    S2 -.-> F
```

**Header (0x40 bytes, little-endian)** [obs, identical on 193/193 for all structure fields]:

| Offset | Size | Field | Observed value |
|---|---|---|---|
| 0x00 | 8 | magic | `57 E0 E0 57 10 C0 C0 10` |
| 0x08 | 4 | `userTag` | 30 (80 files), 1 (69), 5 (44) |
| 0x0C | 4 | file version | 5 |
| 0x10 | 4×u8 | layout: pointer size, little-endian, reusePadding, emptyBaseClassOpt | `4, 1, 0, 1` |
| 0x14 | 4 | section count | 3 |
| 0x18 | 4 | contents section | 2 |
| 0x1C | 4 | contents offset within that section | 0 |
| 0x20 | 4 | class names section | 0 |
| 0x24 | 4 | offset of the contents class name | variable (unused: the root is found by virtual fixup) |
| 0x28 | 16 | contents version, text | `Havok-5.5.0-r1` (193/193) |
| 0x38 | 8 | padding | `ff` × 8 |

The field names come from knowledge of Havok **[inf]**; the values are **[obs]**. The layout is therefore 32-bit little-endian:
the reader rejects any other layout (`Error::Unsupported`). **[ctx]** A Havok packfile records its pointer size and byte order in the header so that one content pipeline can export a file per target; the consoles of the period (Xbox 360, PlayStation 3) were big-endian PowerPC machines with their own layouts, so the PC file is one variant of several the tools could emit. **[inf]** This is consistent with the console-first codebase seen in [01](01-first-contact.md); no other layout is present in the 193 files.

**Section header (0x30 bytes)** [obs]: ASCII name on 19 bytes + a `0xff` byte, then 7 × u32:
`absoluteDataStart` (file offset), `localFixups`, `globalFixups`, `virtualFixups`, `exports`, `imports`, `end`.
The last six are offsets **relative to the start of the section data**. Verified: `exports == imports == end` everywhere,
that is, **no exports and no imports**; the data occupies `[0, localFixups)`.

**Fixup tables** (zone `[localFixups, exports)`), terminated/padded with `0xffffffff` [obs, padding verified on 193×3 sections]:

| Table | Entry | Meaning |
|---|---|---|
| local | `(src, dst)` | the pointer word at `src` points to `dst` in the same section (205,659 entries, all 4-aligned) |
| global | `(src, section_dst, dst)` | pointer to another section (134,743 entries; destinations: section 2 → 121,732, section 1 → 12,292 + 719) |
| virtual | `(object, names_section, name_offset)` | the word at `object` is the vtable; the object's type is the name at `name_offset`. `names_section` is always 0 [obs] |

Section 0 has no fixups; only sections 1 and 2 have any. No global fixup targets section 0 [obs].

**`__classnames__` section** [obs]: sequence of entries `u32 signature`, byte `0x09`, C name terminated by `\0`. Virtual fixups
point to **the first byte of the name** (entry offset + 5). 41 names in the smallest file, 117 distinct classes over the corpus.

**Objects** [obs]: the list of objects of a section = its sorted virtual fixups. The size of an object is not stored; the upper
bound is the distance to the next object, the exact size is `hkClass.objectSize`.
Total: 102,058 objects (9,426 in `__types__`, 92,632 in `__data__`); the contents are always the object at `(section 2, offset 0)`.

### 2.2 Embedded `hkClass` reflection [obs]

Each file embeds in `__types__` the `hkClass` of every class it uses (8,119 `hkClass`, 1,307 `hkClassEnum`).
**The 117 distinct classes have strictly identical definitions from one file to another** (textual comparison of members, 0 divergence).

Observed 32-bit layout (offsets in bytes):

| Structure | Fields |
|---|---|
| `hkClass` | `+0` name*, `+4` parent*, `+8` objectSize u32, `+0xC` interface count (0 on the sample seen), `+0x10` enums*, `+0x14` enum count, `+0x18` members*, `+0x1C` member count; `+0x20`: not examined [?] |
| `hkClassEnum` (16 B) | `+0` name*, `+4` items*, `+8` item count; `+0xC` not examined [?] |
| enum item (8 B) | `+0` value i32, `+4` name* |
| `hkClassMember` (**24 B**) | `+0` name*, `+4` class*, `+8` enum*, `+0xC` type u8, `+0xD` subtype u8, `+0xE` cArraySize u16, `+0x10` flags u16, `+0x12` offset u16, `+0x14` unused word (0 on the sample seen) [?] |

Member types encountered (Havok 5.5 numbering, validated by the decoding of plausible values): 1 bool, 2 char, 3/4 int8/uint8,
5/6 int16/uint16, 7/8 int32/uint32, 9/10 int64/uint64, 11 real, 12 vector4, 13 quaternion, 16 qstransform, 18 transform,
20 pointer, 22 `hkArray` (12 B: pointer, size, capacity), 24 enum (subtype = storage type), 25 inline struct,
26 `hkSimpleArray` (8 B), 28 variant, 29 cstring, 30 ulong. Member offsets are absolute within the object, **ancestors included**.

### 2.3 Class relations found

```mermaid
classDiagram
    hkReferencedObject <|-- hkpShape
    hkpShape <|-- hkpBvShape
    hkpShape <|-- hkpBvTreeShape
    hkpShape <|-- hkpShapeCollection
    hkpShape <|-- hkpSphereRepShape
    hkpBvTreeShape <|-- hkMoppBvTreeShapeBase
    hkMoppBvTreeShapeBase <|-- hkpMoppBvTreeShape
    hkpShapeCollection <|-- hkpListShape
    hkpShapeCollection <|-- hkpExtendedMeshShape
    hkpExtendedMeshShape <|-- hkpStorageExtendedMeshShape
    hkpSphereRepShape <|-- hkpConvexShape
    hkpConvexShape <|-- hkpSphereShape
    hkpConvexShape <|-- hkpBoxShape
    hkpConvexShape <|-- hkpCylinderShape
    hkpConvexShape <|-- hkpConvexVerticesShape
    hkpConvexShape <|-- hkpConvexTransformShape
    hkpConvexShape <|-- hkpConvexTranslateShape
    hkReferencedObject <|-- hkpWorldObject
    hkpWorldObject <|-- hkpEntity
    hkpEntity <|-- hkpRigidBody
    hkpWorldObject <|-- hkpPhantom
    hkReferencedObject <|-- hkpMotion
    hkpMotion <|-- hkpKeyframedRigidMotion
    hkpKeyframedRigidMotion <|-- hkpMaxSizeMotion
    hkpRigidBody ..> hkpMaxSizeMotion : inline motion
    hkpRigidBody ..> hkpShape : collidable.shape
```

Hierarchy read from the reflection [obs]. Containers and content:

```mermaid
flowchart LR
    R["hkRootLevelContainer<br/>149 files"]
    P1["hkpPhysicsSystem<br/>direct root, 44 files"]
    PD["hkpPhysicsData<br/>102 objects"]
    PS["hkpPhysicsSystem<br/>1318 objects"]
    RB["hkpRigidBody<br/>7389"]
    SH["hkp* shapes"]
    UD["In-house *ExportUserData classes"]
    AN["hkaAnimationContainer<br/>hkaSkeleton, spline"]
    R -->|namedVariants| PD
    R -->|namedVariants| UD
    R -->|namedVariants| SH
    PD -->|systems| PS
    P1 -->|rigidBodies| RB
    PS -->|rigidBodies| RB
    RB -->|collidable.shape| SH
    UD -->|rigidBody or system| RB
    UD -->|animContainer| AN
```

## 3. Figures: 193 files, all decoded, and no constraint, action or phantom among them

Cross-checked by `find` / `tools/hkx/inventory.py` / `tools/hkx/invariants.py` [obs].

- **193 files, 193 parsed without error** (100%), **193 fully decoded** by the reflection (the 92,632 objects of `__data__`: no error;
  test `whole_corpus_parses_and_decodes`). Single contents version: `Havok-5.5.0-r1`.
- Sizes: min 4,656 B, median 56,256 B, max 6,276,592 B, total 91,755,840 B (≈ 87.5 MiB).
- Breakdown: `resident` 91, `docks` 15, `downtown` 13, `graveyard` 10, `powerplant` 10, `nem_downtown` 8, `nem_graveyard` 10, `nem_storm` 8,
  `nem_training` 8, `nem_warehouse` 7, `airport_test_03` 7, `end_sequence` 6 (sum = 193). The "91 packfiles" of `docs/12` corresponds to `resident` alone.
- Root: `hkRootLevelContainer` 149 files, `hkpPhysicsSystem` 44 files. `userTag` correlation: 5 ↔ `hkpPhysicsSystem` root (44/44);
  1 and 30 ↔ `hkRootLevelContainer` (69 and 80) [obs]; meaning of the tag [?].

Histogram of the `__data__` classes (objects / files containing the class):

| Class | Objects | Files |
|---|---|---|
| hkaAnnotationTrack | 27,472 | 14 |
| hkaBone | 26,763 | 14 |
| hkpConvexTransformShape | 12,555 | 20 |
| **hkpRigidBody** | **7,389** | 138 |
| **hkpConvexVerticesShape** | **5,009** | 131 |
| hkpBvShape | 2,007 | 29 |
| hkpSphereShape | 1,577 | 63 |
| hkaAnimationBinding / hkaAnimationContainer / hkaSkeleton | 1,373 / 1,322 / 1,322 | 14 |
| hkaSplineSkeletalAnimation | 1,334 | 14 |
| hkpPhysicsSystem | 1,318 | 138 |
| hkpBoxShape | 1,129 | 45 |
| SingleBody_UD | 288 | 27 |
| HavokMaterialExport / cHavokMeshMaterial | 211 / 211 | 27 |
| hkpMoppBvTreeShape / hkpMoppCode | 210 / 210 | 55 |
| CompoundBody_UD | 112 | 16 |
| hkpPhysicsData | 102 | 102 |
| hkpStorageExtendedMeshShape (+ SubpartStorage) | 91 (+91) | 11 |
| hkpListShape | 66 | 10 |
| hkpExtendedMeshShape | 43 | 43 |
| hkaDeltaCompressedSkeletalAnimation | 39 | 6 |
| hkpCylinderShape | 18 | 18 |
| hkpConvexTranslateShape | 3 | 3 |

Full list: `python3 tools/hkx/inventory.py`. The classes `hkpConstraintInstance`, `hkpAction`, `hkpPhantom` have their reflection
but **no instance** in the data (0 objects) [obs]: the game exports neither constraints nor phantoms in the packfiles.

In-house classes (reflection present in the files: `Havok*`, `SingleBody_UD`, `CompoundBody_UD`, `cHavokMeshMaterial`) [obs]:
export data from an editing tool: `HavokExportUserData` (enum `eObjectType`), `SingleBody_UD` (family, breakability,
`instanceName`, `bodyIds`, `bodyParentIds`), `CompoundBody_UD`, `HavokAreaOfEffectExportUserData` (impulses, delay, duration),
`HavokTriggerPhantomExportUserData`, `HavokRespotBoxExportUserData`, `HavokAnimatedSystemExportUserData` (animation bound to a system, `fileName`,
`eventName`, bounding volume data), `HavokMaterialExport` (mesh, indices, vertices, material). The gameplay role of each is [inf] from the names.

### Decoded values (step 3)

Classes decoded down to readable fields: `hkpRigidBody` (and ancestors `hkpEntity`, `hkpWorldObject`, `hkpMotion`, `hkMotionState`),
`hkpConvexVerticesShape`, `hkpPhysicsSystem`, `hkRootLevelContainer`, skeletons/animations `hkaSkeleton`, `hkaSplineSkeletalAnimation`, in-house classes.

Consistency over the **7,389 rigid bodies** [obs]:

- Motion types: `MOTION_BOX_INERTIA` 4,158, `MOTION_KEYFRAMED` 2,316, `MOTION_SPHERE_INERTIA` 871, `MOTION_FIXED` 44.
- **Perfect invariant**: all keyframed/fixed bodies (2,360) have a zero inverse mass; all dynamic ones (5,029) a finite mass.
  Mass = 1 / `inertiaAndMassInv.w`: from 1 to 10,000 kg; 1 kg for 3,582 bodies (probable default value [inf]), then 20 kg (201), 40 (172), 24 (172), 25 (107)…
- Material: friction 0.5 (4,810) or 1.0 (2,570), a few 0.95 / 0.405 / 0.198; restitution 0.4 (7,383 of 7,389); `responseType` = `RESPONSE_SIMPLE_CONTACT`.
- Body shapes: `hkpConvexVerticesShape` 4,455, `hkpBvShape` 2,007, `hkpSphereShape` 560, `hkpMoppBvTreeShape` 210, `hkpBoxShape` 129, `hkpCylinderShape` 18,
  `hkpConvexTransformShape` 7, `hkpConvexTranslateShape` 3.
- Positions (translation of `motionState.transform`): x ∈ [−1906; 1432], y ∈ [−260; 276], z ∈ [−1136; 1682], no NaN; order of magnitude
  consistent with levels several kilometres wide [inf]. Many bodies are at the origin (frame local to the system) [obs].
- Enums decoded with their names (`MotionType`, `ResponseType`, `AtomType`, `weldingType` = `WELDING_TYPE_CLOCKWISE`…).
- `hkpConvexVerticesShape`: 5,009 shapes, 79,037 vertices in total, median 11, max 175 per shape. The 4 `Vs_*` hulls of file `resident/455c60cb.w57`
  have `aabbHalfExtents` ≈ (1.18; 0.63; 2.54) m: the size of a car (2.4 × 1.3 × 5 m) [inf].
- The containers named `Vs_Environment`, `Vs_Object`, `Vs_Vehicle`, `Core` appear in 47 files (names counted); in `resident/455c60cb.w57`,
  each references one `hkpConvexVerticesShape`: one collision hull per category [inf, names only].
- Animations (`end_sequence/20ebeb5c.w57`): `hkaSplineSkeletalAnimation` of 10.0 s, 301 frames, `frameDuration` 0.0333 s (30 Hz), 2 tracks, 2 blocks;
  `referencePose` as 12 floats (translation, quaternion, scale) with a nearly unit quaternion [obs].
- Non-significant fields: some runtime fields are uninitialised noise (e.g. `boundingVolumeData.min`, `savedQualityTypeIndex`) [obs]; they are not to be interpreted.
- `hkpMoppCode.data` reaches 1,563,136 bytes in one file (`airport_test_03/11bfb809.w57`) [obs]: the largest content of the corpus is MOPP bytecode.

## 4. Test and portability

- `cargo test` (in `hkx/`): 4 tests on real files of `out/` — header/sections/object counts of `resident/_unnamed/42ad6018.w57`
  (40 bodies, 28 convex shapes, 37 `hkClass`), decoding of an `hkpRigidBody` (friction 0.5, restitution 0.4, `MOTION_SPHERE_INERTIA`, mass 1,000), rejection of truncated
  inputs / wrong magic, and **parse + decoding of all `.w57` files of the corpus** (≈ 9 s in debug). The tests fail (panic) if `out/` is absent.
- `cargo check --lib --target wasm32-unknown-unknown`: OK (I/O-free lib, no dependency).
- Tools: `hkx-dump [--reflect | --decode CLASS [--max N] | --verify | --bodies] files…`, `tools/hkx/inventory.py`, `tools/hkx/invariants.py`, `tools/hkx/explore.py` (hexdump annotated with fixups, exploration).

## 5. Limits

- Object decoding: no automatic pointer following (displayed as `->section:offset`). An unhandled member type would be rendered `Unsupported`; `hkx-dump --verify` also reports these cases and finds **none** over the 193 files [obs]. The content of blobs remains uninterpreted.
- The reader handles only file version 5, 32-bit pointers, little-endian.
- Blobs (`hkpMoppCode.data`, `hkaSplineSkeletalAnimation.data`, mesh vertices) are read as arrays of values; their semantics are not decoded.

## Mistakes made while reading the format

| What | Cause | Fix |
|---|---|---|
| The brief announced ~295 `.w57` | figure not cross-checked | `find out -name '*.w57' | wc -l` = 193; sum per folder = 193; `docs/12` (91) = `resident` folder alone |
| First reflection unreadable: after the 1st member, empty names and types 0 | `hkClassMember` assumed to be 20 bytes (3 pointers + 8 bytes) | actual size 24 bytes (extra final word), established by reading the name spacing in the hexdump; everything then decodes |
| `explore.py` crashed (`unpack_from` out of buffer) | fixup table read up to the bound without checking that a whole entry (12 B) fits in the `ff`-padded zone | condition `p + 4n <= end` (same guard on the Rust side) |
| First friction/restitution statistics wrong | wrong column indices in the aggregation script (y and z were read) | columns recomputed from the TSV header; figures of §3 come from the 2nd pass |
| 8,161 lines instead of 7,389 bodies | the `hkx-dump` header lines were mixed into the TSV output | filter on `out/` lines with ≥ 9 columns; cross-checked against the object histogram (7,389) |
| A read attempt targeted a `.bin` (`ERREUR tronqué`) | `ls | head -1` had picked a non-`.w57` file | no consequence; the scripts filter on `*.w57` |
| `decode_object` of a class without reflection silently returned an empty structure | `all_members` returns empty for an unknown class | explicit error `class X without reflection`; lets `--verify` prove coverage |

## What is not known yet

Eight open questions, each tagged **[?]**: the meaning of `userTag`, the last member word, the in-house reader's extra processing, the 1 kg masses, the MOPP and spline bytecode, the body-name pairs, what moves the keyframed bodies, and the `eObjectType` values.

1. Meaning of `userTag` (1, 5, 30): correlation with the root only. Does it merely distinguish "content types" on the `cSSHavokBinaryPackfileReader` side? [?]
2. Content of the final 4-byte word of `hkClassMember` and of the `hkClass+0x20` field (`m_defaults` default values?): not systematically examined [?].
3. Does `cSSHavokBinaryPackfileReader` add checks or processing (in-house relocation, versioning) compared with this reader? To be read in the exe when REA is available [?].
4. What does the 1 kg mass for 3,582 dynamic bodies mean (export default value, or mass recomputed at run time)? [?]
5. Internal format of the `hkpMoppCode` bytecode and of the `hkaSplineSkeletalAnimation.data` blocks: needed to reproduce terrain collision and animations; not decoded [?].
6. The shape body names `1265033353.-593453470,…` (`hkpBvShape` bodies of the levels): pairs of identifiers? Link with the `bodyIds` of `SingleBody_UD` [?].
7. The 44 `MOTION_FIXED` bodies and the 2,316 keyframed ones: what moves them at run time (`HavokAnimatedSystemExportUserData` animation, Powerplays)? [?]
8. Values of the `eObjectType` enum (exported object type) and mapping to the gameplay classes of the in-house layer (docs/13) [?].

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| How many packfiles, which version? | 193 `.w57` files (not ~295), all `Havok-5.5.0-r1` | **[obs]** |
| What is the layout? | 0x40-byte header, 3 sections (`__classnames__`, `__types__`, `__data__`), 32-bit little-endian, no exports or imports | **[obs]** |
| Is the reflection reliable? | yes: 117 distinct classes with identical definitions in every file; `hkClassMember` is 24 bytes | **[obs]** |
| Does everything decode? | 193 / 193 files, 92,632 `__data__` objects, 102,058 objects in all, no `Unsupported` member | **[obs]** |
| What do the files hold? | 7,389 rigid bodies, 5,009 convex hulls, shapes, skeletons and animations, in-house export classes; no constraints, actions or phantoms | **[obs]** |
| Do the values hold up? | keyframed and fixed bodies (2,360) all have zero inverse mass, dynamic ones (5,029) a finite mass | **[obs]** |
