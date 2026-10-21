# 28 — Audio and UI format crates (`ss-audio-formats`, `ss-gfx-formats`): decoding sounds and menus whose middleware cannot be run

**The question.** The sounds go through FMOD and the menus through Scaleform GFx, both closed libraries linked into a protected executable ([22](22-middleware-usage.md)), and the cutscenes through Bink. A port can neither call them nor read their source. What is the **minimum a pure Rust parser has to reproduce, and how do we know from the shipped data alone that it got it right?** Phase 2, task P8a. Two crates (no I/O: every entry point takes bytes; `#![forbid(unsafe_code)]`; `wasm32-unknown-unknown` builds) decode the data formats of [chapter 9 (audio)](review/09-audio.md) and [chapter 10 (interface)](review/10-interface.md). They parse; they do not play sounds, draw anything or run ActionScript.

> Provenance: written by Claude under human direction. Tags: **[obs]** measured by [`specs/checks/check_audio_gfx_formats.py`](../specs/checks/check_audio_gfx_formats.py) (a Python implementation written independently of the Rust code) or by a Rust test on the real data, **[inf]** inferred, **[?]** open, left as a documented TODO in the source, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain).

**[ctx]** FSB4 is the sample-bank format of FMOD Ex, and the Flash movies of the interface run in Scaleform GFx, a runtime that plays Flash content inside a game. **[ctx]** ActionScript 3 arrived with Flash Player 9 in 2006; **[obs]** the movies of this game use only ActionScript 1/2 opcodes (section 2.2). The strategy for all three formats is the same: the data is the specification, and an independent Python implementation is the cross-check.

| Crate | Modules | Real-data tests |
|---|---|---|
| `ss-audio-formats` | `fsb` (FSB4), `mpeg` + `mp2` (Layer II frame headers and decoder), `decode` (Layer II, PCM, Xbox IMA ADPCM), `fev` (FEV1), `mixer` (`DynamicMixer.xml`), `engine_states` (`Engine_States.xml`) | 6 (+4 unit) |
| `ss-gfx-formats` | `file` (container), `tags` (typed tags), `shape`, `action` (AS1/2 disassembler), `coverage`, `bink` (Bink 1 container), `bink_video` (Bink 1 video decoder, revisions `h` and `i`) | 4 + 2 Bink (+6 unit) |

Dependencies: `roxmltree` (audio only, pure Rust). The decoder is written in the crate; see §1.2 for why no codec crate is used.

## 1. `ss-audio-formats`: every sample is MPEG Layer II

### 1.1 FSB4 sample banks (15 files, 422 samples)

```text
0x00 "FSB4"   u32 samples   u32 sample-header block size   u32 data size
0x10 u32 version 0x40000    u32 header mode 0x40            0x18 8-byte bank link (also in the .fev)   0x20 16-byte hash
0x30 sample headers (variable size), zero padding, then the data block
     the padding makes 0x30 + header block a multiple of 32: 0 bytes (8 banks), 12 (2), 16 (5)        [obs]
sample header: u16 size (0x50, or 0x50 + 8 + 4n)  name[30]  len  compressed bytes  loop start  loop end  mode  freq
               u16 volume  i16 pan  u16 priority  u16 channels  f32 min dist  f32 max dist  i32 var freq  u16 var vol  i16 var pan
               [ "SYNC" u32 n  n x u32 positions ]
payload of sample i: starts at the running sum of the compressed sizes, each rounded up to 32 bytes
```

- **[obs]** `0x30 + header block + data block` equals the file size for all 15 banks; the sample headers fill the block up to the zero padding.
- **[obs]** Constant fields in all 422 samples: volume 255, pan 128, priority 128, distances 1.0 and 10000.0, variable frequency, volume and pan 0.
- **[obs]** Modes: `0x42220` (112, mono), `0x42240` (180, stereo), `0x80046240` (130). Bits `0x20` / `0x40` give the channel count. **Bit 31 is set exactly on the 130
  samples that carry a `SYNC` extension** (the looping ones: `intensity_1_a`, `helicopter loop`...). The meaning of the other bits is not needed and not named **[?]**.
- **[obs]** Loop end equals `length - 1` for 416 of 422 samples; loop start is non-zero on 121 of the 130 looping samples (music loop points). Each looping sample has 1 to 10 sync points (33 with one, 58 with two) that are sample
  positions inside the sample.
- **[obs]** The 7 `.fev` files and their 7 banks pair by the 8-byte link; 8 locale banks have no `.fev`.

### 1.2 The codec is MPEG audio Layer II, for every sample, and a strict decoder rejects part of it

**[obs]** All 422 payloads begin with an MPEG sync and walk as a clean sequence of Layer II frames: `frames x 1152 == length`, the frame sample rate equals the default
frequency, mono/stereo equals the channel count, and the frames fill the payload exactly. Rates: MPEG-1 44100 Hz (369 samples), 48000 (43), 32000 (2); MPEG-2 22050 (8).
There is **no PCM and no IMA ADPCM sample** in the shipped banks (bit `0x400000` is never set), and no XMA.

Consequences:

- `decode_mpeg` is the decoder the port needs. `decode_pcm8`, `decode_pcm16` and `decode_ima_adpcm_xbox` exist because the FSB4 format can carry them; they are tested
  on synthetic vectors only and carry no golden hash (the data has no sample to hash) **[inf]** for the FMOD flag value of IMA ADPCM.
- **[obs]** A strict decoder rejects part of the data. ISO 11172-3 forbids 32, 48, 56 and 80 kbps for non-mono MPEG-1 streams, and **51 of the 306 MPEG-1 stereo samples** use
  them (FMOD's encoder produced them, its decoder reads them). The one off-the-shelf pure-Rust decoder tried (`symphonia-bundle-mp3` 0.5.5) also applies the MPEG-1 restriction to the
  MPEG-2 stereo samples and fails on the first of them. The crate therefore has its
  own Layer II decoder (`mp2`): allocation tables a-d chosen by sample rate, mono/stereo and bitrate index (the MPEG-1 selection rule), table 3-B.1 for MPEG-2,
  joint stereo with an intensity bound, scale-factor sharing, grouped quantisers, polyphase synthesis with the ISO window (Table 3-B.3, stored as integers over 65536).
- **[obs]** Against ffmpeg on eight samples (mono and stereo at 22050, 32000, 44100 and 48000 Hz; checked by the Python check when ffmpeg is installed): same frame count,
  RMS within 0.2 %, peak within 16 LSB; sample by sample on four of them, the difference after rounding to 16 bits is at most **1 LSB** (on about 25 % of the samples). The
  Rust test locks frames, RMS and peak against the ffmpeg numbers, and an FNV-1a hash of the 16-bit output of each sample (`pcm_hash`) as a regression guard.
- **[obs]** Frames with scalefactor index 63 (forbidden by the standard) occur in the data (`debug_collision` and others); the decoder first rejected them and failed on those samples, it now reads them with the formula's value as ffmpeg does (FMOD does too **[inf]**), and all 422 samples decode ([doc 42](42-audio.md) §1.1).
- The original decoder is FMOD's. Bit-exact equality with it is neither claimed nor needed **[inf]**.
- **[ctx]** Layer II is a lighter codec to decode than Layer III; **[inf]** FMOD's tolerance of out-of-spec bitrates is why the data contains streams a standards-checking decoder refuses.

### 1.3 FEV1 event projects (7 files): the record boundaries tie out

Recovered by a recursive-descent parse that consumes each file up to a 12- or 28-byte trailer. The layout (see the doc comment of `fev.rs` for the exact order):

```mermaid
flowchart TB
    H["header: FEV1, version 0x3d0000, two u32, project name"] --> B["wave banks: flags, max streams, 8-byte link, name"]
    B --> C["category tree: name, volume, pitch, 2 x u32, children"]
    C --> G["event groups (tree): name, reserved, child count, event count"]
    G --> E["events: kind 8 or 0x10, name, GUID, 0x88-byte property block, tail, category name"]
    E --> U["N x 64-byte records (unexplained)"]
    U --> S["sound definitions: name, play mode, waves"]
    S --> W["wave: file, bank, FSB index, length in ms"]
    W --> T["trailer: tag 'comp' (+ 'sett' in 3 files)"]
```

- **[obs]** Counts: 255 events (214 simple `0x10`, 41 complex `8`), 232 sound definitions, 403 waves, in 7 projects (`FrontEndMenu`, `Global_Streamed`, `Music`, `DEBUG_Collision`,
  `DEBUG_GenericPowerPlays`, `DEBUG_particles`, `DEBUG_Surface`). The group count at the head of the section counts top-level groups; children follow their parent (global_streamed:
  12 top-level groups, 17 in all).
- **[obs]** The category named at the end of every event ties the record boundary: the parser finds the earliest length-prefixed known category name after the property block. The
  64-byte-record count and the position of the sound-definition table then agree with the arithmetic (`4 + 64 N`) in all 7 files, which is the evidence that no event boundary is wrong.
- **[obs]** A simple event (`0x10`) has a fixed 62-byte tail: `u16` sound-definition index, two `f32`, then constants, ending with `u32 1`. For `Rewind`, the index resolves to `/MENU/rewind`; for
  `Vehicle_toggle` it resolves to `/MENU/LR_toggle`; the index is a position in the file's sound-definition table, checked to be in range for all 214 simple events.
- **[inf]** Property block (0x88 bytes = 34 words, named by value): volume (`1.0`), pitch, two randomisations, priority (128 or 64), max playbacks, 3-D min and max distance (`1.0`, `10000.0`),
  cone angles (`360`), `800` and `600` in the looping `Rewind` events (fade times in ms). The full word array is kept (`EventProps::raw`).
- **[obs/?]** The tail of a complex event holds layers, parameters and envelopes; **only three things are decoded**: the layer sound-definition indices (pattern `02 00 ff ff 00 00 01 00 00 00 <u16>`,
  e.g. `Music_Level_5` references `/Music/front end level 5` and `..._intro`; `Vehicle_toggle` references `/MENU/LR_toggle`), the parameter names (length-prefixed strings in the tail: `param00`),
  and the final category. The numbers inside layers, parameters (value, range, flags) and envelope points are **[?]**. They are kept as raw bytes (`Event::tail`); a larger sample would be needed
  (41 complex events, 20 distinct sizes, 22 to 1922 bytes).
- **[?]** The N 64-byte records between the groups and the sound definitions (N = 2 to 7, 25 records in all) are unexplained; their first word is 6 (11), 3 (8), 2 (4) or 0 (2).
- **[obs]** Waves against the banks: 403 waves; the FSB sample at the wave's index has the same file name for **379**, a duration within 5 % for 375, and **3 waves point one past the end of
  `debug_surface.fsb`** (stale indices: the `.fev` and the bank were not rebuilt together). The rest are renamed samples (`LR_subscreen_toggle3.wav` pointing at `LR_toggle.wav`).
  A wave's `length_ms` is the duration of the source wave, not of the encoded sample.

Event-path vocabulary used by the interface: see §2.6.

### 1.4 `DynamicMixer.xml` and `Engine_States.xml`: one file that is not well-formed XML

- `DynamicMixer::parse` returns typed data: global volume/pitch and scalers, 16 groups with their 7 DSP slot tags, 4 default presets, 9 stacks, 67 presets (`Preset` = priority,
  transition, reverb preset, per-group modifiers; `Modifier` = value plus fade-in/out times and curves; DSP slot modifiers keyed by slot number). The tags keep their case:
  `FMod_Lowpass` (3) and `Fmod_Lowpass` (1) are different strings, as in the file **[obs]**; whether the original compares them case-sensitively stays **[?]** (chapter 9 §5.4).
- `EngineStates::parse` returns the state tree: `NormalDriving` with 5 sub-states (`IsANDState` 1.0 for `Skidding` and `RevLimiter`, 0.0 for the others) and 345 float parameters.
  **[obs]** The file is **not well-formed XML**: a comment contains `--`. The original reader tolerates it; the crate strips comments first.
- Of the 9 `_StateEngine/<car>.xml` bundles only the Engine file is parsed here (the per-type and per-car files are the same shape, not yet typed) **[?]**.

## 2. `ss-gfx-formats`: 136 movies, 49 opcodes, one way out

### 2.1 Container and tags

`GfxFile::parse`: `"GFX"` + version 8 + file length, RECT, 8.8 frame rate, frame count, tags; the length field must equal the file size. All 136 files parse, and every typed tag
**consumes its whole payload** (a parse that leaves bytes unread is an error), which is the main structural evidence for the layouts below.

- **[obs]** Frame rates 30 fps (110 files), 60 (23), 12 (3). 25 tag types at top level (histogram in the check): 6,092 `ShowFrame`, 8,050 `PlaceObject2`, 2,093 `DefineSprite`, 1,556 `ExportAssets`,
  1,466 `ExternalImage`, 1,241 `DefineEditText`, 1,071 `CSMTextSettings`, 996 `DefineShape`, 338 `DefineShape2`, 49 `DefineShape3`, 104 `DefineShape4`, 232 `DoAction`, 26 `DoInitAction`, 79 `DefineFont3`, 1 `DefineButton2`.
  Inside sprites: 9 tag types (170,567 `PlaceObject2`, 68,331 `ShowFrame`, 2,527 `DoAction`, 656 `SoundStreamHead2`, 142 `StartSound`).
- **[obs]** No `DefineFont`/`DefineFont2`/`DefineText`: all text is `DefineEditText` (HTML text with `$HudFontB`-style font names resolved through `ImportAssets2`).
- **[obs]** No clip actions and no button actions: all 2,785 action blocks are frame scripts (`DoAction`, including sprite frame scripts) and `DoInitAction`.
- Typed: shapes (fill styles solid / linear / radial / focal / bitmap, line styles incl. `LineStyle2`, edge records), `DefineEditText`, `DefineSprite` (recursive), `DefineButton2` (records, cond actions),
  `DefineFont3` (glyph outlines, code table, layout, kerning), `PlaceObject2/3` (matrix, colour transform, name, clip depth, filters, clip actions), `RemoveObject2`, `FrameLabel`, `ExportAssets`,
  `ImportAssets2`, `FileAttributes`, `Metadata`, `SetBackgroundColor`, `CSMTextSettings`. Kept raw: `DefineMorphShape` bodies (9), `StartSound`, `SoundStreamHead2`.
- **[obs]** The 79 `DefineFont3` include 7 stubs without glyphs: 4 empty (flags 7), 1 with a layout of 10 bytes and 2 with **kerning tables only** (1,285 pairs each) although `HasLayout` is clear.
  The parser reads a layout block whenever bytes remain. The fonts have 32 distinct names (the Helvetica Neue family, Arial, `CA BND Web Bold`...); the movies import the shared `gfxfontlib.swf` *Corrected: the library ships as `ui/fonts/gfxfontlib.gfx` (hash 48533c4e), see docs/43 section 2.*
  (not shipped; 106 movies, chapter 10 §3.1) through `ImportAssets2` (146 imported symbols from 4 URLs).

GFx extension tags **[obs]**:

```text
1000 ExporterInfo   u16 version 0x0214  u32 flags  u16 bitmap format  pstring prefix  pstring movie name        136 tags, one per file
1001 ExternalImage  u16 id  u16 format (0 or 13)  u16 width  u16 height  pstring name  pstring file name      1,466 tags, 1,367 + 99, all ".tga"
```

(`pstring` = length byte then bytes.) ExportAssets: 1,556 tags and symbols, 483 distinct names. The `.tga` files are the replacement bitmaps; where they live in the archives is still **[?]** (chapter 10 §3).

### 2.2 ActionScript 1/2: all 2,785 blocks decode

`disassemble` decodes one action block linearly; the block must end exactly on `End` (so it detects any length error). Function bodies are not split off: the `DefineFunction` / `DefineFunction2` record
is followed by `code_size` bytes of ordinary actions in the same block. Push doubles are word-swapped (tested). **[obs]** All 2,785 blocks decode; 44,737 actions; **49 distinct opcodes plus `End`**.

| Group | Opcodes used (occurrences) |
|---|---|
| Data and stack | `Push` 15,912 (types: constant8 15,857, register 3,683, integer 2,571, boolean 1,137, double 825, string 695, undefined 85, null 44; **no float, no constant16**), `Pop` 1,999, `PushDuplicate`, `StoreRegister` 568, `ConstantPool` 198 (largest 187 entries) |
| Variables and members | `GetVariable` 4,488, `GetMember` 5,989, `SetMember` 2,614, `SetVariable` 325, `DefineLocal` 347, `DefineLocal2`, `Delete`, `GetProperty`/`SetProperty` 29 |
| Calls and objects | `CallMethod` 1,373, `CallFunction` 203, `Return` 74, `NewObject` 44, `NewMethod` 8, `InitObject` 42, `InitArray` 31, `Extends` 13, `DefineFunction` 493, `DefineFunction2` 480 |
| Arithmetic and tests | `Add2` 546, `Subtract`, `Multiply`, `Divide`, `Modulo`, `Increment`, `Decrement`, `Not` 692, `Equals2` 263, `StrictEquals`, `Less2`, `Greater`, `BitLShift` 2, `BitXor` 2, `ToString` |
| Flow | `Jump` 463, `If` 779 |
| Timeline | `Stop` 1,755, `Play` 525, `GotoFrame` 20, `GotoFrame2` 3, `GotoLabel` 122, `GetTime` 16, `Trace` 171, `GetURL` 390 (all `FSCommand:`), `GetURL2` 55 |

**Never used [obs]**: `Try`, `With`, `Throw`, `CastOp`, `ImplementsOp`, `Delete2`, `Enumerate`, `Enumerate2`, `TargetPath`, `WaitForFrame`/`2`, `CloneSprite`, `RemoveSprite`, `StartDrag`, `EndDrag`, `Call`,
`ToNumber`, `ToInteger`, `StringExtract`, the multi-byte string opcodes and the old string/boolean ops. A VM needs none of them for these movies.

`DefineFunction2` details **[obs]**: 480 definitions, up to 19 registers and 18 parameters; every one suppresses `arguments` (flag 0x08), 468 suppress `super`, 362 suppress `this` and 118 preload it, 45
preload `_root`, 37 preload `_global`, 12 preload `super`; none preloads `arguments` or `_parent`. `DefineFunction` bodies reach 1,256 bytes. 259 function definitions are anonymous (assigned to a member),
473 distinct names cover the other 714.

### 2.3 What an AS1/2 VM must implement, from the data [obs unless marked]

- **Value model**: undefined, null, boolean, 32-bit integer, double, string, object reference, register, constant-pool index (8-bit indices only). No XML, no `Sound`, no video (chapter 10 §2.1).
- **Objects the bytecode names** (string occurrences in constant pools and pushes): `_global` 92, `_root` 84, `_level0` 36, `Array` 21, `Object` 18, `ASSetPropFlags` 15, `this` 14, `MovieClip` 13, `Key` 11,
  `_parent` 9, `flash` 9 (the `flash.geom` classes: `ColorTransform` 3, `BitmapData` 4), `Math` 8, `Selection` 2, `super`, `random`; members `gotoAndPlay` 115, `text` 110, `_visible` 92, `gotoAndStop` 68,
  `wordWrap` 26, `play` 23, `_x` 20, `prototype` 15, `addListener` 13, `registerClass` 11, `_alpha` 10, `attachMovie` 8, `onEnterFrame` 8, `onKeyDown` 9, the drawing API (`beginFill`, `lineStyle`, `moveTo`, `lineTo`,
  `curveTo`, `clear`, `endFill`: 2 each) and `gfxExtensions` 32 / `noTranslate` 3 (Scaleform extensions).
- **Timeline**: frame scripts on sprites and the root, `Play`/`Stop`/`GotoFrame`/`GotoLabel`/`GotoFrame2`, frame labels (118 top-level, 1,729 in sprites), registers per function, prototype chains through `Extends`/`registerClass`.
- **Host interface**: `GetURL` with the `FSCommand:` scheme is the only path out of a movie (§2.6); the other direction is the 324 typed commands below.
- **Bound function names**: the exe binds 324 `Gfx…_T` / `as…_T` members; 286 carry a readable ActionScript name, 261 distinct (`specs/data/gfx_commands.tsv`, produced from the exe
  by running `check_interface.py` up to its name extraction). **[obs]** 252 of the 261 are `DefineFunction`/`DefineFunction2` names in the movies and 257 occur as strings of the bytecode (chapter 10 found 282 as raw bytes; the
  difference is names that appear only inside text or paths). A VM must therefore expose the movie's own functions to a "call function by name with N arguments" entry point; the 9 argument counts of the
  commands are 0 (176), 1 (87), 2 (36), 3 (9), 4 (10), 5 (2), 6 (1), 7 (2), 9 (1).

### 2.4 Coverage report

`Coverage::add(&GfxFile)` accumulates the opcode histogram, push kinds, constant pools, function names, `FSCommand` names and `PlaySound` events over any set of movies;
`unused_opcodes()` lists the AS1/2 instructions no movie uses. The Rust test `action_coverage_over_all_movies` locks the numbers of §2.2.

### 2.5 Shapes, text and fonts

`DefineShape` (1-4) parses into `Shape { styles, records }` with exact consumption for the 1,487 shapes; coordinates are twips. `DefineEditText` gives bounds, flags, font id/height, colour, layout
(align, margins, indent, leading), variable name and initial text (`is_html()`); `DefineFont3` gives glyph outlines, code table and layout. Rendering these (tessellation, glyph atlas, text layout and
the HTML subset of the text fields) is not part of this task **[?]**.

### 2.6 `FSCommand`: the movies call the game, and the sound project they name is not installed

**[obs]** All 390 `GetURL` actions are `FSCommand:<name>` calls, 46 distinct names in 78 movies: `PlaySound` 180, `TransOutFinished` 48, `TransInFinished` 46, `PB_ButtonText` 16, `PB_BarOn` 15,
`TransitionOutFinished` 13, `TransitionInFinished` 11, `ShowPromptBar` 6, `NextTip`, `Intro_Done`, `Credits_*`, `CreateSave_*`, `SignIn_*`, `Overlay_2D_AllowPausing*` and a few `QA_*` debug hooks. This answers part of
chapter 10 §2.1: the movies do call out, and the `FSCommand:` string of the exe is the receiving side **[inf]** for the handler (the handler itself is not located **[?]**).

`FSCommand:PlaySound` carries an FMOD event path as its argument: **16 distinct paths** (`Menu/Menu/Unlock_car1`..`5`, `Menu/Menu/Unlock_generic`, `Menu/Menu/INFO`, `Menu/Menu/Win`,
`MENU/MENU/POWERBAR_STEP_1`, `CollisionEffects/LOADING_SCREEN/LOADING_SCREEN`...). **[obs]** None resolves against the installed `.fev` files, because their project is `Menu` or `CollisionEffects`, and
`Menu/Menu` and `Collision/CollisionEffects` are two of the 8 projects the code loads and the install lacks (chapter 9 §7.2); only the *group/event* tails `Menu/Misc1` and `Menu/Unlock_generic` exist in
`FrontEndMenu`. The UI sounds are therefore driven by the (absent) `Menu` project, not by the one on disk **[inf]**.

### 2.7 Bink 1 videos (`bink`, `bink_video`): byte-exact against FFmpeg on all 94 files **[obs]**

**[ctx]** Bink is RAD Game Tools' video codec, a common choice for game cutscenes of the period; the 94 files here are one variant, signature `BIKi` (below).

The 94 `.bik` files of `data/movies` (docs/47 section 5.4) are one variant: signature `BIKi`, video flags 0, 256 x 256 to 1280 x 720, 29.97 or 30 fps, 0 to 7 audio tracks. `binkw32.dll` is not used or run: the container is read from the files and the video decoder is written from the public description of the format.

```text
 +0x00  "BIK" rev | u32 file size - 8 | u32 frames | u32 largest frame | u32 frames again
 +0x14  u32 width | u32 height | u32 fps num | u32 fps den | u32 video flags | u32 audio tracks n
        n x u32 unused | n x (u16 sample rate, u16 flags) | n x u32 track id
        (frames + 1) x u32 offsets, bit 0 = keyframe, the last = file size
 frame  per audio track: u32 length + data | video packet to the next offset
 video  u32 (offset of the second plane in the packet) | plane Y | plane V | plane U, each ends on a 32-bit boundary
 plane  9 bundles of Huffman trees (colours: 16 more) | per block row: a batch of each bundle (u<len> count, then values) | 8 x 8 blocks
        block types 0 skip, 1 scaled 16 x 16, 2 motion, 3 run, 4 residue, 5 intra DCT, 6 fill, 7 inter DCT, 8 pattern, 9 raw
```

- **Container figures** (`check_bink.py`, `tests/bink_real.rs`): 94 files, 57,446 frames, 2,443,824,372 bytes; sizes 256 x 256 x19, 320 x 256 x15, 640 x 352 x27, 640 x 360 x1, 1280 x 720 x32; audio tracks 0 x62, 2 x7, 5 x21, 6 x1, 7 x3 (flags `0x7000` = 16-bit stereo DCT, `0x5000` mono); the frame table ends on the file size in all 94; keyframes: 1 (69 files), 3 (21), 4 (4).
- **Decoder**: bit order LSB first; 16 shipped Huffman trees (`TREE_LENS`, `TREE_BITS`, LSB-first prefix codes, Kraft sum 1), 16 run patterns, the zig-zag scan and the two 16 x 64 quantiser matrices are the constants of the public FFmpeg Bink decoder, extracted as data from an FFmpeg shared library by `tools/formats/bink_tables.py` into `bink_tables.rs` (not from `binkw32.dll`). The run lengths of the block-type bundle are `4, 8, 12, 32` (first guess `2, 3, 4, 8` failed: row 0 of `fe_mm_static` came out with a fill where the reference has intra blocks), the DCT is the 8 x 8 integer transform with the constants 2896, 2217, 3784, -5352 and `(x + 127) >> 8` on rows, sums are stored into 8-bit samples **without saturation** (wrap-around: two single-pixel differences of 220+ in `fe_placeholder` and `fe_qp_track1` showed it).
- **Verified**: the YUV 4:2:0 output equals FFmpeg's byte for byte on all 94 videos (62 whole, the 32 of 1280 x 720 for their first 60 frames; 150 frames on five of them separately); 720p decodes at about 85 frames/s in one release thread. `Frame::to_rgba` is BT.601 limited range (not compared with the engine's shader **[?]**).
- **Not done**: Bink audio RDFT (DCT is in `ss-audio-formats`, docs/47 section 5.4), alpha planes, revisions `b`, `f`, `g`. Tools: `ss-gfx-formats/examples/bink_yuv` (raw YUV), `ss-hud/examples/bink_frames` (PNG frames, written outside git).

## 3. Checks, tests and gaps

- `specs/checks/check_audio_gfx_formats.py` (42 assertions): FSB4 layout, codec census, ffmpeg references (skipped when ffmpeg is absent), FEV1 structure and cross-links, XML shapes, GFX tags,
  GFx extension layouts, action decoding and histograms, the 324-command cross-reference, `FSCommand`. It skips cleanly when the game data or `out/` is absent.
- `ss-audio-formats/tests/real_data.rs`, `ss-gfx-formats/tests/real_data.rs`: the same numbers asserted on the Rust parsers; they skip when the data is absent. `cargo check --target wasm32-unknown-unknown`
  passes for both crates.
- `specs/checks/check_bink.py` (Bink: 94 files, the exe imports, the decoder against FFmpeg on all of them, wasm32, no `unsafe`; about 2.5 minutes) and `tests/bink_real.rs`.
- **Gap**: `specs/run.sh` runs the Python checks (this one included) but not the cargo tests of these two crates; run `cargo test -p ss-audio-formats -p ss-gfx-formats` from `ss/`.
- The `.fev` complex-event tails, the 64-byte records, `DefineMorphShape` bodies, sound-tag bodies and the per-type engine-state files are the open parsing work (§1.3, §1.4, §2.1).

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Which codec carries the 422 samples? | MPEG audio Layer II, all of them; no PCM, IMA ADPCM or XMA in the shipped banks | **[obs]** |
| Can an off-the-shelf decoder play them? | not the one tried: 51 of 306 MPEG-1 stereo samples use bitrates the standard forbids; the crate has its own decoder, within 1 LSB of ffmpeg | **[obs]** |
| Are the `.fev` event boundaries right? | yes, the record count and the sound-definition table agree with `4 + 64 N` in all 7 files | **[obs]** |
| How do the menus talk to the game? | only through `GetURL` `FSCommand:` calls: 390 actions, 46 names, 78 movies | **[obs]** |
| What does an AS1/2 VM have to implement? | 49 opcodes plus `End`; no `Try`, `With`, `Throw`, no clip or button actions | **[obs]** |
| Can Bink videos be decoded without `binkw32.dll`? | yes: output equals FFmpeg's byte for byte on all 94 files | **[obs]** |

**What is not known yet.** The numbers inside the layers, parameters and envelopes of the 41 complex `.fev` events; the 64-byte records between groups and sound definitions; whether the original compares the `FMod_Lowpass` / `Fmod_Lowpass` tags case-sensitively; where the `.tga` replacement bitmaps live in the archives; where the `FSCommand:` handler sits in the executable; rendering of shapes, glyphs and HTML text; Bink audio, alpha planes and revisions `b`, `f`, `g`.
