# Chapter 3 — Startup and main loop

**Starting question.** When `SplitSecond.exe` is launched, what runs, in what order, and what exactly happens between two
frames: at what rate does the game run, with what simulation step, and where does the physics sit relative to rendering?

**Marks.** **[obs]** = measured by a check in `specs/checks/check_main_loop.py` (63 assertions, all passing);
**[inf]** = inferred from the pseudo-code or from neighbouring names, not locked by a check; **[?]** = unknown.
The pseudo-code is decompiler output (Ghidra), not original code. Addresses are those of the exe on disk.

---

## 1. The answers in ten lines

| Question | Answer | Certainty |
|---|---|---|
| Display rate | **30 frames/s, capped**: the frame loop sleeps until 1/30 s (constant `0xba0c14`) | [obs] |
| Simulation step | **fixed, 1/60 s** (constant `0xba0d20`): `dt = ticks × 1/60`, and each substep receives 1/60 | [obs] |
| Substeps per frame | **2 per elapsed 1/30 s slice**, capped by the tuning variable `NetTemp/TickRateMax` (**10**); real frame duration capped at **0.2 s** | [obs] |
| Accumulator | yes: a global float `0xd747f4`, never reset anywhere but in the frame loop | [obs] |
| Order within a frame | message pump + inputs → game update (N substeps, then view preparation) → rendering | [obs] for the order of the three blocks |
| Place of the physics | **inside each substep**, between vehicle pre-steps and post-steps; the rewind restores before and records after | [obs] for the order, [inf] for the role of each call |
| Rendering | **after** the update, in the same thread, once per frame (not per substep) | [obs] |
| Startup | CRT → static constructors → `WinMain` → "Init::Main" thread → window and Direct3D 9 → file system → game state machine → bootstrap (`Bootup`) | [obs] |
| Threads | the main thread waits for the `Init::Main` thread (`WaitForSingleObject`), which runs the state loop | [obs] for the wait, [inf] for "the whole game" |
| Audio, inputs, cameras | pad polling inside the pump (`0x410380` → `0x40d920`); the audio runs on **its own thread** (`0x7ec9b0`, [chapter 9](09-audio.md)); cameras only roughly placed | see §8 |

---

## 2. From the operating system to the state loop

```mermaid
flowchart TB
    CRT["Entry point in .secu then static CRT<br/>heap, mt, io, arguments, environment"] --> CINIT["__cinit 0x759767<br/>static constructors 0xb662d0 :<br/>8 game states, tuning variables"]
    CINIT --> WM["WinMain 0xa172b0 hInstance 0x400000"]
    WM --> MUT["Mutex Global DISNEYATVPUREPC<br/>otherwise message Game is already running"]
    MUT --> SYS["Init::cSystem 0xa12ce0<br/>vtable 0xc4a618, instance 0xd646b4"]
    SYS --> THR["Init::Main thread 0xa18020<br/>stack 0x4000, entry 0xa17ff0"]
    WM -. "waits for this thread" .-> THR
    THR --> M1["0x401040"]
    M1 --> S1["0x401160 : cSystem slot 0<br/>0xa13880 : SplitSecond window + Direct3D 9 object"]
    S1 --> S2["0x402860 : root directory, file factory"]
    S2 --> S3["0x410bd0 : construction of the Bootup state"]
    S3 --> S4["0x402ed0 : file system<br/>Resident.ark, Seclusion.ark, CachedLoader, lzss, Audio"]
    S4 --> LOOP["0x558760 : state loop on Bootup 0xd64e88"]
    LOOP --> OUT["0x4011c0 : shutdown"]
```

**[obs]** (checks `CRT startup order`, `WinMain order`, `Init::Main order`, `Init::cSystem vtable`). Details relevant to fidelity:

- Single game instance: the mutex `Global\DISNEYATVPUREPC`; a second instance displays "Game is already running."
  (or the translated `TEXT_GAME_ALREADY_RUNNING`) then exits. The `/revoke` argument (string present) causes an immediate exit with -1 **[inf]**.
- The current directory is reset to the exe folder before the system is created.
- `Init::cSystem` (RTTI: `Init::cSystem`, table `0xc4a618`) has **three virtual slots**; slot 0, `0xa13880`, creates the window
  (`CreateWindowExA`, class `SplitSecond`) and the `IDirect3D9` object (`0x50d340` → `0x89f0d0` → `Direct3DCreate9`).
  The D3D **device** is created later, in the bootstrap (`0x50e190` is reachable from `0x4122b0`, the engine core, and not from slot 0).
- The eight **game states** are **static objects** constructed before `WinMain`; the initial state is the one at address
  `0xd64e88`, with virtual table `0xba2aa4` (`cBootupState`).

> **Period sidebar** [ctx]. The exe was linked on 2010-05-05 with MSVC 8.0 and a static CRT (`digs.md`). A dedicated
> "Init::Main" thread with the original thread waiting is the structure of a console game ported to PC: the
> classic window loop (`GetMessage`) does not exist; only a `PeekMessage` pump is called on every frame (§4).

---

## 3. The game states

**[obs]** Eight states, all from the hierarchy `GameStates::cXxxState` → `cGameState` → `App::cUpdateRenderState` → `App::cState`.
Each has **seven virtual slots**. Slot 2 of **all** states is the same small jump `0x413530` → `jmp 0x558880`:
**the frame loop is common to all states**.

| Slot | Role [inf] | Value for `cInGameRunState` [obs] |
|---|---|---|
| 0 | destructor / reset | `0x417780` |
| 1 | state entry (*Enter*) | `0x4177a0` |
| 2 | one frame (*Run*) | `0x413530` → `0x558880` |
| 3 | state exit (*Exit*) | `0x417eb0` |
| 4 | "may the state be left?"; the `cState` base returns true (`mov al,1 ; ret`, `0x5ef290`) | `0x417740` → jump to `0x413540` |
| 5 | **Update**(ticks) | `0x417940` |
| 6 | **Render** | `0x417e70` |

The state loop `0x558760` [obs: call order]: *Enter* (slot 1); then repeat *Run* (`0x558810`, which jumps to slot 2) followed by `Sleep(1)` as long as *Run* returns the same value (`0x558810` first calls `0xa15020`, a system pump with a shutdown test); then *Exit* (slot 3).
If the shutdown flag `[0xd64e00]+0x200` is raised and slot 4 answers yes, the process ends with
`TerminateProcess(-10)`.

State transitions **[inf]**: a state writes into the fields of its successor and references its static object in
its *Update*. The check measures these references (the `Update` function of each state):

```mermaid
flowchart LR
    B["Bootup"] --> I["Intro"]
    B --> FL["FrontendLoad"]
    I --> FL
    I --> LD["LoadDemo"]
    FL --> FR["FrontendRun"]
    FR --> IL["InGameLoad"]
    FR --> FL
    FR --> IM["InGameMovie"]
    LD --> IL
    IL --> IM
    IL --> IR["InGameRun"]
    IR --> FL
    IR --> IL
    IR --> IM
```

**[?]** The exact mechanism (return value of *Run*? globals `0xd660bc`, `0xd66af4` written by the states?) is not settled;
`InGameMovie` references no successor in its *Update* (it may designate one through another path).

---

## 4. The frame loop `0x558880`: 30 frames/s, 2 ticks of 1/60 s

One frame = one call of `0x558880` (via slot 2). Pseudo-algorithm, reconstructed from the machine code and locked by
five checks (`frame loop: …`):

```text
dt  = real_time_since_previous_call                  # 0x50cf60 : (QPC - previous)/QPF, capped at 0.2 s
acc = acc + dt                                       # global float 0xd747f4
ticks = 0
if acc >= 1/30 :                                     # constant 0xba0c14
    repeat : ticks += 2 ; acc -= 1/30 ; lag += 1 until acc < 1/30
else :
    lag = 0
    Sleep( (1/30 - acc) * 1000 ms )                  # truncated
    acc -= 1/30 ; ticks = 2
if lag >= 5 : Sleep(5)
ticks = clamp(ticks, 1, TickRateMax)                 # NetTemp/TickRateMax, static value 10
message_and_input_pump()                             # 0x410380, ecx = [0xd646c8]
Update(ticks)                                        # slot 5
Render()                                             # slot 6
```

```mermaid
flowchart TB
    A["Frame start 0x558880"] --> T["real dt = QPC, capped at 0.2 s"]
    T --> ACC["acc = acc + dt"]
    ACC --> C{"acc >= 1/30 ?"}
    C -->|"yes"| L["ticks += 2, acc -= 1/30<br/>while acc >= 1/30"]
    C -->|"no"| SL["Sleep until 1/30<br/>ticks = 2"]
    L --> CL["ticks clamped to 1..TickRateMax = 10"]
    SL --> CL
    CL --> P["message pump 0x410380<br/>input object 0xd646c8"]
    P --> U["Update ticks : slot 5"]
    U --> R["Render : slot 6"]
    R --> E["Return to the state loop<br/>Sleep 1 ms"]
```

Examples (accumulator at 0 initially):

| Real duration since the previous frame | Ticks passed to `Update` | Note |
|---|---|---|
| 16.7 ms (fast machine) | 2 | `Sleep` of ≈ 16.7 ms: 30 frames/s cap |
| 33.3 ms | 2 | nominal regime |
| 45 ms | 2 | ≈ 11.7 ms remain in the accumulator |
| 90 ms | 4 | ≈ 23 ms remain |
| ≥ 0.2 s (real-time cap) | 12 → **10** | the game **slows down** instead of catching up |

- **[obs]** Ticks are therefore always **even** (2, 4, 6…) as long as the cap of 10 is not reached: the game never
  "sees" an odd number of steps per frame, except through capping or forcing.
- **[obs]** Nothing other than `0x558880` touches the accumulator or the lag counter: changing game state does **not**
  reset them.
- **[obs]** The `TickRateMax` cap is a tuning variable (`NetTemp/TickRateMax`), with a static value of **10**
  in the file (`.data`).
- **Tick-count overrides** [obs]:
  `NetTemp/FixTickRate` (`0xd66b38`, `Update`: if > 0, replaces the tick count);
  `TrackTivity/Replay/Force Num Ticks from Replay Inputs` (`0xd71238`, `0x4b4f90`: the replay imposes its tick count);
  a "single local player" case with a flag (`[…]+0x9c == 1`) that imposes 1 tick **[inf on the condition]**.

> **Period sidebar** [ctx]. A 30 Hz display with 60 Hz physics is the signature of a game designed for 2010
> consoles; here the 30 frames/s limit is **coded in the loop**, not delegated to vertical synchronization.

---

## 5. The `Update` step: from `0x417940` to the fixed timestep `0x4b2670`

```mermaid
flowchart LR
    U["0x417940<br/>InGameRun.Update ticks"] --> W["0x4b4f90 ticks"]
    W --> D["dt = ticks × 1/60<br/>cvtsi2ss then mulss 0xba0d20"]
    D --> Q{"path with steps?"}
    Q -->|"yes, default"| S["0x4b2670 ticks, 1/60, dt<br/>the fixed-step runner"]
    Q -->|"no, debug freeze"| N["0x4b2120<br/>same view preparations, no steps"]
    S --> F["0x4bad60, 0x454c70 ..."]
    N --> F
```

**[obs]** `0x4b2670` has a single caller, `0x4b4f90`; the latter has a single caller, `0x417940`, itself **without any direct call**
(it exists only as slot 5 of a virtual table). The constant `1/60` is pushed on every call of `0x4b2670` and
of `0x4b2120`.

Before the step, `0x4b4f90` executes (order [obs]): `0x7a9f40`, `0x78ad10` (debug toggle, see below), `0x7a68e0`,
`0x537d00` (one-byte setter to `0xd186fe`, never read; earlier taken for an interface command queue, corrected in [chapter 10](10-interface.md)), applies the tick overrides,
accumulates the game time `+0x1a740` **[inf]**.

**"With steps" or "without steps" branch.** **[obs]** The flag `0xd1135c` is **1 in the file**; it is read only in
`0x4b4f90` and written by `0x78ad10`, which acts only if the debug flag `[0xd8b058]` is raised and an input action is
triggered (toggle `sete cl` / `mov [0xd1135c],cl`). **[inf]** In normal play the path with steps is therefore always
taken; `0x4b2120` serves the debug freeze (keys `DebugCheat_PauseStepByStep*`, read by `0x4af810`). The complete
selection conditions (`[this+0x10]`, `0x7990b0`, timer `0x791bf0`) are not all resolved: **[?]**.

---

## 6. The fixed-step runner `0x4b2670`

Observed signature [obs]: `(ticks, 1/60, dt_total, original_ticks)` on the stack, game object in `ecx`. The order of the phases is
[obs]; the roles written in the nodes are [inf]. Shape:

```mermaid
flowchart TB
    subgraph PRE["Before the substeps"]
        P1["0x53aaa0 1/60, 0x53a4f0<br/>frame start on the physics world side"] --> P2["0x7bdf30 : rewind machine<br/>may request a replay"]
        P2 --> P3["N = 0x7bdea0 ticks<br/>the number of substeps"]
        P3 --> P4{"0x4af810 : debug freeze?"}
        P4 -->|"yes"| P5["reduced branch: inputs, controllers,<br/>no substeps or physics"]
        P4 -->|"no"| P6["preparations: 0x7bc2a0, 0x7bbb10, 0x7b2130,<br/>0x8c3e60, 0x7a69b0, 0x7aedb0, 0x7b0370"]
    end
    P6 --> LOOP
    subgraph LOOP["For i from 0 to N - 1"]
        direction TB
        L1["Substep: see §7"]
    end
    LOOP --> POST
    subgraph POST["After the substeps"]
        Q1["0x7bdd90, 0x555350 and 0x5553b0 : timeline rewind"] --> Q2["0x4cc080, 0x7ca650, 0x4d0310"]
        Q2 --> Q3["0x5824a0 : camera timeline manager [inf]"]
        Q3 --> Q4["player views: 0x7c45d0 per player,<br/>0x4c83e0, 0x799090 ..."]
    end
```

- **[obs]** `N` is the return value of `0x7bdea0(ticks)`: `esi` after the call is stored at `[esp+0x54]`, and the loop compares its counter to
  `[esp+0x48]`; `0x4af810` ends with `ret 0xc` (three arguments cleaned by the callee), which makes these two
  locations the same.
- **[inf]** `0x7bdea0` returns `ticks` when recording and the duration of a segment (or 1) when replaying (`docs/13` §6): during a
  rewind, the number of substeps no longer comes from the frame loop.
- **[obs]** The loop is: `test esi,esi ; jle end` then the body starting at `0x4b2dcc`, with the tail
  `add edi,1 ; cmp edi,[esp+0x48] ; jl 0x4b2dd0`.
- **[obs]** An observer (`this+0x370`) is called once before the loop (slot `+0x10`) and at the end of **each**
  substep (slot `+0x14`).

### 6.1 After the substeps: 137 direct calls, in this order

**[obs]** From the exit of the loop (`jle 0x4b31c4`, when `N` is 0 or the counter reaches `N`) to the end of the function (`0x4b4f8f`),
`0x4b2670` makes **137 direct calls and 11 indirect ones** (`call eax` / `call edx`): this is the "about 140" of the earlier
version of this chapter. The sequence below is the complete list of the direct targets, read left to right and top to bottom
(`check_frame_order.py` compares it with the machine code). `7566f7`, `757756` and `756694` are CRT stubs (allocation).

```text
post-loop-calls
7bdd90 7d8120 555350 5553b0 7a7730 7bd7c0 4e0930 4e0af0
8c34a0 4cc080 a79690 7ca650 5437c0 8700f0 544980 7b2e60
78e490 4d0310 7cb590 7cb650 5824a0 53c230 7aba00 7acc10
7acfd0 7ae490 7a7de0 7a7850 54abe0 78e490 7abb20 794350
5765a0 5765a0 5765a0 576500 54bfd0 7c0320 7bd7c0 4cffb0
7aabb0 50cd80 4cbf10 4cc010 7bd7c0 446a30 4d00e0 78e490
4b9e80 4cfca0 4f1ef0 870710 870760 ab8870 7be180 518c70
7bd7c0 78e270 ab8b50 4cf7a0 7b00a0 7aea10 7990b0 4cd610
794ce0 78e490 4cf720 7988d0 4e0260 794200 794200 794350
8b5390 4bee50 4467e0 786ea0 785360 4bb440 556580 797120
ab6cd0 4467f0 79a530 4aa6b0 4b8dd0 4aa6c0 7b1490 4b0290
7b1d10 88a3e0 4b1c20 4b17e0 7566f7 794350 794350 7c45d0
757756 50b370 50aac0 7c45d0 756694 757756 7566f7 794200
794200 794200 794350 794350 7c45d0 757756 78e490 4467e0
44b8c0 7566f7 50b370 50aac0 7c45d0 756694 4b10c0 756694
756694 78b980 56a680 4c83e0 799090 7bd7c0 79bde0 4bf180
7af390 8b3f60 8c3cb0 4e0af0 7af3f0 4b02e0 7990b0 79a5b0
4b02e0
```

What the order establishes **[obs]** (anchors, call numbers in the list):

| Call no. | Target | What is established |
|---|---|---|
| 1 | `0x7bdd90` | first call after the loop; also called in the prologue, hence a rewind-machine step **[inf]** |
| 21 | `0x5824a0` | camera timeline manager, **before** any view is built (no. 96) **[inf]** on the role |
| 70, 71, 104-106 | `0x794200` | five reads of the active view count (streaming priority, [chapter 12](12-memory-and-streaming.md) §5) |
| 98, 115 | `0x50b370` then `0x50aac0` | the two streaming frusta (16/9 fixed, [chapter 4](04-rendering.md) §1.4), each followed by `0x7c45d0` |
| 96, 100, 109, 117 | `0x7c45d0` | **four** builds of the player views, all after the cameras and after the streaming reads no. 70-71 |
| 124, 125 | `0x4c83e0`, `0x799090` | after the fourth `0x7c45d0`; the earlier diagram groups them with the player views **[inf]** |
| 6, 39, 45, 57, 126 | `0x7bd7c0` | the replay predicate (1 = replaying), tested five times between the rewind block and the end |
| 134, 137 | `0x4b02e0` | called twice; the last direct call of the function |

- **[obs]** None of the 137 targets lies in the Direct3D device wrapper (`0x50e000..0x50ee00`), and `0x417940` (Update), `0x4b4f90` and
  `0x4b2670` have **no static path** to `BeginFrame` (`0x50e8d0`), to the scene renderer (`0x4b7bb0`) or to `Present` (`0x50e400`): the
  post-loop part prepares views and cameras, it neither draws nor presents.
- **[?]** The role of the other targets. Most of the other targets are not named in any chapter; the sequence is a measured order, not an
  explanation. The exact order "cameras / score / interface" of the earlier question is answered for the cameras (no. 21, before the
  views) and stays open for the score and the interface: no call of the list was tied to them.

---

## 7. The order within a substep

The order is **[obs]** (check `sub-step order`, anchors searched only in `0x4b2dd0..0x4b31be`); the "role" column is
**[inf]** (decompilation, neighbouring RTTI classes).

| # | Call | Probable role |
|---|---|---|
| 1 | `0x7bd820` | rewind recording frame counter (`docs/13` §6) |
| 2 | test `Phys frame every X frames` | throttles the physics: if enabled and counter < X, skips the rest of the substep (settings `Physics/SlowPhysics/…`) [obs on the form] |
| 3 | local dt | `1/60`; multiplied by `Physics/Change Phys dt/dt Multiplier` if `Physics/Change Phys dt/On` [obs] |
| 4 | `0x53d0d0`, `0x7ad540` | one-shot flag; memory release (string `Furniture Reclaim Mem`) [obs on the string] |
| 5 | `0x8c3b00` | loop over 32 slots (vehicles) |
| 6 | if replaying (`0x7bd7c0` = 1): `0x7ccdc0`, `0x7cca00`, `0x7cc170`, `0x7ca8b0`, (`0x7c9760`) | **restoration** of the recorded state (`docs/13` §5): vehicles, SICO, COCO, COCTL, Nemesis |
| 7 | `0x8c3de0` | loop over 32 slots, with lock |
| 8 | **`0x53a390(dt, time, index)`** | **physics world step** [inf] |
| 9 | `0x8c3d60`, `0x8c3ce0` | loops over 32 slots: vehicle steps after the physics |
| 10 | `0x7be150(dt)` | 32 slots → `0x7d4680`: per-vehicle update with dt |
| 11 | `0x53a2e0` | processes the contacts accumulated during the step (`0x540bc0` → `0x53e750`) |
| 12 | `0x7ad3b0`, `0x7abac0`, `0x7bbb50`, `0x8c4030`, `0x4bd520` | flag cleanup, per-player loops, object pool… |
| 13 | `0x53a580`, `0x53a010` | inspection ray cast (debug) and flush |
| 14 | `0x7ad390(dt)`, `0x53a2f0`, `0x8c4340` | optional object `+0xc`; contact queue flush; large vehicle step (1,420 bytes) |
| 15 | `0x7be400(dt)` | `0x7be390` + 32 × `0x7d4740(dt)`: Nemesis truck model based on `9.81·dt`, `sin`, speeds (chapter 6b §1: **not** the cars' layer; the cars are updated by row 14's `0x8c4340`) |
| 16 | if recording (`0x7bd7c0` = 0): `0x4afcd0`, `0x7cd060`, `0x7cc810`, `0x7cc490`, (`0x7c9770`) | **recording** of the state for the rewind |
| 17 | `0x7ad990` | reset of two fields |
| 18 | observer `+0x370` slot `+0x14` | end of the substep |

```mermaid
flowchart LR
    A["Restore<br/>if replaying"] --> B["Vehicle<br/>pre-steps"]
    B --> C["PHYSICS STEP<br/>0x53a390 dt, time, i"]
    C --> D["Vehicle post-steps,<br/>contacts"]
    D --> E["Arcade model<br/>0x7be400"]
    E --> F["Record<br/>if recording"]
```

**Why the physics step is marked [inf].** `0x53a390` does receive `(dt, time, index)` [obs: `push edi`, two `fstp`]
and calls `0x5405e0` (neighbour of `cHavokToiResourceManager`), `0x629800` and `0x673e80/0x673ee0` (neighbours of
`hkpPhysicsContext`, in the Havok zone); the contact events are processed **after** it (`0x53a2e0`, `0x53a2f0`).
However, the function also contains mode tests (`+0xc034`) and debug input actions: the call that is
`hkpWorld::stepDeltaTime` is not isolated.

**What receives which step.** [obs] The physics (`0x53a390`) and `0x7be150`/`0x7be400` receive the **local** dt (`1/60`,
possibly scaled by the debug settings), not the raw constant; the cumulative time passed as second
argument sums this local dt. [inf] The `DebugCheat_PauseStepByStep{Slow,Fast}` sliders act through `0x4af810`, which
multiplies the dt and the total in place.

---

## 8. After the update: rendering, inputs, audio

- **Rendering.** [obs] `Render` (slot 6) is called after `Update`, in the same function, hence in the same thread. `InGameRun.Render`
  (`0x417e70`) calls a method of the global object `0xd65ff4` (begin, `+0xc`), then `0x4b1980` (or `0x417de0`, depending on two
  state flags, `+0x18` and `+0x19` **[inf]**), then jumps to `+0x10` (end) **[inf on the roles: begin/end of frame of the rendering engine]**.
  Rendering therefore happens **once per frame, never per substep**: the 2-substep loop interpolates nothing [inf:
  no trace of interpolation].
  The screen is presented inside this `Render`: see §8.1.
- **Presentation.** [obs] Detailed in §8.1: one `Present` per rendered frame, at the very end of the render, in the device wrapper `0x50e400`.
- **Inputs.** [obs] The Windows message pump (`PeekMessageA`, `TranslateMessage`, `DispatchMessageA`) and the update of the
  object `0xd646c8` happen **once per frame, before `Update`**. Input actions are read through slot `+4` of
  this object from `0x7bdf30` (once per frame, rewind trigger) and from `0x53a390` (per substep, debug
  actions): the two substeps of a frame therefore see the **same** input state [inf]. `0x410380` calls `0x40d920`, the per-device
  DirectInput `Poll` and `GetDeviceState` (call edge in `calls.tsv`; [chapter 16](16-what-the-port-learned.md) §3.3,
  `check_review_links.py`) **[obs]**.
- **Audio.** [obs] FMOD `update` is not imported by name (virtual call on the event object). The methods of
  `LLAudio2::cAudioSystemImpl` that touch the audio global `0xd91c48` have **no static call edge** from
  `Update`, `Render` or the frame loop. [chapter 9](09-audio.md) found the path: the substeps only post commands, flushed right after
  `0x4b4f90` (`0x4af6a0` → `cApu::Flush`, `0x7ec270`), and a dedicated thread (`0x7ec9b0`) runs `cAudioManager::Update` and `LLAudio2::Update`;
  the first version of this paragraph (a hypothesis) is therefore confirmed.
- **Cameras.** [inf] `0x5824a0`, after the substeps, is a neighbour of `cCameraTimelineManager`; the player views
  (`0x7c45d0`) are built at the end of `Update`, before rendering.

### 8.1 Where the screen is presented, and vsync

```mermaid
flowchart TB
    S["Sleep until 1/30 s<br/>0x558880"] --> PU["pump 0x410380"] --> U["Update 0x417940<br/>substeps, then 137 calls (§6.1)"]
    U --> R["Render, slot 6<br/>InGameRun: 0x417e70"]
    R --> B["begin: [0xd65ff4]+0xc"]
    B --> D{"0x4b1980<br/>(or 0x417de0)"}
    D -->|"[0xd6994b] set"| X["0x4b7810<br/>BeginFrame, 0x50e0b0, 0x50d910, 0x799140, 0x455ce0, 0x799580, Present"]
    D -->|"reduced path"| Y["BeginFrame 0x50e8d0, 0x50e0b0, 0x50d910, 0x799140, 0x7c1e50<br/>Present 0x50e400"]
    D -->|"main path"| Z["0x4b7bb0: BeginFrame 0x50e8d0, 112 calls, 0x7c1e50<br/>Present 0x50e400, last call (0x4b8686)"]
    X --> E["end: [0xd65ff4]+0x10"]
    Y --> E
    Z --> E
```

- **[obs]** `Present` is the D3D9 device method at vtable offset `+0x44`, called once, with four null arguments, by the wrapper `0x50e400`
  (`EndScene` `+0xa8` first, an optional `StretchRect` `+0x88`, then `Present`). A result of `D3DERR_DEVICELOST` (`0x88760868`) sets the
  flag `[wrapper+0xb48]`; `BeginFrame` (`0x50e8d0`) tests the cooperative level (`+0xc`), calls the reset `0x50e620` on `DEVICENOTRESET`
  and then `BeginScene` (`+0xa4`).
- **[obs]** `0x50e400` has **11 call sites** in 11 functions, no tail `jmp` and no pointer in the data. The Render slot of **six** of the eight
  states reaches it (InGameLoad, Intro, FrontendLoad, InGameMovie, InGameRun, FrontendRun). The Render slot of `Bootup` and `LoadDemo` is
  `0x7d8120` (shared stub): no static path, which does not prove that these states never present **[?]**. `0xa06f80` (called by the
  `Enter` functions of several states and by the engine core `0x4122b0`) also presents: a screen refresh during loading **[inf]**.
- **[obs]** Within the frame the order is therefore: pacing `Sleep` (start of `0x558880`) → pump → `Update` → `Render` ending in
  `Present`. The `Sleep` does not follow `Present`: the 30 frames/s cap is applied at the start of the next frame, by a sleep, not by
  the swap.
- **[obs]** *Vsync.* The presentation parameters are built by `0x50ded0` at `[wrapper+0x57c]`: swap effect `DISCARD` (1), back buffer count
  `1` (or `2` when a flag of the request is set; the request of `0x78f2f0` leaves it at 0), automatic depth buffer **off**. The
  `PresentationInterval` (`+0x5b0`) comes from a selector read at `[0xd646b4]+0x148` (a byte): `0` → `IMMEDIATE`, `1` → `ONE`, `2` → `TWO`,
  other → `FOUR`; a windowed device is always `IMMEDIATE`. The same block asks for an `A8R8G8B8` back buffer (`0x15`) and a `D24S8` depth
  buffer (`0x4b`). `SetPresentationInterval` (`0x50d2d0`) is a stub that only logs "not implemented on DX9!": the interval is set at device
  creation (and by `0x50ded0` at each reset), not changed afterwards. The option names `vsync` / `SetVSyncEnabled` belong to the Flash
  option binding `0x4706d0`.
- **[inf]** With the selector at `1` in fullscreen, `Present` blocks until the vertical blank (Direct3D 9 semantics of `D3DPRESENT_INTERVAL_ONE`),
  on top of the `Sleep` cap: with a 60 Hz screen the 30 frames/s cap and the blank agree. **[?]** Which UI option writes the byte
  `[0xd646b4]+0x148`, and its default.


---

## 9. The bootstrap (`Bootup` state, slot 1 `0x412360`)

The first state prepares all subsystems; between steps it calls `0xa15020`, the pump that tests for shutdown (the
window stays alive during loading). Order **[obs]**:

| # | Call | Content |
|---|---|---|
| 1 | `0x5330a0(0x100000, 0x1c00000)` | sizes 1 MiB and 28 MiB |
| 2 | `0x410e10`, `0xa15040`, `0x413520`, `0x412260` | preparations |
| 3 | `0x4122b0` → `0x78f180`, **`0x78f2f0`** | engine core: shader combinations (`global_shader_combos.fxc`), `ss_default`, memory reserves, **input manager `0x4033a0`** (DirectInput 8 creation by `0x410550`), clock `0x4032e0`, streams **`ParticleStreamer`** and **`WorkerStreamer`** |
| 4 | `0xa21560`, `0x4113c0`, `0x410ec0` | |
| 5 | `0x410f60` → `0x784180` → … | **audio**: FMOD EventSystem created (`SplitSecond APU`) |
| 6 | `0x4d7560`, `0x411120`, `0x78a500`, `0xa15750("Resident\|Dictionary")` | text dictionary |
| 7 | `0x4111e0`, `0x410c40`, `0x4119a0`, `0xa15060`, `0x412190` | end; the state switches to "ready" (`+0x18` = 2) **[inf]** |

The **Direct3D device** is created in this phase, inside `0x4122b0` (`0x50e190` reachable from it), not
in `0x401160`. Measured global order: window and D3D9 object → files/archives (`Resident.ark`, `Seclusion.ark`) → `Bootup`
state: engine core (inputs, clock, asynchronous streams, D3D device; internal order of the device relative to the
inputs not established) → audio → dictionary.

---

## 10. Consequences for the reimplementation (fidelity first)

| Choice | Reference behaviour | Modern option (disabled by default) |
|---|---|---|
| Simulation step | 1/60 s, constant | no change |
| Rate | 30 frames/s capped, 2 substeps per frame | rendering > 30 frames/s with interpolation between two substeps |
| Accumulator | `acc += dt` in slices of 1/30 s, cap 0.2 s, at most 10 ticks | none |
| Rendering and simulation | same thread, simulation then rendering | rendering on another thread |
| Inputs | one read per frame, before the substeps | read per substep |
| Rewind | restore → step → record, in every substep | none |

---

## Port update (2026-10-18): the loop as code, and measured on the original

- **The loop is transcribed** (`ss-game`, `docs/26`). `FrameLoop` (accumulator in 1/30 s slices, real dt capped at 0.2 s, two ticks per slice, ticks clamped to 1..10, `Sleep(5)` when the lag reaches 5, no catch-up), the 8 game states with the 14 edges of §3, the 18 substep groups and the 137 post-loop calls of §6.1 are data in the crate. The two float constants (the 1/30 slice at `0xba0c14`, the 1/60 step at `0xba0d20`) are compared with the executable's bytes by `ss-game/tests/exe.rs`, and the post-loop list equals the chapter's list **[obs]**. Update then render, once per frame, never inside a substep, is a test of the crate.
- **The original's cadence was observed.** With the reference tooling (`docs/38`, `tools/ref/`) the unmodified game presented 29.7 to 30.0 distinct frames per second in the menu and on the start grid (median gap 33.2 ms), and 29.91 per second while driving (2,500 grabs, median gap 33.3 ms, 90th percentile 45.7 ms) **[run]**. This agrees with the 30 Hz of §4 **[obs]** and is the only run-derived confirmation of this chapter.
- **The display rate became a setting** (decision C9 of `docs/21`, crate `ss-display`, `docs/32`). The simulation stays at the fixed 1/60 s step; rendering interpolates between the last two simulation states with `alpha = accumulator / step`, for any rate the monitor and the adapter allow, 30 by default. In the sandbox (`docs/39`) the replay of a free-drive lap is byte-identical at 30, 60, 144, 240 Hz and uncapped (170.6 m, peak 71.4 mph, four wheels down) **[obs]**. On a 240 Hz Windows panel the achieved frame rate equalled the target at 30, 60, 120, 144, 165 and 240 and uncapped, at about 60 ticks per second; an apparent 6 % overshoot was a measurement artefact (`docs/32` §7.2).
- **The state machine is only partly used.** The sandbox runs the in-game state; the front-end flow is a separate loop (`docs/47`), and the successor question of item 3 below is unchanged: the port encodes the 14 edges the chapter measured and nothing more.
- **What the loop drives, as the port wired it** (`docs/41`): the race start (3 s countdown, lap line, laps, respawn at the last checkpoint) and the rewind system run inside the fixed step in the order count, restore, physics, record that §7 measured; the rewind request of -3 s gives 187 frames from the 62.499996 constant of chapter 7 and a separate clamp of 180 applies (`docs/41` §3).
- **In the browser** (`docs/45`) the same loop runs in a Web Worker under `requestAnimationFrame`. On an Intel Iris Xe in Windows Chrome the first lap of downtown first ran at 11 to 15 fps, bound by recording 71,210 draw entries (six stacked copies of every sector); after the sector rule of chapter 4's update it ran at 116.8 fps with 12,221 draws, limited by the display, against the original's 30 **[obs]**.

## What is not known yet

1. ~~**Which call is `hkpWorld::stepDeltaTime`** and the value of the mode `+0xc034`~~ — refined in [chapter 5](05-physics.md) §4.3: `0x53a390` resets the TOI counters, wakes one Havok worker thread (`0x673e80`) and waits for it (`0x673ee0`); the mode `+0xc034` is the start mode 0..3 of §3.2 (0 in shipping).
2. ~~Where and how the audio is updated~~ — answered in [chapter 9](09-audio.md): commands are posted during the substeps, flushed right after `0x4b4f90` (`0x4af6a0` → `cApu::Flush`, `0x7ec270`), and a dedicated thread (`0x7ec9b0`) runs `cAudioManager::Update` and `LLAudio2::Update`.
3. **How a state designates its successor** (return value of *Run*, globals `0xd660bc`/`0xd66af4`) and whether `InGameMovie` has a successor. Still open; [chapter 10](10-interface.md) (question 7) meets the same gap on the front-end side.
4. **The complete conditions** of the `0x4b2670` / `0x4b2120` choice, the flag `[this+0x10]`, and the meaning of the predicate `0x7990b0` (`+8` ∈ {2, 3}). Still open. What the "view preparations" of `0x4b2120` include is partly answered by [chapter 12](12-memory-and-streaming.md) §5: it computes the sector streaming priority from the number of active views (`0x794200`) **[obs]**.
5. ~~**The content of `0x410380`**: where DirectInput/XInput is actually polled (the rest of the exe imports a single XInput call only).~~ — answered: `0x410380` calls `0x40d920` (DirectInput 8 `Poll` + `GetDeviceState(0x110)` per device); XInput is imported for vibration only ([chapter 16](16-what-the-port-learned.md) §3.3, [chapter 14](14-middleware.md) §7, `check_input.py`).
6. ~~**Where the screen is presented** (`Present`) and whether vertical synchronization is awaited~~ — answered in §8.1: wrapper `0x50e400`, last call of the render (`0x4b8686` for the scene); the interval is a device-creation parameter chosen by the byte `[0xd646b4]+0x148`. Open: which option writes that byte.
7. ~~**The detail of the post-processing of `0x4b2670`**~~ — the order of the 137 direct calls is measured (§6.1); the cameras (`0x5824a0`) come before the four player-view builds. Still open: the role of most targets, and the place of the score and the interface.
8. **The role of each of the 18 substep calls**: only the order and a few functions are measured. The physics calls are detailed in [chapter 5](05-physics.md) §11, the rewind and takedown calls in [chapter 7](07-powerplays-and-rewind.md), the AI update in [chapter 8](08-ai.md); the rest is open.
9. **Slots 1 and 2 of `Init::cSystem`** (`0xa13120`, `0xa13200`) are not read.

## Checks that lock this chapter
`specs/checks/check_frame_order.py` (Present, vsync, post-loop sequence, HDR formats) and `specs/checks/check_main_loop.py` (63 assertions): states and vtables, frame loop (constants `1/30`, `1/60`, `1000`, `0.2`),
ticks, `TickRateMax`, unique callers, call order of `0x4b2670` bounded by address, substep loop, physics step,
reduced branch, startup (CRT → `WinMain` → `Init::Main` → state loop), window/D3D, bootstrap, tick overrides,
unique accumulator.

## Mistakes related to this chapter
See `docs/mistakes.md`, nos. 76 to 81.
