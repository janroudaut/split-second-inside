# Chapter 10 — User interface: Scaleform behind a thin layer of named calls

**Starting question.** Menus, HUD and result screens are Flash movies played by Scaleform GFx. How much of Scaleform is in the
executable, what does the game say to it, where does that sit in the frame loop of [chapter 3](03-main-loop.md), and what must a port
reproduce to show the same screens?

**Marks.** **[obs]** = measured by [`specs/checks/check_interface.py`](../../specs/checks/check_interface.py) (66 assertions, all
passing); **[inf]** = inferred from decompiler output or neighbouring names, not locked by a check; **[?]** = unknown. Pseudo-code is
Ghidra output, not original source. Addresses are those of the exe on disk.

---

## 1. The answers in ten lines

| Question | Answer | Mark |
|---|---|---|
| Which Scaleform? | **GFx 2.x**, ActionScript 1/2 VM, linked statically: 113 `GFx*` and 98 `GAS*` RTTI classes. The `.gfx` files carry exporter version `0x0214` and the loader rejects non-2.x files | [obs] |
| Who draws? | Not Scaleform's own Direct3D 9 renderer (no `GRendererD3D*` class): **`AppGfx::cRenderer`**, 33 virtual slots, derived from `GRenderer`, written by the studio | [obs] |
| What are the `Gfx…_T` / `as…_T` "commands"? | **Bound ActionScript function names**: a small member object per call, holding the *name* of a function defined in the movie plus its argument count (`cGfxFunction<N>`, N = 0…7 and 9) | [obs] |
| How many? | **324** classes: Hud 203, InGameUI 95, Frontend 15, CommonUI 11; 286 names read from the constructors, **282 found inside the `.gfx` files** | [obs] |
| How do they run? | The member stores its arguments, then calls a **virtual slot of the movie object** (`vtable + 0x48`) with the name: a GFx `Invoke`-style call | [obs] pattern, [inf] name |
| Assets | **136 `.gfx` files**, 7.7 MB, all in `resident.ark`; uncompressed `GFX` v8 containers; 1,466 images are external `.tga` references | [obs] |
| Front-end | A **3D scene** (`FrontendMapV2.xml`, 22 layers) with Flash billboards; 22 screen classes, one per layer, bound by the layer name string | [obs] |
| UI in the frame | Input step before the substeps, layer update after them, Flash drawn inside `Render`; components built at state entry and freed at state exit | [obs] order, [inf] roles |
| Correction to chapter 3 | `0x537d00` is **not** a command queue: it writes one byte (`0xd186fe`) that nothing reads | [obs] |
| Linked vs reached | wide zone `0x8e0000-0xa40000`: between **12 %** (direct calls) and **66 %** (calls plus vtables) reached from the game roots. **Superseded**: [chapter 14](14-middleware.md) §4 narrows the zone to 4,569 functions and reads **7 % to 70 % to 94 %** (L, M, H) | [obs] bounds |

---

## 2. What is linked: Scaleform GFx 2.x, with a home-made renderer

### 2.1 The census

RTTI gives **113 `GFx*`** classes (loader, movie definition, fonts, text, sprites, shapes, tasks) and **98 `GAS*`** classes (the
ActionScript object model: `GASObject`, `GASArrayObject`, `GASMovieClipObject`, `GASTextFieldObject`, `GASStageObject`, `GASDate`, …)
**[obs]**. Three things are *absent* **[obs]**:

- no `GASSound*`, `GASXML*` or `GASVideo*` class and no `GFxVideo`/`GFxSound`: ActionScript in these movies cannot create a `Sound`, parse
  XML or play video. The loader still has `GFxLoadXMLTask` and `GFxLoadVarsTask`, so the *loader* knows the cases;
- no `GRendererD3D9`: the only `GRenderer` implementation is `AppGfx::cRenderer`;
- `GASExternalInterface` is linked and the string `FSCommand:` exists (`0xc40f9c`): movies can call out; whether the game installs a handler is **[?]**.

### 2.2 What the studio added: the `AppGfx` namespace

`AppGfx` has 23 RTTI types **[obs]**: 9 `cGfxFunction<N>` instantiations (section 4) and 14 classes.

| Class | Role | Evidence |
|---|---|---|
| `cRenderer` | `GRenderer` implementation; 33 slots; global `0xd65ff4`; built by `0x536250`, which first writes the `GRenderer` vtable and then its own | [obs] |
| `cLoader` | wraps `GFxLoader`: installs `GFxFileOpener`, `GFxParseControl`, `GFxActionControl`; global `0xd65ff0`; built by `0x538360` | [obs] |
| `cDefaultFileOpenCallback`, `cCovenantFileOpenCallback`, `cCovFile` | file access through the game's own file system (the `Resident|…` paths of the archives) | [obs] existence, [inf] role |
| `cGfxTexture`, `cGfxTextureManager::cImageCreator`, `cImageInfo` | textures and external images (the `.tga` references) | [obs] existence |
| `cLayer` | a screen/layer base class (16 slots) | [obs] |
| `cCommandManager`, `cCommandHandler`, `cGfxCommandHandler` | command bookkeeping: `cCommandManager` hashes names with a CRC-style table (`0xbc53d8`, seed global `0xd1863c`), looks them up in a sorted array (`0x5377b0`, `0x537a00`) and dispatches to registered handlers (slot 1, `0x537ba0`); how it relates to the members of section 4 is not established | [obs] code, [inf] role |
| `cLog`, `cDLAllocatorMapped` | log sink and allocator hooks (the memory log prints `Before/After InitAppGfx…`) | [obs] |

Initialisation is split in five functions that log free/used memory around themselves **[obs]**: `0x4d67b0` `InitAppGfxComponents`
(creates the `cLoader` through `0x4d6510` and the `cRenderer` through `0x4d6670`), `0x4d7560`
`InitAppGfxCommon` (called by the `Bootup` state, builds the UI manager `0xd64e0c` with the value `0x65`), `0x4d6a60` `InitAppGfxFonts`,
and the two `Free…` counterparts `0x4d6990`, `0x4d7630`.

### 2.3 Linked versus reached

Method (chapter 14 will generalise it; `docs/22` states the limits): a function is *reached* if a chain of direct calls from the roots (the
state vtables, `WinMain`, the static constructors, the startup functions, the audio thread) leads to it; the *upper bound* also follows
every vtable address and every function address appearing as an immediate in a reached function. The "Scaleform zone" is the address block
`0x8e0000-0xa40000` that holds the slots of the `GFx*`/`GAS*` vtables.

| Block | Functions | Reached, direct calls only | Reached, calls + vtables |
|---|---|---|---|
| Wide zone `0x8e0000-0xa40000` (superseded, see below) | 6,626 (1.37 MB) | 12 % | **66 %** |
| `AppGfx` block `0x533000-0x53a000` | 163 | 35 % (57) | 87 % (142) |
| Whole executable | 45,679 | — | 38 % |

**[obs]** for the numbers, **[inf]** for the meaning. The lower bound is too low (virtual calls hide real callers, `calls.tsv` holds no
indirect call), the upper bound is not a proof of use (a vtable can be reached through a class that is never created). The whole-exe
figure shows the method is conservative: it would classify 62 % of the *entire* program as unreached. The honest reading is that
Scaleform behaves like the rest of the program, not that a third of it is dead. [?] A tighter figure needs the jump-table and
data-reference export announced in `docs/22`.

**Superseded by [chapter 14](14-middleware.md) §1 and §4 [obs].** The block `0x8e0000-0xa40000` is too wide: 2,057 of its functions are vehicle,
TrackTivity or network-layer code. The refined Scaleform zone is `0x8e6ce0-0x9f2810` (4,569 functions, 1,047,937 bytes), and on it the same method with
the strict graph gives 7 % (direct calls and tail jumps), **70 %** (plus vtables) and 94 % (plus data tables); on the wide zone the same closure reads
12 % (direct calls) and 70 % (plus vtables), against the 66 % quoted above. The 4-point gap between 66 and 70 % is **not explained** (chapter 14 §12;
restricting the closure to one vtable per class name gives 42 %, so that is not the cause). The "38 %" of the whole executable is chapter 14's
17,730-function closure against the 17,184 counted here, the same gap. Chapter 14 therefore holds the figure to quote: Scaleform is the middleware the game uses most completely.
(`check_middleware_usage.py`.) The wide-zone numbers above stay as measured by `check_interface.py`, which cannot be reconciled
with the refined zone without a function export with true extents.

> **Dig: a 2005 Flash VM in a 2010 game.** The `.gfx` files declare ActionScript 1/2 bytecode (232 `DoAction` and 26 `DoInitAction`
> tags) and the exporter version `0x0214`; the exe was linked on 2010-05-05 (`check_dating.py`). *[ctx?]* AS1/2 is the Flash 8-era
> language; the game ships the interface of a console title on a runtime that does not know ActionScript 3. Proof: `check_interface.py`
> (tags, exporter version).

---

## 3. The movies: 136 `.gfx` files

### 3.1 The container

**[obs]** All 136 files are **uncompressed** `GFX` containers, version 8, whose length field equals the file size; each starts with a
`FileAttributes` tag (69), carries a GFx `ExporterInfo` tag (1000, version `0x0214`, the movie name) and ends with `End`. Frame rates:
**30 fps** (110 files), **60 fps** (23), **12 fps** (3). No image is embedded: **1,466 `ExternalImage` tags (1001)**, all naming `.tga`
files, replace bitmaps. 106 files import the shared font library `../Fonts/gfxfontlib.swf` through `ImportAssets2`.

```text
byte 0   1   2   3   4          8
     +---+---+---+---+----------+---------------------------------------
     | G | F | X | 8 | file len | RECT, fps (8.8), frame count, tags...
     +---+---+---+---+----------+---------------------------------------
tag header: u16 = (id << 6) | len, len == 63 -> u32 follows
GFx extras: 1000 ExporterInfo (version, flags, name)   1001 ExternalImage (id, w, h, name, file)
```

The interface runs at **its own rate** (30 or 60 fps movies), decoupled from the 30 frames/s of the game loop **[inf]** (the movie advance
call is not located, section 5).

### 3.2 Which file is which

The archive stores files under a path hash; the 78 `.gfx` files that have a path in `directory.txt` live under `out/resident/ui/…`, the other
58 under `_unnamed/`. The exe contains **59 literal `.gfx` strings** **[obs]**. Two rules from the code recover more paths **[obs]**:

1. **Pattern strings.** `Resident|UI\InGame\CarUnlock\%s\CarUnlock_%s.gfx` (`0xc14268`): with each vehicle name of `directory.txt`, the
   lowercase path hashes onto **32** unnamed files.
2. **Movie name + family folder.** The movie name stored in `ExporterInfo`, lowercased, in the folder of its family (`ui/commonui`,
   `ui/hud`, `ui/ingame`, `ui/frontend/flash`, `ui/fonts`): **22** more files.

Together **54 of the 58** hash-only files now have a path; 4 stay unresolved (3 `CarUnlock_*` duplicates stored under other names, and a second
`DebugHud`) **[obs]**.

| Family | Folder | Files (named) | Notes |
|---|---|---|---|
| Boot | `ui/bootup`, `ui/demo_bootup` | 2 | `Bootup.gfx`, `DEMO_Bootup.gfx` |
| Front-end | `ui/frontend/flash` | 33 | billboards (`*_billboard*.gfx`), posters, widgets, pop-ups |
| In-game | `ui/ingame` (+`demo`, `decalunlock`, `vehicleselect`) | 26 | results, pause menu, unlock screens, demo screens |
| HUD | `ui/hud` | 9 | `Hud`, `DialsPower`, `DialsInfo`, `TimerOverlay`, `PowerPlayIcons`, `ChopperBattleIcons`, two `HUD_PlayerName*`, `DebugHud` |
| Common | `ui/commonui` | 6 | loading screen, safe frame, prompt bar, credits, system background |
| Fonts | `ui/fonts` | 2 (+`Fonts_EN`, `gfxfontlib` unnamed) | `Fonts_PL` 1.05 MB and `Fonts_RU` 0.64 MB: the languages with their own glyph sets |

Where the 1,466 `.tga` images end up was **[?]** when this chapter was written: the texture banks (`UI/InGame/Textures` with `InGame1-3`, `UI/HUD/Textures`,
`UI/Frontend/Flash/Textures/Flash`) are created in `0x79aa70` and `0x462100`, but the bank format was not read. It is answered in §11 (phase 2): the stem rule resolves 425 of the 525 external
images of the front-end movies, and the full-size pixels of the "doubled" banks are in a `.streamtex` entry next to the bank.
The font library marked "unnamed" in the table above is `ui/fonts/gfxfontlib.gfx` (hash `48533c4e`): it **is** shipped, contrary to the earlier reading.

---

## 4. The typed commands

### 4.1 What a `Gfx…_T` class is

Each element class (for example `Hud::cWrongWayElement`) owns *members* whose type is a `Gfx…_T` class, itself derived from
`AppGfx::cGfxFunction<N>` **[obs]**. The constructor of the element (`0x570aa0` for `cWrongWayElement`) fills, for every member, a
vptr, the owner pointer (offset +8) and **a pointer to a C string at +0xc**:

```text
member (stride 0x28 in cWrongWayElement and cMessageElement; larger with more arguments)
   +0x00  vptr  -> GfxShow_T vtable      (3 slots: destructor, 0x56a680 = ret 4, 0x459cf0 = ret 0x18)
   +0x08  owner -> the element / movie holder
   +0x0c  name  -> "ShowWrongWay"
   +0x10  argument buffer of 16-byte entries, then the count (+0x20 in 0x45ab30, +0x30 in 0x467c80)
```

Decompiler excerpt, `0x570aa0` (cWrongWayElement constructor, abridged; Ghidra output):

```c
in_ECX[6]    = Hud::cWrongWayElement::GfxShow_T::vftable;
in_ECX[8]    = param_1;           in_ECX[9]    = "ShowWrongWay";
in_ECX[0x10] = ...GfxHide_T::vftable;
in_ECX[0x12] = param_1;           in_ECX[0x13] = "HideWrongWay";
in_ECX[0x1a] = ...GfxInstantHide_T::vftable;
in_ECX[0x1c] = param_1;           in_ECX[0x1d] = "InstantHideWrongWay";
```

**[obs]** The two shared stubs only clean the stack: a command has **no virtual behaviour** apart from its destructor; the class exists to
*name a call site* and to carry an argument count (its base `cGfxFunction<N>`; RTTI mangling `$0A@` = 0, `$00` = 1 … `$08` = 9).

| Arguments | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 9 |
|---|---|---|---|---|---|---|---|---|---|
| Commands | 176 | 87 | 36 | 9 | 10 | 2 | 1 | 2 | 1 |

### 4.2 How a call is made

```mermaid
flowchart LR
    G["Game code<br/>for example Hud::cTimerElement"] -->|"push args into the member<br/>0x467dc0"| M["Member Gfx…_T<br/>name + args + owner"]
    M -->|"Invoke 0x467c80 / 0x45ab30"| W["0x536a70<br/>wrapper"]
    W -->|"movie vtable +0x48<br/>name, result, args, n"| V["GFx movie<br/>[owner+4]"]
    V --> AS["ActionScript function<br/>defined in the .gfx"]
```

**[obs]** `0x467dc0` appends one argument (16-byte entry: type/value) to the member and calls `0x467c80`, which calls `0x536a70(name, …)`;
`0x536a70` is `cmp [ecx+4],0 / je / mov ecx,[ecx+4] / call [vtable+0x48]` (returns false when the movie is absent). `0x45ab30` is the same
sequence with a one-entry buffer (count at +0x20; 74 callers). **[inf]** The slot `+0x48` is the movie's method call by name (`GFxMovieView::Invoke`); its
name comes from the signature `(name, result, args, count)`, not from a symbol.

The call is **synchronous in the caller's thread**: nothing queues the command for another thread **[inf]** (no cross-thread structure
found, unlike the audio queue of [chapter 9](09-audio.md)).

### 4.3 The names are real ActionScript functions

**[obs]** 286 of the 324 names are read directly from the constructors. Searching the 136 `.gfx` files for those strings: **271 occur
verbatim, 11 more once a movie-root path is removed** (`_root.SetTitle`, `_level0.theController_mc.Init`: 4 in `CommonUI::DebugSubMenu`, 7 in
`InGameUI::cInGameCredits`), and **4 are not found** (`ShowRearFireBlue/Red` in `cHud2DPPHighlight`, `SetEpisodePointStrings` and
`SetWidgetText` in `cSeasonEventSelect`: the name is probably built or inherited from another movie **[?]**). The remaining 38 names are not
read this way: the 15 `Frontend` commands (`cStats` 9, `cCredits3D` 5, `cEventSelect` 1), 8 in `cHudTargetIcon2D`, 6 in `cPowerBarElement`, 4 in
`cQAHelpMenu`, 3 in `cCommonUI` and one each in `cRaceResults` and `cRaceEnd` **[?]**.

| Namespace | Classes with commands | Commands | Largest owners |
|---|---|---|---|
| `Hud` | 27 | 203 | `cPowerBarElement` 45, `cHud2DPPHighlight` 17, `cMessageElement` 13, `cMultiplierElement` 11 |
| `InGameUI` | 12 | 95 | `cRaceResults` 16, `cEventObjectives` 14, `cRaceEnd` 13, `cRaceStats` 12 |
| `Frontend` | 3 | 15 | `cStats` 9, `cCredits3D` 5, `cEventSelect` 1 |
| `CommonUI` | 3 | 11 | `cQAHelpMenu` 4, `DebugSubMenu` 4, `cCommonUI` 3 |

The naming convention follows the namespace **[obs]**: `Gfx…_T` in `Hud` (203) and `CommonUI` (8), `as…_T` in `InGameUI`, `Frontend` and
three `CommonUI` ones.

**Reading.** The "command" is a typed handle on `function X(...)` of a movie. The Hud is therefore driven *by name from the C++ side*: for
`cTimerElement` the names `SetTimer`, `LargeTimerSetMins`, `LargeTimerSetSecs`, `LargeTimerSetHundreths`, `LargeTimerShow`, `LargeTimerHide`,
`LargeTimerPositionOverride` are the full interface between the game and `TimerOverlay.gfx`. The port can replace Scaleform by anything that
exposes these calls, provided the movies' own logic (tweens, transitions, text layout) is also replaced **[inf]**.

---

## 5. Where the interface sits in the frame

```mermaid
flowchart TB
    SL["State loop 0x558760 → frame 0x558880"] --> U["Update slot 5, InGameRun 0x417940"]
    U --> A["0x4b4f90: pre-step work"]
    A --> I["0x4d60f0 UI input step<br/>reads the input object 0xd646c8<br/>with action ids 0x1d, 0x22, 0x24"]
    I --> S["0x4b2670: fixed-step runner<br/>2 substeps of 1/60 s"]
    S --> L["0x454c70(dt): layer update<br/>virtual +0xc on every layer, +0x10 on the active one"]
    L --> F["0x4af6a0: audio flush (chapter 9)"]
    F --> R["Render slot 6, 0x417e70"]
    R --> B["renderer slot +0xc = empty stub 0x7d8120"]
    B --> SC["scene 0x4b1980 or 0x417de0<br/>includes the Flash layers [inf]"]
    SC --> E["renderer slot +0x10 = 0x535b10<br/>clears a list, flushes 0x8f9e50"]
```

**[obs]** (call order inside `0x4b4f90`, check `UI input step … layer update`): `0x4d60f0` comes **before** `0x4b2670`, `0x454c70` **after** it.
`0x454c70` walks the layer array of its object (count at +0x5c, active index at +0x54) and calls two virtual slots with `dt`.
**[inf]** `0x4d60f0` is the menu-navigation input step (it tests three input actions through the input object). The UI update therefore runs
**once per frame**, not once per substep; the float it receives is not identified (**[?]**, probably the frame time).

**`Render`** **[obs]**: `0x417e70` calls the renderer's slot `+0xc`, then the scene, then tail-jumps to slot `+0x10`. Slot 3 of `cRenderer` is `0x7d8120`
(a bare `ret`): there is **no "begin frame" work**; slot 4, `0x535b10`, ends the frame by clearing a list (`0x5359b0`) and flushing
`0x8f9e50` **[obs]**, i.e. the studio's renderer collects draw lists and finalises them at the end. Where the movies are *advanced* and
*displayed* (`GFxMovieView::Advance`/`Display`) is not visible statically: the layers are reached through virtual slots and no direct call
edge connects `0x4b1980` to `AppGfx` **[?]**.

### 5.1 Correction to chapter 3

Chapter 3 (§5) listed `0x537d00` as a neighbour of `AppGfx::cCommandManager` "interface command queue **[inf]**". The measure shows
otherwise **[obs]**: `0x537d00` is `mov al,[esp+4] ; mov [0xd186fe],al ; ret`, called from `0x4b4f90` with the byte `[0xd113c8]`. The flag
`0xd186fe` has **one reference in the code (the write) and its address occurs once in the whole file**: nothing reads it. The function is
a dead setter in this build **[inf]** (possibly a debug switch). The interface "command queue" role belongs to the members of section 4,
not to this function.

### 5.2 Lifetime: built at state entry, freed at state exit

**[obs]** `0x4d67b0` (`InitAppGfxComponents`) is called from `0x4139c0`, `0x414a60`, `0x415070` and `0x417370`; `0x4d6990` (`Free…`) only from
the **Exit** slots of `Intro` (`0x414be0`), `InGameMovie` (`0x417580`), `InGameRun` (`0x417eb0`) and `FrontendRun` (`0x4192a0`). The front-end is
built by `0x462100` (reached from `cController@Frontend` slot 1, `0x454150`, via `0x454bd0` and the load task `0x415070`); the in-game UI by
`0x79aa70` (called by `0x4aacc0`, itself called by `0x4ae930`).

```mermaid
flowchart LR
    BO["Bootup<br/>InitAppGfxCommon 0x4d7560"] --> FL["FrontendLoad [inf]<br/>0x415070 → Init + 0x462100"]
    FL --> FR["FrontendRun<br/>Exit frees 0x4d6990"]
    FR --> IL["InGameLoad [inf]<br/>0x4139c0 → Init, later 0x79aa70"]
    IL --> IR["InGameRun<br/>Render 0x417e70, Exit frees"]
    IR --> FL
```

The state graph is that of chapter 3 §3. The labels are placements, not proofs: `0x415070` and `0x4139c0` have no direct caller and are placed next to the
load states by address and role **[inf]**; `0x4ae930` (caller of the in-game UI construction) is not tied to a state **[?]**.

---

## 6. The front-end: a 3D scene with Flash billboards

### 6.1 `FrontendMapV2.xml`

`0x462100` loads `Resident|UI/Frontend/FrontendMapV2.xml` and `UITweaks.params` **[obs]**. The XML (1.86 MB, 25,003 elements) holds **22 `Layer`
elements**, each with models (4,002 in total), one `CameraViewPoint` and placeholders (67; `reflection`, `car`, camera look-at points) **[obs]**.
Each layer is a **screen of the front-end placed in a 3D world**: a podium, red-streak decorations, a camera with its own name
(`MediaModuleCamera`, `LobbyPodCamera`, `VehicleSelectCamera`, `EventSelectCamera`, …). The Flash menus are drawn on polygons of that world
(`FE_*_billboard*.gfx`, `Frontend::cFlashOnPoly`, the string `Scaleform RTT` for render-to-texture **[inf]**).

### 6.2 One class per layer

**[obs]** Each layer name is a literal in the exe, referenced by one **screen constructor** (`FE_vehicle_select` has a second reference at `0x8095c0`), and that constructor writes the vtable of
exactly one screen class. Layers and classes are in 1:1 correspondence (check `layer names … screen class`):

| Layer | Screen class | Constructor | Models | First camera |
|---|---|---|---|---|
| `FE_title_screen` | `cTitleScreenLayer` | `0x44d810` | 13 | TitleCamera |
| `FE_main_menu` | `cMainMenu` | `0x47e660` | 12 | MediaModuleCamera |
| `FE_quick_play` | `cNewQuickPlay` | `0x479770` | 21 | QuickPlayCamera |
| `FE_quick_match` | `cQuickMatch` | `0x474690` | 12 | SingleMovieCamera |
| `FE_create_match` | `cCreateMatch` | `0x478910` | 12 | SingleMovieCamera |
| `FE_online_play` | `cOnlinePlay` | `0x478cc0` | 12 | MediaModuleCamera |
| `FE_lobby` | `cLobby` | `0x4764a0` | 13 | LobbyPodCamera |
| `FE_start_game` | `cStartGameLayer` | `0x474d70` | 0 | EmptyCamera |
| `FE_vehicle_select` | `cVehicleSelect` | `0x472b90` | 15 | VehicleSelectCamera |
| `FE_event_select` | `cEventSelect` | `0x47bcc0` | 18 | EventSelectCamera |
| `FE_episode_select` | `cEpisodeSelect` | `0x47dfd0` | 13 | CarouselCamera |
| `FE_decals_viewer` | `cDecalsViewer` | `0x46d770` | 12 | Carousel_SmallCamera |
| `FE_options` | `cOptions` | `0x470c80` | 15 | DoublePolyPodCamera |
| `FE_configure_controls` | `cConfigureControlsPC` | `0x44f530` | 14 | LeadrBrdPodCamera |
| `FE_stats` | `cStats` | `0x468c40` | 12 | StatsPodCamera |
| `FE_leaderboards` | `cLeaderboards` | `0x46ee10` | 14 | LeadrBrdPodCamera |
| `FE_more` | `cMore` | `0x46fdf0` | 12 | MediaModuleCamera |
| `FE_popup` | `cPopUpScreen` | `0x46cb60` | 9 | SinglePolyCamera |
| `FE_PCProfileSelection` | `cPCProfileSelection` | `0x46b900` | 14 | LeadrBrdPodCamera |
| `FE_PCFriendSelection` | `cPCFriendSelection` | `0x4696f0` | 12 | StatsPodCamera |
| `FE_PCInviteSelection` | `cPCInviteSelection` | `0x46aa30` | 12 | StatsPodCamera |
| `FE_credits` | `cCredits3D` | `0x468450` | 9 | BlackRockCamera |

**[obs]** The `Frontend` namespace has 80 RTTI types; 14 are `…DynamicMenuConfigObject` classes (a configuration object per menu).
**[inf]** a screen = a layer of the 3D map + a Flash movie + a camera; moving between menus is a camera move inside the scene, which is why the
front-end has no "scene change". The title, quick-play and sign-in flow also builds eight *named* overlay screens in `0x462100`
(`signin`, `createsave`, `installgamedata`, `profilecreation`, `onlineprofilecreation`, `pcsearchstring`, `onlinecountdown`,
`QuickPlayNewContent`) and names eight movies directly (`SignIn`, `CreateSave`, `InstallGameData`, `FE_ProfileSelection`,
`FE_OnlineProfileSelection`, `FE_quick_play_Popup`, `ComingUpOverlay`, `DebugMenu`) **[obs]**.

```mermaid
flowchart TB
    CT["cController@Frontend slot 1<br/>0x454150"] --> B["0x462100<br/>front-end construction"]
    B --> X["FrontendMapV2.xml<br/>22 layers, 4,002 models"]
    B --> P["UITweaks.params<br/>reflection, environment"]
    B --> S["22 screen constructors<br/>one class per layer"]
    S --> F["Flash movies on billboards<br/>FE_*.gfx"]
    B --> O["8 named overlays<br/>signin, createsave, ..."]
```

---

## 7. In-game UI and HUD

### 7.1 The in-game screens

`0x79aa70` builds the in-game interface and lists the movies **[obs]**: four texture banks (`InGame1`, `InGame2`, `InGame3`, `Hud`), `BRTV`,
`DebugMenu`, `RaceResults`, `EventObjectives`, `IG_GameModeInstructions`, the pause menu `FE_PauseMenu_NEW` (or `DemoPauseMenu`),
`RaceEnd`, `RaceStats`, `Rewards`, `DecalUnlock`, per-vehicle `CarUnlock`, `VehicleSelect`, `FE_InGameEventSelect2`,
`FE_InGameEpisodeSelect` and, when the mode is split screen, `RaceEnd_SplitScreen`. Each is registered in the UI manager's table
(`[0xd64e0c + 8][id × 4]`, from the decompiler output **[inf]**); the function logs `Push Layer %d` **[obs]**. **[obs]** Six **demo** movies (`DemoPauseMenu`, `DemoPressStart`, `DemoController`, `DemoTutorial`,
`DemoTeaser`, `DEMOTUTORIALOVERLAY`) are named in the branch of `0x79aa70` that follows a test of the byte at `[…]+0x9b2` **[obs]**; that the byte is a "demo build" flag is **[inf]**. They ship
in the data of this retail build. The 12 `InGameUI` classes that carry commands are the screens whose content the game fills in from C++
(`cRaceResults`: `SetResultsRow`, `SetChampionshipData`, `ShowEpisodeName`, …).

### 7.2 The HUD

**[obs]** The HUD is not a single movie: `Hud`, `DialsPower`, `DialsInfo`, `TimerOverlay`, `PowerPlayIcons`, `ChopperBattleIcons` and two
`HUD_PlayerName*` movies are named by literal strings. Its **layout is data**: 11 files `GameModeHUDs/*.params` (`quickrace`, `elimination`,
`nemesis`, `timetrial`, `tutorial`, `demolition`, `helicopter*`, …) hold, per camera view (`Bonnet`, `Bumper`, `Chase`, and for split screen
`Splitscreen Horizontal/Vertical`), an `Enable … Element` switch and an `… X/Y` position for each of **16 element types**. Each type has a
`Hud` class (two under a different name: *Distance Driven* → `cDistanceElement`, *Elimination Countdown* → `cEliminationTimerElement`).

| Mode file | Camera sections |
|---|---|
| `quickrace`, `timetrial`, `elimination`, `nemesis`, `nemesismulti`, `nemesissplitscreen`, `helicopterrevenge`, `helicoptersurvival` | 5 |
| `demolition`, `tutorial`, `helicoptermulti` | 3 |

The element positions are fractions of the screen (limits such as `(0.0, 1.0)`); `Lap Element X = 1.075` in `quickrace` Bonnet view is an
example of a value outside the range that the editor accepts, stored as is **[obs]**. The `Hud` namespace (27 element classes with commands)
is the largest consumer of typed commands: 203 of 324.

---

## 8. Code that is linked or shipped but not part of the game

| Item | Evidence | Mark |
|---|---|---|
| Debug/QA UI: `CommonUI::cQAHelpMenu`, `DebugSubMenu` (4 + 4 commands), movies `QA_Menu`, `QA_Info`, `ResourceStats`, `DebugHud`, `DebugMenu`, string `UI/Show Gfx log output`, `AppInit/ResourceStats/EnableScaleformAccountant` | RTTI, files, strings | [obs] existence |
| Demo movies (6) | named only in the branch after the `+0x9b2` byte test | [obs], [inf] on the meaning |
| `TEST_floor.gfx`, `FE_BU_Middleware.gfx`, `FE_weekly_challenge_*`, `WeeklyChallengeResult.gfx`, `FE_IG_detonator_Popup.gfx`: movies with no string naming them in the exe | movie name only in `ExporterInfo`, file names recovered by the hash rule | [obs] existence, [?] use |
| `0x537d00` flag setter | one reference, never read | [obs] |
| Scaleform parts the movies never use (video, sound, XML objects) | classes absent from the link | [obs] |
| `GASExternalInterface` / `FSCommand:` | linked; no handler located | [obs], [?] use |

## 9. Home-made versus middleware

| Layer | Middleware | In-house |
|---|---|---|
| Movie format, ActionScript VM, text and shape model, loader | Scaleform GFx 2.x | — |
| Drawing | `GRenderer` interface | `AppGfx::cRenderer` (D3D9, draw lists, end-of-frame flush) |
| File access | `GFxFileOpener` interface | `cDefaultFileOpenCallback`, `cCovenantFileOpenCallback`, `cCovFile` |
| Textures for movies | `GFxImageCreator` interface | `cGfxTexture`, `cImageCreator` |
| Calling the movies | `GFxMovieView` calls | the `Gfx…_T`/`as…_T` members (324) |
| Screens, HUD layout, front-end world | — | `Frontend`, `InGameUI`, `Hud`, `CommonUI`, `FrontendMapV2.xml`, `GameModeHUDs/*.params` |

## 10. What the port must reproduce exactly

1. The **324 function names** and their argument counts (section 4): they are the contract between logic and movies. A list is a by-product of
   `check_interface.py` (names read from the constructors).
2. The **136 movies as data**, ActionScript 1/2 bytecode included: either a Flash runtime that plays `GFX` v8 files or a rewrite of each
   movie. No ActionScript sound, XML or video is needed (absent from the VM).
3. The **30/60/12 fps** rates per movie, and the update point: UI input before the substeps, layer update after them, once per frame.
4. The **front-end as a 3D scene**: `FrontendMapV2.xml` and the camera per layer; the screen ↔ layer table of section 6.2.
5. The **HUD layout** from `GameModeHUDs/*.params` with per-camera sections, including out-of-range stored values.
6. The **path rules** for loading by hash: lowercase path hash, the `CarUnlock` pattern.
7. Modern options (widescreen UI, scaling) stay disabled by default: the safe-frame movie (`SafeFrame.gfx`) and the `UITweaks.params` values define the reference layout **[inf]**.

---

## What is not known yet

1. **Where movies are advanced and displayed**: no static call edge leads from the frame (`0x4b1980`, `0x454c70`) to `AppGfx`; the layer objects are
   reached by virtual slots. The identity of the slots `0x48` and `0x4c` of the movie object (`Invoke`, `SetVariable`) is by signature only.
2. **The meaning of `0x4d60f0`'s three input actions** (`0x1d`, `0x22`, `0x24`) and the table of input actions.
3. ~~**The bank format of the 1,466 `.tga` images** and where they are stored in the archives.~~ — answered in §11: SXET banks addressed by the image stem, plus the `.streamtex` pixel entry for doubled banks; 100 external images (60 distinct names) are in no resident bank **[?]**.
4. **38 command names** not read through the constructor pattern (all of `Frontend`, 8 `cHudTargetIcon2D`, 6 `cPowerBarElement`, `cQAHelpMenu`, `cCommonUI`, two more),
   and the 4 names absent from the movies.
5. **The 4 hash-only movies** without a path, and the use of `TEST_floor`, `FE_BU_Middleware`, the weekly-challenge movies.
6. **Whether `FSCommand`/`ExternalInterface` has a handler** in the game, and what `GFxActionControl`/`GFxParseControl` flags are set.
7. **How a screen asks to be shown** (the state-to-screen mechanism behind `0xd64e0c` indices such as `0x14`, `0x17`, `0x25`, `0x2c`) and the successor logic
   of the front-end menus (button handlers are ActionScript, not C++).
8. ~~**A tighter linked-vs-reached figure** for Scaleform (needs data references; `docs/22`).~~ — answered in [chapter 14](14-middleware.md) §4 (refined zone, three nested bounds); the 66 versus 70 % gap remains unexplained.
9. **The role of `AppGfx::cCommandManager`** (name hashing, handler dispatch) relative to the members of section 4: no link was found.
10. ~~**Localisation of the UI text**~~ — answered in §11: seven `DICT` files, one per language, with a lookup2 key hash and a self-relative offset rule.

## 11. What the port added (phase 2)

Marks as above; the sources are [`docs/31`](../31-gfx-vm-crate.md), [`docs/43`](../43-hud.md) and [`docs/47`](../47-frontend-settings.md). The question of this section: once the movies, the 324 names and the
frame position are known, what does it take to show the HUD and the menus without Scaleform?

### 11.1 A host for the movies: `ss-gfx-vm` and `ss-hud`

**[obs]** `ss-gfx-vm` is an ActionScript 1/2 interpreter written for the 136 movies. All 49 opcodes the movies use have a match arm and a unit test; 46 of them are reached when the 136 movies are run for 300 ticks;
no run ends in a VM failure, and 252 typed-command paths resolve over the movies (`check_gfx_vm.py`). It answers the engine's calls by function name (`Invoke`-style) and reports what leaves the movie
(`FSCommand`, `PlaySound`, `getURL`, `trace`) through a `Host` trait. Nothing in it draws.
**[obs]** `ss-hud` is a CPU rasteriser on top of it: exact signed-area coverage for shapes, solid, linear and radial gradients, `DefineEditText` laid out with the font advances, glow, drop-shadow and blur filters, bitmap
fills, and three blend layers (the 15 blend rows of the exe's table map onto `over`, `add` and `mul`, with Screen, Difference, Invert, Overlay and HardLight drawn as Normal exactly as the exe's table does).
The result is blended over the colour target by a two-triangle overlay pass in `ss-render`. The ceiling is a full-canvas CPU pass per frame (5 to 12 ms at 1280 x 720 in release); a dirty rectangle is the upgrade **[inf]**.
The host also had to answer `textWidth`, `_width` and `_height`, because the movies lay out their own backers with them.

### 11.2 The HUD is five movies and the exe's own calls

**[obs]** The in-race HUD is `ui/hud/dialsinfo.gfx` (infobar: position, lap, action, timers), `dialspower.gfx` (the power ring), `hud.gfx` (2D messages), `timeroverlay.gfx` and `powerplayicons.gfx`, with the font library
`ui/fonts/gfxfontlib.gfx` (`$HudFontB` PositecBold-Italic, `$HudFontA` Positec-Italic). The element constructors and updaters are located (position `0x560c60`, lap `0x56b080`, action `0x55f300`, power bar `0x566370`, message `0x570570`;
updaters `0x560ea0`, `0x560f80`, `0x56b230`, `0x56b1e0`, `0x565e40`) and `ss-hud::feed` makes the same calls (`SetPosition`, `SetNumRacers`, `SetLap`, `SetNumLaps`, `SetActionText`, `SetPowerLevel1..3`).
**There is no numeric speedometer**: none of the 324 commands carries a speed, and the original screenshots show position, lap and an energy gauge. The label keys are `TEXT_POSITION_%d_SUFFIX`, `TEXT_DRAFT`, `TEXT_DRIFT`,
`TEXT_JUMP`, `TEXT_EVADE`. The infobar is a 3D component in the original (`3d_hud.params`, `Chase/Infobar`: mode 2, distance 0.5273, scale 2.32); the port **does not** project it but places the movie by a fit on one 2560 x 1600
screenshot (bright cores of the position block within 5 px in x and 1 px in y), which is a fit, not an independent check **[inf]**.

The HUD pixels were missing at first and the way they were found is the instructive part. `ui/hud/textures/hud.textures` is a **doubled bank**: 232 entries, of which 116 are 1 x 1 stubs and 116 carry the real sizes, entry `j` and `j + 116`
sharing a hash. The pixels are in a different entry whose path is the bank path with `.textures` replaced by `.streamtex` (`1481c1cc`, 2,939,856 bytes: `u32 size | DDS`, repeated). The exe opens it from the bank constructor
`0xb1c4b0` through `0xb1c190`, which formats `%s(noassert)|%s/%s.streamtex`. The file had been extracted all along as one of 87 resident DDS `bin` entries and was discarded by a size search; all 87 doubled containers pair with a
`.streamtex` entry (889 images, 191,020,524 bytes), checked on the 47 whose path is known. With it 86 bitmaps are bound in the three movies (mistake: "the HUD pixels are in no archive entry", corrected in `docs/47` section 10).

### 11.3 Localisation: the `DICT` files

**[obs]** Strings live in seven `DICT` files of `resident.ark`, one per language (French is `9ffa88c5`). The language comes from `ssversion.ini` `[LOCALISATION] LANG` (`0x78a500`; 2 in the install, French). The key hash is Bob Jenkins' `lookup2` over the
lower-cased key with a seed read from the header (`0xa15bb0`, `0xa180b0`); 444 of the 488 `TEXT_…` keys of the exe have an entry. The table has 2,145 slots, 1,787 occupied in French, and the offset field is self-relative
(value position = `0x19 + 12 x slot + offset`): all 1,787 French strings resolve. This answers item 10 above and corrects an early "2,144 entries" count.

### 11.4 The front-end as a state machine

**[obs]** The 22 screens of §6.2 are driven by one controller (`cController@Frontend`, vtable `0xbaafc0`, built at `0x454150`) with a double-buffered queue of 0x540-byte records drained at the start of the frame by `0x454460`
(12 commands: show, refresh, back, unwind to an id, enable and disable input, deferred call). `0x451cd0(id, camera)` pushes a screen, `0x451b60` pops one. Every screen receives a **10-byte input record** (accept, back, two options, left,
right, up, down) which `0x4dca10` turns into Flash key codes (Enter `0x0d`, Space `0x20`, Shift, Ctrl, arrows `0x25` to `0x28`) sent as `{type 5, key}` events, so the movies handle navigation themselves **[inf]**. The main-menu handler is `0x47edd0`
(10 targets, `MAIN_MENU_TARGETS`: season, quick play, online, profile, split screen, options, controls, more, quit). The 22 ids, classes and constructors are locked by `check_frontend.py` against the constructor code.
In the original captures the flow is: boot (logo, Bink videos), autosave notice, loading screen with a tip, title, main menu, then the season path (episode, event, vehicle) or the quick path (mode, circuit, vehicle).
Not traced **[?]**: the producer of the 10-byte record (DirectInput actions to bytes), the order of the main-menu card list, the original options and controls screens.

### 11.5 Bitmaps and videos

**[obs]** A movie's `ExternalImage` names `<stem>.tga`; the bank holds `<stem>_DXT5`, `_DXT1` or `_RAW`. Stripping the suffix and comparing in lower case resolves **425 of the 525** external images of the 33 front-end movies and
the boot and in-game movies (388 in embedded banks, 37 in doubled ones); 100 (60 distinct names) are in no resident bank, cause **[inf]**. The install has **94 Bink 1 videos** (revision `i`, 2.44 GB, 57,446 frames), of which 62
are 256 to 640 pixel texture sources for the **menu cards** rather than cut-scenes; `Blink::cMovie` (`0x57b720`) registers the engine's own frame buffers (`BinkRegisterFrameBuffers`), so the YUV planes are textures and the colour
conversion is a shader **[inf]**. `ss-gfx-formats` decodes the video (YUV 4:2:0, equal to FFmpeg on all 94 files) and `ss-audio-formats` decodes the Bink audio (DCT tracks, equal to FFmpeg to float rounding). The 3D card the video is mapped on is drawn offscreen from `frontendmapv2.xml` (`docs/47` section 2.6): models, camera, the video and the card movie as textures, unlit.

### 11.6 What was drawn, and what was not

Compared with original screenshots: the title line, the main-menu title, the help line and the two prompt-bar buttons carry the original strings in the five languages and sit where the original puts them. Not reproduced **[obs]**: the glass shards, particles, reflection and lighting of the 3D layer behind
the menus (the logo, podium, cards and car are drawn offscreen, `docs/47` section 2.6), the camera moves between screens, the original options and controls screens (the port uses a native settings screen, `split-second-port.ini`, rows for rate, adapter, resolution, touch and
per-pad rebinding with a learn mode, written as data; the original `config_ss.cfg`, 65 bytes, and the `.sav` profiles are never written by it). The `hud.gfx` 2D messages measure their text through `textWidth`, which the host now answers; whether they render correctly in the sandbox was not re-verified **[?]**. The power-play prompts,
timers and split-screen sections are not fed. The countdown is not in the HUD movies: the red and green lights are in the level.

## Checks that lock this chapter
[`specs/checks/check_interface.py`](../../specs/checks/check_interface.py), 66 assertions: container and exporter of the 136 files, path
rules, the 324 command classes (vtables, bases, constructor sites, names, match in the movies), the Scaleform census and absent classes,
`cRenderer`/`cLoader` set-up, the linked-versus-reached bounds, the dead flag `0xd186fe`, the order of the UI calls in `0x4b4f90`, the
`Render` slots, the 22 layers ↔ 22 screen classes, `0x462100`/`0x79aa70` strings, the HUD parameter files.
Section 11 is locked by [`check_gfx_vm.py`](../../specs/checks/check_gfx_vm.py), [`check_hud.py`](../../specs/checks/check_hud.py), [`check_frontend.py`](../../specs/checks/check_frontend.py),
[`check_texture_banks.py`](../../specs/checks/check_texture_banks.py) and [`check_bink.py`](../../specs/checks/check_bink.py).

## Mistakes related to this chapter
To be logged by the supervisor (see the report of task T17): the `0x537d00` misreading in chapter 3, and the early assumption that the `Gfx…_T`
classes were message objects. Phase 2 added: "`gfxfontlib` not shipped" and "the HUD pixels are in no archive entry" (both false: the font is `ui/fonts/gfxfontlib.gfx`, the pixels are in `hud.streamtex`; `docs/43` section 8 and `docs/47` section 10), an overlay compared on a screenshot that already contained the HUD, and a position fitted on glow pixels instead of the bright core.
