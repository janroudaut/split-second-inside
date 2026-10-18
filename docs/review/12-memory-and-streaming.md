# Chapter 12 — Memory, jobs and streaming: one heap, a few pinned threads, and a pool that is only a budget

**The question.** The game ships 22 sector archives of up to 574 MB each, yet it reserves **57 MiB** for streamed level content. Who
allocates, who runs concurrently, and what decides which part of a level is in memory at a given moment? Chapter 3 placed the audio
thread, chapter 9 found its command queue; this chapter maps **everything else that is not the main loop**: the allocators, every thread
the executable can create, the two job systems, and the streaming of sectors.

The analysis proceeds in this order: the answers (summary), the allocators (§1), the thread census (§2), `JobStream` (§3), the
`BackgroundLoader` and the file layer (§4), the data stream manager and sector streaming (§5), what is registered but never read (§6), the
"home-made, dead, to be reproduced" balance sheet (§7 and §8), then what is not known (§9). **[obs]** marks point to
[`specs/checks/check_memory.py`](../../specs/checks/check_memory.py) (102 checks, about 4 s); **[inf]** is an inference; **[?]** an unknown;
**[ctx]** is general historical knowledge, never measured here. Code excerpts are **disassembler output**, not original source.

## Summary: what the code settled

| Question | Answer | Mark |
|---|---|---|
| What does `new` do? | one global entry, `0x530290`: take the **current thread's heap** (TLS slot), stamp an allocation tag, call vslot `0x3c` of a 29-slot heap interface | [obs] |
| Which heap is behind it? | a studio-written heap (`Slag::cDerivedHeapInterface`) built on **one 64 MiB block** taken from the CRT `malloc` at first use; it grows in 256 KiB-rounded blocks | [obs] |
| Is memory shared with the middleware? | **no**: Scaleform has its own dlmalloc-style allocator over `VirtualAlloc`; FMOD is hooked into **named audio heaps**; Havok and Quazal routing is not traced | [obs] Scaleform and FMOD, [?] the others |
| How many thread-creation sites exist? | **15** through one generic wrapper, plus **2** other creators (`0x662420`, CRT `_beginthreadex`) | [obs] |
| How many job systems? | **two**: `JobStream` (particles, frustum culling; 2 streamers, 4 worker threads) and `BackgroundLoader` (one worker; sector streaming and audio loading) | [obs] |
| Does the game size its threads from the machine? | **no**: cores are hard-coded (1 to 5), and the game never queries the CPU count or the amount of memory | [obs] |
| What is the "memory pool" of the streaming? | a **bookkeeping model** (57 MiB for levels, 14 MiB for the front-end): the call that would register its address range is a 3-byte `ret 0xc` | [obs] stub, [inf] reading |
| How is a file read? | **overlapped** `ReadFile` on a handle opened with `FILE_FLAG_OVERLAPPED`, completed by `GetOverlappedResult(wait = TRUE)` | [obs] |
| Is the streamed content larger than the pool? | yes: **2.26 GB** of stream archives in 11 levels; the largest is 10 times the pool; every single entry (at most 3.5 MB) fits the 9 MiB stage buffer | [obs] |

---

## 1. The allocators

### 1.1 `operator new` is a four-step protocol
**[obs]** `0x530290` is the global allocation function (2,718 call or tail-jump sites in the executable); `0x5302d0` is its twin for release
(4,363 sites). Their bodies are identical in shape:

```text
0x530290 (new)                                 0x5302d0 (delete, after the null test)
call 0x54a240      ; make sure the heaps exist  call 0x52f130      ; current heap
call 0x52f130      ; current heap -> esi        heap->vslot_0x58(tag)   ; tag = global 0xd18130
heap->vslot_0x58(tag)      ; tag = [0xd18130]   heap->vslot_0x5c(-1)
heap->vslot_0x5c(-1)                            heap->vslot_0x44(ptr)   ; free
heap->vslot_0x3c(size)     ; allocate
```

The two small slots only store a value (`0x548f80`: `[this+0x110] = tag`; `0x548f90`: `[this+0x21c] = -1`), so the "tag" is **a global that
callers set around allocations** and the heap records on the next block **[inf]** (the tag's meaning and the code that writes `0xd18130` are
not traced, §9).

### 1.2 The heap: `Slag`
```mermaid
flowchart TB
    NEW["operator new 0x530290<br/>2,718 sites"] --> CUR["0x52f130 current heap<br/>TLS array fs:0x2c, index 0xd7cca8<br/>slot+0xc, else global 0xd728ec"]
    CUR --> HI["Slag::cDerivedHeapInterface<br/>29 virtual slots, vtable 0xbcbd34"]
    INIT["0x54a240 first call<br/>guard byte 0xd746d8"] -->|"size = 0x54a910 = 64 MiB"| MAL["CRT malloc 0x75875b<br/>kernel32 HeapAlloc"]
    MAL -->|"0x549890(block, size)"| HI
    HI -->|"out of room, autogrow"| GROW["0x54a950<br/>(2n + 0x3ffff) and not 0x3ffff<br/>= multiple of 256 KiB, CRT malloc"]
    HI -->|"no autogrow"| OOM["Out of memory! message<br/>heap dump 0x549c70, fatal 0x531060"]
    GROW --> MAL
```

**[obs]** At the first call `0x54a240` asks `0x54a910` for the size (`mov eax, 0x4000000`: **64 MiB**), allocates that block with the **CRT
`malloc`** (`0x75875b`, which ends in `HeapAlloc`; the process heap comes from the single `HeapCreate` site `0x75e1a1`) and builds the heap on
it (`0x549890`, which also builds two **named critical sections**, `HeapInterface` and `HeapInterfacePool`: their constructor `0x4063e0` holds
`InitializeCriticalSection`). The current heap is
found through a **per-thread array**: `fs:[0x2c]` is the TLS array, `[0xd7cca8]` the slot index, `[slot+0xc]` the thread's current heap, and
`[0xd728ec]` a global fallback when the thread has none.

**[obs]** The base interface `cHeapInterface` (vtable `0xbc50a4`) has 29 slots, 28 of them pure (the shared stub `0x75660c`);
`cDerivedHeapInterface@Slag` implements all 29. When the heap runs out and growth is enabled (`[this+0x10] != 0`), `0x54a950` requests
`(2n + 0x3ffff) & ~0x3ffff` bytes from the CRT, so the growth step is a multiple of **256 KiB** and at least twice the failing request;
otherwise it formats `Out of memory!  Trying to allocate %d bytes, but only have %d left (%d largest).`, dumps every heap (`0x549c70`) and calls
the fatal handler `0x531060`.

**[inf]** The dump strings (`Autogrow is enabled`, `There are other heaps below me on the stack`, `This heap will be automatically freed when it
is popped`, `from parent heap (%d)`) show that heaps can be **pushed and popped as a stack, with parent heaps**: a loading phase can use a
temporary heap and free it in one operation. No push or pop site was traced (§9).

### 1.3 The other allocators

| Allocator | Evidence | Mark |
|---|---|---|
| `Core::cAlloc` family: `cAllocFixed`, `cAllocStack`, `cAllocGlobalHeap<0/1>`, `Slag::cInitialAllocatorProxy`, `SysUtils::cGlobalStack` | RTTI; hierarchy; `cAlloc` vtable has 3 slots, 2 pure | [obs] |
| **Scaleform**: `AppGfx::cDLAllocatorMapped` derives `GAllocator` (7 slots), singleton | RTTI; its destructor prints `%d bytes leaked from AppGfx heap!`; commits pages through `0xa17030` (`VirtualAlloc`, 4 KiB or large pages) from `0x532a20`, which three of its slots embed as a pointer | [obs] class and path, [inf] "dlmalloc-style" (the `DL` prefix) |
| **FMOD**: `FMOD_Memory_Initialize(no pool, alloc 0x86df90, realloc 0x86dfe0, free 0x86dfc0)` | one caller `0x86e095`; the callbacks fetch the audio heap named `FMOD` and never call `operator new` | [obs] |
| **Audio heaps**: `AudioAllocator::cAudioHeap`, `cAudioHeapAllocator`; registry getter `0xaf4ac0` (163 call sites) | heaps are selected **by name**: `SplitSecond APU`, `LLAudio2`, `SoundBank`, `FMOD`, `FileSystem`; `TonicHeap` in the Tonic code | [obs] |
| **Quazal**: `Quazal::MemoryManager` (3 slots, `MemoryManager.cpp`, `Default memory manager`) | RTTI and strings only | [obs] existence, [?] routing |
| **Havok**: `hkThreadMemory` (RTTI), tweak `Physics/HavokVDB/WorldMemory` | RTTI and string only | [?] routing |
| **CRT**: `HeapAlloc` 6 sites, `VirtualAlloc` 7 sites (4 inside the CRT's address range, 2 in Scaleform's block allocator, 1 in the page-commit class) | import scans | [obs] |

```mermaid
flowchart LR
    G["Game code<br/>new / delete"] --> S["Slag heap<br/>64 MiB + growth"]
    S --> CRT["CRT malloc<br/>HeapAlloc"]
    SF["Scaleform<br/>AppGfx::cDLAllocatorMapped"] --> VA["VirtualAlloc<br/>own region"]
    FM["FMOD"] -->|"FMOD_Memory_Initialize<br/>3 callbacks"| AH["AudioAllocator<br/>named heaps"]
    SND["LLAudio2, Tonic,<br/>SoundBank, APU"] --> AH
    QZ["Quazal MemoryManager"] -.-> S
    HK["Havok hkThreadMemory"] -.-> S
```

The dotted edges are **[?]**: the executable shows the classes, not the wiring.

The executable never queries the machine: no `GlobalMemoryStatus(Ex)`, no `GetLogicalProcessorInformation`; `GetSystemInfo` appears only at
`0x753cb6` (CRT) and `0x8e8af7`, `0x8fdda2` (Scaleform's address range) **[obs]**. All sizes in this chapter are therefore **constants**.

> **Dig: a PlayStation 3 string in the PC build.** The vehicle loader keeps `Vehicle '%s' loaded.  SPU heap using %dK out of total of %dK`
> (`0xc60c00`, referenced by `0x00ac61a0`) **[obs]**, and the physics settings are named `HavokThreads/ppuNumber` and `spuNumber`
> (see §6). **[ctx]** The PlayStation 3 pairs one general-purpose core (PPU) with satellite processors (SPUs). Proof: `check_memory.py`,
> its last section.

---

## 2. Threads: a census by creation site

### 2.1 One wrapper, one 16-byte record
Almost every thread of the game goes through `0x405f80` → `0x405eb0`. **[obs]** The record handed to it is four words:

```text
thread config record (0x405c20 writes the defaults)
+0x00  name           (char*, 0 = anonymous)
+0x04  priority       default 0   -> SetThreadPriority
+0x08  core           default -1  -> SetThreadAffinityMask(1 << core), skipped when negative
+0x0c  stack size     default 0x8000 -> CreateThread dwStackSize
```

`0x405eb0` calls `CreateThread` with `CREATE_SUSPENDED` (4), then `SetThreadPriority`, then `SetThreadAffinityMask(thread, 1 << core)` when
`core >= 0`, then `ResumeThread`. **The core number is never clamped** and nothing in the executable counts CPUs (§1.3).

### 2.2 The census
`0x405f80` has exactly **15** call sites in 15 different functions (raw `rel32` scan). The table gives the values read from the instructions
around each site; "-" means "left at the default". **[obs]** for every row marked with a function address; the *role* column is **[inf]**
unless the name says it.

| Creator | Name in the record | Core | Priority | Stack | Role |
|---|---|---|---|---|---|
| `0xa18020` | `Init::Main` | - | - | 0x4000 | the game thread of chapter 3 (the OS thread waits for it) |
| `0x7ecac0` (config by `0x410f60`) | `Audio::APU` | **4** | **1** | 0x10000 | the audio thread of chapter 9 (priority forced to 1 by the constructor) |
| `0xa14ec0` (via `0xa14f80`) | `cJobManager::cWorkerThread` | **3** | - | 0x8000 | the `BackgroundLoader` worker (§4) |
| `0xa18910` x 4 | `JobStream::cJobThread%d` | 1, 2, 3 and 3 | 1 | 0x8000 | `JobStream` workers: 3 for `ParticleStreamer`, 1 for `WorkerStreamer` (§3) |
| `0xa18c50` x 2 | `JobStream::cJobScheduler` | 4 | 2 | 0x8000 | one scheduler per streamer |
| `0x412190`, `0x414e10`, `0x4153e0` | `Loading Thread` | 2 | -1 | 0x10000 | threads of the loading screens |
| `0x414680` | `Loading Thread` | 2 | - | 0x20000 | same name, other state |
| `0x420630` | `Compositor Compressor Thread` | 2 | - | 0x8000 | vehicle livery compositing |
| `0x57b720` | `BinkLoad` | 1 | - | 0x8000 | Bink movie loading (`cDynamicMovie`) |
| `0x57c8d0` | (anonymous) | - | 1 | 0x20000 | a second thread of the movie code |
| `0x829410` | `Tracktivity Replay Loader` | 1 | -1 | 0x8000 | replay loading for the Tracktivity feature |
| `0x89f620` | `Audio::Tonic` | - | 1 | 0x8000 | the engine-sound synthesis thread (chapter 9) |
| `0x883050` | (anonymous; body prints `cKeepNetZAlive: worker quitting`) | - | - | 0x8000 | network keep-alive worker |

The `JobStream` rows combine the 15-site census with §3: two streamers create `3 + 1` workers and `2` schedulers at run time, from only two code
sites (`0xa18910` and `0xa18c50` are the constructors of the thread objects, called once per thread).

Two more creators exist outside that wrapper **[obs]**: `CreateThread` is also called at `0x662437`, inside a 44-byte wrapper `0x662420` with
**four callers**, two of which (`0x53f15a`, `0x53f1fc`) belong to the physics job pool `0x53ec60` (§6) and two (`0x67461a`, `0x6746b0`) to the
Havok address range; and the CRT `_beginthreadex` (`0x75a940`, `CreateThread` at `0x75a9bf`) has two callers: `0x8e97c0`, a virtual slot of
**Scaleform's `GThread`**, and `0x5ceae0`, which sits among Quazal's `ObjectThreadRoot` and `ThreadVariable` slots (ownership by Quazal is a
proximity **[inf]**).

```mermaid
flowchart LR
    subgraph C0["no core"]
        T0["Init::Main<br/>game thread"]
        TN["Audio::Tonic prio 1"]
        TK["cKeepNetZAlive"]
    end
    subgraph C1["core 1"]
        P1["Particle worker"]
        B1["BinkLoad"]
        R1["Tracktivity Replay Loader"]
    end
    subgraph C2["core 2"]
        P2["Particle worker"]
        L2["Loading Thread x4"]
        K2["Compositor Compressor"]
    end
    subgraph C3["core 3"]
        P3["Particle worker"]
        W3["Worker streamer"]
        BL["BackgroundLoader worker"]
    end
    subgraph C4["core 4"]
        AP["Audio::APU prio 1"]
        S4["2 JobStream schedulers prio 2"]
    end
```

**[inf]** The numbering is a **console layout**, not a PC one: workers on cores 1 to 3, the "service" threads (audio, schedulers) on core 4,
physics threads numbered up to 5 (§6), the game thread free. **[ctx]** Windows reads `SetThreadAffinityMask` literally: a mask naming a CPU the
machine does not have makes the call fail, and the thread then simply runs wherever the scheduler puts it. What the shipped game does on a
two-core machine was not observed (the analysis is static): **[?]**.

> **Dig: priorities.** The records hold priorities -1, 0, 1 and 2 **[obs]**, i.e. the Win32 constants
> `BELOW_NORMAL`, `NORMAL`, `ABOVE_NORMAL`, `HIGHEST` **[ctx]**: the scheduler threads of `JobStream` are the only ones above
> `ABOVE_NORMAL`. Proof: `check_memory.py` §B.

---

## 3. `JobStream`: an interface made for other hardware

### 3.1 The classes
**[obs]** RTTI holds **17** classes in the `JobStream` namespace: 10 base classes (`cJobCallback`, `cJobChain`, `cJobContainer`, `cJobDataRead`,
`cJobDataWrite`, `cJobEvent`, `cJobGuard`, `cJobMemoryContext`, `cJobStreamer`, `cJobWaitEvent`) and 7 in `JobStream::GenericImpl` (`cJobChain`,
`cJobDataRead`, `cJobDataWrite`, `cJobGuard`, `cJobMemoryContext`, `cJobStreamer`, `cCompleteEventGeneric`).

| Interface | Slots | Pure (stub `0x75660c`) | Implemented by |
|---|---|---|---|
| `cJobStreamer` | 4 | 3 | `GenericImpl::cJobStreamer` (constructor `0xa19100`) |
| `cJobChain` | 20 | 19 | `GenericImpl::cJobChain` (`0xa19790`) |
| `cJobDataRead` | 10 | 9 | `GenericImpl::cJobDataRead` (`0xa19b30`) |
| `cJobDataWrite` | 15 | 0 (12 are the shared empty stub `0x56a680`, one is the no-op `0x4f1ef0`) | `GenericImpl::cJobDataWrite` (`0xa19d00`) |
| `cJobMemoryContext` | 5 | 4 | `GenericImpl::cJobMemoryContext` (`0xa19ae0`) |
| `cJobGuard` | 2 | 1 | `GenericImpl::cJobGuard` (`0xa19f70`) |

**[obs]** There is **one** implementation of each interface, and all six are constructed (each vtable is stored by a constructor that has a
caller). An abstract interface with a single "generic" back-end is the shape of a **portable job layer** whose other back-ends (for a console
accelerator, **[ctx]**) were compiled out of the PC build **[inf]**; the generic one runs plain threads.

### 3.2 Streamers: two, named and registered
```mermaid
flowchart TB
    CORE["engine core init 0x4122b0"] --> INIT["0x78f2f0<br/>after shader combos load"]
    INIT -->|"cfg: ParticleStreamer, cores 1..3"| S1["cJobStreamer ctor 0xa17780"]
    INIT -->|"cfg: WorkerStreamer, core 3"| S2["cJobStreamer ctor 0xa17780"]
    S1 --> REG["global list 0xd57440<br/>lookup by name 0xa17740"]
    S2 --> REG
    S1 --> SCH1["scheduler thread, core 4, prio 2"]
    S1 --> WK1["3 workers, cores 1,2,3, prio 1"]
    S2 --> SCH2["scheduler thread, core 4, prio 2"]
    S2 --> WK2["1 worker, core 3, prio 1"]
    CTX["0x79f1a0 job context<br/>(particle systems)"] -->|"0xa17990 by name"| REG
    FE["Frontend::cController slot 1"] --> CTX
    IG["in-game 0x4b1130"] --> CTX
```

**[obs]** `0x78f2f0` builds two configuration records and calls the streamer constructor `0xa17780` twice (call sites `0x78f5f3` and
`0x78f640`; the function is called only from `0x4122b0`). The record is eight words:

```text
streamer config (0xa176c0 writes the defaults)
+0x00 name        0   -> "ParticleStreamer" / "WorkerStreamer"
+0x04 sched core  1   -> 4 in both
+0x08 first core  2   -> 1 / 3
+0x0c last core   2   -> 3 / 3        worker count = last - first + 1, worker i on core first + (i mod count)
+0x10 sched prio  1   -> 2 in both
+0x14 worker prio 1   -> unchanged
+0x18 queue size  0x200 (passed to the container, role [inf])
+0x1c job buffer  0x8000 bytes per worker, allocated by operator new in the thread constructor
```

The constructor registers each streamer in a **global intrusive list** (`0xd57440`, sentinel `0xd57444`); `0xa17740` finds one **by name**
(`strcmp` through `0xa176f0`), and the only users of the names are `0x78f2f0` (creation) and `0x79f1a0` (lookup) **[obs]**. `0x79f1a0` builds
the job context of the particle systems, through the factory `0xa17990` (two call sites), and has two callers: `0x4543b1` (slot 1 of
`Frontend::cController`, vtable `0xbaafc0`) and `0x4b1441` (in-game) **[obs]**. Both places therefore use the **same** pair of streamers.

### 3.3 Who submits jobs
**[obs]** The hierarchy table shows seven job-container classes and seven callbacks derived from the interface: three `InGame` particle jobs
(`cInGameParticlesUpdateJob`, `cInGameParticlesPrepDrawDataJob`, `cInGameGeometryParticlesPrepDrawDataJob`), `FrustumCullingJob`,
`GeometryParticleJobUpdate`, `JobStandardParticleUpdate`, `JobTimelineParticleUpdate`. **`JobStream` therefore serves the particle systems and
the frustum culling, and nothing else** (rendering chapter, §4 of chapter 4, for the particles themselves). Tweaks named
`FloatingPointExceptions/Enabled For Particle Thread` and `Particles/Vehicles/SelfStream` exist **[obs]** (strings from the tweak scan).

### 3.4 The two loops
**[obs]** The worker (`0xa18810`, entry thunk `0xa18900`) repeats: `0xa18e00` takes the next item from the scheduler's queue; type 0 runs a job
(a `cJobMemoryContext` and a `cJobDataRead` are built on the worker's stack around the call), type 1 signals an event through virtual slot 1;
`0xa19770` then reports the completion; the loop ends when the queue returns null. The scheduler (`0xa18af0`) sleeps on a flag with **5**-unit
timeouts (`0x409a40`, unit not confirmed) and, once woken, visits every registered chain with `0xa19030`; it exits when `[this+0x44]` is set.

> **Dig: a job layer that outlived its hardware.** The generic back-end of `JobStream` allocates a **32 KiB private buffer per worker**
> (`0x8000`, configuration word 7) **[obs]**. **[ctx]** A fixed-size private buffer per worker is the usual shape of jobs written for a
> processor with a small local store; here it is plain heap memory. Proof: `check_memory.py` §C.

---

## 4. `BackgroundLoader` and the file layer

### 4.1 A second job system, for I/O
**[obs]** `GameUtils::cBackgroundLoader` derives `BackgroundLoader::cJobManager` and is a `Core::cSingleton`. The boot code `0x410ec0` allocates it
(0xb8 bytes) and calls its constructor `0xa14f80` with **queue 0x100** and **core 3**; the worker thread is the `cJobManager::cWorkerThread`
of the census. Jobs derive from `BackgroundLoader::cJob`, and exactly three classes do: **`DataStream::cLoaderJob`**,
`DataStream::cLoaderJobPooled` and **`LLAudio2::FMOD::cLoaderJob`**. The loader is therefore the shared worker of **sector streaming and audio
loading**.

`0xa14300` wakes the loader. It is called twice by boot, once by `0x4178e0` and **five times from the in-game `Update` `0x417940`** **[obs]**.
Six tuning names expose the loop: `BackgroundLoader/Disable During Update()`, `Enable Update Sleep`, `Update Sleep Time (ms)`,
`Enable Dynamic Thread Priority`, `Dynamic Thread Priority`, and the profile zone `Background Loader Update` **[obs]**. Their meaning (the
loader can be paused during the update, sleep between passes, and change its priority at run time) is **[inf]**.

### 4.2 Reads are overlapped
```text
WinFileLoader::open  0x573490   CreateFile(GENERIC_READ, share 1, OPEN_EXISTING, FILE_FLAG_OVERLAPPED | SEQUENTIAL_SCAN = 0x48000000)
WinFileSaver::open   0x573500   CreateFile(GENERIC_WRITE, 0, CREATE_ALWAYS, SEQUENTIAL_SCAN)            -- not overlapped
read   0x5730f0   ReadFile(h, buf, n, &got, OVERLAPPED*)        ; ERROR_IO_PENDING (0x3e5) -> pending = 1, remember buf and n
wait   0x573180   GetOverlappedResult(h, OVERLAPPED*, bWait = TRUE)   ; through `call ebp`, so an IAT-site scan does not see it
```

**[obs]** The retry limit is `0x20` (32) for the read, the wait and the open. `WinFileLoader` (21 slots) completes `DoubleBufferedLoader`:
slot 18 is the seek (`0x5730b0`, the base default is `0x7ed780`), slots 19 and 20 are `read` and `wait`, **pure** in the base. No
`ReadFileEx`, no I/O completion port and no file mapping is imported **[obs]**: the asynchrony is "issue the read, do other work, block in
`GetOverlappedResult` when the data is needed", with the blocking done on the **loader thread** **[inf]**. The archive classes sit on top of
these loaders (docs/09): `ArkLoader`, `CachedLoader`, `EndianLoader`, `MemoryLoader`, `ProxyLoader` and their factories.

---

## 5. The data stream manager and the streaming of sectors

### 5.1 The manager
**[obs]** `DataStream` is the streaming core. Its manager is built by `0x7a5550` from a **configuration record**, logs
`Creating data stream manager: %dk stage buffer, %dk mem pool`, and has exactly two creators:

| Creator | Stage buffer | Pool | Copy budget | Note |
|---|---|---|---|---|
| `0x463f80` (front-end) | **6 MiB** (`0x600000`) | **14 MiB** (`0xe00000`) | 0.5 ms | `0x463ffd` |
| `0x7c6140` (level loader) | tweak `Stage Buffer MB` = **9** MiB | tweak `Memory Pool MB` = **57** MiB, **+4 MiB** when a parameter flag is set | 0.5 ms | `0x7c65fb` |

Two overrides sit in `0x7c6140` **[obs]**: `game_setup/disable_sector_streaming` (`0xd82800`) makes both sizes `0x400` bytes, and
`game_setup/low_res_sector_textures` (`0xd82808`) makes the pool **16 MiB**. Both flags are zero at load (they live in the zero-initialised
tail of `.data`).

What the manager does with those numbers **[obs]**: it allocates the **stage buffer** through `0x512af0` (size = word 0, alignment `0x1000`),
creates a 0x44-byte object (`0xabe940`) and a copy engine (`0xabf4c0`, whose vtable is `DataStream::cGPUMemoryCopy`), a 0x254-byte queue
(`0xabf2a0`) and a **block allocator over the pool size with 0x200-byte granularity** (`0xaf5a80`). The call that would register the pool's
address range, `0x4f1ef0(base, stage + pool, 0)`, lands on **`ret 0xc`** (3 bytes, also a slot of `cJobDataWrite`). So **no memory backs the 57 MiB**:
the pool is an **allocation model** (offsets, defragmentation, eviction) that drives the *decisions*, while the actual resources are created
by the renderer **[inf]**. The three switches `Streaming/MemoryPool/DefragEnabled`, `EvictEnabled`, `AddEnabled` are 1 in `.data`, and the
manager forces `DefragEnabled` to 1 at its end **[obs]**; the string `Memory Pool Add` names the profile zone of the add path (`0xabf0d0`).

### 5.2 The tuning variables that shape residency
Registered by static initialisers with `0x487a20(name, &var, min, max)` (integers) or `0x487ae0` (floats); the values below are the ones the
data section holds at load. **[obs]** for every row.

| Variable (tweak path) | Default | Range | Used by |
|---|---|---|---|
| `Sectors/Streaming/c; Stage Buffer MB` | 9 | 0 to 10 | `0x7c6140` |
| `Sectors/Streaming/d; Memory Pool MB` | 57 | 0 to 100 | `0x7c6140` |
| `Sectors/Streaming/e; Minimum Memory Free In Memory Pool MB` | 4 | 0 to 16 | `0x7c3180`: subtracts `MinFree x 1 MiB` from the free-space expression |
| `Sectors/Streaming/e; Max Sector Stream Dist` (float) | 400 | - | `0x7c2750`: a sector farther than this is not requested |
| `Sectors/Streaming/g; Max queue size KB` | 1536 | 0 to 10240 | `0x7c3180`: tested for non-zero |
| `Streaming/Budgets/Copy Memory Budget (KB)` | 1536 | 0 to 30720 | manager reader `0x7a54f0` |
| `Streaming/Budgets/Copy Time Budget (ms)` (float) | 0.5 | - | rewritten by the constructor from the configuration |
| `Streaming/Budgets/Defrag Memory Budget (KB)` | 2560 | 0 to 30720 | `0x7a54f0` |
| `Streaming/Budgets/Defrag Time Budget (ms)` (float) | 0.8 | - | rewritten by the constructor from the configuration |
| `Sectors/Race Streaming/b; Geom Priority Offset` | 100 | - | `0x4b2120` |
| `Sectors/Race Streaming/c; Geom Priority Offset Per View` | 50 | - | `0x4b2120` |
| `Sectors/Intro Cam Streaming/c..f` (current/next, geometry/texture offsets) | 150, 50, 150, 50 | - | the step runner `0x4b2670` (chapter 3) |
| `Sectors/Entities/b; Max Entity Stream Dist`, `c; Entity Priority Offset` | 400, 50 | - | `0xae6b80` |

The group `Sectors/Streaming` has **two entries labelled `e;`** (`Minimum Memory Free` and `Max Sector Stream Dist`) and **no `f;`**: the
developers added a variable and renumbered nothing **[obs]** (a small clue that the group grew by hand).

**Priority.** For a race, `0x4b2120` computes `priority = GeomPriorityOffset (100) + viewCount x PerView (50)` from the number of active views
(`0x794200`) and stores it with a frustum-test flag (`Race Streaming/a; Frustum Test`) **[obs]**. The per-sector function `0x7c2750` takes the
sector's distance (`0x82d4e0`), **drops the sector when it exceeds the maximum stream distance**, and otherwise starts from the constant
`100000.0` (`0xba7c80`) minus the distance; `Disable geometry streaming`, `Disable texture streaming` and `low_res_sector_textures` change the
number of levels (steps) considered **[obs]**. Reading these as "priorities rise as sectors get closer, geometry before textures, more views
raise the bar" is **[inf]**; the combination and the order of the queue are **[?]**.

### 5.3 The loader creates the names
`0x7c6140` (the 7 KB level loader) builds, for a level name, `%s.Static.ark` and `%s.Stream.ark` (the archives of docs/15), `%s|%s.streamtex`,
`%sMD.model.stream`, and builds a `.sectorInfo` path (reading it was **[inf]**; it is `sectors/<level>.sectorinfo` inside the level archive and [docs/34](../34-level-crate.md) section 3 decodes it **[obs]**); it prints `Sector size: %.0f`, `Sector count: %d` and `Stream memory pool is %.3fmb`, and
names four resource groups: **`CityStatic`, `CityStream`, `CityStaticOverlay`, `CityStreamOverlay`** **[obs]**. The resources are
`EnvironmentSS::cStreamModelResource` and `cStreamTextureResource`, both deriving `DataStream::cResourceObject` **[obs]**; two error strings say
`Stream texture resource too big to stream: %s` and `Stream model resource too big to stream: %s` **[obs]**, so a single resource larger than the stage
buffer is probably rejected **[inf]**.

```mermaid
flowchart LR
    LV["Level loader 0x7c6140<br/>names, .sectorInfo"] --> MG["DataStream manager 0x7a5550<br/>stage 9 MiB, pool model 57 MiB"]
    PR["Priorities<br/>0x4b2120 and 0x7c2750<br/>400 m limit"] --> MG
    MG -->|"DataStream::cLoaderJob"| BL["BackgroundLoader worker<br/>core 3"]
    BL --> FL["WinFileLoader<br/>overlapped ReadFile"]
    FL --> ST["stage buffer"]
    ST --> CP["cGPUMemoryCopy<br/>0.5 ms / 1536 KB per frame"]
    CP --> RS["cStreamModelResource<br/>cStreamTextureResource"]
    MG --> DF["defrag 0.8 ms / 2560 KB<br/>evict, add switches"]
```

The edges "manager to loader job" and "job to file layer" are **[inf]**: the class relations are measured (§4.1) and the submission call was not
traced (§9).

### 5.4 The data side
Every level has **two** sector archives under `Environments/Levels/<level>/sectors/`: one `.static.ark` and one `.stream.ark` **[obs]**.

| Level | Static: entries, MB | Stream: entries, MB |
|---|---|---|
| `airport_test_03` | 1,160, 29.6 | 1,143, 179.4 |
| `docks` | 1,780, 131.0 | 1,804, 420.2 |
| `downtown` | 1,348, 169.7 | **1,523, 574.2** |
| `end_sequence` | 46, 1.8 | 345, 32.9 |
| `graveyard` | 1,136, 93.1 | 1,307, 347.2 |
| `nem_downtown` | 76, 2.9 | 374, 53.4 |
| `nem_graveyard` | 78, 7.8 | 306, 64.5 |
| `nem_storm` | 90, 5.3 | 213, 37.9 |
| `nem_training` | 86, 6.5 | 376, 70.7 |
| `nem_warehouse` | 112, 4.4 | 331, 53.9 |
| `powerplant` | 2,512, 80.3 | 1,891, 321.1 |

The 11 stream archives total about **2.26 GB** and the static ones about **0.56 GB** (a ratio near 4). The largest, `downtown.stream.ark`, is
more than **10 times** the 57 MiB pool; the largest single entry of any stream archive (stored size) is **3.5 MB**, well under the 9 MiB stage
buffer **[obs]**. The five arenas `nem_*` and `end_sequence` have static parts under 8 MB and stream parts of 33 to 71 MB, which is **about the
size of the pool**; the five tracks have static parts of 30 to 170 MB. The static archive is what the level needs at all times; the stream archive
is the part cycled through the pool **[inf]**.

---

## 6. Registered, but never read

The tweak scan finds **4,918** registration sites, 3,017 with a readable name; the groups relevant here hold 62 names under `Sectors/`, 10
under `Streaming/`, 8 `Budgets/`. Several are dead **[obs]** (no instruction other than the registration embeds their address; a read through
a computed base would not be seen, so this is "direct references only"):

- **`Budgets/Environment`, `Vehicle`, `Powerplay`, `UI`, `VFX Costs`, `Fixed Costs`, `Frontend Fixed`, `Frontend Variable`**: eight booleans
  that nothing reads. **[inf]** They were switches of a budget display (`Squeezer/Render Budget Bars` is registered next to them, as is
  `game_setup/show_sector_budget`).
- **`Physics/Havok Setup/HavokThreads/number` (3), `ppuNumber` (1), `spuNumber` (2)**: registered with these defaults and never read. The six
  per-thread entries `HavokThreads/zero..five` (defaults 0, 3, 1, 2, 4, 5) **are** read, by the physics job pool `0x53ec60` (built by `0x539e30`,
  its only caller), which starts two groups of threads through `0x662420` with entries `0x540ff0` and `0x540e60`. How those numbers become an
  affinity is **[?]**: that wrapper does not set one.

---

## 7. Linked, unused, or written over a middleware

The library-level shares (what part of Havok, Scaleform and Quazal is reached) are in [chapter 14](14-middleware.md); this section lists the items of memory and tasks only.

| Item | Status | Mark |
|---|---|---|
| `JobStream` interfaces | one implementation (`GenericImpl`) each; the interface was designed for several back-ends | [obs] one implementation, [inf] reason |
| `cJobDataWrite` | all slots are default stubs in the interface; the generic class overrides them | [obs] |
| `0x4f1ef0` | 3-byte `ret 0xc`, used as the pool range registration of the manager | [obs] |
| `HavokThreads/number`, `ppuNumber`, `spuNumber`; 8 `Budgets/*` | registered, never read directly | [obs] |
| `0xa17030` page-commit path with large pages | used only by Scaleform's allocator; whether the large-page branch is taken depends on a runtime page size | [obs] path, [?] branch |
| `SPU heap using %dK` message | a console-era string in the PC build | [obs] |
| **Home-made over middleware** | `Slag` heap and `Core::cAlloc*` (instead of the CRT heap), `AppGfx::cDLAllocatorMapped` (Scaleform's `GAllocator` interface implemented by the studio), `AudioAllocator` named heaps (FMOD's memory callbacks), `WinFileLoader` overlapped layer (FMOD is also given the game's file system, chapter 9), the physics thread pool `0x53ec60` in the game's own address range | [obs] classes, [inf] "instead of" |

---

## 8. What the port must reproduce, and what it may change

**Exactly (they decide what is on screen and when):**
- the **budgets as defaults**: stage buffer 9 MiB and pool 57 MiB for levels (+4 MiB flag, 16 MiB low-resolution override, 1 KiB when streaming is
  disabled), 6 MiB and 14 MiB for the front-end; minimum free 4 MiB; queue limit 1,536 KB; copy 1,536 KB / 0.5 ms and defragmentation
  2,560 KB / 0.8 ms per frame;
- the **distances**: 400 for sectors and for entities; the **priority offsets** 100 (+50 per view), intro 150 / 50, entities 50;
- the **file naming** (`.Static.ark`, `.Stream.ark`, `.streamtex`, `.model.stream`, `.sectorInfo`) and the two archive roles;
- **asynchrony**: requests are issued ahead and polled, never awaited in the render path (the decision C1 of docs/21 is consistent with the
  measured model: one loader worker, overlapped reads).

Any modern option (bigger pool, farther distance) is an **opt-in** setting, off by default (project rule).

**Free to change (implementation, not behaviour):** the heap (the port has no use for a 64 MiB Slag), allocation tags, the number of worker threads,
priorities and affinities (a console layout), the job layer's shape, overlapped I/O (a browser build uses its own fetch), `MEM_LARGE_PAGES`.

---

## 9. What is not known yet
- **[?]** What the **allocation tag** (`0xd18130`) holds, who writes it, and whether heaps are pushed and popped during a level load (the dump
  strings suggest a stack of heaps); the routing of **Quazal** and **Havok** allocations.
- **[?]** What the **stage buffer** contains (compressed or decompressed entries), how a 57 MiB model maps to Direct3D 9 resources on this port
  of a console engine, and what `+4 MiB` (the parameter flag of `0x7c6140`) stands for.
- **[?]** The **submission path** from the data stream manager to the `BackgroundLoader` (the class relation is measured, the enqueue call is
  not), the semantics of `Dynamic Thread Priority`, `Single Update` and `Eject Stream Resources`.
- **[?]** How the sector **priority** combines (the constant `100000.0`, the levels loop, the frustum test) into the order of requests; the
  meaning of `Race Streaming/a; Frustum Test` (zero at load) and of the camera-mode test next to it in `0x4b2120`.
- **[?]** The unit of the scheduler's **5** timeout, the meaning of configuration words `0x200` and `0x8000` (queue and buffer), and whether
  `JobStream` is also used for anything other than particles and culling on the code paths not reached by the RTTI.
- **[?]** Whether the **affinity masks** (cores 4 and 5, absent on common PCs of 2010) were harmless in practice; the number of physics threads
  actually started (the count comes from a caller argument) and what `HavokThreads/zero..five` do besides being stored.
- **[?]** The creators and counts of **Quazal**'s threads and of `0x57c8d0`'s role.

## 9b. What the port did with it (phase 2)

The first-lap slice is the first consumer of the streaming rules; two results bear on this chapter. Sources: [`docs/45`](../45-web-build.md), [`docs/37`](../37-scene-renderer.md) section 8, [`docs/39`](../39-first-lap.md).

- **Reading the archives lazily, in a browser [obs].** The port never reads an archive whole: `ssark` parses the 12-byte header and the table, then reads the stored range of each entry. In the browser a read costs about 2 ms whatever its size
  (4 KB 1.92 ms, 64 KB 2.21 ms, 1 MB 4.04 ms, 8 MB 15.96 ms, in a worker over `FileReaderSync`), so the first version, which issued each read as asked, loaded downtown in 68 to 70 s (25,559 reads, 996 MB). Two measures brought it to 28 to 36 s with
  5,660 reads and 2.6 GB moved: aligned 256 KB blocks (64 blocks per archive), and one sequential 8 MB-chunk pass over the 795 MB `resident.ark` that keeps the first 1 KB of every entry (the 17,189 heads that texture set-up takes at random offsets).
  This is the port's answer to "overlapped I/O is free to change" of §8.
- **What is drawn decides what is read [obs].** The sector visibility rule of the scene renderer (`0x78b0c0` -> `0x7c5570`; the camera sector is the first whose quad A contains the eye; LOD level 3 under 150 m, 2 under 300 m, 1 under the low distance, then clamped by the
  `SectorVisibility.xml` row) cut downtown's draw set from 71,210 entries (six stacked copies of every sector, one per light rig) to 12,221 (226 models), and the archive bytes read in the browser from 2,643 MB to 2,005 MB; the load went from 31.6 s to 23.6 s.
  The static models are the sector models `<sector>_rig<k>l.model` (low, resident) and `<sector>_rig<k>md.model` (mid and detail, external stream); all 1,348 downtown entries and the 8,424 static entries of the 11 levels resolve to one (sector, rig, kind) by the hash of the name (format string `CityStatic|%s_rig%d`, `0xc19134`),
  which ties the streaming files of this chapter to the light rig of the level (one rig per race). The streaming distances of §5 (`Sectors/Streaming/e; Max Sector Stream Dist` = 400) are separate from the draw distances and the sandbox does not implement them: it creates all the models of the chosen rig at load and draws by the visibility rule **[inf]**, so the priority and request order of §5 are not reproduced.
- **The pixels of a doubled texture bank are a separate stream [obs].** The 87 resident `.textures` containers whose entries come in stub/real pairs have their pixels in an entry `<bank>.streamtex` (`u32 size | DDS` repeated); the exe's bank constructor (`0xb1c4b0` -> `0xb1c190`) opens it next to the bank and a loader job
  (`DataStream::cLoaderJobPooled`, `0xabe570`, queue `0xa146a0`) reads it on first use. This is the front-end counterpart of `.Stream.ark` for levels ([`docs/47`](../47-frontend-settings.md) section 5.1).
- **Load time [obs].** Before the sector rule downtown loaded in 16 s natively on the discrete GPU (`docs/39`) and in 31.6 s in Chrome on an integrated GPU (23.6 s after it, above); the original's own load time was not measured **[?]**.

## 10. Checks that lock this chapter's numbers
[`specs/checks/check_memory.py`](../../specs/checks/check_memory.py) (102 checks): `new`/`delete`/current-heap/lazy-init listings, the 64 MiB constant,
growth and out-of-memory paths, the `cHeapInterface` and `Slag` vtables, raw call counts (2,718 / 4,363), Scaleform's allocator class and its
`VirtualAlloc` path, FMOD's three callbacks and the named audio heaps, the `ret 0xc` stub; the thread config record, the `CreateThread` sites, the
15 wrapper callers and the per-site values; `JobStream` RTTI, vtables, constructors, users, streamer configurations, worker and scheduler loops,
the registry and the factory; `BackgroundLoader` classes, creation and wake sites; the overlapped file layer and the absent imports; the data stream
manager (constructor, creators, overrides), the six pinned tweak registrations and the float defaults, the priority code of `0x4b2120` and
`0x7c2750`; the sector archives (counts, sizes, ratios); the physics job pool and the unread tweaks; the absence of any CPU or memory query. The
reading of the tag (§1.1), the stack of heaps (§1.2), the roles in the census, the model reading of the pool (§5.1) and everything marked **[inf]**
or **[?]** have no check.

## 11. Mistakes made on the way
See `docs/mistakes.md` (entries for the supervisor to log): initial values read past the raw end of `.data` (BSS) for tweak booleans; a tweak
min/max regex that dropped `push 0` (printed `0`, not `0x0`) and crossed into the previous initialiser; configuration-record offsets read without
accounting for an intervening `push` (a `+0x4` shift of the stack pointer); a thread-configuration emulator that gave wrong rows (replaced by pinned
immediates); `GetOverlappedResult` missed by an import-site scan because it is called through a register; callers of a virtual-slot function
(`0x5733a0`'s wrappers, `0xa17030`) missing from `calls.tsv`.
