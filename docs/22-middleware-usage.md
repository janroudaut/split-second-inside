# 22 — What is linked, what is used: how much of the third-party code in `SplitSecond.exe` the game actually reaches

**The question.** A 2010 console-first game ships licensed middleware (Havok, Scaleform, Quazal, FMOD, Bink) and a static C runtime. For a port, the useful number is not how much of it is *linked* but how much the game *uses*: that is the scope to reimplement. With no source and a stripped executable, "used" has to be bounded from the code itself. This note applies **one reachability closure to every library**, so the percentages can be compared, and reports a range instead of a single figure. Backlog task T12.

> Provenance: written by Claude under human direction. Every number below is locked by [`check_middleware_usage.py`](../specs/checks/check_middleware_usage.py) (see section 10) unless it is tagged otherwise; the older per-library checks (`check_havok_usage.py`, `check_audio.py`, `check_interface.py`, `check_network.py`) stay valid for their own questions. Tags: **[obs]** measured, **[inf]** inferred, **[?]** unknown, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). The narrative version is [review chapter 14](review/14-middleware.md); the map of the whole review is [chapter 1](review/01-overview.md).

**[ctx]** Licensing a physics engine, a UI runtime, an audio engine, a video codec and a network stack, rather than writing them, was ordinary for a studio of this size and period. **[ctx?]** A static link pulls in code at the granularity of the object file or, when the library is built for it, of the function, so a linked library commonly carries code the program never calls. Both statements only frame the measurements; they do not predict them.

> Result in one sentence: **nothing was linked wholesale and left unused**, but every statically linked library carries code that no chain
> of references reaches. The share is large for Havok (25 to 30 % of its bytes are unreached even by the most generous bound, 11.9 % are
> referenced by nothing at all) and small for Scaleform (3 to 6 % unreached, 0.5 % unreferenced). The game's own code has 0.4 %
> unreferenced.

## 1. Two different situations: dynamic libraries can be counted by name, static ones by reachability

| Family | Linking mode | What can be counted |
|---|---|---|
| **Dynamic libraries**: `d3d9`, `d3dx9_42`, `dinput8`, `xinput1_3`, `fmodex`, `fmod_event`, `binkw32`, `winmm`, `ws2_32`, `kernel32`... (17 DLLs, 330 imports) | imported by name or by ordinal | functions **imported**, **called** and **reached**, compared with the functions **exported** by the DLL when the DLL ships with the game |
| **Static libraries**: Havok 5.5, Scaleform GFx, Quazal, zlib 1.2.3, the C runtime | objects copied into the exe | functions **linked** compared with functions **reached** from the game |

## 2. Method: one closure for every library, in two graphs

The same reachability closure is used for every library, so the percentages can be compared. It runs over the 45,679 functions of
`analysis/functions.tsv` with the references found by a byte scan of `.text` (relative `call`/`jmp`, vtable stores, 32-bit
immediates) and of `.rdata`/`.data` (words that are function addresses).

```mermaid
flowchart TB
    R["1. Roots<br/>OEP chain, WinMain, init vtable,<br/>game-state vtables, audio thread (13 + slots)"] --> L
    L["L: direct calls and tail jumps"] --> M
    M["M: + vtables stored by reached code<br/>+ function addresses used as immediates"] --> H
    H["H: + data tables<br/>(32 words after any .rdata/.data address<br/>used as an immediate)"]
    N["no reference: no call, no jump, no immediate,<br/>no data word anywhere in .text or data"]
    Z["2. Zones: disjoint address ranges<br/>per library (section 3)"] --> T
    L --> T["3. Table per zone:<br/>functions, bytes, L, M, H, no reference"]
    M --> T
    H --> T
    N --> T
    I["Imports: IAT slot to thunk to caller,<br/>instruction-validated"] --> U["4. Table per DLL:<br/>imported, called, reached L/M/H"]
```

Two graphs carry the same closure, because the function export is imperfect:

- **Strict**: a reference belongs to the function whose recorded size contains it. L and M equal bounds A and B of
  `docs/12-havok.md` for Havok (638 and 2,037 functions), which ties this study to the earlier one, and to chapters 9 to 12.
- **With tails**: a reference in the gap after a function (at most 4 KiB, before the next function) belongs to that function. The export
  records one block per function, so tails and unexported functions are real code the strict graph ignores: the caller of FMOD
  `registerDSP` (`0x867248`) is in the tail of the 65-byte function `0x8671c0`, and `listen`, `accept`, `gethostname` of `ws2_32` are
  called from the tails of two Havok socket functions. The tails graph is the **upper** bound: it can also attach an unexported
  function to its neighbour, so its L is not a lower bound.

| Bound | Reads as | Weakness |
|---|---|---|
| **L** | a chain of direct calls reaches the function | too low: virtual calls and tables are invisible |
| **M** | L plus vtables and immediates | can include a vtable of a class that is never built |
| **H** | M plus data tables | too high: a table address pulls in 32 following words |
| **no reference** | no instruction and no data word names the function (raw scan of every byte offset, so a coincidence hides a dead function, never invents one) | a lower bound on dead code; says nothing about code referenced only by other dead code |

**A bound is not a verdict**: the studio's own code is reached 45 % (strict) to 67 % (tails) at M, so a library near that figure behaves like
the rest of the program.

## 3. Zones: disjoint address ranges, and a pie that had been counting 283,778 bytes twice

The `.text` section (7,970,705 bytes) is cut into disjoint zones. 17 listed functions (2,840 bytes) are in the `.secu` section, the
protection stub, outside `.text` and outside the pie. The other 45,662 functions sum to 7,177,918 bytes (3,153 bytes of which overlap the
next function); 795,940 bytes of `.text` lie outside any listed function (792,787 net of the overlap): 392,751 are padding (`int3`, `nop`,
zero) and 403,189 are other content (tails and unexported functions, jump tables, data in code). That is the reason for the second graph.

| Zone | Limits | How the limits were fixed | Mark |
|---|---|---|---|
| Havok 5.5 | `0x5f3fb0`–`0x755d54`, `0xb0a8d0`–`0xb18792` | first and last vtable stores, `jmp [iat]` thunks (`check_havok_usage.py`) | [obs] |
| Quazal core (NetZ) | `0x590000`–`0x5f3fb0`, minus zlib | first Quazal-only vtable function `0x591550`, last `0x5f3ed0` | [inf] limits |
| Quazal RV clients | `0xaf0000`–`0xb0a8d0` | first Quazal-only function `0xaf5560`, last `0xb0a800` | [inf] limits |
| zlib 1.2.3 | `0x5dc90e`–`0x5dfbd0`, `0x5e5734`–`0x5e8100` | holes between Quazal functions that contain every function referencing a zlib message; entered only from `ZLibCompression` | [inf] limits |
| Scaleform GFx | `0x8e6ce0`–`0x9f2810` | first named function `Wait` (`0x8e6ce0`), vehicle code ends below, a GFx message at `0x9f23f0` is inside, TrackTivity code starts above | [inf] limits |
| C runtime | `0x755dfd`–`0x771300` | 363 of 574 functions carry a Ghidra name (FID match: `__onexit`, `_memset`, `_atol`...) | [obs] names |
| Studio network layer | `0x870000`–`0x889000`, `0x9fd000`–`0xa36000` | zones 2 and 3 of `docs/review/11-network.md` (`cATVNetManager`, `Net`, `LiveWrapper`) | [inf] |
| Import thunks | 125 functions of 6 bytes (`jmp [iat]`) | bytes | [obs] |
| SEH funclets | 12,445 functions named `Unwind@...` (`0xb30000`–`0xb66xxx` and scattered) | Ghidra names; entered through exception tables | [obs] |
| Protection stub | 17 functions in `.secu` | section | [obs] |
| Game and the rest | everything else | studio code plus STL instantiations and smaller libraries, not separable | — |

### Bytes of `.text` by origin

```mermaid
pie showData title .text by origin (bytes)
    "Game code and unseparated rest" : 3749530
    "Outside any listed function (net)" : 792787
    "Havok 5.5" : 1355901
    "Scaleform GFx" : 1047937
    "Quazal core, RV and zlib" : 476415
    "Studio network layer" : 313772
    "SEH funclets" : 139979
    "C runtime" : 93634
    "Import thunks" : 750
```

**Correction of the first version of this pie.** It showed Scaleform at 1,374,146 bytes (the zone `0x8e0000`–`0xa40000`) and Quazal at
855,740 bytes (the four zones of chapter 11). The two overlapped: 218,231 bytes of the Quazal network layer lie inside the old
Scaleform zone and 65,547 bytes of the first and last Quazal zones are Havok. Those 283,778 bytes were counted twice, the old zone also
swallowed 2,057 functions of vehicle and TrackTivity code, and the remainder was understated by 391,762 bytes [obs]. The zones above
are disjoint.

## 4. Linked versus reached: Havok carries the most dead code

Percentages are shares of the zone's functions at L / M / H, in the strict graph and in the graph with tails (section 2). No reference =
functions that nothing names anywhere (the strongest dead-code candidates).

| Zone | Functions | Bytes | Strict L / M / H | With tails L / M / H | No reference |
|---|---|---|---|---|---|
| Havok 5.5 | 4,434 | 1,355,901 | 14 / 46 / 70 % | 19 / 56 / 80 % | 451 (161,262 B, 11.9 %) |
| Quazal core (NetZ) | 3,031 | 353,775 | 19 / 72 / 88 % | 21 / 79 / 93 % | 10 (1,886 B, 0.5 %) |
| Quazal RV clients | 820 | 101,086 | 8 / 72 / 90 % | 9 / 84 / 92 % | 2 (696 B, 0.7 %) |
| zlib 1.2.3 | 43 | 21,554 | 0 / 65 / 100 % | 30 / 65 / 100 % | 0 (0 B, 0.0 %) |
| Scaleform GFx | 4,569 | 1,047,937 | 7 / 70 / 94 % | 7 / 70 / 95 % | 34 (5,648 B, 0.5 %) |
| C runtime | 574 | 93,634 | 43 / 69 / 82 % | 57 / 88 / 96 % | 11 (1,238 B, 1.3 %) |
| Studio network layer | 2,397 | 313,772 | 26 / 59 / 93 % | 27 / 77 / 94 % | 3 (1,802 B, 0.6 %) |
| Import thunks | 125 | 750 | 69 / 86 / 92 % | 70 / 89 / 100 % | 0 (0 B, 0.0 %) |
| SEH funclets | 12,445 | 139,979 | 0 / 0 / 7 % | 0 / 0 / 24 % | 0 (0 B, 0.0 %) |
| Game and the rest | 17,224 | 3,749,530 | 31 / 45 / 81 % | 35 / 67 / 85 % | 67 (14,822 B, 0.4 %) |
| **Whole executable** | **45,679** | — | **17 / 39 / 62 %** | **20 / 50 / 70 %** | 588 (190,121 B) |

Reading **[inf]**:
- **Havok is the library with the most dead code**: 451 functions (161,262 bytes, 11.9 % of its bytes) have no reference at all, against
  0.4 % for the game's own code, and 341,042 bytes (25 %, 908 functions) are unreached even by the most generous bound with tails (30 %
  in the strict graph). Together with the vehicle kit (section 5.1) this is the clearest dead code in the executable.
- **Scaleform** is at 70 % at M in both graphs, above the rest of the program in the strict graph: a movie runtime is mostly virtual calls, so
  its vtables are all taken once a class is built. About 3 to 6 % of its bytes are unreached at H.
- **zlib** is entered only through `ZLibCompression` virtual methods: strict L reaches nothing and M reaches 28 of 43.
- **SEH funclets** are not code the program calls: exception tables enter them, so the bounds do not apply and they are kept apart.
- The old Scaleform figures (12 % and 66 % in chapter 10) are reproduced as 12 % and 70 % on the same wide zone. The 4-point gap at M
  is not explained: chapter 10's closure follows one vtable per class name, but restricting this closure the same way gives 42 %, not
  66 % [?] (section 9).

## 5. Library by library

### 5.1 Havok 5.5

Bound **C** of `docs/12-havok.md` is a different measure from L, M, H (everything referenced from game code, then Havok-internal
closure); it is kept so the figure of the first version stays comparable. Bounds A and B of that document are L and M of the strict graph.

```mermaid
pie showData title Havok code, bytes (bound C of docs/12)
    "Referenced from the game" : 763408
    "Linked, never referenced" : 592493
```

At least 44 % of Havok's bytes are linked and never referenced **from the game** **[obs, bound]**. The vehicle kit (14 `hkpVehicle*`
classes, 88 functions, 21,131 bytes) is entered from outside by one function only, the type-info stub of `hkpVehicleRaycastWheelCollide`,
and is never constructed: the driving model is the studio's own (`docs/19`, section 4.B). The studio replaces Havok pieces with its
own classes: collision filter, TOI manager, packfile reader, thread memory, two constraint types, a break-off listener
(`docs/12`, section "What the game uses"). Two licence strings ("Havok Physics evaluation key has expired", and the same for Havok Animation)
are present; the Animation one is in `0x6a5ff0`, which no bound reaches, the Physics one in `0x6e29b0`, reached at M.

### 5.2 Scaleform GFx 2.x

Refined zone: 4,569 functions, 1,047,937 bytes. Scaleform was built **without** zlib and JPEG: five messages say so (`zlib is not linked`,
`libjpeg not included`...), all referenced from the zone. The renderer is the studio's `AppGfx::cRenderer`; the allocator is the studio's
`cDLAllocatorMapped` (chapter 10, chapter 12).

### 5.3 Quazal and zlib

Quazal core and RV clients are 3,851 functions and 454,861 bytes; with zlib, 476,415. zlib 1.2.3 is **inside** Quazal: its 8 entry
functions are called from `ZLibCompression` only, and the start-up message `Network: set ZLib as compression engine` is referenced by
`0x5c30d0`. The game does not call zlib itself, and Scaleform has none. The 18 `Net::RV` matchmaking classes are not reached in the shipped
configuration (`docs/review/11-network.md`); they belong to the studio layer, not to the Quazal zones above.

### 5.4 C runtime and STL

574 functions, 93,634 bytes, linked statically (no `msvcr*` import): memory (`malloc` over `HeapAlloc`), `printf`-family, exception
frames, locale. Its imports are the bulk of `kernel32` (80 of 124 functions are used by CRT code). The STL cannot be delimited: only 14
RTTI classes live in `std` (exceptions), and container templates are instantiated inside the code that uses them, so they sit in
"game and the rest" **[?]**. The entry point is inside the protection stub (`0x118f150`), so the CRT start-up chain is not among the roots:
`HeapCreate` and `HeapDestroy` (called from the CRT start-up `0x75e135`) are the only two imports unreached at H.

## 6. Imported DLLs: all 330 imports are called

Imported = names in the import table. Called = at least one instruction references the IAT slot, directly or through its `jmp [iat]` thunk
(callers validated by decoding, section 7). L / M / H = reached in the graph with tails. All 330 imports are called by some instruction.

| DLL | Imported | Called | L | M | H | Exported by the DLL |
|---|---|---|---|---|---|---|
| `kernel32` | 124 | 124 | 100 | 120 | 122 | not shipped |
| `fmodex` | 66 | 66 | 49 | 66 | 66 | 693 |
| `user32` | 41 | 41 | 29 | 41 | 41 | — |
| `ws2_32` | 36 | 36 | 11 | 26 | 36 | — |
| `fmod_event` | 26 | 26 | 25 | 26 | 26 | 421 |
| `binkw32` | 16 | 16 | 9 | 16 | 16 | 71 |
| `d3dx9_42` | 7 | 7 | 2 | 7 | 7 | — |
| `ole32`, `shell32`, `oleaut32` | 3, 2, 2 | 3, 2, 2 | 3, 1, 2 | 3, 2, 2 | 3, 2, 2 | — |
| `d3d9`, `dinput8`, `xinput1_3`, `winmm`, `shlwapi`, `wininet`, `gdi32` | 1 each | 1 each | 1 | 1 | 1 | — |
| **Total (17 DLLs)** | **330** | **330** | **238** | **316** | **328** | |

- **FMOD**: 92 imports of 1,114 exported (8.3 %: 66 of 693, 26 of 421), `EventSystem` through its virtual table. All 92 are reached at M in
  the graph with tails; in the strict graph four were not (`registerDSP`, `getUserData`, `getBypass`, `reset`). Chapter 9 had
  found the single call site of `registerDSP` (`0x867248`, in a callback at `0x867210` that no function entry covers); the tails graph
  attributes it to the preceding function `0x8671c0` (65 bytes), which is why the import is reached there.
- **Bink**: 16 of 71 exports (22.5 %), all called from game code.
- **D3D9 and D3DX**: `d3d9` is a single import, `Direct3DCreate9`; everything after it goes through COM vtables, which an import
  count cannot show. D3DX contributes 7 functions (three texture creators, two shader compilers, one surface loader) and no math, mesh,
  font or sprite function **[obs]**. Its exports are not available (the DLL is not in the game folder).
- **Input**: `dinput8` = `DirectInput8Create`; `xinput1_3` = ordinal 3 (`XInputSetState`, vibration only); so the pad is read through
  DirectInput (`docs/21`). `winmm` = `timeGetTime`, used by Quazal core and by Scaleform.
- **Network**: `ws2_32` is used by Quazal's `BerkeleySocket` (32 functions) and by Havok's `hkBsdSocket` (20, visual debugger); `gethostname`,
  `WSAAsyncSelect`, `listen` and `accept` are called only from Havok's socket code.
- `fmodex`, `fmod_event`, `binkw32`, `d3dx9_42`, `dinput8`, `xinput1_3` and `d3d9` are touched by studio code only.

```mermaid
pie showData title FMOD Ex + Event DLL exports
    "Imported by the exe" : 92
    "Not imported" : 1022
```

## 7. Limits to state up front
- The analysis is **static**: an indirect call whose target is unresolved can make a reached function look dead. The result is a
  **range** (L, M, H, no reference; strict and with tails), never one number.
- The function export cuts function bodies: 403,189 bytes of `.text` outside any listed function are neither padding nor listed code. A
  call found only there made `ws2_32`, `registerDSP` and six `kernel32` imports look uncalled in the strict graph. The same class of error
  as an absence in `calls.tsv`.
- Zone limits are inferences, except Havok's. A boundary error of a few functions matters little for the large zones and much more
  for the small ones (the zlib zone has 43 functions).
- Class names tie a vtable to a library, but a helper shared between libraries (allocator, string) belongs to the zone that holds it.
- A library's "dead code" is not always avoidable: a class linked because another one needs it is not waste. The result is
  descriptive.
- Raw byte scans produce false positives: a 4-byte match inside an x87 sequence listed Havok function `0x634340` as holding the address
  of the FMOD `addDSP` thunk. Import callers are therefore validated by decoding the owner function.

## 8. What the result brings to the port
- **Havok**: the reached functions are the scope to reimplement; a quarter of the bytes can be ignored with high confidence and the vehicle
  kit entirely (T5).
- **FMOD, Bink, D3DX, input**: the exact list of functions the game calls is the interface a replacement must offer: 92 FMOD functions,
  16 Bink, 7 D3DX (texture and shader loading only), 1 each for Direct3D, DirectInput, XInput.
- **Scaleform**: only the roughly 70 % that M reaches matters for behaviour; the renderer and allocator are already the studio's.
- **Quazal**: the game uses it as a socket and session layer; zlib is the only compression engine in the network path.

## 9. Not determined yet
- **[?]** A tighter H bound: the 32-word window is arbitrary; a real table-boundary export from Ghidra would separate tables from
  structures.
- **[?]** A function export with true extents (Ghidra function bodies with all chunks, plus the unexported functions of the 403,189 bytes):
  it would merge the two graphs into one.
- **[?]** STL and any other third-party code inside "game and the rest" (no strings or RTTI delimit it).
- **[?]** The exports of `kernel32`, `user32`, `d3dx9_42` (Windows DLLs are not read here), so "imported of exported" exists for FMOD and
  Bink only.
- **[?]** Why chapter 10 reads 66 % where this closure reads 70 % for the same zone (section 4): the single-vtable restriction is not the
  cause. Whether the older chapters should quote this closure is for the supervisor.

## 10. Checks
`specs/checks/check_middleware_usage.py`: closure sizes and nesting in both graphs; zone arithmetic (45,679 functions, 7,177,918 listed
bytes, 795,940 outside); evidence for each zone limit; the table of section 4; the pie; the import table, exports and importers; the double
counting of the first pie; the false positive of the plain scan. Method background: `docs/12-havok.md` (bounds A, B, C),
`docs/review/10-interface.md` section 2.3.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Was any library linked wholesale and left unused? | no, but every static library carries unreached code | **[obs]** |
| How much of Havok is dead? | 11.9 % of its bytes referenced by nothing; 25 to 30 % unreached at the most generous bound | **[obs]** |
| And Scaleform? | 3 to 6 % unreached at H, 0.5 % unreferenced | **[obs]** |
| Does the game use Havok's vehicle kit? | no: 14 `hkpVehicle*` classes (88 functions, 21,131 bytes), entered from outside by one type-info stub | **[obs]** |
| How much of the DLL surface does the game call? | 330 of 330 imports; 92 of 1,114 FMOD exports, 16 of 71 Bink exports | **[obs]** |
| Is the study a measurement of dead code? | a range: L, M, H, no reference, strict and with tails; static analysis only | **[inf]** |

**What is not known yet.** The items of section 9: a tighter H bound than the 32-word window, a function export with true extents, the STL and any third-party code hidden in "game and the rest", the exports of the Windows DLLs, and the unexplained 4-point gap between this closure (70 %) and chapter 10's (66 %) for the Scaleform zone.
