# Chapter 13: Internal tools: tweak variables, `.params` files, debug menus

**Starting question.** The game ships with thousands of settings (vehicle mass, combo delay, maximum simulation rate...) and with
`.params` text files that describe them. How does the engine declare them, how does a file end up in a variable, and what remains,
in the commercial executable, of the tools the developers used to modify them during play: debug menus, hot-edit servers, cheat
options? In other words: what is **live** and what is **dead code**?

**Tags.** **[obs]** = measured by [`specs/checks/check_tools.py`](../../specs/checks/check_tools.py) (67 assertions, about 7 s, all
pass) and by [`specs/checks/check_params_parser.py`](../../specs/checks/check_params_parser.py) (34 assertions: parser, lexer, run-time names, write path); **[inf]** = deduced from the disassembly or from names, not locked by a check; **[?]** = unknown. Addresses are those
of the executable on disk; the analysis is static (since 2026-10-18 the original may be observed from outside, without debugger or injection; nothing in this chapter depends on it). The names `Tweak…`, `NServer::…`,
`Oats::…`, `Catnip` come from the type information (RTTI) and the strings of the exe, not from an original source.

---

## 1. The answers in ten lines

| Question | Answer | Certainty |
|---|---|---|
| What is a "tweak variable"? | a **node** (8 or 16 bytes) that carries the **pointer** to a live C++ variable, plus a range (min, max) for numbers; it is registered under a **slash-separated path** (`Physics/Run physics`) in a global registry | [obs] |
| How many node classes? | **9** registered (integer, unsigned integer, float, boolean, enumeration, string, float list, two kinds of curves), all derived from `TweakVar::TweakNode` | [obs] |
| How many registrations? | **5,415 call sites** to 14 registration entry points: **1,362 in static initialization**, the rest in object constructors; 2,656 distinct literal paths | [obs] on the sites; [inf] on "one site = one variable" |
| "Live" writing | the setter writes **directly into the variable** through the node pointer, **without comparison with the range**, without notification; the game rereads the variable every frame | [obs] (setters), [inf] (general rereading) |
| The `.params` format | CRLF text: `!directory:`, group headers `/A/B:`, lines `'name' = value (min, max);`; **a variable path = group without the leading slash + "/" + name** | [obs] |
| The lexer | 18 token names (`TOK_EOF`...`TOK_STATE_NONE`); the name table is **read by no code** | [obs] |
| The range written in the files | equal to the range given at registration in **97.1%** of the 3,544 lines compared | [obs] |
| Who loads a `.params`? | **143 functions** construct an `NServer::Loader` and call the parser `0xabc460` (lexer `0xabb5e0`); its callbacks pass typed values to the **tweak systems** by path prefix | [obs] (§6.3) |
| Where do the run-time names come from? | objects **register nodes under names they build** (group stack, `sprintf`) **before** the load; the camera data managers route by name themselves | [obs] on the mechanisms, [inf] on the coverage (§6.4) |
| Who writes a `.params`? | **nothing in the exe**: the node export exists, but the only output sink (`NullTweakInterface`) is made of `ret` stubs | [obs] / [inf] (§6.5) |
| Debug menus and options | a real **debug menu** (`InGameUI::cDebugMenu`) is constructed **unconditionally** and its `.gfx` ships; 37 `game_setup/…` options; 41 `DebugCheat_…` actions | [obs] |
| Live or dead in the commercial build? | the **infrastructure** is live (registry, nodes, file reads); the **outputs to external tools** are dead (no network `TweakInterface` class); the **menus** exist but **how they are reached on screen remains unknown** | see §8 |

---

## 2. The registry: a directory of pointers

### 2.1 The classes (RTTI)

```mermaid
classDiagram
    class TweakNode {
        +vtable 11 slots
        +ptr to the variable
    }
    TweakNode <|-- NumericTweakNode_MM : float
    TweakNode <|-- NumericTweakNode_HH : integer
    TweakNode <|-- NumericTweakNode_IH : unsigned integer
    TweakNode <|-- BoolTweakNode
    TweakNode <|-- EnumTweakNode
    TweakNode <|-- StringTweakNode
    TweakNode <|-- FloatListTweakNode
    TweakNode <|-- DataCurveTweakNode
    TweakNode <|-- BinCurveTweakNode
    class TweakSystem {
        +path prefix
        +typed slots
    }
    TweakSystem <|-- BlimeyTweakSystem : the registry
    TweakSystem <|-- cLightingTweakServer
    TweakSystem <|-- cReloadTweakSystem
    TweakSystem <|-- cCameraDataManager
```

**[obs]** (`registrars`, `class derives`): nine typed registration points, `0x487a20` (integer), `0x487a80` (unsigned), `0x487ae0`
(float), `0x487b40` (boolean), `0x487b90` (enumeration), `0x487c50` (string), `0x487bf0` (float list), `0x488620` and
`0x488050` (curves), allocate a node, write into it the virtual table of the matching RTTI class (`0xbb2468` for the
float, `0xbb252c` for the boolean...) and then pass `(name, node)` to `0x489a30`. Five other entry points register
**groups**; their roles are **[inf]** (reading of the code and of the strings `action`, `_r`/`_g`/`_b`): `0x489300` (color: three
float nodes with range 0 to 1), `0x489360` ("action", a button without a value, string `action` at `0xbb2608`), `0x489440` (boolean node
**[obs]** then action), `0x488cf0` (display metadata: path, label, slider type), `0x488990` (registers an already-built node).

### 2.2 Anatomy of a node **[obs]**

```text
 NumericTweakNode<float|int>   (16 bytes, allocated by 0x530290)
 +0x00  vtable         0xbb2468 (float) | 0xbb2498 (int) | 0xbb24fc (uint)
 +0x04  pointer        to the live variable (argument 2 of the registration)
 +0x08  low bound      (argument 3)  -- modifiable afterwards (slot 5/7)
 +0x0c  high bound     (argument 4)

 BoolTweakNode / StringTweakNode   (8 bytes)
 +0x00  vtable         0xbb252c (bool) | 0xbb2408 (string)
 +0x04  pointer        to the live byte / string
```

The first 8 slots of the virtual table of a numeric node are [obs]: destructor `0x4878a0`, **export** (slot 1),
two no-op slots `0x8881c0` / `0x4f1ef0`, then the four **setters**: *from an integer*, *range from integers*,
*from a float*, *range from floats* (`0x487530`, `0x4879e0`, `0x487540`, `0x487600` for the float). The float export
(`0x4874f0`) reads the value **through the pointer** and calls slot `+0x24` of a visitor with `(min, max, value, -1)`: this is
the function a serializer calls to write `value (min, max)`.

### 2.3 The registry is itself a "tweak system" **[obs]**

The global registry is the pointer `0xd6fca8`. Each registration point starts with `cmp [0xd6fca8],0 ; call 0x487300`:
**lazy creation** (`0x487300` allocates 0x20 bytes and starts `0x4898a0`, which stores `this` in `0xd6fca8`, constructs an 8-byte object
of class `TweakVar::BlimeyTweakSystem` and appends it to the global list `0xd676c0` returned by `0x41dd80`). Insertion
(`0x489a30`) and lookup by name (`0x489b30`) are wrapped in the same pair of calls `0x406400` / `0x406420` **[inf]**: a lock
(registrations can arrive from several threads). `BlimeyTweakSystem` has **no path prefix** (`+4` = 0).

Its methods (`0x489cc0`, `0x489d00`, `0x489d50`, `0x489da0`, `0x489df0`) all have the same shape **[obs]**: registry created if needed,
**lookup by name**, *silent return if the name does not exist*, otherwise call of a typed slot of the node (`+0xc`, `+0x10`, `+0x14`,
`+0x18`, `+0x1c`). A typo in a settings file is therefore ignored without any message **[inf]** (no error path
in these functions).

```mermaid
flowchart LR
    subgraph ENR["Registration"]
        INIT["Static C++ initializers<br/>table 0xb9b570..0xba0184, 4,869 entries<br/>1,362 call sites"] --> REG
        CTOR["Object constructors<br/>(vehicle, game_setup, UI...)<br/>4,053 call sites"] --> REG
        REG["typed entry points<br/>0x487a20 0x487ae0 0x487b40 ..."] --> NODE["node: vtable, pointer, range"]
        NODE --> BLIM["BlimeyTweakSystem<br/>registry 0xd6fca8"]
    end
    subgraph USE["Writing"]
        SRC["typed value coming from a file,<br/>a menu or a tool"] --> LKP["lookup by name 0x489b30<br/>silent if absent"]
        LKP --> SET["node setter<br/>*(ptr) = value, no comparison"]
        SET --> VAR["live C++ variable"]
    end
    BLIM --> LKP
```

---

## 3. How many, and of what type: the census

### 3.1 Method
A byte scan locates every `E8 rel32` whose target is one of the 14 entry points (with overlap); in the static initialization
region `0xb662d0`-`0xb80000`, a linear disassembly (capstone) finds **exactly** the same counts
(`linear disassembly`: no false positive and no miss) **[obs]**. The static initializers are small functions
(`push name ; push pointer ; call registry ; mov [handle], eax ; ret`) of which **every address is in the C++ initializer table**
`0xb9b570..0xba0184` (4,869 entries, the table that `__cinit` walks before `WinMain`, chapter 3): the 1,362 static
registrations therefore run **unconditionally** at startup. Membership in the table is **[obs]** (`every static registration call lies in a function whose start is an
initializer-table entry`); the complete walk of the table by `__cinit` is **[inf]**.

### 3.2 The counts **[obs]** (`census of call sites per registrar`)

| Type | Call sites (all) | of which static initialization |
|---|---|---|
| float | 3,086 | 633 |
| boolean | 1,501 | 502 |
| integer | 302 | 83 |
| unsigned integer | 17 | 2 |
| enumeration | 29 | 12 |
| string | 118 | 26 |
| curves (data, binary) + float list | 93 | 0 |
| color | 94 | 23 |
| action | 85 + 10 (boolean+action) | 45 |
| display metadata | 36 | 26 |
| already-built node | 44 | 10 |
| **total** | **5,415** | **1,362** |

The **other 4,053 sites** are in constructors: for example the constructor of the launch options `0x412fc0` registers
37 `game_setup/…` names as **members** of an object, and the vehicle settings registry `0x8df100` contains 31 calls of the float
entry point and no other type **[obs]**; their **correspondence** with the 30 settings + `Mass` of the table in `docs/19` A.1 is [inf]
(equal counts, names built at run time). A site can be executed several
times (loop): "site" is not "variable".

**Literal names.** When the name is a `push imm32` right before the call, it can be read: **1,248** names in static code, **1,409** in
dynamic code, **2,656** distinct **[obs]**; the rest is built at run time (group prefix + name, `%s_%s`, suffixes).
Most populated families: `Audio/` 311, `Vehicles/` 208, `RaceSetup/` 204, `UI/` 151, `Physics/` 137, `Lighting/` 131,
`CameraDirector/` 131, `Rumble/` 112, `SSAI/` 109, `Particles/` 95. **328** names carry an order prefix `NN;` (`01;Filename`,
`1a; Primary Camera Style`) that fixes the display order in the tools and stays **in the name** (§5.3).

### 3.3 Starting value: file or BSS?
For static registrations of booleans, floats and integers whose pointer is a `push imm32`, the variable is either in
the part of `.data` that is **present in the file** (readable starting value), or **beyond** it (`0xd65000` and above = BSS, zero at
load) **[obs]** (`static bool/float/int tweak variables`):

| Type | Starting value in the file | BSS (zero at load) |
|---|---|---|
| float | 512 | 118 |
| boolean | 197 (of which **188 true**) | 305 |
| integer | 72 | 11 |

Useful examples: `NetTemp/TickRateMax` = **10** in the file (chapter 3); `game_setup/enable_TrackTivity` = **1**;
`NetTemp/FixTickRate`, `TrackTivity/Replay/Force Num Ticks from Replay Inputs` and **`Cheats/qa_menus`** are in BSS, hence **false** at
start **[obs]**. A starting value is not a final value: other initializers or files may change it **[inf]**.

---

## 4. Writing "live": what the word means

**[obs]** The setters are tiny:

```text
0x487540  float :  mov eax,[ecx+4] ; fld [esp+0x10] ; fstp [eax] ; ret 0x14
0x4877a0  int   :  mov eax,[ecx+4] ; mov ecx,[esp+0x10] ; mov [eax],ecx ; ret 0x14
0x487890  bool  :  mov eax,[ecx+4] ; mov cl,[esp+0x10]   ; mov [eax],cl  ; ret 0x14
```
(disassembly, not original source). Four consequences, all measured on this code:

1. **No copy**: the game reads the global variable or object member that the node designates. The "live update" is
   only the fact that the game code **rereads this variable when it needs it** (chapter 3 shows `NetTemp/TickRateMax`
   read every frame by `0x558880`) **[obs]** for this case, **[inf]** for the general case.
2. **No clamping**: the setters never compare against the range; the `(min, max)` ranges of the files and of the nodes are
   **metadata** (slider bounds in the tools). This is why `docs/19` A.5 finds 136 file values outside the
   range without the game rejecting them **[obs]** for the setters, **[inf]** for the explanation.
3. **No notification**: there is no "value changed" callback. A subsystem that needs a recomputation (reloading textures,
   for example) goes through another mechanism, the *reload commands* (§7).
4. **Modifiable ranges**: the "range" slots (`0x487600`, `0x4877e0`) rewrite `+8` / `+0xc` **[obs]**. The 8 names out of 201
   whose file range differs from the registration range (§5.4) are the clue **[inf]**.

> **Fidelity.** Reproducing the original behavior means reproducing a registry of **typed pointers without validation**, not a
> property model with constraints. Validation (clamping) would be a modern option, disabled by default.

---

## 5. The `.params` format and its grammar

### 5.1 What the file says **[obs]**
`1,302` files, `492,992` lines, **0 lines** outside the grammar (taken from `check_params_format.py` in `check_tools.py`); all
with **CRLF** line endings (1,302 / 1,302). A real example (`out/resident/_unnamed/5e72f83d.txt`):

```text
/RaceSetup/Scoring/Combo:
	'Actions per level' = 1 (1, 20);
	'Combo timeout' = 0.0 (0.0, 20.0);
	'multiplier - level 1' = 0.0 (0.0, 10.0);
```

Grammar deduced from the 390,935 assignment lines read (all lines are read by the regular expression; not all are loaded by the game, see the reconciliation below):

```text
file        ::= { section }
section     ::= "!directory:" path LF  { group | LF }       (one or more per file)
group       ::= [TAB] path ":" LF  { assignment }
assignment  ::= (TAB | 4 spaces) name "=" value [ "(" number "," number ")" ] ";"
name        ::= "'" characters (\' escaped) "'"  |  word without space or "="
value       ::= number | "true" | "false" | "'" string "'" | word | "[" { number } "]" | (empty)
```

The seven kinds of values, counted over all assignments **[obs]**: floats 243,981, booleans 84,052, strings in
apostrophes 24,912, integers 13,194, empty 10,248, **bare words** 9,669 (enumerations: `None`, `Paint`, `Generic`,
`COMPLETIONIST`..., 845 distinct words), arrays 4,879. Outside apostrophes, the **only punctuation signs** in assignment
bodies are `( ) , [ ]` (254,545 times the parentheses and comma, 4,879 times the brackets): `!`, `:`, `=`, `;` are
structural.

**[obs]** Reconciliation with the `ss-assets` loader (`docs/23` § 6, `check_assets_crate.py`): of the 390,935 lines, 374,356 are loaded as entries, 10,248 are empty values, 25 are dropped (24 ranges starting with a word, 1 list starting with a word) and 6,306 are unloadable: the lines `NAME0; = true;` / `false;`, where the exe's lexer ends the name at `;` (the 6,306 are all counted among the booleans, 84,052 − 6,306 = 77,746 loaded). **[inf]** The count of 390,935 is therefore a count of lines of the grammar, not of settings reaching the game.

### 5.2 The tokens: 18 names, a dead table **[obs]**
The exe contains, at `0xd5e608`-`0xd5e64c`, a table of **18 pointers** to token names: `TOK_EOF`, `TOK_BANG`, `TOK_COMMA`,
`TOK_COLON`, `TOK_SEMICOLON`, `TOK_SQUARE_OPEN/CLOSE`, `TOK_ROUND_OPEN/CLOSE`, `TOK_EQUALS`, `TOK_DIRECTORY`, `TOK_STRING`,
`TOK_QUOTED_STRING`, `TOK_INT`, `TOK_FLOAT`, `TOK_TOO_LONG`, `TOK_ERROR`, `TOK_STATE_NONE` (in this order in memory). **No
32-bit word of the exe points into this table**: it is read by no code (lexer logging or debugging
compiled out of the commercial version **[inf]**). The **numbering** is nevertheless live: the lexer `0xabb5e0` returns the position of
the name in this table (`!` = 1, `,` = 2, `:` = 3, `;` = 4, `[` = 5, `]` = 6, `(` = 7, `)` = 8, `=` = 9, path = 10, word = 11, number = 13 or 14),
see §6.3 **[obs]**. There is **no boolean token**: `true` / `false` are words compared by the parser **[obs]**. The literal `!directory`
does not exist in the exe: the lexer returns `!` as a token and the parser accepts any word after it **[obs]** (§6.3).

### 5.3 The path of a variable **[obs]**
The rule "**path = group without the leading slash + "/" + name, `NN;` prefix kept**" yields a registered name for
**5,485 lines** of **164 files**, that is **385 distinct paths** out of the 2,656 literal paths. The groups most concerned:
`RaceSetup` 201, `RaceSetupOverlay` 26, `CameraDirector` 26, `EnvironmentSS` 22, `PlayerLOD` 19, `UI` 15, `RaceSetupStatic` 14.
Two findings:

- **The ~2,270 other literal paths appear in no shipped file**: they can only be modified by a tool or a
  menu (starting value from the code) **[obs]** for the absence from the files, **[inf]** for "development tools".
- **A large share of the file lines matches no literal path** (largest groups: `CameraDirector`
  71,720 lines, `PostProcessDatabase` 68,808, `Vehicles` 62,744, `Cameras` 58,361, `Powerplays` 40,514). Their names are built
  at run time (vehicle settings, post-processing keys) or read by data managers (`cCameraDataManager`,
  `cCameraDirector` are `TweakSystem`s, §7) **[inf]**. The number "385" is therefore a **lower bound** of the share of the files
  that goes through named variables. Section 6.4 traces the three mechanisms behind the other lines.

### 5.4 The ranges **[obs]**
For the 201 names with static integer or float registration with literal bounds and present in the files, the file's `(min, max)`
equals the range given at registration in **3,443 of 3,544 lines** (97.1%); 8 names differ. The file is indeed the
serialization of the node: `value (min, max)` = what the node export (§2.2) supplies to the visitor.

---

## 6. From the file line to the variable: the loader

```mermaid
sequenceDiagram
    participant F as .params file
    participant L as NServer::Loader (0x41d180)
    participant S as TweakSystem list (0xd676c0)
    participant B as BlimeyTweakSystem (registry)
    participant N as node
    participant V as game variable
    F->>L: tokens: path, typed value
    L->>S: for each system: prefix empty or equal to the start of the path?
    S->>B: typed slot (+0x1c, +0x28, +0x40...)
    B->>B: lookup by name (silent if absent)
    B->>N: typed setter (+0x10, +0x18...)
    N->>V: *(ptr) = value
```

**[obs]** `NServer::Loader` (virtual table `0xba48bc`, derives from `NFile::Loader`) has its slots 6 to 11 (`0x41d2c0`, `0x41d460`,
`0x41d630`, `0x41d7d0`, `0x41d9b0`, `0x41db10`) built on the same model: walk of the system list (`0x41dd80`), prefix
comparison (`0x530a10`), then call of a typed slot of the system (`+0x1c`/`+0x14`, `+0x1c`/`+0x14`, `+0x28`/`+0x20`, `+0x28`/`+0x20`, `+0x40`,
`+0x2c`). **143 functions** construct an `NServer::Loader` (call graph): this is the common entry of the consumers of
`.params` (strings `Resident|Generic/Params/RigidBodies.params`, `GameLogic/GameplayParameters.params`, etc. in these functions).
**[obs]** The six slots are the callbacks of a parser: one per value type. The parser itself, the code that reads `!directory`, `=` and `;`,
is `0xabc460` (§6.3).

### 6.1 The `Oats` family: three serializers
`Oats::cSerialise` has three children **[obs]** (RTTI): `cSerialiseBIN`, `cSerialiseXML` and **`cSerialiseTweakVar`**. The number of game
functions (below `0xb00000`) that construct them **[obs]**: **XML 37**, **BIN 6**, **TweakVar 5**. The five of the last are `0x58fb60`
(debug page manager: reads/writes `DebugPages`, `Visible`, `CurrentPage`, `ActiveList`, that is, **the page state**),
`0x8b4a10`, `0xa08140`, `0xa0a820` and `0xa0aba0` (audio dynamic mixer: paths `Audio/DynamicMixer`). On the game side, the tweak variable
serializer is thus a **registrar** that exposes the state of those objects as nodes (§6.5); the bulk of the shipped `.params` goes through the
loader above (§6.3). The 37 XML sites read `.xml` data files, not `.params` (§6.5).
The suffixes `_r`, `_g`, `_b`, `_x`, `_y`, `_frange`, `_xrange`, `_grange` of the strings `0xbb25b8..0xbb25e0` show that colors,
vectors and curves register **companion nodes** under `name_suffix` **[obs]** for the strings, **[inf]** for their use.

### 6.2 The 32 "tweakable classes"
32 instantiations of the template `TweakVar::cTweakableClassHelper<T>` (31 `GameLogicNew::…` classes such as `cScoring`, `cLaps`, `cNemesis`,
`cNearMiss`, `cRanking`... plus `InGame::cInGameResources`) derive from `cTweakableBase` **[obs]**. **[inf]** These are the "classes with settings" whose fields are the
`RaceSetup/…` paths (204 literal paths, of which 131 under `RaceSetup/Scoring/`): the race logic is **data-driven**.

### 6.3 The parser `0xabc460` and its lexer `0xabb5e0`

*Answer to former open point 1.* **[obs]** (`check_params_parser.py`) Every one of the 143 loader-constructing functions calls the
same parser, `0xabc460` (844 bytes), after `NFile::Loader`/`Loader` (`0x402f10`) has opened the file by its virtual path
(`Resident(noassert)|…`, `root(noassert)|SPLITSECOND.PARAMS`...). The parser pulls tokens from the lexer `0xabb5e0` and calls the
virtual slots of the `NServer::Loader` (table `0xba48bc`):

| Token sequence (ids from the table of §5.2) | Action | Loader slot |
|---|---|---|
| `!` word `:` word-or-path-or-number | the `!directory: /x` line | slot 4, `+0x10` = `0x8881c0`, a bare `ret 8`: **parsed, then discarded** |
| path `:` (id 10, or a word containing `/` or `-`) | group header | slot 5, `+0x14` = `0x41d1a0`: strips the leading `/`, stores the text in `this+0x18` |
| name `=` integer [`(` lo `,` hi `)`] | integer, optional range | `0xabbe00` then slot 6, `+0x18` |
| name `=` float [`(` lo `,` hi `)`] | float, optional range | `0xabbf20` then slot 8, `+0x20` |
| name `=` word `true` / `false` | boolean | slot 11, `+0x2c` |
| name `=` any other word or quoted string | string (enumerations included) | slot 10, `+0x28` |
| name `=` `[` integers `]` / `[` floats `]` / `[` `]` | list, optional range | `0xabc060` (slot 7, `+0x1c`) / `0xabc200` (slot 9, `+0x24`); the empty list takes the float form |

```mermaid
flowchart LR
    F["file bytes"] --> L["lexer 0xabb5e0<br/>ids 1-9 punctuation, 10 path,<br/>11 word, 13/14 number, 15 too long"]
    L --> P["parser 0xabc460<br/>switch on 1, 10, 11, 16"]
    P -->|"! … :"| S4["slot 4: ret 8"]
    P -->|"path :"| S5["slot 5: group = path"]
    P -->|"name ="| V["readers 0xabbe00 / 0xabbf20 /<br/>0xabc060 / 0xabc200"]
    V --> S["slots 6-11: group/name,<br/>offered to every TweakSystem"]
```

Findings **[obs]** unless marked:

- The lexer is a character state machine (initial state 17 = `TOK_STATE_NONE`). The nine punctuation signs come out of a two-level
  switch (byte map `0xabbdb8`, targets `0xabbd84`); each returns its id, or **15 (`TOK_TOO_LONG`) when the token buffer is
  exhausted** (0x200 bytes for names, 0x400 for values). `'` and `"` open a quoted state (12) closed by the same character, with `\'` and `\\`
  as the only escapes; a quoted and a bare word both come back as id 11, so **`'true'` between quotes is a boolean too** and an enumeration
  value is simply a string **[inf]** for the consequence.
- A word is made of letters, digits and `# . @ _`; a `-` or `/` turns it into a path (id 10), which may also contain spaces. This is why a
  header like `Cameras/Data/1257524949.-1680562332.params:` (no leading slash; thousands of such headers, all beginning with `Cameras/` or `CameraDirector/`) is a regular group header.
  A `#` at token start skips the rest of the line **[inf]** (decompiled loop, not locked by a check).
- `;` (id 4) has no case in the parser: it is skipped like any other unexpected token, so the terminator is not checked. An empty
  value (`'name' = ;`, 10,248 lines) calls **no slot**: the variable keeps its previous value **[inf]**.
- The word after `!` is not compared with `directory` **[inf]** (the only `strcmp` calls of the parser, `0x530970`, test `true` and `false`),
  and slot 4 does nothing: the `!directory:` header is **documentation for the tools**, the real binding comes from the group headers.
- The rest of the dispatch is the one of §6: slots 6 to 11 concatenate `group + "/" + name` (the string at `0xba38f4` is `/`), offer the
  result to each `TweakSystem` of the list `0xd676c0` whose prefix is empty or matches, and the registry ignores an unknown name silently.

### 6.4 How the run-time names reach their nodes

*Answer to former open point 2.* The parser never creates a node: a line only reaches a variable that **already exists in the registry**
(or in a system that answers by itself). The 99% of lines without a literal path are served by three mechanisms **[obs]** for the code,
**[inf]** for the coverage of each family of files:

1. **Objects register under names they build, then load.** The same registration points (§2.1) are called with a name assembled at run time,
   either by `sprintf` (`Vehicles/ColorPalettes/%s/%02d/Paint Color`, `0x41e810`, which then constructs a `Loader` and parses
   `Vehicles/VehicleColors.params`), or through a **group stack** (`0x841670` push, `0x8415d0` build; twin `0x425330` / `0x425290`).
   The camera director's four methods use it: `0xa9a970` (`CameraDirector/PowerplaySequenceDirector/<sequence>/Shot<N>/…`),
   `0xa797c0` (`TakedownTriggers`), `0xa7f9e0` (`Evaluation`, `CameraStyles`, `CameraModes`, `ScreenTransitionTimes`) and `0xa9c4b0`
   (`TakeDownSequences`). A flag of the stack object selects *register* (nodes `0x487ae0`...) or *unregister* (`0x487a00`), and a second
   flag the **ordered form `%s/%03d;%s`**: this is the origin of the `NNN;` prefixes seen in the names (34,081 names in the shipped files; `NN;`
   with 133 names comes from `cSerialiseTweakVar`, `%02d;`). The literal in the file (`'za; Transition Effect Name'`) is the literal of the
   code. The order "register, then load" is **[obs]** for the palettes and the post-processing, **[inf]** for the camera director.
2. **The camera data managers answer by themselves.** `cCameraDataManager`, `cBehaviorDataManager`, `cCameraSplineDataManager` and
   `cCameraDirector` copy the same prefix, the pointer `0xd5a268` (the string `Cameras`), into `this+4`. Their typed slots (integer `+0x14`,
   float `+0x20`, boolean `+0x2c`; the other slots keep the default no-op) split the path, find the named resource in their
   `cResourceManager` (`0xa736f0` for the cameras) and hand the value to **the resource's own setters**. The group headers
   `Cameras/Data/<id>.<id>.params:` therefore address resources, not registry nodes. The strings of those setters were not read here **[?]**.
3. **Post-processing registers per slot, then loads.** `0x48ba40` builds the prefix of each slot (`PostProcessDatabase/`,
   `PostProcessDatabaseStatic/` or `UI/Frontend/PostProcessingDatabase/` + the entry name) and calls `0x54d350`, which registers a string, floats and
   booleans at `prefix/a; Name`, `/b; Fade In Time`, `/c; Fade Out Time`... (and `0x54d700` removes them); `0x48bd00`, `0x48b8c0` and
   `0x48b700` then load `PostProcessDatabase/*.params` and `Environments/Levels/<level>/Params/PPD/…`. Vehicles follow mechanism 1
   (chapter 6 §2-3, 17 registrars, 71 files by name).

What remains: the line-by-line share of each mechanism (the group-name census of §5.3 does not separate them) and the setters inside the camera
resources.

### 6.5 The write path of a file

*Answer to former open point 3.* **[obs]** The export exists up to the sink: a float node's slot 1 (`0x4874f0`) calls slot `+0x24` of an
interface with `(min, max, value, -1)`, the boolean node (`0x487860`) slot `+0x10`, and the registry's own slot 1 (`0x489c30`) walks the
children of a group, announcing each group name (`+4`) and exporting each node. **Everything that should turn this into text is absent
from the exe:**

- the only class deriving from `NServer::TweakInterface` is `NullTweakInterface`, and every slot of its table (`0xba494c`) after the destructor is a bare
  `ret N`: an export into it writes nothing;
- no standalone string `!directory` or `directory` exists in the executable, and the lexer needs no keyword for it (§6.3);
- `Oats::cSerialiseTweakVar` (`0xae2bf0`, the 5 sites of §6.1) does not format text either: `0xae3190` **registers** a boolean node over a field of
  the serialised object, or **unregisters** it, according to a mode flag (`this+0x2b4`). It is the bridge that lets an `Oats` object expose its
  fields as nodes, one `Serialise` method serving the three backends **[inf]**.

**[inf]** The writer of `value (min, max);` was therefore a `TweakInterface` implementation that is not in this build, presumably in the
external tools of §7, and the shipped files are the output of such a tool. The commercial exe contains no reader of the format other than
the parser above and no writer: a reimplementation needs the parser only. Which tool wrote the files, and who calls the registry's export
(slot 1), is not decidable from the exe **[?]**.

`cSerialiseBIN` (6 construction sites) and `cSerialiseXML` (37) are not in this path. **[obs]** The 37 XML sites read data files (strings
`Resident|UI/Frontend/Cameras/Cameras.xml`, `Vehicles/VehicleDatabase.xml`, `UI/Frontend/FrontendMapV2.xml`, the audio swooshes, portals and
triggers, the powerplay timelines, leaderboards, achievements...) with one tag name per field. The BIN sites are not characterised (`0x49e7a0`
references `StartPositions`) **[?]**. Whether these serializers also write, in the tools, is **[?]**.

---

## 7. The "Catnip" tweak systems and hot reloading

`NServer::TweakSystem` has **19 direct children** in the RTTI **[obs]**: the registry (`BlimeyTweakSystem`), the "Catnip" editors
(`LiveUpdate::PhysicsEntitiesCatnip`, `PowerplayTimelineCatnip`, `SplitSecondPowerplays::cPowerplayCatnip`, `Triggers::cTriggerCatnip`),
`Lighting::cLightingTweakServer`, `LensFlare::cLensFlareTweakServer`, `Icleparts_Game::cIclepartsTweakSystem`, the audio servers
(`cAudioInterfaceTweakServer`, `cAudioTweakServer`, `LLAudio2::FMOD::cLiveUpdateManager`), `LiveUpdateReload::cReloadTweakSystem`,
`NippleRecorder::cNippleRecorder`, `AreaOfEffect::cAreaOfEffectDataBase` and the camera managers (`Tripod::cCameraDataManager`,
`cBehaviorDataManager`, `cCameraSplineDataManager`, `cCameraManager`, `Cameras::cCameraDirector`).

**The path prefix** of a system is a `.data` pointer copied into `this+4` by its constructor: `0xd41ee4` →
`Catnip/Lighting/` for `cLightingTweakServer` (`0x851db0`), `0xd41e5c` → `Catnip/LensFlare/` for `cLensFlareTweakServer`
(`0x84adf0`) **[obs]**. The lighting handler `0x851e00` compares the received path with this prefix (length computed at startup by
`0xb86fe0`), then reads the rest of the path: this is a **message protocol** `prefix/field` + typed value, with a destination
slot in the system. The same paths `Catnip/Audio/Trigger/`, `Catnip/PowerplayTimelines/`, `Catnip/Physics/InteractiveObjects/`
exist as strings **[obs]**.

**The link with an external tool does not exist in the commercial exe.** `NServer::TweakInterface` has only **one** derived class,
`NullTweakInterface` **[obs]**, and the six loader methods construct a null interface on the stack before dispatching *in
process* to the systems **[inf]**. The RTTI contains only **four** `NServer` classes **[obs]**: `Loader`, `TweakInterface`, `NullTweakInterface`, `TweakSystem` (no connection class). **[inf]** The tools of the period (light
editor, lens flare editor, timeline editor, camera editor) talked to the systems through a network implementation of `TweakInterface`
present in the tool and **absent from this version**; `NullTweakInterface` ensures that the same dispatch code works
without a network.

**Hot reloading.** `LiveUpdateReload::cReloadCommandTyped<T, R>` has three specializations **[obs]** (`cSkydome`,
`cColorCubeManager`, `cEnvironmentPhysicsManager`) and the labels `Reload Skydome`, `Reload Color Cubes`, `Reload Track Collision
Data`, `Reload Track Language Collision Data` exist as strings referenced by game functions **[obs]**
(`Sectors/Visibility/Reload Map` is a registered variable name, without direct reference). **[inf]** These are the "reload from disk" actions of the debug menus; they complement the variables
(§4 point 3) for heavy data.

---

## 8. Debug menus and options, family by family

| Family | Observed content | Start | Certainty |
|---|---|---|---|
| `Cheats/…` (4) | `qa_menus`, `CheatEvenInSubmission`, `ShowActiveCheats`, `Freecam_on_2nd_pad` | `qa_menus` false (BSS); `Freecam_on_2nd_pad` true (file) | [obs] |
| `game_setup/…` (37 in `0x412fc0`) | `use_dev_menus`, `skip_frontend`, `level`, `game_mode`, `num_players`, `player_vehicle`, `infinite_laps`, `disable_hud`, `tty_streams`, `ForceRussian`, `DemoMode`... | members of an object; `use_dev_menus` prefilled to **0** | [obs] |
| `QA/…` (13) and `QA_*` actions | `Enable Info Overlay`, `Fake Game Results`, `Increment Lap Count`, `Fill Boost`, `Show Trueskill Data`... | `Enable Info Overlay` true (file) | [obs] |
| `debug/…` (23) | network fault injection: `force_lobby_error`, `fail_next_N_quazal_joins`, `room_manager/blacklist_id`... | — | [obs] names |
| `TrackTivity/Replay/…` (13) | event registrar: `Use Keyframed recording`, `Min error distance…`, `Time size of the events buffer (in secs)`, `Force Num Ticks from Replay Inputs` | `enable_TrackTivity` = **1** | [obs] |
| `NetTemp/…` (2) | `FixTickRate`, `TickRateMax` (chapter 3) | `TickRateMax` = 10; `FixTickRate` BSS | [obs] |
| `Profiler/…` (50), `Squeezer/…` (12) | on-screen profiling display (`Profiler/Display/…`), automatic resolution compression | 6 `Profiler/…` booleans true out of 50 names | [obs] names |
| `DebugPages/…` (62) | debug screen pages (`DynamicParts/Collision panel`, `Parts table`), layouts (`Position x`, `Text alpha`...) | — | [obs] names |
| `DebugCheat_…` (41 input actions) | free camera (`CameraFree*`), slow/fast motion, `ShowAIDriveTraces`, `RespotCar`, `AIFullPowerbar` | — | [obs] names |
| `PCcheat;…` (10 labels) | unlocking of "branded" vehicles (`XD Branded Car`, `Euro Livery Pack`...) | — | [obs] names |

### 8.1 The debug menu (`InGameUI::cDebugMenu`)
The object is constructed by the in-game interface initializer `0x79aa70` with no branch other than allocation failure, from the
file `UI\InGame\DebugMenu.gfx` **[obs]**; this file (and `debughud.gfx`) is **shipped** in the archives (`out/resident/ui/…`,
path hash `0xc08070e0`). The page constructor `0x7fc0d0` adds entries whose set depends on **`Cheats/qa_menus`**
(global flag `0xd8b058`):

```mermaid
flowchart TB
    A["0x7fc0d0: builds the main page"] --> Q{"qa_menus?"}
    Q -->|"false: starting value"| D["Select PowerPlay, PowerPlay Debug Rendering,<br/>Select Vehicle, Render Environment Collision,<br/>Select Light Rig, Reset Interactive Bodies"]
    Q -->|"true"| QQ["(nothing more)"]
    D --> C["QA Cheats"]
    QQ --> C
    C --> E["Exit Debug Menu"]
    C -. "other pages 0x7fc160 / 0x7fc5d0" .-> P["Power Cheat, Track Walker, Car to Car Collisions,<br/>Immune To Area Of Effect, Force Finish on Next Line Cross,<br/>Force All Humans To Finish, Select Trigger"]
```

**[obs]** The 15 labels are referenced by the three page constructors `0x7fc0d0`, `0x7fc160`, `0x7fc5d0`; `qa_menus` is
**never written by code** (four `cmp` in `0x78acc0`, `0x78ad10`, `0x7fc0d0`, `0x7fc9b0`, and the `push` of the registration). Therefore,
in the shipped version, `qa_menus` is false unless a tool, a menu or a file changes it, and none of the 1,302 shipped files
contains it. The same variable controls, in `0x78ad10`, the switch of the "stepless" path of the simulation loop
(chapter 3, §5) **[obs]**.

**What is not established: how the menu is opened on screen** **[?]**. The constructor has one static caller and the main page
has none (call through a virtual table), the input action that opens it is not identified among the `DebugCheat_…`, and the role of
`game_setup/use_dev_menus` (member `+0x1078`) is read by no traced access.

---

## 9. Live in the commercial version, or dead code?

| Item | Verdict | Evidence |
|---|---|---|
| `TweakVar` registry, nodes, 1,362 static registrations | **live**: executed before `WinMain` | [obs] initializer table |
| Variables read by the game (rate, physics, vehicle, post-processing...) | **live** | [obs] chapters 3 and 4, `docs/19` |
| Reading of the `.params` by the loader and the managers | **live** | [obs] 143 loader constructions; [inf] the complete chain |
| "Developer" starting values that are true (`QA/Enable Info Overlay`, `Freecam_on_2nd_pad`, `Profiler/Display/…`) | **present** | [obs] file bytes; their effect is not traced [?] |
| Network link to the tools (`TweakInterface`) | **absent**: a single class, the null one | [obs] RTTI |
| Table of token names | **dead**: no reference | [obs] |
| Serializer `cSerialiseTweakVar` | **live but marginal**: 5 functions (debug pages, dynamic mixer); registers nodes over object fields | [obs] |
| Serializers `cSerialiseBIN` (6 functions) and `cSerialiseXML` (37 functions) | **live**; they read binary and `.xml` data (§6.5), not `.params` | [obs] |
| Writing of a `.params` | **absent**: export reaches `NullTweakInterface` only | [obs] / [inf] (§6.5) |
| Debug menu (code and `.gfx`) | **present and constructed**; on-screen access **unknown** | [obs] / [?] |
| Options `game_setup/…`, `QA/…`, `debug/…` | **present**, starting values mostly "off"; activation mode unknown (command line? file?) | [obs] names; [?] |
| Input actions `DebugCheat_…` | **strings present**; binding to keys not verified | [obs] names |

Fidelity note: **the shipped game is a `RELEASE` build** (build identifier, `digs.md` E3) **that keeps its
tools**. Reproducing the original means reproducing this *registry*, its names and its starting values; the debug tools are an
**option** (§10).

> **Dig: the development menu in the production binary.** *[obs]* The game is linked in RELEASE configuration on
> 2010-05-05 (`check_dating.py`) and nevertheless contains `Cheats/CheatEvenInSubmission`, a debug menu constructed unconditionally and
> the `DebugCheat_…` actions (`check_tools.py`). *[ctx]* On consoles, certification builds ("submission") required
> neutralizing cheats; keeping the code but driving its activation through a tweak variable is one way to do so without
> recompiling. See `digs.md`.

---

## 10. Consequences for the reimplementation (fidelity first)

| Choice | Reference behavior | Modern option (disabled by default) |
|---|---|---|
| Tweak model | global registry of **typed pointers** by path `A/B/C`, informative range, setters without validation | validation and clamping |
| Creation | lazy; static registration before the game; registration in object constructors | — |
| Unknown name on write | ignored **without a message** | warning log |
| `.params` format | CRLF; seven kinds of values; `NN;` prefixes kept in the name; `path = group + "/" + name` | JSON/TOML in addition, never instead |
| Starting values | those of `.data` (188 booleans true, 305 false via BSS...) then files | — |
| Tools | no network link; `NullTweakInterface` | hot-edit server (idea: link with the level editor) |
| Debug menu | present, access unknown; `qa_menus` false | menu enabled by a key or an option |

---

## What is not known yet

1. ~~**The format parser**: the code that reads `!directory`, `=`, `;` and calls the six loader slots is not located.~~
   Answered in §6.3: parser `0xabc460`, lexer `0xabb5e0`, slots 4 to 11 identified (`check_params_parser.py`). Still open: the exact
   handling of a `TOK_TOO_LONG` token and of a `#` comment are read from the decompilation only [inf].
2. **The link between the shipped `.params` and the nodes** for the ~99% of lines whose name is not a literal (vehicles,
   cameras, post-processing): names built at run time, or dedicated data managers? Answered in §6.4 for the mechanism: objects register nodes under built names before the load (palettes, camera director, post-processing), and the camera data managers route `Cameras/…` paths to their resources; vehicles: [chapter 6](06-driving-and-collisions.md) §2-3. Still open: the share of each mechanism per line, and the setters inside the camera resources.
3. ~~**The write path** of a file (saving): the caller that produces `value (min, max);` is not traced.~~ Answered in §6.5: the exe has
   no text writer (only `NullTweakInterface` receives the export); `cSerialiseXML` reads `.xml` data. Still open: the caller of the registry's
   export slot [?]; the 6 `cSerialiseBIN` sites are partly answered in §11 (profile and `config_ss.cfg`).
4. **How the debug menu is opened** and the exact role of `game_setup/use_dev_menus`, `Cheats/CheatEvenInSubmission`, the
   `DebugCheat_…` actions and a possible command line (nothing other than `/revoke` was seen in chapter 3).
5. **The final values** (not only starting values) of the BSS variables: initialized by other functions? Never compared with the
   files.
6. **The 8 names** whose file range differs from that of the code: which function rewrites the range, and when?
7. **The role of the 4,053 dynamic sites** taken one by one (groups, built names): only `0x8df100` (31) and `0x412fc0` (37 names) have been read here. [Chapter 6](06-driving-and-collisions.md) §2 reads the vehicle part further: `0x8df100` is the Chassis block of 17 sibling registrars that declare 227 settings (`check_vehicle_registrars.py`); the camera and post-processing families are traced in §6.4 (mechanism only; the per-site census is still open).
8. **The `Catnip/…` keys on the protocol side**: exact form of the messages, outside lighting (`0x851e00`).

## 11. What the port did with it (phase 2)

**The registry became generated code [obs].** Where the reference behaviour is a typed registry filled by constructors, the port generates the same shape from the executable's own registrars instead of copying values by hand:
`ss-ai` carries the difficulty block (one field per registered variable at its exe offset, defaults replayed from the constructor), 46 tweak globals of the SSAI range and the six per-car variables with their ranges
([`docs/30`](../30-ai-crate.md), `check_ai_crate.py`); `ss-camera` a registry of 263 chase-camera settings read from the registrar `0xa824b0` (167 and 119 for the bonnet and bumper registrars `0xa8e220` and `0xa8aac0`);
`ss-vehicle` the Chassis settings of `0x8df100` and the crash-state registry of `0x8d9b50` (**2,289 settings**, run on the exe and compared in both directions with `Vehicles/CrashState/Generic.params`, `check_crash_state_registry.py`).
The unknown-name-on-write rule of §10 holds there too: a name absent from the registry is skipped and reported, never an error.

**Files the game does not write as text [obs].** §6.5 found no text writer. Phase 2 found what the game does write: the profile `_<hex of the name>.sav` and `config_ss.cfg` (65 bytes) are a **tagged tree** serialised through a `cSerialiseBIN`
(`FUN_0041c7a0`, `FUN_0041c8c0` wrap a `Memory|` buffer; section nodes `f00dabcd | CRC-32 of the name | items | deaddcba`, CRC table `0xbc53d8`, seed `0xffffffff`, no final xor, binary version 3, flags 4), and the `.sav` is then passed
through a position-keyed xor by the protection layer, which was **not read** ([`docs/49`](../49-career-and-saves.md) section 2). Whether these calls are among the 6 `cSerialiseBIN` sites counted in §3 was not matched **[?]**.
The port keeps its own settings in a text file of another name (`split-second-port.ini`, [`docs/47`](../47-frontend-settings.md) section 7.2) and refuses to write the original's folder: the `Storage` type rejects any path containing `disney interactive studios`.

**The tweak values the sandbox reads [inf].** `GameModeHUDs/*.params` (11 files, 16 element types), `ssai/percarinfo.params`, the `PostProcess` groups and the light-rig files are loaded through the port's `.params` reader (`ss-assets`, lexer tables checked against the exe) and drive the HUD layout, the AI turn speeds and the
post chain; the debug menu and the `QA/…` options of §8 are not reproduced.

## Checks that lock down this chapter
[`specs/checks/check_params_parser.py`](../../specs/checks/check_params_parser.py) (34 assertions): loader vtable and the no-op `!directory` slot, parser and
lexer (token ids against the name table, switch, readers), run-time registration (group stack, `NNN;` names, palettes, camera managers, post-processing),
write path (null interface, export, no writer string, XML sites).
[`specs/checks/check_tools.py`](../../specs/checks/check_tools.py) (67 assertions): classes and typed registration points, layout
of a node, lazy registry, lock, setters without clamping, typed slots of the registry, initializer table (4,869 entries) and
regularity of the static registrations, counts per entry point (byte scan = linear disassembly), literal names
(1,248 / 1,409 / 2,656), the figures cited (groups, values, ranges), `group/name` ↔ registered name correspondence (5,485 lines, 385 names), range equality (3,443 / 3,544),
18 token names and unreferenced table, line grammar, kinds of values, punctuation, `Oats` family, callers of
`cSerialiseTweakVar`, 19 children of `TweakSystem`, null interface, `Catnip` prefixes, loader dispatch, `Cheats/qa_menus`
(BSS, read-only accesses), debug menu (labels, unconditional construction, shipped `.gfx`), starting values (file / BSS).

## Mistakes related to this chapter
Recorded in the report of task T20 (numbers assigned by the supervisor in `docs/mistakes.md`): (1) the token table counted as 17
entries instead of 18; (2) "starting values" read from the file for BSS addresses (beyond the part of `.data`
present on disk); (3) the statement "only `cSerialiseTweakVar` is constructed by the game" written before the callers
of `cSerialiseBIN` (6) and `cSerialiseXML` (37) were counted; (4) a check label that swapped `min` and `max` of the node export; (5) a
tautological test (`… or True`) left in a first draft; (6) `[obs]` sentences written before the check that measures them (twenty sentences
of the first draft, later attached to assertions).
