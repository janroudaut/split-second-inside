# 31 — The ActionScript VM crate (`ss-gfx-vm`): a Flash interpreter sized by 136 movies

**The question.** The game's menus, HUD and pause screens are 136 Scaleform movies whose logic is ActionScript bytecode, and the original executable runs them inside Scaleform with no source to read. A Rust port needs those scripts to run, but not the Flash Player: which virtual machine is *enough* for exactly these 136 files, and how do you know it is? The answer here is empirical. The 136 movies define the language subset, and the subset is then tested by running every one of them.

> Provenance: written by Claude under human direction (task P8c). Tags: **[obs]** observed or measured (check: `specs/checks/check_gfx_vm.py`), **[inf]** inferred, **[?]** not verified, **[ctx]** general historical knowledge never measured here (**[ctx?]** when uncertain). The crate sits on `ss-gfx-formats` ([docs/28](28-audio-and-gfx-format-crates.md) §2); the host interface of the original is in [chapter 10](review/10-interface.md).

**Why a subset is possible.** **[ctx]** Scaleform GFx was a middleware that played Flash content inside a game's own renderer, so that studios could author interfaces in Flash tools without shipping Flash Player. **[ctx]** ActionScript 1/2 is a prototype-based, ECMAScript-like language compiled to a stack-machine bytecode. **[inf]** A bounded interpreter is therefore feasible. **[obs]** The movies use 49 distinct opcodes (§3); the rest of the AS2 instruction set never appears.

## 1. The crate runs all 136 movies without a VM failure

**[obs]** The crate loads any of the 136 movies, runs its init scripts, frame scripts and `onEnterFrame` handlers, answers the engine's calls by function name with typed arguments (252 typed-command paths resolved over the movies), and reports every call out of the movie (`FSCommand`, `PlaySound`, `getURL`, `trace`, unresolved functions) through a `Host` trait; no run of the 136 movies ends in a VM failure.

The VM does not render: positions, alpha, visibility, frame numbers, text contents and drawing-API calls are kept as data for the renderer of a later step.

## 2. Eight modules, one stack machine

```mermaid
flowchart LR
    gf["ss-gfx-formats<br/>GfxFile, Action, Tag"] --> def["def.rs<br/>MovieDef: timelines, characters, code blocks"]
    def --> clip["clip.rs<br/>display list, goto, tick, events, engine API"]
    clip --> interp["interp.rs<br/>stack machine, one exec per action range"]
    interp --> vm["vm.rs<br/>heap, members, scope chain, calls"]
    vm --> bi["builtins.rs<br/>globals and natives"]
    clip --> host["host.rs<br/>Host trait, Arg, Recorder"]
    clip --> run["runner.rs<br/>run, scenario"]
    classDef core fill:#e8f4ea,stroke:#3a7d44
    class clip,interp,vm core
```

| Module | Role |
|---|---|
| `value.rs` | `Value` (undefined, null, bool, number, string, object, clip), `ObjId`, `ClipId`, number to string with Flash's 15 digits, string to number as in SWF 7+ |
| `def.rs` | `MovieDef` from a `GfxFile`: per-sprite `Timeline` (frames of `Place` / `Remove` / `Action` ops in tag order, labels), characters, exports, init actions, image sizes |
| `vm.rs` | object arena, `Class` (plain, activation, array, script function, native, `super`), member lookup along `__proto__`, scope chain, `call_value`, `construct`, `call_method` |
| `interp.rs` | `exec`: one `match` on the opcode; registers, constant pool, `DefineFunction` / `DefineFunction2` bodies as action ranges of the defining block |
| `clip.rs` | clip instances, display list, `goto`, `tick`, frame-script queue, key / mouse events, `invoke`, `get_path`, `set_path`, `dump_tree` |
| `builtins.rs` | globals and natives (§4) |
| `host.rs` | `Host`, `Arg`, `Event`, `Recorder` |
| `runner.rs` | `run` (N ticks, host calls) and `scenario` (scripted session, §6) |

Public entry points: `Vm::new(host)`, `Vm::load(&GfxFile)`, `Vm::tick()`, `Vm::invoke(name, &[Arg]) -> Result<Arg>`, `get_path` / `set_path`, `key_event`, `mouse_move`, `fire_clip_event`, `opcode_hits`, `dump_tree`, and the public field `diag`. One `Vm` per movie, each with its own `_global` **[inf]**.

### 2.1 Functions are objects, and the heap never frees

**[obs]** The movies push no float and no 16-bit constant index (docs/28 §2.2); the VM accepts both. Integers become doubles. A function is an `Object` whose cell is a script function or a native (`Vm::is_function`); there is no separate `Function` variant. A movie clip is `Value::Clip(ClipId)`; its script members live in an ordinary object (`Clip::obj`) whose `__proto__` is `MovieClip.prototype` or, after `Object.registerClass`, the registered class's prototype.

The heap is an arena that never frees. **[inf]** Movies are loaded for the duration of a screen and the arena of a 200-tick run stays small; a collector is a documented ceiling, not a gap in the 136 movies.

### 2.2 The scope chain follows the AS2 rules the movies need

- Variables: `GetVariable` walks the scope chain (activation objects, then the clip of the code), then `_global`. `this` is special-cased. A dotted name (`_root.a.b`, `_level0.x`) is resolved as a path; `/` and `:` separators are accepted.
- `SetVariable` writes to the first scope that already holds the name, otherwise to the timeline of the running code.
- A function captures the scope chain, the constant pool and the clip of its definition. `DefineFunction2` sets up registers: `this`, `arguments`, `super`, `_root`, `_parent`, `_global` are preloaded into registers 1, 2, ... in that order when their flags are set and suppressed otherwise; flag layout in `vm.rs` (`0x01` this, `0x04` arguments, `0x10` super, `0x40` root, `0x80` parent, `0x100` global; `0x02`, `0x08`, `0x20` suppress). **[obs]** The 480 shipped `DefineFunction2` use flag combinations covered by this.
- `new f(args)` allocates an object whose `__proto__` is `f.prototype`, then calls `f`. `Extends` builds the prototype object with `constructor` and `__constructor__` set to the superclass. `super(args)` calls the constructor found on `__constructor__` of the prototype; `super.m(args)` looks `m` up from the prototype's parent with the same `this` **[inf]** (the exact AS2 rule for `super` outside constructors is not in the shipped data).
- An unresolved `CallFunction` goes to `Host::call_external` and is also logged in `diag` **[obs]** (two movies call functions they never define, §7).

### 2.3 The timeline model fixes the order scripts run in

- Frames are 1-based; `GotoFrame` carries a 0-based index, `GotoFrame2` and the methods a 1-based number or a label **[obs]** (checked against the three `GotoFrame2` sites and the 122 `GotoLabel`). Labels compare case-insensitively **[?]**.
- A clip placed by `PlaceObject2` runs its frame 1 at creation: the display list of frame 1 is built, the frame's `DoAction` is queued, the registered class constructor (if any) is called. The order of queued scripts is the tag order of the file: a child's frame-1 script is queued when its `PlaceObject2` is met, so it runs before the parent's `DoAction` when that tag comes later and after it when the tag comes first **[inf]**. In `hud.gfx` the root `DoAction` tags precede the `PlaceObject2` tags, so the root script runs first.
- Forward `goto` replays the placement ops of the frames in between and queues only the target frame's scripts. Backward `goto` (and `goto` the same frame) recomputes the display list of the target frame, removes timeline-placed children that are absent or have another character at their depth, creates the missing ones, and keeps the others with their state **[?]** (the keep rule for a character that is unchanged at its depth is the behaviour of Flash Player as remembered, not observed here).
- `tick` order: (A) every playing clip, parents first, advances one frame (a clip of one frame does not replay its script) and wraps from the last frame to frame 1; (B) `onEnterFrame` handlers run; (C) the script queue runs until empty. The relative order of (B) and (C) is **[?]**; it is one place in `Vm::tick`.
- `GetTime` is derived from the frame rate (`tick * 1000 / fps`) and `Math.random` / `random()` are seeded: runs are deterministic **[inf]**.
- Assigning NaN to `_x`, `_y`, `_xscale`, `_yscale`, `_rotation` or `_alpha` is ignored, as in Flash Player **[inf]**.

### 2.4 The movies ask for Scaleform extensions, and the exe answers with a version string

**[obs]** The movies set `_global.gfxExtensions = true` and `_global.noInvisibleAdvance = true` (32 and 6 string occurrences in the pools, docs/28 §2.3) and read `_global.gfxVersion` to choose a code path (9 sites in 5 movies, among them `hud.gfx` `expandBrackets`). The exe defines the member: function `0x976830` pushes the strings `gfxVersion` (`0xc408f4`) and `2.2.64` (`0xc40900`) and sets the member when the extension flag is on (and calls a different slot, a removal **[inf]**, when it is off). The VM does the same when `gfxExtensions` is assigned on `_global`.

**[inf]** With the extensions on, a clip whose `noAdvance` member is true, or that is invisible while `_global.noInvisibleAdvance` is true, does not advance, and neither do its children (no frame step, no `onEnterFrame`). The names are in the exe (`noAdvance` `0xc3eff8`, `noInvisibleAdvance` `0xc44ea4`) with no cross-reference found, so the exact semantics are those of the documented Scaleform extension, from memory. Effect on the data: with this rule the 108 `goto` failures that `dialspower.gfx` produced without it disappear.

## 3. 49 opcodes cover every movie

**[obs]** All 49 opcodes of the movies plus `End` have a match arm and a unit test (`tests.rs`, one or more per opcode, 46 unit tests in all); the check recomputes the census with `examples/opcodes.rs`. The three that the 136 movies do not reach in the runs of `tests/real_data.rs` (300 ticks plus every typed command) are `Delete`, `Decrement` and `GotoFrame2`; they are decoded and covered by unit tests.

| Group | Opcodes |
|---|---|
| Stack and data | `Push` (all kinds), `Pop`, `PushDuplicate`, `StoreRegister`, `ConstantPool` |
| Variables and members | `GetVariable`, `SetVariable`, `GetMember`, `SetMember`, `DefineLocal`, `DefineLocal2`, `Delete`, `SetProperty` |
| Calls and objects | `CallFunction`, `CallMethod`, `Return`, `NewObject`, `NewMethod`, `InitObject`, `InitArray`, `Extends`, `DefineFunction`, `DefineFunction2` |
| Arithmetic and tests | `Add2`, `Subtract`, `Multiply`, `Divide`, `Modulo`, `Increment`, `Decrement`, `Not`, `Equals2`, `StrictEquals`, `Less2`, `Greater`, `BitXor`, `BitLShift`, `ToString` |
| Flow | `Jump`, `If`, `End` |
| Timeline and host | `Play`, `Stop`, `GotoFrame`, `GotoFrame2`, `GotoLabel`, `GetTime`, `Trace`, `GetURL`, `GetURL2` |

Also implemented, because they cost a line each and no movie needs them: `GetProperty`, `TypeOf`, `InstanceOf`, `StackSwap`, `BitAnd`, `BitOr`, `BitRShift`, `BitURShift`. Everything else (`Try`, `With`, `Throw`, `Enumerate`, `CloneSprite`, `StartDrag`, `WaitForFrame`, the old string and boolean opcodes ...) aborts the running script with `unsupported opcode` in `diag`; docs/28 §2.2 lists them as never used **[obs]**.

Conversions follow SWF 7+: a string is true when non-empty; `undefined + 1` and `Number("")` are NaN; `==` between `null` and `undefined` is true and `===` is false; `Less2` on two strings compares them, otherwise numbers. `Number(null)` gives 0 as in ECMA-262; Flash Player 7+ may give NaN **[?]** (no movie path depends on it).

## 4. Built-ins are sized by the constant pools

Chosen from the constant pools and pushes of the 136 movies (docs/28 §2.3), then checked by running the movies (an unimplemented native is a `diag` entry and fails the test):

| Group | Members |
|---|---|
| Globals | `_global`, `NaN`, `Infinity`, `parseInt`, `parseFloat`, `isNaN`, `isFinite`, `int`, `getTimer`, `random`, `fscommand`, `getURL`, `ASSetPropFlags` (no-op), `removeMovieClip`, `unloadMovie` |
| Classes | `Object` (`registerClass`, `hasOwnProperty`, `toString`, `valueOf`), `Function` (`call`, `apply`), `Array`, `String`, `Number`, `Boolean`, `MovieClip`; `Math` (16 functions, `PI`, `E`, `SQRT2`) |
| Broadcasters | `Key` (listeners, `isDown`, `getCode`, `getAscii`, key constants), `Mouse`, `Selection` (listeners; `setFocus` true, `getFocus` null) |
| `MovieClip` methods | `gotoAndPlay`, `gotoAndStop`, `play`, `stop`, `nextFrame`, `prevFrame`, `attachMovie`, `createEmptyMovieClip`, `removeMovieClip`, `unloadMovie`, `swapDepths`, `getDepth`, `getNextHighestDepth`; the drawing API (`beginFill`, `endFill`, `lineStyle`, `moveTo`, `lineTo`, `curveTo`, `clear`) is recorded in `Clip::draw` |
| `flash.geom` / `flash.display` | `ColorTransform` (plain fields; `rgb` is read when the transform is assigned), `Transform` (assigning `colorTransform` stores it in `Clip::color_transform`), `BitmapData.loadBitmap` (object with `linkage`, `width`, `height` from the `ExternalImage` tags, null when unknown) |

**[obs]** The movies call few string and array methods (the pools hold no `substring`, `split`, `push`); a small set of them is implemented anyway (`String`: `charAt`, `charCodeAt`, `indexOf`, `lastIndexOf`, `substring`, `substr`, `slice`, `split`, `toUpperCase`, `toLowerCase`; `Array`: `push`, `pop`, `shift`, `unshift`, `join`, `slice`, `concat`, `reverse`).

Stubs and gaps **[?]**: `setTextFormat` does nothing; `setImageSubstitutions` (a Scaleform text extension used 8 times) stores its argument in `_imageSubstitutions`; `Selection.setFocus` does not move focus; `flash.display.BitmapData` has no pixels. Not implemented and not used by the movies: `XML`, `Sound`, `LoadVars`, `Date`, `TextFormat`, `Color`, `Stage`, `setInterval`, `ExternalInterface`, `loadMovie` (the `GetURL2` flags are ignored; all 55 sites carry flags 0).

## 5. Every call out of a movie is an `FSCommand`

```rust
pub trait Host {
    fn begin_frame(&mut self, n: u32) {}
    fn fs_command(&mut self, command: &str, args: &str) {}
    fn play_sound(&mut self, event: &str) {}
    fn get_url(&mut self, url: &str, target: &str) {}
    fn trace(&mut self, msg: &str) {}
    fn call_external(&mut self, name: &str, args: &[Arg]) -> Option<Arg> { None }
}
```

**[obs]** All 390 `GetURL` and 55 `GetURL2` actions are `FSCommand:` calls (docs/28 §2.6); `FSCommand:PlaySound` goes to `play_sound` with the FMOD event path as its argument, every other name to `fs_command`, a non-`FSCommand:` URL to `get_url`. The global `fscommand(cmd, arg)` takes the same path.

Engine to movie: `Vm::invoke("SetTimer", &[Arg::Num(..)])` resolves the name as a variable path from `_root` (`SetTimer`, `_root.SetTitle`, `_level0.theController_mc.Init`), calls the function with `this` set to its owner, runs the scripts it queued and returns the result as an `Arg` (objects and clips become `Undefined`). `Arg` is undefined, null, bool, number or string, the types of the 16-byte argument entries of the exe's `cGfxFunction` **[inf]**. Input: `key_event(down, code, ascii)` and `mouse_move(x, y)` call the `Key` / `Mouse` listeners; `fire_clip_event(path, "onPress")` calls a clip handler.

## 6. Tests: unit bytecode, 136 real movies, seven golden traces

| Tool | Use |
|---|---|
| `examples/run.rs` | `run movie.gfx [frames]` prints the host calls then the diagnostics; `run movie.gfx @session.scn` runs a scripted session; `TREE=1` prints the display list |
| `examples/dis.rs` | disassembles the blocks containing a string, constants resolved |
| `examples/funcs.rs` | named functions of a movie with their parameter counts, and its `FSCommand` strings |
| `examples/opcodes.rs` | the opcode histogram of a directory of movies |

Scripted sessions (`runner::scenario`): `tick N`, `call <name> <args>`, `get <path>`, `set <path> <value>`, `key down|up <code>`, `fire <path> <event>`, `tree`. The output lists the host calls after the step that made them, with the tick number, then the distinct diagnostics.

**Unit tests** (`src/tests.rs`, hand-assembled bytecode through the test-only assembler `asm.rs`): one or more per opcode, functions with registers and preloads, closures, recursion, prototypes, `Extends` and `super`, timelines and display-list rebuilds, `attachMovie` with `registerClass`, the extension flags, host calls and `invoke`.

**Movie tests** (`tests/real_data.rs`, skipped when `out/resident` is absent):

1. All 136 movies, 200 ticks: no VM failure (`script error`, `unsupported opcode`, step budget, depth, missing native), and the residual diagnostics equal `tests/golden/residual.txt` exactly (§7).
2. Every typed command whose function name a movie defines is invoked by its path from `gfx_commands.tsv` with its argument count and 3 ticks follow each call: 252 paths are called and succeed; the only one that is not reachable from `_root` is `SetCar` of `fe_ingameeventselect2.gfx`, defined inside a clip **[obs]**. The count is paths, not names (docs/28 counts 252 names defined as functions; 252 paths here include the `_root.` and `_level0.` spellings). The same runs execute 46 of the 49 opcodes (§3).
3. Seven golden traces (`tests/golden/*.scn` and `.trace`): `hud`, `dialspower` (HUD), `raceend` (in-game), `fe_quick_play_popup`, `fe_detonator_popup`, `fe_loadingscreen`, `fe_pausemenu` (front-end). `UPDATE_GOLDEN=1 cargo test -p ss-gfx-vm` rewrites them.

**[inf]** The golden traces are regression locks produced by this VM, not evidence of fidelity: they pin the behaviour that the unit tests and the structure of the movies make plausible. Examples of plausible content: `ShowWrongWay` moves `theWW` from frame 1 (hidden, `OFF`) to frame 5 after 3 ticks and shows it; `raceend` calls `PlaySound` `Menu/Menu/INFO_PostRace` at tick 1 and 2, `Menu/Menu/Win` at tick 28, `TotalCreditsActive` at tick 77 and `TransOutFinished` at tick 97; `fe_quick_play_popup` emits `TransitionInFinished` at tick 72 and `TransitionOutFinished` at tick 112 after the engine's calls.

## 7. The 22 residual diagnostics are bugs in the movies, not in the VM

**[obs]** After 200 ticks of each movie, 22 diagnostics remain in 9 movies. Each was traced to the bytecode and the data; none is a VM defect as far as the checked paths go:

| Movie | Diagnostic | Cause in the data |
|---|---|---|
| `demotutorialoverlay.gfx` (3) | `setImageSubstitutions()` on undefined | `mcText2` and `mcText4` are placed without an instance name; `mcText15` is never placed (the movie has `mcText0` to `mcText14`) |
| `hud.gfx` (1) | `setImageSubstitutions()` on undefined | `theMessage.mc_msgAnim` does not exist (children are `mc_msgPosAnim`, `mc_msgNegAnim`) |
| `dialspower.gfx` (6) | `play()` on undefined | `segment3` has no `mc_pulseOut` where `segment1` and `segment2` have it |
| `fe_ingameeventselect2.gfx` (6) | `gotoAndStop()` on undefined | the script reads a variable `parent` (no underscore) that no script sets |
| `installgamedata.gfx` (1) | `gotoAndPlay()` on undefined | `mc_systemscreen_redbar` is placed unnamed |
| `raceresults.gfx` (1), `dialsinfo.gfx` (1) | call of `ShowButtons`, `secondaryScoreHide` | never defined in any movie; reported to `Host::call_external` |
| `3cdd8404.gfx` (2) | `SetOptionList`, `SetScreenTitle` not found | QA menu functions defined in no shipped movie |
| `13d35e01.gfx` (1) | `GotoLabel In` | the clip's labels are `stop` and `Play` |

**[?]** Flash Player would ignore each of these silently; whether Scaleform does the same is not verified here. A case such as `hud.gfx` `expandBrackets` (a `GotoLabel` inside a function applies to the clip where the function was defined) is the open question on the target of timeline commands inside functions: the VM uses the defining clip **[?]**.

## 8. What the VM does not do yet

> **Update (P17, `docs/47` section 6):** `_width`, `_height` and `TextField.textWidth` / `textHeight` are answered (`MovieDef.bounds`, `Host::text_metrics`); a colour transform without multiply terms returns `_alpha` to 100. `loadMovie` and several movies in one VM remain open.

- **[?]** `_width`, `_height` and `TextField.textWidth` return 0 or are absent: they need shape bounds and text layout. `hud.gfx` uses `textMask._width + 50` in `expandBrackets`, and `textWidth` appears 5 times; layout code that reads them sees 0 until the renderer exists.
- **[?]** The `variable` binding of `DefineEditText` (a text field bound to a variable name) is stored as a property but not synchronised.
- **[?]** Clip actions and button actions are not executed (none exist in the movies, docs/28 §2.1); `DefineButton2` is a static character. `StartSound` and `SoundStreamHead2` tags are ignored; the sounds the movies play go through `FSCommand:PlaySound`.
- **[?]** `ImportAssets2` symbols (fonts of the missing `gfxfontlib.swf`) cannot be resolved: `attachMovie` of an unknown linkage returns undefined and logs. *Corrected: the library ships as `ui/fonts/gfxfontlib.gfx` (hash 48533c4e), see docs/43 section 2.*
- **[?]** One movie per VM: `_level1` and `loadMovie` are absent; `_root` is the loaded movie.
- **[?]** Instance depth handling is minimal: `swapDepths` and `attachMovie` replace a clip at the same depth.
- Order (B) before (C) in `tick`, the label comparison and the goto keep-rule (§2.3) are the three timeline choices to re-check against any runtime evidence.

## 9. Checks

`specs/checks/check_gfx_vm.py` (14 assertions): opcode census against the interpreter and the unit tests, `forbid(unsafe_code)` and no `unsafe`, no I/O in library code, golden files complete, the `2.2.64` string and its code at `0x976830`, `cargo test -p ss-gfx-vm` and `cargo check --target wasm32-unknown-unknown -p ss-gfx-vm`. `specs/run.sh` runs the Python checks, so this one is included; the cargo tests of the crate run through it.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Is a full Flash Player needed? | no: 49 opcodes plus `End`, each with a match arm and a unit test | **[obs]** |
| Do the 136 movies run? | yes: 200 ticks each, no VM failure; 252 typed-command paths resolved and called | **[obs]** |
| How do the movies talk to the engine? | 390 `GetURL` and 55 `GetURL2`, all `FSCommand:` calls, through the `Host` trait | **[obs]** |
| Are the residual diagnostics VM defects? | no: 22 in 9 movies, each traced to missing instance names or functions in the data | **[obs]** |
| Are the golden traces proof of fidelity? | no: regression locks produced by this VM | **[inf]** |
| Which Scaleform version does the exe report? | `2.2.64` (`0x976830`) | **[obs]** |

**What is not known yet.** Whether Scaleform ignores the 22 broken calls as Flash Player does; the target of timeline commands inside functions; the order of `onEnterFrame` handlers against queued scripts; the label comparison and the goto keep-rule; the exact semantics of `noAdvance` (taken from the documented extension, from memory). Rendering, text layout and several movies per VM are later steps (§8).
