# Chapter 6b — The per-vehicle update, instruction by instruction

**The question.** Chapter 6 settled that the cars are driven by the studio's own code and not by Havok's vehicle kit, and that 227 settings describe a car. It left the model itself open (§8 there:
"what the arcade model `0x7d4740` and the update `0x8c1450` compute"). This chapter opens that box: where the update sits in a substep, which object it works on, how the 71 configuration files reach it,
what it does in what order, and — for the pieces that could be read completely — the formulas, with the constants taken from the executable.

Tags: **[obs]** is measured by [`specs/checks/check_vehicle_update.py`](../../specs/checks/check_vehicle_update.py) (about 5 minutes, 120 assertions, including the byte-for-byte replay of the golden vectors) or by a unit test of the crate `ss/ss-vehicle` (the large transcriptions are also compared bit for bit with the original bytes run through an interpreter, section 13); **[inf]** is inferred from names, tweak
strings or data flow; **[?]** is not known. Code excerpts are disassembler output, not original source. Offsets are bytes; `veh+K` is a field of the vehicle object, `body+K` a field of the Havok rigid body, `cfg+K` a field
of the configuration object (the offsets of `analysis/vehicle-registry-all.tsv`).

## Summary: what this chapter settled

| Question | Answer | Mark |
|---|---|---|
| Is `0x7d4740` "the arcade model of the cars"? | **No.** It is the update of the **Nemesis keyframed truck** component (`SplitSecondNemesis::cNemesisKeyframedPhysicsComponent`, component name string `GcNemesisKeyframedPhysicsComponent`), driven by its own 0x260-byte settings object `NemesisTruckPhysics`; chapters 3, 5 and 6 named it the cars' arcade model by mistake | [obs] |
| Where does the car update sit in a substep? | `0x8c4340` (32 slots, one call to `0x8c1450` each) runs **after** the Havok step `0x53a390`, after the wheel rays (`0x8c3d60`, `0x8c3ce0`) and the truck pre-step `0x7be150`, and **before** the truck model `0x7be400` | [obs] |
| What is the unit of work? | one vehicle object of **0x19a0 bytes** (constructor `0x8bc810`), 19 constructed members and 4 wheel objects of 0x390 bytes; its 15 settings holders receive `cfg + base` pointers from the binder `0x8bd830` | [obs] |
| How do the 71 files reach it? | file `Vehicles/Handling/Configs/<car>.params` -> cache lookup `0x8c3590` -> 0x14e0-byte object filled by the 18 registrar calls of `0x8da2e0` -> binder `0x8bd830` -> holder pointers inside the vehicle | [obs] |
| How does it write to the physics body? | only through virtual slots of the body's `hkpBoxMotion` (the tyre model adds `+0x4c`, the engine `+0x50`): `+0x40` set linear velocity, `+0x44` set angular velocity, `+0x58` force over a step, `+0x54`/`+0x5c` force at a point / torque; slot bodies read and listed in §4.3 | [obs] |
| What precision does the arithmetic run in? | `CreateDevice` is called with behaviour flags `0x44` (no `D3DCREATE_FPU_PRESERVE`): Direct3D 9 puts the x87 unit in **24-bit precision** [ctx], so every x87 operation rounds like a `float` operation | [obs] flags, [inf] effect |
| How much is transcribed? | the 27 steps of `0x8c1450` in order with their conditions (§5) and **assembled** in `sim::VehicleSim` (§13.7); every function of the update up to and including the collision response, the four-wheel tyre model, the drive routine, the engine and the Nemesis truck is ported to formula level with Rust tests, and the large ones are replayed bit for bit against the original bytes (§13). Phase D (§13.8) adds the suspension unit `0x8bd9e0`, the kinematic snapshot `0x8be590` with the ground frame `0x8be1d0`, the clearance half of `0x8bfd60`, `0x8bf2f0`, `0x8d1380`, `0x8d1010`, `0x8d0290`, the handling modifiers `0x8d1ce0` (surface part), all replayed bit for bit. Phase E (§13.9) adds the crash-state object and its registry, the classifier, the dispatcher with five of the eight handlers, step 5 `0x8c0e30` and the contact-event wiring. Phase F (§13.10) adds the three remaining handlers `0x8cb190`, `0x8cbf60`, `0x8cca40`, the chassis collision callback `0x8c7570` with the response `0x8c6e10`, the filter `0x8c67f0` and the reaction `0x8c6760`, the draft feed `0x8d1510` and the box push `0x8d1700`. Phase G (§13.11, task R3) adds the proximity pass, the debris accumulator, the spark gate, the box callbacks and the inverse-mass scaling. Not ported: the effects manager that consumes the spark records, the ray part of the box re-sample `0x8d1b10`, the truck block helpers | [obs] |
| Is there a gearbox? | **No.** The engine is a set of speed-to-acceleration curves (§13.4); the transmission strings of the image are Havok vehicle-kit reflection data | [obs] curves, [inf] strings |
| What is `0x8cd730`, "the wheel state machine"? | **Not a wheel thing.** It is the mode state machine of the vehicle (`this = veh+0x670`, initial state `0x1d`), whose classifier picks the next state by a weighted random choice (§13.6) | [obs] |
| What does the wheel spin float `+0x48` do? | It is the wheel's spin rate, written by the tyre routine (drive and brake torques, slip impulses), `0x8bdef0`, the drift and the axle clamp; the dispatcher's overwrite hit the state object, not the wheel | [obs] |

---

## 1. Corrections to chapters 3, 5 and 6

1. **`0x7d4740` belongs to the trucks.** The chain is measured: `0x7d4740` has one caller, `0x7be400`; the 32 slot objects are built only by `0x7be1a0`, whose only caller is `0x4f1380`; `0x4f1380` is slot 3 of
   the vtable `0xbbd3a8`, whose RTTI name (vtable `[-1]` -> locator -> type descriptor) is `.?AVcNemesisKeyframedPhysicsComponent@SplitSecondNemesis@@`; the constructor `0x7d4020` stores its fourth argument at `model+0x120`, and that argument is `manager+0x84`, a 0x260-byte object built in
   `0x7be040` from the name `NemesisTruckPhysics`. Every settings read of `0x7d4740` goes through `+0x120`. The `9.81` literal and the velocity-setter calls that chapters 5 and 6 attributed to "the cars' arcade layer" are the
   truck's. The tweaks `MGF/NemesisTruckPhysics/{MaxOffCourse (25), minoffCourse (2), correctionAngVelScaler (0.5)}` belong to the same model **[obs]**.
2. **The "vehicle pre-step" of chapter 5 (row 10) is the truck pre-step.** `0x7be150` calls `0x7d4680` for each of the 32 truck slots. The cars have no pre-step between the Havok step and the update: their per-substep calls are
   `0x8c3b00` (before), `0x8c3de0` (before), `0x8c3d60` / `0x8c3ce0` (rays, after the step), `0x8c4030` (show/hide) and `0x8c4340` (the update) **[obs]**.
3. **Chapter 6 §1.3** called `0x8c1450` "the big per-vehicle update [inf]": it is, and its size is 5,496 bytes (the next function starts 5,504 bytes later because of 8 bytes of `int3`); it calls 35 distinct functions at
   41 call sites; following direct calls only, the closure inside the vehicle code (`0x8b0000..0x8e0000`) is 89 functions and 65,284 bytes, and the closure over the whole `.text` is 375 functions and 136,807 bytes
   (virtual calls not followed) **[obs]**.

## 2. Where the update sits

```mermaid
flowchart TB
    S1["0x8c3b00<br/>per vehicle 0x8bc690 (16-byte reset)"] --> S2["restore (rewind)"]
    S2 --> S3["0x8c3de0<br/>per vehicle 0x8bc6a0 (world operation)"]
    S3 --> H["0x53a390<br/>Havok step"]
    H --> R1["0x8c3d60<br/>per vehicle 0x8c0bf0: build 4 wheel rays"]
    R1 --> R2["0x8c3ce0<br/>per vehicle 0x8c0a20: cast or queue them"]
    R2 --> T1["0x7be150<br/>TRUCK pre-step 0x7d4680"]
    T1 --> Q["0x53a2e0 ... 0x53a2f0<br/>ray-job queue dispatch and wait"]
    Q --> U["0x8c4340<br/>32 x 0x8c1450: THE CAR UPDATE"]
    U --> T2["0x7be400<br/>TRUCK model 0x7d4740 x 32"]
    T2 --> REC["record (rewind)"]
```

The order is measured on the 38 direct calls of the substep body `0x4b2dd0..0x4b31be` **[obs]**. Consequences **[inf]**: the update reads the body state *after* Havok has integrated and collided it, and the wheel
ray results of this substep; whatever it writes (velocities, forces) is seen by the next Havok step.

### 2.1 The loop `0x8c4340(this = vehicle manager, dt, controllers, flag)`
- First `0x8c3b30` (car-to-car proximity: for each pair closer than a threshold, `0x8d1510` on the draft component of the first car) **[obs]** structure, [inf] role.
- For each of the 32 slots `i`, `veh = mgr[1 + i]` (loaded as `[mgr+4+4*i]`); empty slots are skipped **[obs]**.
- `veh+0x1758 = (i < controller count) ? controller.78f760() : 1`, `veh+0x1759 = !(i < count ? controller.78f780() : 1)` **[obs]**; the meaning of the two controller queries is **[?]**.
- `veh+0x1858 = mgr+0x88 != 0 ? mgr.float[0x8c + 4*i] : 0` — a per-slot value that is non-zero only while the byte `mgr+0x88` is set; the byte is also passed on as the second argument of `0x8c1450`. The weight
  transfer, the multiplayer catch-up and the drag all read it (§6.1) **[obs]**; "rubber banding" is the reading from the tweak names **[inf]**.
- Then `0x8c1450(veh, dt, mgr+0x88, flag)`. The rest of `0x8c4340` (from `0x8c443a`) is debug drawing behind the globals `0xd97af0` / `0xd97af8` **[obs]** guards.

## 3. The vehicle object and its configuration

### 3.1 Creation
`0x8c39a0` allocates **0x19a0 bytes**, runs the constructor `0x8bc810`, stores the pointer in the manager slot `[mgr + 4 + 4*count]`, binds the configuration (`0x8c30a0` -> `0x8bd830`), initialises (`0x8bd0a0`),
and increments `[mgr+0x84]`. `0x8bc810` zero-initialises the scalar fields and runs the constructors of 19 members and of the 4 wheels **[obs]**.

| Offset | Constructor | Holds | Mark |
|---:|---|---|---|
| `+0x000` | — | pointer to the configuration object (`cfg`) | [obs] |
| `+0x0a0` | `0x8cf030` | weight-transfer state; first dword = `cfg+0xac` | [obs] |
| `+0x100` | `0x8d04e0` | engine holder; first dword = `cfg+0x48c` | [obs] |
| `+0x130` | `0x8d4620` | drift holder (`cfg+0xcc`) | [obs] |
| `+0x15c` | `0x8d3130` | brake state; first dword = `cfg+0x7d8` | [obs] |
| `+0x170..+0x4ff` | `0x8c4d10` at `+0x170` | the suspension / ray block: suspension holder at `+0x330` (`cfg+0xcb0`, `+0x334` points back to the vehicle); per wheel k: ray origin `+0x340 + 16k`, ray direction `+0x420 + 16k`, current ray length `+0x400 + 4k`; the wheelbase (`+0x4f0`) and track (`+0x4f4`) floats read by the weight transfer | [obs] reads, [inf] block extent |
| `+0x500` | `0x8d41b0` | **input state**: floats `+0x00` (steering), `+0x18`, `+0x28`, `+0x38`, four hold timers (§6.1), `+0x48` float (reset to 1.0), `+0x4c` byte | [obs] |
| `+0x550` | `0x8d3140` | steering holder (`cfg+0xea0`) | [obs] |
| `+0x580` | `0x7aa8c0` | chassis holder (`cfg+0x1120`) | [obs] |
| `+0x584` | (field) | **pointer to the Havok rigid body** | [obs] |
| `+0x58c` | `0x8d3130` | velocity-assist holder (`cfg+0x1200`) | [obs] |
| `+0x598` | `0xa35180` | aerodynamics holder (`cfg+0x1210`) | [obs] |
| `+0x59c` | `0x8d26d0` | collision holder (`cfg+0x12a0`) | [obs] |
| `+0x5d8` | `0x8d14a0` | 4-state machine (§6.2) | [obs] |
| `+0x610`, `+0x620` | (field), `0x8d0ee0` | draft holder (`cfg+0x1378`), area-of-effect state (first dword `cfg+0x13c4`, timer at `+0x2c`) | [obs] |
| `+0x670` | `0x8cafb0` | state object whose word `+0x0c` (`veh+0x67c`) is compared with `0x1d` four times in the update | [obs] |
| `+0x7a0` | `0x8d1cb0` | handling-modifiers holder (`cfg+0x13d4`) | [obs] |
| `+0x830`, `+0x83c`, `+0x84c`, `+0x87c` | `0x8d3130`, `0x8d2190`, `0x8d1e70`, (field) | high-speed holder (`cfg+0x143c`), low-speed holder (`cfg+0x1448`), body-roll state, body-roll settings (`cfg+0x1490`) | [obs] |
| `+0x8c8` | `0x8d1da0` | catch-up state (§6.1) | [obs] |
| `+0x8e0`, `+0xc70`, `+0x1000`, `+0x1390` | `0x8cda00` x 4 | the 4 wheel objects, 0x390 bytes each; wheel index 0 and 1 use the front settings (`cfg+0xae0`), 2 and 3 the rear (`cfg+0x910`) | [obs] |
| `+0x1720..+0x1990` | — | kinematics and state written by `0x8be590` (`+0x175c` position, `+0x177c` rotation columns, `+0x17bc` linear and `+0x17cc` angular velocity, `+0x17fc` speed, `+0x1804` local velocity, `+0x1854` wheels on the ground, `+0x186c` ground state, `+0x1890..+0x1904` timers) | [obs] |
| `+0x1908`, `+0x190c`, `+0x1910` | (allocated in the constructor) | three ray-job objects | [obs] |

### 3.2 From the file to the vehicle
1. The car name selects the file `<prefix><name>.params` (format string `%s%s.params`, prefix `Resident(noassert)|Vehicles/Handling/Configs/` at `0xc35c80`, global `0xd48720`) in `0x8c3590`; that function caches one configuration
   object per name in a hash map at `[holder+0x100]` **[obs]**. In the archive the file is named by the hash of the **lowercased** path `vehicles/handling/configs/<name>.params` (the `Default` file included): 68 of the
   71 extracted files carry exactly that hash **[obs]**; the other 3 repeat the header name of another car (`Musclecar_09`, `Supercar_09`, `AISupercar_02b` occur twice) and their archive path is **[?]**.
2. A miss allocates **0x14e0 bytes**, runs its constructor `0x8d9e20(name)` and the loader `0x8da2e0`, which calls the 17 registrars 18 times (docs/19 section A.3) and parses the file through the `.params` parser; the groups
   inside the file are `Vehicles/Config/<name>/...` (string `0xc38c88`) **[obs]**.
3. `0x8c30a0` stores the vehicle in `[holder + 8*slot]`, takes the configuration from `[holder + 8*slot + 4]` and calls the binder `0x8bd830(vehicle, cfg, name-object)` (its two direct callers are `0x8c30a0` and `0x8c3ab0`).
4. The binder writes the **sub-block pointers** (check, section 3):

| Holder in the vehicle | `cfg +` | Block | | Holder | `cfg +` | Block |
|---:|---:|---|---|---:|---:|---|
| `+0x0a0` | `0x0ac` | WeightTransfer | | `+0x598` | `0x1210` | AeroDynamics |
| `+0x100` | `0x48c` | Engine (through `0x8d0490`) | | `+0x59c` | `0x12a0` | Collision |
| `+0x130` | `0x0cc` | Drift | | `+0x610` | `0x1378` | Draft |
| `+0x15c` | `0x7d8` | Brake | | `+0x620` | `0x13c4` | AreaOfEffect |
| `+0x330` | `0xcb0` | Suspension | | `+0x7a0` | `0x13d4` | HandlingModifiers |
| `+0x550` | `0xea0` | Steering + NudgeInBehaviour | | `+0x830` | `0x143c` | HighSpeedEffects |
| `+0x580` | `0x1120` | Chassis | | `+0x83c` | `0x1448` | LowSpeed |
| `+0x58c` | `0x1200` | VelocityAssist | | `+0x87c` | `0x1490` | BodyRoll |
| wheels 0, 1 (`0x8cdd40`, indices 0, 1) | `0xae0` | Front Wheels | | wheels 2, 3 (indices 2, 3) | `0x910` | Rear Wheels |

   The wheel initialiser stores the settings pointer at `wheel+0x40` and the index at `wheel+0xac` **[obs]**. The binder passes the same 18 bases as the registry (check: the two sets are equal).
5. **Missing settings.** The loader has no defaults; a setting absent from a file keeps its constructor value. Measured by the Rust test `all_71_car_configs_load`: **54 of the 71 files carry all 227 registered settings**; the
   other 17 lack between 6 and 137 (the thinnest: `Default` 128, `Truck_Demolition` and `Musclecar_Drone` 107, the two duplicate-header files 137; the remaining twelve lack 6 to 23). Whether the constructor value is zero is **[?]** (`0x8d9e20` was not read).

### 3.3 The Havok body (`body = [veh+0x584]`)
`hkpRigidBody` layout as the update uses it **[obs]** (offsets in the body): `+0xd0` the motion object (an `hkpBoxMotion`), `+0xe0 / +0xf0 / +0x100` the three rotation columns (column 0 lateral, 1 up, 2 forward in the
update's usage **[inf]**), `+0x110` position, `+0x150` rotation quaternion, `+0x1a0` linear and `+0x1b0` angular velocity (these two are motion `+0xd0` / `+0xe0` seen through the body). `0x6345f0(body)` wakes the body
(clears the deactivation counters and re-activates it) and precedes every write below.

## 4. Numerics and shared primitives

### 4.1 Single precision
`IDirect3D9::CreateDevice` is called at `0x50e295` with `BehaviorFlags = 0x44` = `D3DCREATE_HARDWARE_VERTEXPROCESSING | D3DCREATE_MULTITHREADED` and **without** `D3DCREATE_FPU_PRESERVE (0x2)` **[obs]**. Direct3D 9
documents that a device created without that flag sets the creating thread's x87 control word to single precision **[ctx]**. The update runs in the main loop thread, which is the thread that created the device **[inf]**. Caveat **[?]**: the image holds 630 `fldcw`; 596 are the round-toward-zero switch of float-to-int conversion
(316 with `or eax,0xc00`, 280 restores), 26 are not classified, and 8 sites in five CRT floating-point control functions (`0x763370`, `0x763b76`, `0x763d7c`, `0x763e2e`, `0x766bb4`: `or eax,0x300` / `0x33f`) can set the precision bits; whether any of
them runs after the device creation is not established statically.
Consequences adopted by the port: every x87 sequence is transcribed as `f32` arithmetic **in the operand order of the disassembly** (an `fmul`/`fadd` pair rounds twice, like two `f32` operations); `sqrt` is exact.

**Transcendentals (task R3, [obs] by measurement on the hardware).** The precision field does not touch `fsin`, `fcos`, `fptan`, `fpatan` and `f2xm1`: they leave a **64-bit mantissa** on the stack, and the next `fmul`, `fadd` or `fcompi` sees that value. Measured on an Intel i7-12700H with the control word `0x007f` (`tools/vehicle/x87_golden.c`, 24,155 vectors in `specs/data/x87-golden.tsv`):

| Case | libm binary64 rounded to `f32` vs the hardware | Why |
|---|---|---|
| `fsin`/`fcos`/`fpatan` stored at once (`fstp dword`) | **0 differences in 20,000,000** random arguments | one rounding either way; binary64 is enough |
| `sin(x) * k`, `atan2 * 57.29578`, `acos * 57.29578` (the value stays on the stack for the `fmul`) | **23 % of results differ by one ulp** (4.66 million of 20 million) | the port rounded to `f32` first, then multiplied: two roundings against one |
| `exp` of the nudge `0x8d3170` (`fldl2e fmul frndint fsub f2xm1 fld1 faddp fscale`) | **67 % differ, up to 6 ulp** (arguments down to -10) | the product by `log2 e` and the sum `f2xm1 + 1` round to 24 bits, then the exponent is shifted: a different function from the correctly rounded `exp` |
| `fcos` then `fcompi` against an `f32` | equal unless the `f32` is within half an ulp of the cosine | the exe compares the unrounded cosine |

The hardware is not correctly rounded: its 64-bit results differ from the exact ones by up to one unit of the last place away from multiples of pi, and **near multiples of pi/2 by up to 1e-13 relative, because `fsin`/`fcos` reduce the argument with a 66-bit approximation of pi** (`0xC90FDAA22168C234C / 2^66`; measured: using it in the range reduction removes every large difference). `ss-vehicle::x87` models a stack value (`X80`, a double-double holding a 64-bit mantissa): `sin`, `cos`, `tan` (`fptan`), `atan2` (`fpatan`, Newton step on the double-double sine and cosine), `f2xm1`, `fldl2e`, `frndint`, `fscale`, and the 24-bit `add`/`sub`/`mul`/`div`. It uses no libm below 2^20 radians (an argument above that is outside the game's reach and the hardware's own reduction is meaningless there), so the results are the same on `wasm32` and on the host. Against the hardware vectors: **every result agrees once rounded to `f32`** (sin 5,065, cos 4,565, tan 1,500, atan2 4,025, f2xm1 3,000 vectors), the 64-bit values agree to one unit of the last place (2 to 5 % of them differ by that unit, never by more), and the two chains `acos * 57.29578` (3,000) and the nudge exp (3,000) are **bit for bit**.

**The CRT `acos` (`0x757e40`) does not use `fpatan` on a normal machine.** `[0xd9b7ec]` is set at start-up from CPUID (`0x75f1d8`, `0x76b18c`); when it is non-zero and MXCSR is the default (`& 0x1f80 == 0x1f80`) and the x87 exception masks are set (`cw & 0x7f == 0x7f`, which `0x007f` satisfies), the function jumps to `0x765200`, the SSE2 table routine of the C library, which returns a **binary64** on the stack. The `fpatan(sqrt((1 + x)(1 - x)), x)` path at `0x757e98` is taken only without SSE2 or with other control words. The first version of the port (and of the draft-feed golden) used the x87 formula **[mistake]**; the port now returns the binary64 `acos` (`x87::acos`, correctly rounded; the library routine is within an ulp of it, not replayed because the interpreter has no SSE2 packed integer instructions) and the callers multiply it by `57.295776` in one rounding (`x87::acos_deg`: draft feed `0x8d166b`, skid angle `0x8d3b40`, tyre slip angle, truck off-course angle); `0x8ba31d` (handling) stores it at once.

**`0x758980` is `asin`, not `acos` [mistake found by this reading].** Its x87 path (`0x7589bb`..`0x7589ff`) is the same sequence as `acos` without the `fxch st(1)` before `fpatan`, i.e. `atan2(x, sqrt((1 + x)(1 - x)))`. The two calls in the vehicle code (`0x8be90d` in the snapshot `0x8be590`, `0x8c140b` in step 5 `0x8c0e30`) compute the **heading angle `veh+0x1800 = asin(direction.x)`** (zero under a squared speed of 0.0001), not `acos(direction.x)`: the first port and the suspension/snapshot golden both hooked it as `acos`, so they agreed with each other and not with the executable. `snapshot.rs` now uses `x87::asin` and `vehicle-golden-snapshot.tsv` was regenerated (the `angle` field of 67 of 100 rows changed).

**Effect on the replays.** The interpreter `emu.py` now leaves the transcendental unrounded (binary64) on its stack, as the hardware leaves 64 bits (module flag `ROUND_TRANSCENDENTALS`, default off; the three camera oracles `bb_oracle.py`, `chase_oracle.py`, `seq_oracle.py` turn it on because `ss-camera` still rounds every libm call to `f32`: **the camera crate has the same gap and is not changed here**; the AI goldens run unrounded). Six golden files changed: `drive` 29 of 60 rows (the half-angle quaternion of `0x667af0`, `sin * axis`), `crashroll` 65 of 420, `crashmachine2` 13 of 260, `crashstep` 9 of 200, `crashmachine` 5 of 260, `truck` 1 of 120. The ports follow the stack at the sites of `x87.rs`: `0x667af0` (`fsin` stays for four `fmul`), the cosine compares (`fcos` + `fcompi`: `x87::cos_gt`/`cos_lt`), the in-air stabilisation (`fpatan` then `fsub`: `in_air::atan2_less`), the steering angles (`fpatan` then `fmul 57.29578`), and the exp of the nudge (`x87::exp`). **Rewind:** the 360-frame determinism is unaffected by the choice (any fixed function is deterministic); what the port gains is that it no longer depends on the host's libm, which may differ between glibc and the `wasm32` libm by one ulp of the binary64 result (not measured here).

### 4.2 Constants
Literals are in `.rdata` (`0xb9b000..`), never written. `.data` values (`0xcf5000..0xd65000` on disk) are writable globals: those registered by `0x487ae0` / `0x487b40` are tweak variables and the on-disk value is only
their **initial value** (the tweak system can change it at run time: `Vehicles/InAirStabilisation/*`, `MultplayerCatchup/*`, `Vehicles/InAirState/*`...); the others (`0xd4870c`, `0xd48710`, `0xd48714`, `0xd48718`,
`0xd48e0c..18`, `0xd48af0`, `0xd48af4`) have no registration, and every reference to them in the whole image (decoded one by one) is a read-only operand, so they are constants in practice **[obs]**. Addresses at or above `0xd65000` are BSS and have no value in the file.

| Constant | Value | Where | Used by |
|---|---|---|---|
| mph per m/s | **2.2374146** (not 2.2369363) | `0xbb7cc4` | every speed conversion |
| m/s per mph | 0.44694445 (the inverse of the above) | `0xba7b7c` | aero |
| g | 9.81 | `0xc35234`, `0xc372c4` | lateral gravity force, weight transfer |
| 1/g | 0.101936795 | `0xc372c8` | weight transfer |
| ray length / miss distance | 50.0 | `0xc35238` | wheel rays, clearance |
| degrees to radians | 0.0174532924 | `0xba4c8c` | in-air stabilisation |

### 4.3 The Havok motion slots the update calls
Resolved from the `hkpBoxMotion` vtable (`0xbf077c`, RTTI `hkpBoxMotion`) and the bodies of the slot functions **[obs]**:

| Slot | Function | Effect |
|---:|---|---|
| `+0x40` | `0x629240` | `motion[0xd0..0xdc] = v` (linear velocity, 4 floats) |
| `+0x44` | `0x629270` | `motion[0xe0..0xec] = w` (angular velocity) |
| `+0x4c` | `0x644f60` | apply point impulse: `v += imp * invMass`; `w += I_world^-1 * ((p - com) x imp)` (inertia from `motion+0x10..0x38`, `+0xc0..0xc8`) |
| `+0x54` | `0x644e80` | `(dt, force, point)`: impulse = force * dt, then slot `+0x4c` |
| `+0x58` | `0x644e10` | `(dt, force)`: `v += (force * dt) * invMass` (`motion+0xcc` is the inverse mass) |
| `+0x5c` | `0x644ed0` | `(dt, torque)`: angular counterpart of `+0x58` (body not read) |
| `+0x48` | `0x6292a0` | `(impulse)`: `v += impulse * invMass` on the four lanes (used by the drift) |
| `0x629150` (direct) | — | mass = `invMass != 0 ? 1/invMass : 0` |

### 4.4 The curve evaluator `0x579220` (85 call sites; 49 of the 227 settings are curves)
The curve object (layout in the crate docs): `+8` sample count `n`, `+0xc` samples, `+0x10` `x_max`, `+0x14` step `= x_max / (n-1)`, `+0x18` `1/step` (both set by `0x5791f0`), `+0x1c` scale. The three file rows of a curve
(`<name>`, `<name>_<x>Max`, `<name>_<y>Scale`) fill the samples, `+0x10` and `+0x1c` (`0x488620` registers them at the record start, `+0x10`, `+0x1c`). Evaluation, in order: `x <= 0` -> `samples[0] * scale`;
`x >= x_max` -> `samples[n-1] * scale`; otherwise `i = trunc(x * inv_step)`, `i == n-1` -> last sample, else
`(a0 + ((a1 - a0) * (x - i * step)) * inv_step) * scale` **[obs]** (Rust `Curve::eval`, example: the brake curve of Musclecar_12 at 52.5 mph is 138.1579).

---

## 5. `0x8c1450(veh, dt, catchup_enabled, flag)` in order

`this = veh`, `body = [veh+0x584]`, `K = 2.2374146`. Two local float slots, `fwd_mph` and `speed_mph`, live across the whole function: they receive the values of step 2, and are **overwritten** by step 7 when
`veh+0x67c != 0x1d` **[obs]** (the slot addresses coincide, verified from the stack arithmetic). Everything below is **[obs]** unless marked.

| # | Address | Step | Condition | Rust |
|--:|---|---|---|---|
| 1 | `0x8c1463` | `veh+0x18a5 = flag`; `veh+0x1990 += 1`; `veh+0x1934 += dt`; `veh+0x1938 += dt` | always | — |
| 2 | `0x8c147d..0x8c1516` | `fwd_mph = ((col2.z*v.z + col2.y*v.y) + col2.x*v.x) * K`; `speed_mph = sqrt(z*z + (y*y + x*x)) * K` (v = `body+0x1a0`) | always | `kinematics::forward_speed_mph`, `speed_mph_before` |
| 3 | `0x8c1520..0x8c154a` | `0x8be590(dt)` kinematics + ground state; `0x8bf520(dt)`; `0x8bf170(dt)`; `0x8bf2f0(dt)` | always | `snapshot::Snapshot::capture` (`0x8be590` with `0x8be1d0`), `hung_up::HungUp` (`0x8bf2f0`); hooks for `0x8bf520`, `0x8bf170` |
| 4 | `0x8c154f..0x8c1562` | `0x8d40d0` resets the input state at `+0x500` | `veh+0x67c != 0x1d` | `input_timer` (reset) |
| 5 | `0x8c1570` | `0x8c0e30(dt)`: the mode state machine `0x8cd730` on `veh+0x670` and, outside state `0x1d`, the kinematic recompute (§13.6) | always | — |
| 7 | `0x8c1581..0x8c1608` | `fwd_mph`, `speed_mph` recomputed from the velocity as it is after the wheels: `speed = sqrt((x*x + z*z) + y*y) * K` | `veh+0x67c != 0x1d` | `kinematics::speed_mph_after` |
| 8 | `0x8c160c` | `ok = 0x8d1890(veh, &veh+0x18f0)` on `+0x7a0` | always | `gates::wheels_usable` |
| 9 | `0x8c1627..0x8c1708` | **lateral gravity**: force `F = (mass * col0.y * 9.81) * col0` (4 lanes), wake, motion slot `+0x58(dt, F)` | `ok` and `veh+0x186c` is 1 or 3 | `kinematics::lateral_gravity_force`, `motion::apply_force` |
| 10 | `0x8c170a..0x8c199a` | wheel geometry: contact point of wheel k `p_k = origin_k + dir_k * len_k` (`+0x340 + 16k`, `+0x420 + 16k`, `+0x400 + 4k`); front mid-point `(p_0 + p_1) * 0.5` and rear mid-point `(p_2 + p_3) * 0.5` (two 4-float locals); axle averages of the per-wheel float at wheel `+0x48` (`veh+0x928`, `+0xcb8` front; `+0x1048`, `+0x13d8` rear) | always | — |
| 11 | `0x8c19a2..0x8c19f0` | `0x8d1010(veh, &state, dt)` area of effect on `+0x620`; if `catchup_enabled`: `0x8d1dc0(body, &state, mph_hs, speed_mph, veh+0x1858)` catch-up on `+0x8c8` | `veh+0x1759 == 0` | `area_effect::AreaEffect` (`0x8d1010`), `catchup::Catchup::update` |
| 12 | `0x8c19f5..0x8c1a04` | `0x8d4120(dt)`: update the four input timers | always | `input_timer::InputTimer` |
| 13 | `0x8c1a0c..0x8c1a3f` | `0x8d3000(body, &catchup, catchup_enabled, speed_mph, veh+0x186c == 4, dt)`: aero force on `+0x598` | always | `aero::force` |
| 14 | `0x8c1a44..0x8c1a64` | `veh+0x12e = veh+0x54c != 0`; if so `veh+0x12d = 0`; `veh+0x114 = veh+0x548` | always | — |
| 15 | `0x8c1a72..0x8c1ac6` | `0x8d38e0(...)`: **steering** on `+0x550`, with the front and rear wheel mid-points of step 10 | always | `steering::SteeringState::update` |
| 16 | `0x8c1ad1..0x8c1bf3` | `veh+0x1724 = -veh+0x558`; body-roll inputs from the weight-transfer outputs: `roll = sign(a_lat) * max(\|lat term\|, \|a_lat\|)` (`veh+0xe8`, `+0xf0`), `pitch = sign(a_long) * max(\|long term\|, \|a_long\|)` (`veh+0xec`, `+0xf4`); `0x8d1f10(roll, pitch, veh+0x14c > 0, dt)` body-roll springs on `+0x84c` | always | `body_roll::BodyRollState::update` |
| 17 | `0x8c1bf8..0x8c1c58` | `0x8bd9e0(dt)`; `0x8d1ce0` handling modifiers per wheel on `+0x7a0`; `0x8bdbb0(&mid_points, dt)`; `0x8d1380(veh, veh+0x538, dt)` 4-state machine on `+0x5d8` | always | `suspension::SuspensionState::update` (`0x8bd9e0`), `handling::modifiers` (`0x8d1ce0`, surface part), `engine::{gather, EngineState::update}` (§13.4), `draft::Draft` (`0x8d1380`) |
| 18 | `0x8c1c71..0x8c1c9f` | `0x8d4270(&state, body, front_f48, rear_f48, speed_mph, fwd_mph, veh+0x12d, dt)`: **brake** on `+0x15c` | always | `brake::Brake::update` |
| 19 | `0x8c1ca4..0x8c1d02` | gate `g = max(0, -veh+0x14c)`; `0x8cf4f0(...)`: **weight transfer** on `+0xa0` with wheelbase `veh+0x4f0`, track `veh+0x4f4` | always | `weight_transfer::WeightTransfer::update` |
| 20 | `0x8c1d02..0x8c1d6f` | `0x8d12d0` / `0x8d0ea0` area-of-effect factor and flag; `0x8d4670` **drift** on `+0x130` | always | `gates::area_*`; `drift::DriftState::update` |
| 21 | `0x8c1d74..0x8c1db1` | `0x8bff30(dt)` drive torque to the wheels (Engine rear/front wheel power; §7); `0x8bfd60(dt)` ground timers and wheel clearance; `0x8d0290(veh, dt)` chassis (`0x8cfe60`); `0x8d2490(veh, dt)` **high-speed** on `+0x830` | always | `drive::run` (§13.3), `ground::Ground::{update_timers, update_clearance}`, `greased_wall::update` (`0x8d0290`), `high_speed::HighSpeed` |
| 22 | `0x8c1dc4..0x8c1ebc` | `0x8d2360(...)` low-speed on `+0x83c` (eight unregistered constants, §6.1); `0x8d2720(...)` **collision** yaw/speed-loss correction on `+0x59c` | always | `low_speed::LowSpeed::update`; `collision::CollisionState::update` (§13.1) |
| 23 | `0x8c1ec7..0x8c1f8f` | timers: `veh+0x189c -= dt` while positive; `veh+0x2c += 1`; `veh+0x8c`, `+0x88`, `+0x90`, `+0x38`, `+0x84`, `+0x3c += dt`; if `veh+0x84 > 1.0` (tweak `NudgingIntoCrash/001`) then `veh+0x18 = -1`; the four counters `+0x1c..+0x28`, when positive, clear `+0x8c`, `+0x90`, `+0x84`, `+0x88` | always | — |
| 24 | `0x8c1f8f` | **everything below up to step 27 requires `veh+0x67c == 0x1d`** | — | — |
| 25 | `0x8c1fa3..0x8c2313` | **grounded** (`veh+0x1854 != 0`): for each wheel k: `p_k` as in step 10; `m = 0x8d5130(&G, body, &p_k, &G)` (effective mass along `G = veh+0x1834..` at the point); force `F = G * -(m * 5.0)`; slot `+0x54(dt, F, p_k)`. Then, if `|col2 . w| > 1`, the angular velocity component about column 2 is clamped to +-1 and written through slot `+0x44` | `veh+0x1854 != 0` | `kinematics::limit_roll_rate` |
| 26 | `0x8c2318..0x8c2656` | **in air** (`veh+0x1854 == 0`): angular-velocity correction (§6.1), written through `0x54bf40` | tweak 000 on, `veh+0x1898 >= 0.1`, `|w| < 5` | `in_air::stabilise` |
| 27 | `0x8c265a..0x8c29c5` | **rest**: still, idle, 3 s -> freeze the pose (§6.1); returns | always | `rest::Rest::update` |

Reading notes **[inf]**: the unit of `speed_mph` passed to the brake is mph, but the brake multiplies it by `K` again for its first curve (§6.1) — an inconsistency of the original that the port keeps.
The state word `veh+0x67c == 0x1d` also gates the wheels' own state machine (`0x8cd730` compares `wheel+0xc` with `0x1d`); the shared value suggests one enumeration for "normal driving" **[?]**.

---

## 6. Components

### 6.1 Transcribed (formula level, Rust function, unit test)

Every item: **[obs]** for the instruction sequence, constants and operand order (pinned by the check and by the byte fingerprints in `specs/data/vehicle-update-fingerprints.tsv`); the *role names* are **[inf]**.

**Ground / air state — `0x8bfd60` (first half) and the tail of `0x8be590`** (`ground.rs`). Timers: with `n = veh+0x1854` wheels on the ground, `n > 0`: `+0x1890 = (n == 4) ? +0x1890 + dt : 0`, `+0x1894 = +0x1898 = 0`;
`n == 0`: `+0x1898 += dt`, `+0x1894 += dt`, `+0x1890 = 0`. State `veh+0x186c` (switch through the jump table `0x8bea44`; states above 4 do nothing):

| State | Action |
|---:|---|
| 0, 2 | if `+0x1890 > 0.2` -> state 1; (2 also clears the peak `+0x1904`); then, if fewer than 4 wheels touch -> state 3 |
| 1 | clear `+0x1904`; if fewer than 4 wheels touch -> state 3 |
| 3 | if `5.0 (MinSpeedForAirborneMajor) > speed*K` -> `+0x1898 = 0`, else if `+0x1898 > 0.2 (InAirMinorToMajorTransition)` -> state 4; then if `+0x1890 > 0.2` -> state 1 |
| 4 | `+0x1904 = max(+0x1904, +0x1900)`; if any wheel touches: state 2 when `+0x1904 > 0.5`, else 1 |

`+0x1900` is the sum of the four wheel clearances of the update; `0x8bfd60` computes the clearance of wheel k from the ray batch at `veh+0x190c`: 0 when the batch at `veh+0x1908` reports a hit for that wheel,
`|hit - from| * fraction - radius` (radius from `cfg+0xcd8 + 4*axle`) when the wheel ray hit, `50.0` when it missed **[obs]**. State names (airborne minor/major, landing) follow the tweak names **[inf]**.

**Weight transfer — `0x8cf4f0` + `0x8cf1b0`** (`weight_transfer.rs`; settings `WeightTransfer`). With `dv = v - previous_v`, `a_long = sign(col2 . dv) * |col2 * (col2 . dv)| / dt` (and the same along column 0 for `a_lat`), the terms
`lat = LatSensitivity * a_lat` and `long = (a_long > 0 ? LongAccelSensitivity : sensitivity) * a_long`; `W = mass * 9.81`; `m = W * 0.101936795`; `Fl = m * long`, `Ft = m * lat`; `hb = wheelbase/2`, `ht = track/2`;
`q = (YOffset * Ft) / (((zo + hb) + (hb - zo)) * ht * W)` with `zo = ZOffset`. The four per-wheel loads, clamped at 0, are
`front: (1/L -+ q) * ((hb + zo) * W - YOffset * Fl) / 2`, `rear: (1/L -+ q) * (YOffset * Fl + (hb - zo) * W) / 2` (wheels 0, 1 front; 2, 3 rear; left/right by the sign of `q`). The sensitivity `+0x40` follows
`0x8cf1b0`: with `x = |steering| * brake_input`, above 0.8 it grows by `((x-0.8)/0.8) * DecelFromSteering * dt` (halved when the steering changed sign less than 0.1 s ago), below 0.8 it moves by `(1 - x/0.8) * DecelFromNoSteering * dt`,
clamped to `[MinLongSensitivity, MaxLongSensitivity]`; a lock flag (`+0x5c`) toggles with the gate argument, the brake input and a 0.02 s timer. Test: a car at rest splits 4905 N evenly; a 20 m/s^2 forward
acceleration of a 1000 kg, 2 m wheelbase car puts 7452.5 on each rear wheel and 0 on the front ones.

**Brake — `0x8d4270`** (`brake.rs`; settings `Brake`). Demand: `pedal * BrakingVsSpeed(|speed_mph| * K)` where the pedal is `+0x38` when `veh+0x12d` is set else `+0x18` (0 when reversing without the flag; the constant 0.2 when
the byte `+0x4c` is set). Shares: `t = |steering| * (1 - FrontAxleBrakePercent)`, 0 below 5 mph; `rear = t * demand`, `front = (1 - t) * demand`. **Sticky stop:** when `+0x4c` is set or (speed < 1 mph and pedals and
steering below 0.01) the tangential part of the velocity is multiplied away: `f = (0.9 - s) * 0.995 + s`, `s = clamp(speed_mph, 0, 1)`, new `v = v - f * (v - up * (up . v))`, written through slot `+0x40`. **Turning torque:**
while `+0x18 > 0`, a torque `-(SpeedToExtraBrakeTurningTorque(speed_mph) * (1 - min(|up . w| / 2, 1)) * pedal_a * steering)` along column 1 through slot `+0x5c`. The first curve receives the speed converted twice and the second
does not **[obs]**.

**Aerodynamics — `0x8d3000`** (`aero.rs`; settings `AeroDynamics`). In ground state 4 the force is `-mass * Downforce(speed_mph) * 0.44694445` along column 1; otherwise `-mass * Drag(speed_mph [+ catch-up top-speed delta])
* 0.44694445` along column 2. Applied with slot `+0x58`.

**High-speed effect — `0x8d2490`** (`high_speed.rs`). With `s = speed * K`: above `mHighSpeedMPH` the time grows by `dt` up to `mTimeAtHighSpeedForFullScale`, otherwise it falls by `mDecreaseScale * dt` down to 0; the scale is
`clamp(time / full, 0, 1)`.

**Catch-up — `0x8d1dc0`** (`catchup.rs`). `friction = max(2.0 * amount + 1, 0.2)`, `top_speed_delta = 30 * amount` (tweaks `MultplayerCatchup/{MaxFrictionMultiplier, LowerLimitFrictionMultiplier, Top speed delta}`),
plus the speed and the amount. The consumers of the friction multiplier are **[?]** (not in the transcribed set).

**Input hold timers — `0x8d4120`, `0x8dc600`, `0x8dc6c0`** (`input_timer.rs`). Four inputs at `+0x500`: a signed one (the steering; timer object at `+0x04` with the previous value and the time the sign was kept) and three unsigned
ones (`+0x1c`, `+0x2c`, `+0x3c`). Per timer: time at or above 0.9, time at or below 0.1, time above 0.1 (cleared after 0.1 s of release). The reset `0x8d40d0` clears the first two fields only **[obs]**.

**Gates — `0x8d1890`, `0x8d12d0`, `0x8d0ea0`** (`gates.rs`). The wheel gate fails when an enabled wheel has a value under 0.2 or any wheel stands on surface type 11; the area-of-effect factor is the setting
`ForcedDriftSpeedMaintain` while the timer is positive, else 1.

**Lateral gravity and roll clamp** (`kinematics.rs`): step 9 and the second half of step 25 above.

**In-air stabilisation — step 26** (`in_air.rs`; tweaks `Vehicles/InAirStabilisation/000..007`, defaults on / 5 / 1 / 5 deg / 1 / 1 / 0.1 s / 1). With `c0, c1, r2` the rotation columns 0, 1, 2:
`P = (atan2(r2.y, c1.y) - adv * (c0 . w) + 5 deg) * 1`, `Q = (atan2(-c0.y, c1.y) - adv * (r2 . w)) * 1`, correction `= Q * r2 + P * c0`; when the speed exceeds 1 m/s, `Y = (atan2(c0 . n, r2 . n) - adv * (c1 . w)) * 1`
(n = velocity direction) is added along `c1`; the new angular velocity is `w + correction`. Test: a level car in the air tilts by the 5 degrees alignment angle about column 0.

**Rest — step 27** (`rest.rs`). The 6-component energy `|v|^2 + |w|^2 < 0.25` with both pedals `<= 0.05` and ground state != 5 accumulates `veh+0x193c`; the car is frozen when `(byte +0x54c || timer > 3.0) && state == 1`: both
velocities are zeroed through slots `+0x40` and `+0x44`, the position and rotation quaternion are saved (`+0x1950..`, `+0x1960..`); while frozen they are written back every update (`0x6319d0`, `0x631a00`) and the wheel
floats at `+0x48` are cleared; the freeze is released when the condition no longer holds.

**Spring-damper — `0xb20600` / `0xb20650` / `0xb20570`** (`spring.rs`). Nine floats: `+0x00` inverse mass (`1 / arg0`), `+0x04` strength, `+0x08` damping, `+0x0c` position limit, `+0x10` velocity limit (configuration, rewritten
by every call of the owner), `+0x14` target, `+0x18` force accumulator, `+0x1c` position, `+0x20` velocity (state, cleared by `0xb20570`). A step with `dt`: `a = acc - (pos - target) * strength`;
`v = a * inv_mass * dt - damping * v + v`, clamped to `[-0.0 - vmax, vmax]`; `pos = v * dt + pos`, clamped the same way with the position limit; the accumulator is set to 0 at the end (the first read of `+0x18` is
therefore always the constructor value, 0). A trailing `fld`/`fstp` pair reloads `+0x1c` through the x87 stack: it changes nothing but a denormal **[inf]**. Test: strength 10, damping 0.5, target 2, `dt` 0.1 gives
`v = 2.0`, `p = 0.2` then `v = 2.8`, `p = 0.48`.

**Body roll — `0x8d1f10(roll, pitch, drift, dt)`** (`body_roll.rs`; settings `BodyRoll` `cfg+0x1490`, state at `+0x84c`: matrix `+0x00..+0x28` in rows of stride 0x10, roll spring `+0x34`, pitch spring `+0x58`). The drift
byte selects the `Drift*` settings (`+0x14` roll, `+0x3c` pitch) over the normal ones (`+0` roll, `+0x28` pitch); each spring is configured with mass 1, strength, damping, `MaxAngle` as position limit and
`MaxVelocity` as velocity limit. Targets: roll `InputScale * roll_in`, pitch `-0.0 - InputScale * pitch_in`. After both steps the angles (degrees, times `0.0174532924`) build the row-vector rotation matrices `0x5768a0`
(roll about `(0,0,1)`, pitch about `(1,0,0)`; entries such as `m00 = x*x - x*x*c + c`, `m01 = (y*x - y*x*c) - z*(-s)`, with `c = fcos` stored as a float and `-s = -fsin` stored as a float) and the product
`0x449710` (`out = roll * pitch`, each cell `(a0 b0 + a1 b1) + a2 b2`) is written to `+0x00..+0x28`. Test: a quarter turn about z gives `[[0,1,0],[-1,0,0],[0,0,1]]`; roll input 4 with strength 10 and scale 0.5 moves the
roll spring to 0.2 degrees in one 0.1 s step.

**Low-speed block — `0x8d2360` + `0x8d21b0`** (`low_speed.rs`; state at `+0x83c`: `+0x04` spin, `+0x08` never written here, `+0x0c` second term; arguments traced from the call site `0x8c1e34`: `veh`, the input state
`veh+0x500` whose float `+0x38` is read as the gas **[inf]**, `speed_mph`, engine `+0x280` (rear) and `+0x284` (front) wheel power, `veh+0x564`, `veh+0x54c`, "fewer than 4 wheels on the ground", `dt`). Eight constants
`0xd48ce8..0xd48d04` = 40, 40, 0.7, 15, 30, 20, 20, -20 (no tweak registration found) plus 0.25, 1e-6, 0.9, 0.1. Spin (`0x8d21b0`): when `|speed| < 0.25` and `|gas| <= 1e-6` it decays by 0.9 and snaps to 0 under 0.1;
otherwise `c = clamp(speed / 15, 0, 1)`, `limit = (1 - c^2) * 40`, `f = (1 - 0.7) * c^2 + 0.7`; when `0 < speed < 15` and `veh+0x54c` is clear `x = gas > f ? (gas - f) / f : -(1 - gas / f)` clamped to
`[-1, 1]`, else `x = -1`; `spin += 40 * x * dt`, clamped to `[0, limit]`. Second term: in the air `+= ((20 - -20) * gas + -20) * dt` up to 20, on the ground `-= 30 * dt` down to 0. The sum
`extra + spin + second` times the rear power goes to the rear wheels' float `+0x84` (`veh+0x1084`, `+0x1414`); the front wheels (`veh+0x964`, `+0xcf4`) get sum times the front power, or 0 when the rear power exceeds
0.05. Test: speed 7.5 mph with full gas gives `spin = 1.16129` and 0.580645 on the rear wheels.

**Steering — `0x8d38e0`, `0x8d3830`, `0x8d3170`, `0x8bdef0`** (`steering.rs`; settings `Steering` `cfg+0xea0`; state at `+0x550`: `+0x08` angle (radians between updates, degrees inside), `+0x0c` follow, `+0x10` align,
`+0x14` skid angle, `+0x18` align ratio, `+0x1c` yaw ratio, `+0x20` previous angle, `+0x24` persistent time, `+0x28` drag, `+0x2c` countersteered). Arguments (call site `0x8c1ac6`): speed in mph, the two mid-points, `veh`,
the input state, a flag (`veh+0x14c > 0` or ground state 4), `veh+0x124`, `dt`. Order: velocity at the front point `v + w x (p - pos)`; unit direction (fallback column 2 under `|v|^2 <= 0.01`);
skid angle `acos(clamp(d . col2, 0, 1)) * 57.29578`; align ratio (between `MinSkidAngleToAlignToVelocity` and `Max...`, forward speed above 0.1 mph, speed above 10 mph); yaw ratio from `|w . col1|` between the two
`SkidAngleToReduceSteering` values; stop force `mass * |v . col2| / dt`; sensitivity curve of the input hold time; rate limit `MaxSteeringRate` (or `MaxCounterSteeringRate` when the input opposes the stored angle) times
sensitivity times `dt`; grip `SkidAngleRatio...Factor(yaw ratio) * MaxSteeringGrip`; target `0x8d3830` = `SpeedToAdditionalSteeringAngle(speed) + atan(clamp(grip_term * mass / max(stop force, 0.1), 0, 1)) in degrees`
(plus a BSS tweak `0xd97c64`, no static writer found, times the gas above 130 mph); `follow += clamp(input * target - follow, +-rate)`; the countersteer flag; `align = MatchVelocityCurve(align ratio) * -(sign(lateral) * min(skid, mMaxDriftBaseSteeringAngle))`;
`angle = clamp(follow + align, +-MaxSteeringAngle)`; the nudge; persistent-steering timer; radians. The drag (not in the air gate, forward speed above 0) is `|input| * SpeedToMaxSteeringDrag(speed) *
TimeSteeringToSteeringDragScale(hold time) * gas`, applied as `col2 * -(drag * 2.2374146)` through `0x8bdef0` (force `v * mass` by slot `+0x58`; each wheel's angular velocity `+0x48` gains
`(dir . v) / wheel radius * dt`, front wheels use the vector at `veh+0x8f0`, rear at `veh+0x1010`). The nudge-in behaviour `0x8d3170` (`NudgeInBehaviour/*`): two decaying hit timers (`exp` through `f2xm1`/`fscale`), an
azimuth band interpolation over `[-90, 90]` degrees, the other car's persistent steering and the lateral collision speed, a mass-difference factor, then angle, linear velocity (along column 0), angular velocity (along
column 1), position and orientation changes. Tests: see the Rust module (target angle 60 and 66 degrees, nudge angle 10 -> 10.5, full-lock step saturating at the rate limit).

**Drift — `0x8d4670`** (`drift.rs`; settings `Drift` `cfg+0xcc`, state at `+0x130`; ten stack arguments traced from `0x8c1d6f`: the area-of-effect flag `0x8d0ea0` and factor `0x8d12d0` (both end in a plain `ret`,
so the six words pushed before them are arguments of the drift), a byte `veh+0x67c == 0x1d && !veh+0x12d`, the input state, wheel 0, the vehicle, `veh+0x564`, the wheel count, `veh+0x8c`, `dt`). With a byte set and at least
one wheel down: `lat = v . col0`, `counter = lat * steer < 0`, `fast = |v| > 4.469444 m/s` (10 mph), `rear = mean of wheel+0x68 of the two rear wheels` **[inf]** (rear lateral slip). Two hysteresis flags: *side*
(`|yaw rate| + |lat| > RearLatSlipToApplyExtraTorque`, halved while the flag is set, and fast) and *rear* (`|rear| > RearLatSlipToApplyDampening`, halved while set, and fast); both are OR-ed with the area flag. When
*rear* is set the drift is active (`+0x18`): torque `x = v1 + (v2 - v1) * gas` with `v1 = NoGasTorque(veh+0x564) * -s`, `v2 = GasTorque(...) * -s`, `s = sign(rear)`; `y = SteeringAndBrakeTorque * brake + SteeringTorque`
(the *Counter* pair when `counter`); `yaw_rate += (-(y * steer) + x) * dt`; the body's angular velocity has its component along column 1 replaced: `w' = (w - col1 * yaw) + col1 * yaw_rate` (slot `+0x44`). With four wheels
down and `veh+0x8c > 1` a forward "maintain" vector `col2 * (SpeedToExtraDriftAccel(speed mph) * gas * factor * 0.44694445)` goes through `0x8bdef0`; when the speed fell since the last update, the brake is below 0.05, the gas
above 0.5 and *rear* was set, a force `col2 * (mass * max(min(cap, drop / dt), 40 mph - forward speed))` follows (slot `+0x58`) and both rear wheels' `+0x48` gain `(r / [settings + 0xe0]) * dt`; otherwise the speed is stored.
Side damping (also under *rear*): `m = min(((|steer| * WithSteeringIn(v564) or 0 if countersteering) + SideDampeningWithoutGas * (1 - gas) + SideDampeningForce) * dt, |lat|)` removed from the lateral velocity by an
impulse (slot `+0x48`), then the lateral speed is capped at `AtSpeedToMaxSideSpeed(forward mph) * 0.44694445` by a second impulse. When the drift is not active the yaw rate follows the body's (clamped to +-1.0, constant
`0xd48e4c`), the stored speed is refreshed and a timer (`+0x1c`) counts down; while active it counts up once the four wheels have been down for 0.2 s. Tests: slip, no-slip and four-wheel cases with hand values
(yaw rate -0.35, lateral speed 0.44694445, maintain vector 1.0726667, deceleration force 7877.78).

**Wheel rotation — `0x8cdaa0`** (`wheel.rs`): angular velocity `+0x48` clamped to `+-(80.45 / d)` with `d = [settings + 0xe0]`, angle `+0x44 += (extra_spin(+0x84) + velocity) * dt`. `d` is **not a registered setting**: the Wheels registrar registers `WheelInertia` at `+0xe4` (10 front, 100 rear in `Musclecar_12`) and nothing at `+0xe0`, and the only non-stack store to `[reg + 0xe0]` in the vehicle code is the constructor `0x8dbe50` of a sub-object of the wheel; with `80.45 m/s` = 180 mph the quotient reads as a rolling radius if the word held one **[?]** (open question 13).

### 6.2 Inventoried, not transcribed

**Update (phase D, §13.8):** `0x8be590`, `0x8bf2f0`, `0x8d1010`, `0x8bd9e0` (with `0x8c5c60`, `0x8c5630`, `0x8c5a30`), `0x8d1ce0` (surface part), `0x8d1380` and `0x8d0290` -> `0x8cfe60` are now ported and replayed bit for bit; the rows below keep their first-pass descriptions. Still open: `0x8bf520`, `0x8bf170`, the mode machine.

Settings counts come from the pointer-tracking tool `tools/vehicle/xref_settings.py` and are **lower bounds** (reads through registers it does not follow are missed).

| Callee | Bytes | `this` | Reads found | Evidence for the role |
|---|---:|---|---|---|
| `0x8be590` | 1,203 | vehicle | — | copies position, rotation, velocity from the body into `veh+0x175c..`, speed `+0x17fc`, local velocity `+0x1804`, ground state (transcribed tail); calls `0x8bc000`, `0x8cf9d0`, `0x8be1d0`; CRT `0x758980` (inverse trigonometric) for `+0x1800` |
| `0x8bf520` | 1,541 | vehicle | — | tweaks `NudgingIntoCrash/001` (1.0 s, 1 m/s); calls `0x8bc1d0`, `0x8d0000`: crash nudge points |
| `0x8bf170` | 373 | vehicle | — | tweaks `CarDickingAbout/{SpeedThreshold 2, SpeedIncrease 40}`, `HorizontalUpComponentCrashDetection/RecentContacts 2` |
| `0x8bf2f0` | 229 | vehicle | Engine `RearWheelPower`, `FrontWheelPower` | tweaks `CarHungUp/{MaxSpeed 5, Timer 5}` |
| `0x8c0e30` | 1,559 | vehicle | `HighSpeedEffects/mHighSpeedMPH` | step 5, **not the wheels**: builds a context record on its stack (kind 7 by default, 1 to 5 from the flags `veh+0x185c..0x1878` and the pointers `veh+0x1860`, `veh+0x1874`), calls the **mode state machine** `0x8cd730` on the object at `veh+0x670`, then, when the state is not `0x1d`, recomputes the kinematic snapshot and forces ground state 5 (§13.6); the tweaks `HorizontalUpComponentCrashDetection/*` belong to it |
| `0x8d1010` | 689 | `+0x620` | `AreaOfEffect/DriftYaw` | area-of-effect state machine (timers `+0x2c`, `+0x3c`, `+0x30`) |
| `0x8bd9e0` | 455 | vehicle | — | tweak `MGF/doSuspensionPenetrationCode`; calls `0x8c5c60`, which rejects ray hits whose normal is too far from vertical (`MGF/CarWheelRaycasts/RejectWheelRaycastWithNonVerticalSurfacesCosLimit` 0.35) |
| `0x8d1ce0` | 184 | `+0x7a0` | — | per-wheel handling-modifier update; calls `0x8d1700`, `0x8d1b10` |
| `0x8bdbb0` | 828 | vehicle | `Engine/*` | **ported** with `0x8d0af0` (875), `0x8d0530` (481), `0x8d0720` (530): `engine.rs`, §13.4 |
| `0x8d1380` | 260 | `+0x5d8` | — | 4-state machine; state 2 -> 3 only when three fields equal 99999.0 (`0xd48c08..10`); fed by `0x8d1510` from the proximity pass: draft/slipstream bookkeeping |
| `0x8bff30` | 1,848 | vehicle | `Engine/RearWheelPower`, `FrontWheelPower` | **ported** with the tyre routines `0x8ce010` (1,903) and `0x8ce780` (1,044): `drive.rs`, `tyre.rs`, §13.3 |
| `0x8d0290` -> `0x8cfe60` | 21 + 403 | `+0x580` | chassis | `0x8cfe60` -> `0x8c64c0` |
| `0x8d2720` | 2,258 (`ret 0x24`: 9 stack arguments) | `+0x59c` | `Collision/*` | **ported**: `collision.rs`, §13.1 |
| `0x8d5130` | 338 | cdecl `(body, point, direction)` | — | **ported**: `tyre::effective_mass` (the inverse inertia comes from motion slot `+0x28`, §13.2) |
| `0x54bf40`, `0x6319d0`, `0x631a00`, `0x579a40` | 26, 38, 38, 153 | body | — | wake + angular velocity; set position; set rotation; rotation matrix to quaternion |

---

## 7. Wheel rays and contacts

- **Rays [obs].** **Correction (phase D):** the 50 m rays are only the *clearance* job. The suspension rays are cast by `0x8c0a20` (`veh+0x1908`, from `veh+0x340` to `veh+0x3c0`, `WheelRadius + SuspensionSpringLength` long, through the phantom `[veh+0x33c]`) with the starts and ends of the previous update (§13.8). `0x8c3d60` calls `0x8c0bf0` for each vehicle: for wheel k the ray starts at `p_k = origin_k + dir_k * len_k` and ends `50.0` further along `dir_k` (literal `0xc35238`); wheels for which the batch at
  `veh+0x1908` already reports a hit are skipped; unless the tweak `Switch Off Height Raycast` is on and `veh+0x67c != 0x1d`. The requests are written into the batch at `veh+0x190c` (from-points at `+0x24`, to-points at `+0x30`,
  stride 16). `0x8c3ce0` calls `0x8c0a20`, which casts them at once and flushes the queue `0x540c50`, or posts them to the ray-job queue depending on `[0xd73ebc]` (chapter 5 §11 row 9).
- **Self-hits [obs].** The two `cRejectRaycastChassisListener` classes (vehicle and keyframed truck) share slot 0 = `0x8c4c00`: `if ([event+4] == [this+4]) [event+8] = 1`, a 22-byte function that marks hits on the car's
  own chassis as rejected. (Its argument is a phantom-overlap event; `[this+4]` is the owner.)
- **From hits to forces [obs].** After the step, `0x8bfd60` turns the results into clearances (§6.1). The forces themselves come from `0x8bff30` (step 21), which runs the four-wheel tyre model ported in §13.2 and §13.3. The big state machine that chapter 6b first
  called "per-wheel" is something else (§13.6).
- **The state machine `0x8cd730(ctx)` [obs]** (634 bytes, `ret 4`). **Correction of the first version of this chapter:** `this` is not a wheel. `0x8c0e30` calls it with `ecx = veh+0x670`, the 0x130-byte state object whose constructor `0x8cafb0` stores kind 7 at `+8` and the
  initial state `0x1d` at `+0xc` (that is `veh+0x678` and `veh+0x67c`); its first dword is a pointer to the **crash-state object** (0x23d0 bytes, §13.6; the binder `0x8bd830` stores its third argument `[manager+0x15c]` there, `0x8cb0b0` adds the vehicle-database entry at `+4`), not to the vehicle: the three floats at its `+0x550..+0x558` (**not** the steering holder's words: the owner is not a vehicle, so the earlier reading of them as the settings pointer, a word and the angle was wrong) are copied by the dispatcher to `this+0x48..+0x50`, and its
  `+0x59c + 0xb4 * state` is a table of 0xb4-byte per-state records (curve objects at `+0x60`/`+0x70`; the last record ends at `0x59c + 0x1e * 0xb4 = 0x1ab4`, inside the 0x23d0 bytes). Since `this+0x48` is `veh+0x6b8`, the overwrite that open question 12 worried about does not touch any wheel spin. Mechanics: state `0x1d` (normal driving) and kind not 7 ->
  the classifier `0x8c8e50` chooses the next state; kind 3 forces state `0x1a`; the state indexes the byte table `0x8cd9d4` and the jump table `0x8cd9ac` (10 entries): state 1 -> `0x8c8200` (354 bytes), states 2..7 -> `0x8c9380` (1,913), 8..13 -> `0x8cb190` (1,759), 14..15 -> `0x8cb880` (1,749),
  16..21 -> `0x8cbf60` (2,780), 22..24 -> `0x8cca40` (3,304), 25 -> `0x8c9b00` (1,191), 26 (`0x1a`) -> `0x8c8370` (198); states 0, 27, 28, 29 call nothing. The eight handlers total 13,248 bytes. Unless the state is `0x1d` or `0x1b`, four helpers follow (`0x8c9fb0`, `0x8ca0d0`, `0x8ca1b0`,
  `0x8ca670`) and the timers `this+0x2c`, `+0x30` advance by `ctx+0x54`. `0x8c8200` and `0x8c8370` scale (`veh+0x197c`, `veh+0x1980`) or zero the body velocities through slots `+0x40` / `+0x44`.
- **Grounded stick force [obs].** Step 25 applies, at each contact point, `F = -5.0 * m_eff * G` (slot `+0x54`), with `G = veh+0x1834..0x1840` and `m_eff` from `0x8d5130`; the origin of `G` is **[?]**.

### 7.1 Boundary with the physics world

`ss/ss-vehicle/src/interface.rs` fixes what the update needs from `ss-physics` without a dependency: `RigidBodyView` (mass, **origin** `+0x110`, **centre of mass** `+0x130`, orientation, the three rotation columns, linear and angular velocity),
`RigidBodyCommands` (the six motion slots `+0x40` set linear velocity, `+0x44` set angular velocity, `+0x48` impulse, `+0x54` force at a point, `+0x58` force, `+0x5c` torque, plus set position and orientation), `WheelRay` and
`WheelRayCaster` (ray from `origin + dir * len`, 50.0 long, hits on the car's own chassis rejected as by `0x8c4c00`), `ContactState` (the vehicle fields the contact callback writes and the collision and nudge code read),
and `Command`, a recorded form of the outputs with an `apply` that replays them on any `RigidBodyCommands`. `SimpleMotion` implements slots `+0x40`, `+0x44`, `+0x48`, `+0x58` and `+0x5c` exactly as the Havok functions of §4.3
(`v += (F * dt) * inverse mass`), so command sequences are testable without a world. **Two body points exist** in the original: the origin (`+0x110`, set by `0x6319d0`, moved by the nudge) and the centre of mass (`+0x130` = `motion+0x60`, the lever arm that `0x644f60` subtracts and the steering point velocity uses); they differ by the rotated `Chassis/COM`. `ss-physics::Body` has one position `tf.pos` used as the lever-arm origin by `apply_impulse` and `velocity_at`: an adapter must either keep `tf.pos` at the centre of mass and derive the origin as `com - R * Chassis/COM`, or `ss-physics` must grow a centre-of-mass offset **[?]** (not decided here). Mapping: slots `+0x58` and `+0x54` are `apply_force` / `apply_impulse` with `F * dt`; `+0x48` is `apply_impulse` at the centre; `+0x40` and `+0x44` are `set_velocity`; position and orientation are `set_transform`. **[?]** the wheel `surface_type` index and the writers of `ContactState` (docs/19) are not connected.

## 8. The truck model `0x7d4740`

Documented here because it was misfiled until now. **[obs]** facts: 2,880 bytes; per slot (`this = model`): `[model+0x18]` enable byte; `[model+0xd4]` the truck's wheel/contact block (four entries
of 0x70 bytes at `+0x160` with a positive weight at `+0x1b4`); settings object `[model+0x120]` (0x260 bytes, `NemesisTruckPhysics`, registrar `0x82a2e0`, 5,730 bytes); the motion object of `[model]` (the truck's body) is
written through slots `+0x40` and `+0x44`; the tweaks `MaxOffCourse (25)`, `minoffCourse (2)` and `correctionAngVelScaler (0.5)` belong to the correction branch.

**The 47 settings [obs]** (`analysis/nemesis-truck-registry.tsv`, produced by `tools/vehicle/registry_extract.py` run on `0x82a2e0`, struct `ss/ss-vehicle/src/nemesis.rs`; group prefix `GameLogic/Nemesis/Nemesis/`):

| Group | Settings (offset) |
|---|---|
| `BasicPhysics` | `Mass` +0 [1, 3000], `Max steer angle(deg)` +4 [0, 35], `TopSpeed(MPH)` +8 [0, 200], curves `AccelerationVsSpeed` +0xc, `DecelerationVsSpeed` +0x54, `AccelMultiplierVsSteerAngle` +0x114, `SteerDamping` +0x15c [0, 1] |
| `Suspension` | `SpringK` +0x160, `SpringDamp` +0x164, `SpringLengthRear` +0x168, `SpringLengthFront` +0x16c, hard points Rear/Front Z +0x170/+0x174, Y +0x178/+0x17c, X +0x180/+0x184 |
| `Trailers/Pivots` | `TruckPivotPoint` X/Y/Z +0x188/+0x18c/+0x190, `TrailerPivotPoint` X/Y/Z +0x1b0/+0x1b4/+0x1b8 |
| `Trailers/RigidBody` | `Length`, `Width`, `Height` +0x1bc..+0x1c4, `Mass` +0x1c8, `COM` (vec3) +0x1a0, `LinearDamping` +0x1fc, `AngularDamping` +0x200, `TrailerMaxAngularVelocity` +0x204 |
| `Trailers/Suspension` | `SpringK` +0x208, `SpringDamp` +0x20c, `SpringLengthRear` +0x210, `SpringLengthFront` +0x214, `Trailer0HardPoint...` +0x1cc..+0x1e0, `Trailer1HardPoint...` +0x1e4..+0x1f8 (Z, Y, X; rear then front) |

**The update body [obs]** is ported in `truck.rs` and replayed bit for bit against the original bytes (§13.5); the block helpers `0x82fdd0`, `0x82fa50`, `0x830bd0` and the pose request `0xb13030` are not ported. The earlier skeleton reading (spring force per entry, gravity, bicycle model, off-course correction, acceleration curves along column 2, `TopSpeed` copied to `+0xd8`) was right in outline; the order, the conditions and the operand order are in §13.5.

## 9. Data flow

```mermaid
flowchart LR
    F["Configs/&lt;car&gt;.params"] --> L["0x8c3590 cache<br/>0x8da2e0 + 17 registrars"]
    L --> C["cfg 0x14e0 bytes<br/>18 sub-blocks"]
    C --> B["binder 0x8bd830"]
    B --> H["15 holders +<br/>4 wheels in vehicle 0x19a0"]
    I["controllers 0x8c4340<br/>veh+0x1758/59/1858"] --> U
    H --> U["0x8c1450 update"]
    P["Havok body state<br/>velocity, rotation, position"] --> U
    R["wheel rays 0x190c<br/>clearance 0x18d0.."] --> U
    U -->|"slot 0x58 / 0x54 force"| M["hkpBoxMotion"]
    U -->|"slot 0x40 / 0x44 velocity"| M
    U -->|"slot 0x5c torque"| M
    U -->|"0x6319d0 / 0x631a00 pose"| M
    M --> N["next Havok step"]
```

## 10. What a port must keep

1. The **order**: Havok step, wheel rays, car update, truck model, record.
2. **`f32` arithmetic with the original operand order** and the 2.2374146 mph constant.
3. The **quirks** that change behaviour: the double speed conversion in the brake curve, the reset that spares the third timer field, the half-open comparisons (`0.2 > x`, `x > 0`) written with the original operand order, the
   `veh+0x67c == 0x1d` gating, the 3 s rest and the 0.05 pedal threshold.
4. The tweak variables as **settings with the original initial values** (not hard-coded constants), because the original exposes them at run time.

## 11. Open questions and TODO

| # | Question | Where to look |
|--:|---|---|
| 1 | The mode state machine `0x8cd730` with its classifier `0x8c8e50` and the large handlers (13 KB, §13.6): structure and data flow measured, **the data file is identified (`Vehicles/CrashState/Generic.params`)**, **arithmetic since transcribed and replayed bit for bit (classifier `0x8c8e50`, dispatcher `0x8cd730`, handlers of states 1 to 26; §13.9, §13.10)**; `0x8bdbb0`'s callees `0x8d0940`, `0x8d0a20`; `0x8bf520`, `0x8bf170` (`0x8bd9e0`, `0x8d1010`, `0x8d1ce0` surface part, `0x8d1380` ported in §13.8) | the registrar `0x8d9b50` of the crash-state object and its per-state records |
| 2 | Truck update `0x7d4740`: ported (§13.5); still open: the block helpers `0x82fdd0`, `0x82fa50`, `0x830bd0`, the pose request `0xb13030` and where the trailer settings are read | the `[model+0xd4]` block (0x3a0+ bytes) |
| 3 | Meaning of `veh+0x67c` values (0x1d, 0x1a, ...) and of the controller queries `78f760` / `78f780` | the state object at `+0x670` (constructor `0x8cafb0`, helper `0x8c9270`) |
| 4 | Constructor value of absent settings | `0x8d9e20` |
| 5 | **Resolved [obs] (§13.8).** The slot order is the name table `0xd3c258` the registrar walks (`HANDLING_TRACK, WETTRACK, CONCRETE, WETCONCRETE, DIRT, SAND, METAL, WET_METAL, COBBLES, WOOD, WATER, NOT_DRIVEABLE`), **not** the alphabetical order of the file sections; the surface type of a triangle is the first word of the record `0xc1ad68 + 20 * material type`; slot 11 is NOT_DRIVEABLE (material types 13 to 22 and 24) | closed |
| 6 | **Resolved [obs] (§4.1, task R3).** `atan2` / `sin` / `cos` / `tan` / `f2xm1` against the x87: measured on the hardware, modelled by `ss-vehicle::x87`, 24,155 vectors | closed |
| 7 | **Partly resolved [obs] (§13.8).** `G = veh+0x1834` is row 1 of the ground frame built by `0x8be1d0`; `veh+0x14c`, `+0x150`, `+0x134`, `+0x138` are the drift holder's `+0x1c`, `+0x20`, `+0x04`, `+0x08`, `veh+0x124` the engine holder's `+0x24`, `veh+0x564` the steering holder's `+0x14`. Still open: `veh+0x548`, `veh+0x1924` and the first-read note below. Origin of `veh+0x558`, `veh+0x548`, `veh+0x1924`, `veh+0x14c`, `veh+0x564`, `veh+0x124`, `veh+0x134` as first posed: no store in 0x8b0000..0x8e0000 writes `veh+0x564`, `+0x6a4`, `+0x124`, `+0x134`, `+0x150` (the only stores found belong to the configuration object's initialiser `0x8d5500` or to the wheel sub-object constructor `0x8dbe50`); `veh+0x14c` is cleared by the collision; `veh+0x1924` is written by `0x8bcc1c`, `0x8bfb92`, `0x8bfc99`, `0x8c2f14` | writers outside the vehicle code (race manager, power plays) |
| 8 | Role of the input float `+0x38` (read as the gas by the low-speed block and the steering drag) and of the two timer floats `+0x0c`, `+0x14` | the input-state constructor `0x8d41b0`, the brake use of `+0x18` / `+0x38` |
| 9 | The BSS word `0xd97c64` (and `0xd97c44` of the collision): **resolved [inf]**, 0.0. Both sit 4 bytes after a 4-byte colour object (`0xd97c60`, `0xd97c40`, constructed by `0x40e2b0`, bytes +0..+3 only), have no tweak registration and exactly one reference (a read) in the whole image | closed |
| 10 | Writers of the contact fields read by the nudge and the collision code (`veh+0x30/0x31`, `+0x38..+0x50`, `+0x60`): **`0x8bf520`** (event list at `veh+0x10`, jump table over the event types 4 to 0x1f, calls `0x8bc1d0`, `0x8d0000`, `0x7d7cc0`) writes them; not ported | the chassis collision callback (docs/19) that builds the events |
| 12 | **Resolved [obs].** `0x8cd730`'s `this` is the state object at `veh+0x670`, not a wheel (§13.6); the three copied words land at `veh+0x6b8..0x6c0`. The wheel spin `wheel+0x48` is written only by the tyre routines (§13.2), `0x8bdef0`, the drift and the axle clamp | closed |
| 13 | **Resolved [obs].** The word `+0xe0` of the `Wheels` settings blocks is set to 1.0 (literal `0xba0b20`) by the group constructor `0x8e2650` (called for `cfg+0x910` and `cfg+0xae0` by `0x8d9e20`), is not registered by any registrar and is never written afterwards: the divisor is 1.0 for every car, the wheel rim speed cap is 80.45 rad/s | closed |
| 11 | **Resolved [obs].** The steering call receives the front mid-point first (local `esp+0xd0`) and the rear one second (`esp+0xc0`); the steering point (velocity at the front axle) is the first. The collision and the engine receive the rear one (`0x8bdbb0`, collision argument 2) | closed |
| 14 | `veh+0x12d` and `veh+0x12e` are the engine holder's bytes `+0x2d` (reversing) and `+0x2e` (engine cut); `veh+0x114` is its `+0x14` (divisor of the wheel speed, set from `veh+0x548` every update); `veh+0x108/0x10c/0x110` are its `+0x08/0x0c/0x10` outputs (§13.4). Initial value of `veh+0x548` and of the timers `veh+0x84/0x88/0x8c/0x90` | **[?]** the sim defaults to 1.0 and 99999.0 |
| 15 | **Resolved [obs] except one routine (§4.1).** The x87 results are modelled (hardware vectors); the CRT `acos` runs the SSE2 routine `0x765200` on a machine with SSE2 and returns a binary64; the port uses the correctly rounded value (the routine itself is not replayed) | the SSE2 `acos` table routine (`0x76521e`, constants at `0xc069b0..0xc08180`) |
| 17 | `veh+0x8` (the constructor's `!bl`, enabling the graphical-penetration push) and the cars that pass it; the constructor argument chain of `0x8c39a0` | **[?]** callers of `0x8c39a0` |
| 18 | Material type of a hit on a layer-19 collidable (`0x7a4970` / `0x7a4840`, reached when the owner's `+0xc` object has type byte 4) | **[?]** the keyframed props |
| 16 | What the tweaks `AOEOnTruckCollision/{CamShakeScale, AOEImpulse, RadiusProportion}` (BSS, 0.0 at start) are set to at run time | no data file of the archives extracted so far contains the names |

## 12. Checks and code

- [`specs/checks/check_vehicle_update.py`](../../specs/checks/check_vehicle_update.py): 121 assertions (order, bounds, call sequence, object layout, binder, truck chain, motion slots, curve evaluator, device flags, constants, instruction patterns of every transcribed function with its real end and `ret N`, byte fingerprints of 59 functions
  in `specs/data/vehicle-update-fingerprints.tsv`, float32 recomputation of the test examples, the Nemesis registrar against its table, generated settings in sync, the golden vectors against the interpreter, the absence of a gearbox, the wheel settings word `+0xe0`, the BSS words). About 5 minutes.
- [`specs/checks/check_r3_fidelity.py`](../../specs/checks/check_r3_fidelity.py): 26 assertions for §4.1 and §13.11 (the trig sites and the two paths of the CRT `acos`, the integration step `0x655040`, the proximity pass, the debris accumulator, the spark gate, the box callbacks, the golden files `motionstep`, `debris`, `proximity`, the 24,155 hardware vectors, `cargo test` of `ss-vehicle` and `ss-physics`, wasm32). Tools: `tools/vehicle/x87_golden.c` (hardware vector generator, `gcc -O1 x87_golden.c -lm`), `golden_motion.py`, `golden_remainder.py`; the Rust side is `ss/ss-vehicle/src/x87.rs` (125 lib tests now).
- Crate `ss/ss-vehicle` (pure, `#![forbid(unsafe_code)]`, builds for `wasm32-unknown-unknown`): `curve`, `params` (lookup trait), `settings` (generated by `tools/vehicle/gen_settings.py`: 18 structs, 227 registry entries), `motion`, `kinematics`, `gates`, `ground`, `high_speed`, `catchup`, `input_timer`, `weight_transfer`, `aero`, `brake`, `in_air`, `rest`,
  `spring`, `body_roll`, `low_speed`, `steering`, `drift`, `wheel`, `nemesis` (truck settings), `interface` (rigid-body traits, `SimpleBody`), from phase C `collision`, `tyre`, `drive`, `engine`, `truck`, `sim`, and from phase D `suspension`, `snapshot`, `handling`, `hung_up`, `draft`, `area_effect`, `greased_wall` (§13.8); 95 unit tests (hand-computed values and golden replays) and 2 data tests (all 71 files load, 54 complete). The second check [`check_vehicle_suspension.py`](../../specs/checks/check_vehicle_suspension.py) locks phase D.
- Tools: `tools/vehicle/disasm.py` (section-aware reader; refuses BSS), `symx.py` (straight-line symbolic transcription; its x87 stack handling is unreliable around `fxch`/`faddp`, use `ssa.py`), `ssa.py`, `emu.py`, `vmem.py` (vehicle memory image for the interpreter), `golden.py`, `xref_settings.py`, `globals.py`, `refs.py`, `gen_settings.py`.

## 13. Phase C: collision, tyre model, drive, engine, truck, assembly

**Method.** Three tools, all working on the bytes of the executable on disk (no process, no protection involved), turned a 22 KB reading job into something that can be checked:
`tools/vehicle/emu.py` interprets the x86 / SSE scalar / x87 subset the vehicle code uses (single-precision rounding after every operation, the 24-bit precision of section 4.1; motion-slot calls run the real `hkpBoxMotion` functions);
`tools/vehicle/ssa.py` runs the same interpreter on symbolic values and prints a function (or a path through it) as SSA lines in the operand order of the code (used for `0x644f60`, `0x644ce0`, `0x6450c0` and the truck contact loop);
`tools/vehicle/golden.py` feeds each large function random inputs and stores inputs and outputs in `specs/data/vehicle-golden-<name>.tsv` (collision 80 cases, drive 60, engine 120, truck 120). The Rust tests replay those files **bit for bit**
(`f32` equality, no tolerance); the check re-generates the files and fails when they differ. The deviations of the interpreter from the executable are `acos`/`sin`/`cos`/`atan2`/`tan`/`f2xm1`, taken from libm in binary64 and left unrounded on the stack (the hardware leaves 64 bits: a difference in about 2^-29 of the roundings; the Rust port uses `x87.rs`, which matches the hardware vectors, section 4.1) and the CRT `acos`, hooked to the binary64 value of the SSE2 path (question 15).

**Integer flags of the interpreter.** The integer group of `emu.py` (`add sub cmp adc sbb and or xor test neg not inc dec shl shr sar rol ror rcl rcr mul imul div idiv bt bts btr btc`, `cmovcc`, `setcc`, `lahf`, `sahf`) sets CF, PF, AF, ZF, SF and OF as the hardware does at 8, 16 and 32 bits; flags the manual calls undefined (AF after a logic instruction or a shift, OF of a shift by more than one, the flags after `mul` and `div`) are left unchanged. Until task F42 `neg` left every flag alone, `adc`/`sbb`/`inc`/`dec` never set OF, shifts cleared CF and OF and changed the flags on a count of zero, `imul` set no flag and `mul`, rotates, `bt`, `cmovcc` and `sahf` halted the interpreter; `0x7d5290` therefore always returned 7 (mistake 944). `tools/vehicle/test_emu_flags.py` runs each instruction both in the interpreter and natively on the host CPU (a throw-away executable stub, register forms, edge and random values) and compares registers and defined flags; every golden generator that uses `emu.py` regenerated the committed files unchanged afterwards.

### 13.1 Collision response `0x8d2720` (`collision.rs`) **[obs]**

`this = veh+0x59c` (settings `Collision`, `cfg+0x12a0`), nine stack arguments: vehicle, rear and front mid-points (the locals at `esp+0xc0` and `esp+0xd0` of the update), **`fwd_mph`** (the signed forward-speed slot that the brake also receives), `max(0, -veh+0x14c)`, `veh+0x150`, the catch-up state `veh+0x8c8`, the catch-up flag, `dt`.
Holder fields: `+0x08/0x0c/0x10` hit counters of the light/medium/heavy object classes, `+0x14..0x1c` cleared, `+0x20..0x28` accumulated effect, `+0x2c..0x34` last clamped ratio, `+0x38` timer between area-of-effect events (constructor `0x8d26d0`: -1.0).

1. **Speed loss and yaw correction**, only when `veh+0x67c == 0x1d`, four wheels on the ground and `fwd_mph > MinSpeedToApplySpeedLossAndYawCorrection`. When a hit byte is set (`veh+0x30` world, `veh+0x31` car) and (`g > 4.0` or `veh+0x150 < 2.0`):
   `m = min(|fwd|, FrictionSpeedLossPerSecond(|fwd|))`, `X = -(sign(fwd) * (m * 0.44694445))`, the vector `col2 * X` (times the catch-up friction when the flag is set) goes through `0x8bdef0` (force `v * mass` plus the wheel spin increments).
   The yaw part runs while `TimeToApplyYawCorrectionOnCarCollisions > veh+0x88` (strength 1.0) or `TimeToApplyYawCorrectionOnWorldCollisions > veh+0x90` (strength `UndersteerOnWorldCollisions`): with `inv = 1/|rear - front|`, `fwd = col2 . v`,
   `target = (-(((UndersteerOnWorldCollisions * fwd) * inv) * steering_angle)) * strength`, `yaw = col1 . w`; when the hit side matches the sign of the yaw rate (`yaw > 0` and `veh+0x30`, or `yaw < 0` and `veh+0x31`) the target becomes `-(sign(yaw) * [0xd97c44])` (0.0, question 9),
   `veh+0x138` receives it and `veh+0x14c` is cleared; the angular velocity is then moved along `col1` by `target - yaw` unless `yaw * target > 0`, `|yaw| > |target|` and the hit side does not match.
2. **First hit** (`veh+0x1758 == 0`, `veh+0x88 == 0.0` and the holder timer is -1.0): the timer becomes 0, the linear velocity is multiplied by `DampingOnNemesisCollision`, and one **area-of-effect event** is queued by `0x8284b0` on the global manager `[0xd70f58]`
   (32 records of 60 bytes at `+0xd80`, count at `+0x1500`): slot, the constants 1, 1.0, 0.0, 0.0, 0, `CamShakeTime` (2.5), `CamShakeScale`, `AOEImpulse` (negated when the car is more than 1 m from the hit plane `veh+0x64`/`veh+0x74`), `RadiusProportion`, and the point `veh+0x175c + col0`.
   The three tweaks `CamShakeScale`, `AOEImpulse`, `RadiusProportion` are BSS words (0.0 at start) **[inf]**. The timer then runs up to `MinTimeBetweenTruckAOEs` (0.8) and re-arms.
3. On the very first update (`veh+0x2c == 0`) an upward velocity is clamped to zero; with `veh+4 == 1`, `veh+0x84 == 0`, `veh+0x90 == 0` and the global getter `0x791be0` equal to 3 the pair `veh+0x1860 = 0`, `veh+0x185c = 1` is set (the getter reads `.data` `0xd36ee8`, 6 in the file).
4. **Object collisions**: for each class with a positive counter, `ratio = clamp(effect / {Light,Medium,Heavy}ObjectEffectForFullDeceleration, 0, 1)` and `0x8be060(-((SpeedToMaxDecelerationCurve(speed_mph) * 0.44694445) * ratio), dt)` (a force-and-spin along `col2`); counters and effects are cleared. A car in the scripted mode (`0x8beae0`) loses all velocity while `veh+0x88 < 0.5`.

### 13.2 The tyre model `0x8ce010` and `0x8ce780` (`tyre.rs`) **[obs]**

The routines operate on a wheel object (0x390 bytes, constructor `0x8cda00`) and the `Wheels` settings of its axle (`cfg+0xae0` front, `cfg+0x910` rear). Fields: `+0x00` contact point projected on the plane through the centre of mass perpendicular to the body's up axis, `+0x10`/`+0x20` rolling and lateral directions
in world space, `+0x30` ground normal, `+0x44` angle, `+0x48` **spin rate**, `+0x4c`/`+0x50` effective masses along lateral and rolling directions, `+0x54` their series combination with the wheel inertia, `+0x58` inertia (+150 while braking hard), `+0x5c` slip ratio, `+0x60` slip angle over 90 degrees,
`+0x64` rim speed minus ground speed, `+0x68` lateral ground speed, `+0x6c`/`+0x70` grip from the slip curves, `+0x74`/`+0x78` impulses accumulated over the sub-steps, `+0x7c`/`+0x80` per-sub-step ceilings, `+0x84` extra spin (low-speed block), `+0x88` friction circle clipped, `+0x89` grounded, `+0x8c`/`+0x90` force ceilings.

**`0x8ce010` (forces for the update).** With `u = col1`, `d = P - com`, `t = u . d`: contact `Pp = P - u * t`, point velocity `vp = v + w x (Pp - com)`; rolling direction = `row2` of the wheel basis (identity for rear wheels, the steered matrix `quat_to_matrix(axis_angle(up, veh+0x1724))`
for front wheels) times the body rotation, lateral direction = `row0` likewise. Effective mass along `n` at `r`: `1 / (n . ((I^-1 (r x n)) x r) + inverse mass)` (`0x8d5130`, the inverse inertia in world space from motion slot `+0x28`). Spin: `spin0 = (WheelInertia + m_long) * ((drive / E0) * dt) + spin`,
then reduced in magnitude by `min(|spin0|, (brake / E0) * dt)`. Slip: `s_long = dir_long . vp`; `slip_ratio = min(|(E0 * spin - s_long) / s_long|, 1)` when `s_long > 0.05`, else 0; slip angle `acos(min(|dir_long . vp/|vp||, 1)) * 57.2958 / 90`. Grip: `grip_long = LongSlipRatioToGripCurve(slip_ratio) * modifier`,
`grip_lat = LatSlipAngleToGripCurve(slip_angle) * modifier` (times 0.1 when the car slides into a wall). Down-force factor `DF = DriftAngleToDownforceScale(skid) * SpeedToFrictionDownforceFactorCurve(speed_mph) + 1`; `L1 = VerticalLoadToLateralForce(load) * DF`; ceilings
`+0x7c = L1 * DF * grip_lat`, `+0x80 = L1 * DF * grip_long`; force ceilings `+0x8c = ((mass * LongAdhesiveLimit) * DF) * 9.81`, `+0x90 = (((mass * LatAdhesiveLimit) * DF) * a7) * 9.81` (`a7` = `veh+0x134` for rear wheels, 1.0 for front wheels). `E0` is the settings word of question 13, 1.0.

**`0x8ce780` (one friction sub-step, `frac = i / n`).** Recomputes `vp` and the two slip speeds, adds `eff_mass * |slip| / dt` to the accumulators, clamps them to `ceiling * frac`, divides by the force ceilings and, when `a^2 + b^2 > 1`, scales both back onto the unit circle (flag `+0x88`);
the change of the accumulators gives a rolling impulse (sign of the slip) that also reduces the spin by `((impulse / inertia) * dt) / E0`, and a lateral impulse (sign of the lateral speed); the sum, with its component along the ground normal removed, is applied at the contact point by motion slot `+0x4c`.

### 13.3 Drive `0x8bff30` (`drive.rs`) **[obs]**

Not a torque formula: with `veh+0x1854 > 0` it computes the sliding flag (`veh+0x1c > 0` and a hit byte against the lateral velocity), the rear and front drive terms `((veh+0x10c + veh+0x108) * veh+0x110) * RearWheelPower` and `(FrontWheelPower * veh+0x110) * veh+0x108`, calls the tyre routine for wheels 3, 2, 0, 1
(brake terms `veh+0x160` rear and `veh+0x164` front, which are the brake state's two shares; loads `veh+0xc0 + 4k` from the weight transfer; handling modifier times `veh+0x6a4`), then runs `n = .data 0xd48708 = 2` friction sub-steps over the four wheels and clamps the spins of the two wheels of an axle
to +-1.0 (`.data 0xd48704`) around their mean. Always, last, it copies the ground flags `veh+0x18a6 + k` into `wheel+0x89` and integrates the wheel rotations (`0x8cdaa0`, divisor 1.0).

### 13.4 Engine `0x8bdbb0` -> `0x8d0af0`, `0x8d0530`, `0x8d0720` (`engine.rs`) **[obs]**

The engine holder is the block of the vehicle at `+0x100` (first dword: `Engine` settings). **There is no gearbox**: `AccelerationVsSpeed`, `SkidAccelerationVsSpeed`, `EngineBrakingVsSpeed` and `ReversingVsSpeed` are speed-to-acceleration curves; the `gear`/`transmission`/`clutch` strings of the image are Havok vehicle-kit reflection data **[inf]**.
`0x8bdbb0` gathers the arguments (forward speed `col2 . v`, mean rear wheel spin times `E0 * 0.5`, lateral speed of the rear mid-point, mean rear slip speed, the `max(0, -veh+0x14c)` gate, `veh+0x1890`, `veh+0x8c`, a flag `veh+0x1924 > 2.0 && state == 0x1d`).
`0x8d0af0`: `x = (rear_wheel_speed * 2.2374146) / holder+0x14`; acceleration curve at `x`, blended towards the skid curve by `RearSlipToApplySkidAccelCurve(|lateral|)` when steering and lateral speed agree and both `veh+0x8c` and `veh+0x1890` are at least 2 s;
engine braking `-(sign(v) * EngineBrakingVsSpeed(|x|))`; reversing is entered when gas and speed are below 0.05 with the brake pedal above 0.1 and then uses `-ReversingVsSpeed` driven by the brake pedal; output `holder+0x08 = (pedal >= 0.2 ? accel * min(1, (pedal - 0.2) / 0.8) : min(1, 1 - pedal / 0.2) * braking) * 0.44694445`;
traction factor `holder+0x10 = 1.0`, replaced by the stabilising curve in the first seconds after a drift exit, a collision or a landing, and capped by `StandardDrivingWheelSpinTractionControlCurve` while the gate is positive; the output is zeroed when the engine is cut or while the brake pedal is above 0.1, the wheel is turned and the car is above 5 mph.
`0x8d0530` is the hammer-on assist (full gas with the wheel turned beyond 0.7 for `TimeToHammerOn`: engine torque `holder+0x0c` and a yaw torque `-(((1 - min(1, |yaw| / 2)) * HammerOnYawTorque) * steering)` along `col1`), `0x8d0720` the gas turning torque (ramp `Increment` while steering beyond 0.9 under `GasThreshold`,
then a torque along `col1` scaled by the ramp, the gas above the threshold and the sign of the yaw rate, until `MaxYaw`; the ramp decays by `Decrement`).

### 13.5 Nemesis truck update `0x7d4740` (`truck.rs`) **[obs]**

The function is 2,886 bytes (`functions.tsv` stops at 2,880, before the final `mov esp, ebp; pop ebp; ret 4`). Per contact entry of the block (`block+0x160 + 0x70 k`, weight at `+0x1b4`): `t0 = weight * dt`, the body velocity gains `force * (t0 / mass)`, and an angular term `(frame . body) (P x A)` with `P = -block[0x50 + 0x10 k]`, `A = -(entry+0x170) * t0` is added to the block accumulator `block+0x3a0`
(the 3x3 product of the truck frame at `model+0xe0` with the body rotation was lifted by `ssa.py`). Then: velocity copy `model+0x20` with gravity (`-(mass * 9.81 * dt) / mass` on y, `* 0.0` on the other lanes, keeping the original rounding), speed, distance accumulator, and, unless `model+0x7d` is set and `model+0x7e` clear, the steering block: target angle `-(Max steer angle * input)`, damped by `SteerDamping`;
bicycle yaw rate `sin(angle) * speed / wheelbase` along `col1`; above 5 m/s the off-course correction (angle between velocity and heading above `minoffCourse`, scaled by `MaxOffCourse` and `correctionAngVelScaler`, flipped by the lateral side); angular velocity = yaw + correction + block accumulator; centripetal term `speed^2 * mass / R` along `col0` when `|angle| > 0.001 rad`;
acceleration `(throttle * AccelerationVsSpeed(mph) * [AccelMultiplierVsSteerAngle(|angle|) above 35 mph]) - brake * DecelerationVsSpeed(mph)` along `col2`. Velocity and angular velocity are written only when the body's motion type (`body+0xd8`) is not 7 (keyframed). The tail stores the previous orientation rows and position and asks for the pose update `0xb13030(position, orientation, 1/dt, model+4)`
and `0x830bd0(dt)` on up to four children at `model+0x110`; the Rust function returns that request. Not ported: the block helpers `0x82fdd0` (1,515 bytes), `0x82fa50` (163), `0x830bd0` (443) and `0xb13030` (565).

### 13.6 The mode state machine and its classifier **[obs structure, ? arithmetic]**

`0x8c0e30` (step 5) and `0x8cd730` are the machine that decides what the vehicle *is* at the moment (state `0x1d` normal driving; other values are crash, recovery and scripted states chosen by flags such as `veh+0x185c`, `veh+0x1864..0x1867`, `veh+0x1860`, `veh+0x1874`). Its classifier `0x8c8e50` (1,042 bytes, `ret 4`) is a **weighted random choice**: for each of the 0x1c candidate states
it takes a weight from a table (0xb4-byte records starting at `owner+0x59c`), zeroes it when the speed, the heading angle (`acos` of the direction cosine between the velocity and the heading, from `ctx+0x74..0x7c`) or the kind do not fit the record's ranges, normalises the weights to a sum of 1, clamps the running sum to [0, 1] and picks the first state whose cumulative weight
exceeds a random number from the generator object at `0xd48974` (`0x576540`); with all weights zero it logs an error (format `0xc36bc0`, `0x7d8120`) and returns 0. The handlers (13,248 bytes) read the per-state records and the owner's steering words. They are not transcribed: the owner pointer is set by the binder `0x8bd830` (`call 0x87de20` = `[this] = arg` on `veh+0x670`) from its third argument, which `0x8c30a0` reads from `[holder+0x15c]`, a field of the object that also caches the configurations (`[holder+0x100]`, `0x8c3590`); so the 0x1e records of 0xb4 bytes are manager-wide data, **not** the vehicle `.params` files. **Identified (phase D) [obs]:** the manager constructor `0x8c3120` stores at `holder+0x15c` a 0x23d0-byte object built by `0x8d9cf0`, which runs its registrar `0x8d9b50` and loads the data file `Resident(noassert)|Vehicles/CrashState/Generic.params` (format `%sGeneric.params`, error text `Couldn't find crash state generic file`; hash `59d7379a`, 113,427 bytes, 2,806 lines, 31 top-level sections: the 28 crash motions that the classifier chooses among (`Backward flip`, `Forward flip`, `Collision roll` / `corner roll` / `yaw and slide` / `yaw then roll` 1 to 3, `Explosion ...` 1 to 3, `HeadOn`, `HeadOnAndYaw`, `Crushed`, `Drone takedown`, `Simple`; each with scalars such as `Launch angle`, `Launch speed`, `Initial flip revs` and ramps `AngularDamping`, `ExtraDownAcceleration`, `Friction`, `RevLimits`), a `Common` section and the two `Selection - AI` / `Selection - Human` tables). The handlers are the data-driven crash and recovery motions. Consequence for the port: `sim::Hooks::mode_machine` is the plug point; with no hook the vehicle stays in state `0x1d`.

### 13.7 Assembly `VehicleSim` (`sim.rs`) **[obs order, inf plumbing]**

`VehicleSim::step(body, rays, dt, flag)` runs the 27 steps of section 5 in order over a `CarBody` (`RigidBodyView + RigidBodyCommands + InertiaView` plus the force-and-spin routine `0x8bdef0`), applying every command at once so that later steps read the live body, exactly as the original re-reads `body+0x1a0`.
`interface::SimpleBody` is a faithful stand-in for the `hkpBoxMotion` slots (`+0x40`, `+0x44`, `+0x4c`, `+0x50`, `+0x54`, `+0x58`, `+0x5c`, `+0x28`: their operand order was lifted from the executable and is replayed by the golden tests). Unported pieces are named by address in the `Hooks` trait (`0x8bf520`, `0x8bf170`, `0x8bf2f0`, `0x8c0e30`, `0x8d1010`, `0x8bd9e0`, `0x8d1ce0`, `0x8d1380`, `0x8d0290`, the rest of `0x8be590` and `0x8bfd60`)
and do nothing by default; the fields they would write are plain data in `Fields`. The kinematic snapshot of `veh+0x175c..` is read from the live body (**[inf]**, `0x8be590` is not lifted). Tests (hand-computed): lateral gravity followed by the idle sticky stop and the four grip sticks, the 3 s freeze, the in-air tilt, full gas turning the rear wheels, bit-identical repeated runs.
Wheel half of `0x8bdef0`: the steering drag, the drift maintain vector and the collision go through a wrapper (`Wheeled`) that applies the force to the body and adds `((dir . v) / E0) * dt` to the four spins, front pair with wheel 0's rolling direction, rear pair with wheel 2's (hand-tested). The steering nudge runs before the drag, as in `0x8d38e0`, and
applies velocity, angular velocity, position (`origin + col0 * p`) and orientation (`quat_mul(q, axis_angle_quat(col1, angle))`, `0x667af0` / `0x61f960` / `0x631a00`); the rest freeze saves the pose and writes it back while held; step 23 advances the nudge timers `veh+0x38` / `veh+0x3c`.
Known deviations of the assembly after phase D: (a) the origin's w lane cannot be read through the trait (0 is passed to `set_position`); (b) the per-axle spin averages of step 10 feed nothing (the brake receives none in the port); (c) `Fields` defaults for the constructor-zeroed timers are guesses (question 14); (d) the world centre of mass `veh+0x176c` (`0x8bc000`), the chassis holder `0x8cf9d0` and the quaternion `veh+0x17ac` of `0x8be590` are not ported; (e) after phase F the mode machine with all eight handlers, `0x8bf520` and the chassis callback (§13.10) run; the pieces that need other cars or the Havok contact properties are missing; `0x8bf170` runs (`dicking_about`) with the race-table byte as an input. The former deviations (b) snapshot and ray fields from the live body, (e) the missing adapter and (f) the unlocated owner of `[veh+0x670]` are closed: `VehicleSim::step` now takes the hits of the suspension rays and runs `0x8bd9e0` and `0x8be590` itself, `ss-driving` implements `CarBody`, and the owner is the crash-state object of §13.6.

### 13.8 Phase D: the suspension, the snapshot and the small hooks (`suspension.rs`, `snapshot.rs`, `handling.rs`, `hung_up.rs`, `draft.rs`, `area_effect.rs`, `greased_wall.rs`) **[obs]**

**Method as in §13**: each function is run on random inputs through `tools/vehicle/emu.py` (new instructions `sbb` / `adc`), the inputs and every output are stored in `specs/data/vehicle-golden-<name>.tsv` (`suspension` 80 cases, `snapshot` 100, `clearance` 80, `hungup` 80, `draft` 80, `areaeffect` 100, `greasedwall` 100; generators in `tools/vehicle/golden_susp.py`) and the Rust tests compare **bit for bit**. All seven passed at the first run of the Rust code, which was written from the disassembly; the generators were widened where the first run left a branch uncovered (the flat-ground branch of the suspension, the greased wall's firing condition).

**Suspension unit `0x8bd9e0`** (this = vehicle; holder `H = veh+0x170`, constructor `0x8c4d10`, settings `Suspension` at `[H+0x1c0]`). Order: `0x8c5c60(&veh+0x18a6, &veh+0x1854, veh)` then `0x8c5630(veh+0x500, body, flag, dt)` with `flag = (veh+0x186c == 2 || == 4)`, then for the four wheels the copy of the material type and surface of the contact record into `veh+0x18e0` / `veh+0x18f0` and the penetration `0x8c5a30(k, veh+0x84c)`; if `veh+0x67c == 0x1d`, `veh+8 != 0` and the byte `0xd486c4` (1 in the file), the body's position is moved by `col1 * min(max penetration, 0.2)` through `0x6319d0`. The holder (layout in the header of `suspension.rs`): per wheel a 0x70-byte contact record at `H+0x70k` (position, normal, direction, start, end, length, compression speed, `-1/cos`, material, surface, last shape key, owner flag, kind), the world starts / ends / directions at `H+0x1d0 / 0x250 / 0x2b0`, the body-frame starts at `H+0x210`, the lengths at `H+0x290`, the bottomed-out bytes at `H+0x2a0`, the normal copies at `H+0x2f0` and the velocities of the ray starts at `H+0x330` (all 4 x vec4 unless noted).

- `0x8c5400` + `0x8c4da0` (default branch, the byte `0xd97b28` is 0 in the image): body-frame start = wheel centre of the `.rdata` with y gained by the spring length (`0x8e1cc0`) and lowered by `Ride height adjustment`; world start = frame * point + origin (`0x65f790`, order `((c2 z + c1 y) + c0 x) + o`), direction = frame * (0, -1, 0) (`0x65f850`), end = direction * (radius + spring length) + start. `0x8c5170` gives the box of the 8 points (the phantom's box via `0x6300d0`).
- `0x8c5c60`: for each wheel, `hit = body != 0 && 1.0 > fraction` of the entry (stride 0x60: normal at +0, fraction +0x10, shape keys +0x20, collidable +0x50) and the enable byte `veh+0x18aa+k` (1 from the constructors); `kind` from the collidable's layer (9: environment, 0x13: keyframed, else other); distance `(spring + radius) * fraction`, position `start + direction * distance`, length `distance - radius` clamped to `[Min, Max]` (the `bottomed` byte is `length == Min`); material by the mesh table lookup `(key & 0x7fffffff) >> (32 - shift)` for layer 9 (default 0x19 without a record), 1 for kind 0; surface from `0x7d7040`; a hit whose normal.y is under `0xd487a8` (0.35) or whose `|dir . normal|` is under `Suspension+0x188` becomes a miss (`0x8c5540`: position = end, normal = -direction, length = Max, speed 0, `-1/cos` = 1); an accepted hit sets `veh+0x18a6+k` and counts into `veh+0x1854`; with `cos >= -RaycastNormalClippingAngle` the speed is 0 and the factor `1 / clip`, otherwise the speed is `((vA - vB) . n) * (-1 / cos)` with `vA`, `vB` the velocities of the contact position on the car and on the hit body (`v + w x (p - com)`).
- `0x8c5630`: see `docs/36` section 5 for the formula; the impulse point is the ray **start**; the loop also stores the velocity of each start (`v + w x (start - com)`) at `H+0x330`.
- `0x8c5a30(k, roll matrix)`: `max(0, ((spring - length) - y') - MaxGraphicalSuspensionLengths)` with `y' = (M[2][1] z + M[0][1] x) + M[1][1] * 0` of the body-frame start and the body-roll matrix `veh+0x84c`.

**Kinematic snapshot `0x8be590`** (`snapshot.rs`): copies origin, columns and velocities into `veh+0x175c..` (keeping the previous velocities at `+0x17dc` / `+0x17ec`), speed `+0x17fc = sqrt((x^2 + y^2) + z^2)`, the **ground frame** `0x8be1d0` (row 1 = the normal of the grounded wheel whose `direction . normal` is largest, above -9.99; row 2 = column 2, or column 1 times the sign of its dot with the velocity when column 2 is shorter than 1e-3, normalised; row 0 = row 1 x row 2, written only when a wheel is on the ground), the local velocity `M v`, its unit direction, the heading angle `acos(clamp(direction.x))` above 0.1 m^2/s^2, and the ground-state tail. **This is the writer of `G = veh+0x1834` (question 7).**

**Clearance `0x8bfd60` second half** (`ground.rs`): `veh+0x18d0 + 4k` = 0 when the suspension entry has a body, else `|(to - from) * fraction| - radius` for a hit of the long job (also added to `veh+0x1900`, never cleared during play), else 50.0.

**Hooks.** `0x8bf2f0` (hung-up timer), `0x8d1380` (draft machine: states 0 to 3, the vector `+0x18..` comes from the proximity pass `0x8d1510`), `0x8d1010` (area-of-effect: a steering kick `-(gas * steer * dt)` added to the drift yaw rate `veh+0x138` while the kick timer `+0x2c` runs, a one-shot yaw at `+0x30`, a sideways impulse along `direction` with its component along column 2 removed), `0x8d0290` -> `0x8cfe60` (**greased wall**: with speed under `Chassis/GreasedWall/MaxSpeed`, `|steer| > MinSteer`, `|gas| > MinThrottle`, no brake pedal, `veh+0x1c > 0` and four wheels down, a torque `G * (TorqueMagnitude * 150000) * sign(-steer)` over `dt` through motion slot `+0x5c`), and `0x8d1ce0` (surface part: the per-wheel modifier is `Friction` of the surface slot, 0 in the air; the box states `0x8d1700` / `0x8d1b10` are not ported).

**Several "vehicle fields" are holder members** (the first assembly fed them as free zeros): `veh+0x134` is the drift holder's `+0x04` (set to 1.0 every update; the tyre's rear friction ceiling multiplier `a7`: 0 gave a division by zero), `veh+0x14c` / `+0x150` its `+0x1c` / `+0x20` (the drift timer and its copy), `veh+0x138` its `+0x08` (the yaw rate), `veh+0x124` the engine holder's `+0x24` (extra steering grip), `veh+0x564` the steering holder's `+0x14` (skid angle), `veh+0x6a4` the mode-state object's `+0x34`.

**Not ported, with the reason.** `0x8bf520` (1,541 bytes) is the contact-event processing: it walks the list at `veh+0x10` that the chassis collision callback fills and sets the hit bytes, contact vectors and the crash trigger kind; it needs the callback's record layout, which `ss-physics` would have to produce. `0x8bf170` reads a race-wide per-slot table (`[slot * 0x1a00 + veh+0x188c + 0x12430]`). `0x8d1700` / `0x8d1b10` run for the acceleration and slow-down boxes of the power plays. `0x8d1510` needs other cars.

### 13.9 Phase E: the mode state machine, its classifier and step 5 (`crash_state.rs`, `crash_ctx.rs`, `crash_classify.rs`, `crash_machine.rs`, `crash_step.rs`) **[obs]**

**Data.** The registrar `0x8d9b50` was run on the executable bytes (`tools/vehicle/crash_registry.py`, the registration primitives replaced by recorders) and gives 2,289 settings with their offsets in the 0x23d0-byte crash-state object (`analysis/crash-state-registry.tsv`); the constructor `0x8d5500` run the same way gives the default image (`analysis/crash-state-defaults.tsv`, 1,636 non-zero words). `specs/checks/check_crash_state_registry.py` matches the registry against `Vehicles/CrashState/Generic.params` in both directions (every registered name has a file line with the same range; the file lines the code never registers are the whole `HeadOnAndYaw` section, the `Head-on and yaw` column of the selection tables and 7 `Crushed` lines). Layout: two selection tables (Human at `+0x000`, AI at `+0x2a0`; 6 kinds x 28 states of weights, row stride 0x70; the state and kind names come from the enum maps `0xd54158` and `0xd54118`), the `Common` block at `+0x540`, 27 per-state records of 0xb4 bytes at `0x59c + 0xb4 s` (six ramps, restitution, speed cap and deceleration at `+0x98` / `+0x9c`, trigger window `+0xa0..+0xac`, hit-kind bytes `+0xb0` glancing, `+0xb1` head-on, `+0xb2` corner) and a per-state extension (stride 0x48 for the yaw and roll families from `0x18f4`, 0x68 for the flips from `0x183c`, fixed addresses for the drone `0x2384` and the crushed state `0x23a0`). A ramp is `{initial, final, hold, change}` (`0x8d5290`; the vector form `0x8d5410` is three of them).

**Classifier `0x8c8e50`.** For a collision (context kind 2) it first runs the corner test `0x8c85c0` (three rays ahead of the chassis, minimum angle to the surface normal per ray), picks glancing (0) or head-on (1) from `cos(Common/Glancing collision minimum look-normal angle)` against the body's forward axis and the impact direction, and computes the collision speed `-(a - b) . direction` in mph. Then for each of the 28 states: weight from the table row `kind` (+6 for non-human cars), zeroed when the speed fraction (`|v| / HighSpeedEffects/mHighSpeedMPH`) is under the record's minimum or above its maximum (the maximum only when below 0.99), when the collision speed leaves the record's window, when the hit-kind byte is clear, when a corner was detected and the record does not allow corners, or (states 22 to 24) when no corner was detected. The weights are normalised to cumulative sums clamped to [0, 1], the last positive entry is forced to 1.0 and the draw `rng(0.999)` picks the first cumulative value above it; all weights zero returns state 0 (and logs). The generator at `0xd48974` is a congruential generator (`state = ((hi(a) lo(b) + hi(b) lo(a)) << 15 & ~0x7fff) + lo(a) lo(b) + 1 & 0x3fffffff`, result `state * scale * 2^-30`); **its only reference in the code is the classifier** and its seed `0x075bcd15`, multiplier `0x01df5e0d` are static data **[inf]** (no writer found; the first crash of a process therefore draws a fixed number).

**Dispatcher `0x8cd730`** (`crash_machine::update`): from state `0x1d` and a context kind other than 7 it classifies and stores kind and state (kind 1 also stores the explosion point); from any state but `0x1a` a kind-3 context forces the crushed state `0x1a`. Outside `0x1d` and `0x1b` every update then applies the record's ramps to the body: wheel-friction scale and friction (`+0x34`, `+0x58`), the centre of mass moving from the context start to `Common/Centre of mass` (or the shape box centre with the ground-axes flag) over `Common/Centre of mass change time` (`0x8c9fb0`), the extra downward acceleration after its delay (`0x8ca0d0`), the angular damping with the rev limits (`0x8ca1b0`: local angular velocity clamped to `limit * 2 pi`, damped by `min(1, ramp * dt * 60)`) and the linear damping with the speed cap and the deceleration once the cap was exceeded on entry (`0x8ca670`), the in-air upward damping, and the two timers. The handlers ported so far: state 1 `0x8c8200`, state `0x1a` `0x8c8370`, states 2 to 7 `0x8c9380` (yaw and slide: scaled angular velocity, a yaw spin towards `Initial yaw revs` signed by the side of the hit, a sideways impulse of `Slide speed`, then a maintained yaw while the car stays within an angle of the ground normal), states 14 and 15 `0x8cb880` (flips: flip and roll spins after their delays, a launch impulse along the up vector tipped by `90 - Launch angle`, both spins maintained by the shared helper `0x8cabf0`), state 25 `0x8c9b00` (drone takedown: shove along the drone's lateral axis, yaw spin, deceleration). The handlers of states 8 to 13, 16 to 21 and 22 to 24 are ported in phase F (§13.10).

**Step 5 `0x8c0e30`** (`crash_step::mode_step`, `VehicleSim::step_with_mode`): the horizontal-up crash detection (byte `veh+0x1864` set when a hit is under 2 s old, the up vector's y is under 0.8, or 0.95 under 5 mph, no wheel is down and the car is not scripted), the choice of the context kind from the flags (`veh+0x1759`, `0x185c`, `0x1860`, `0x1864`..`0x1867`, `0x1874`, `0x1878` and the game-object byte), the context record, the machine, then `0x8bbf00` (chassis damping and centre of mass in normal driving, zero damping and the machine's centre of mass otherwise), the area-of-effect reset `0x8d0e60`, and the ground state forced to 5 outside normal driving. The kinematic recompute behind the byte `0xd97a38` is dead (the byte is read once and never written). Fourth lanes of the context vectors (`ctx+0x0c`, `+0x1c`, ..., the explosion point) are stack words that nothing writes; the port uses 0 **[?]**.

**Contact wiring.** `VehicleSim` now runs `contact::process_events` at step 3 on its `events` list (the chassis collision callback `0x8c7570` is the writer; ported in §13.10), copies the hit bytes, the update count and the recent event (`veh+0x1874`) into the fields that step 5 reads, and clears the list after step 5.

**Checks and tools.** `tools/vehicle/crash_registry.py`, `crash_defaults.py`, `gen_crash_state.py` (generated `crash_registry.rs`), `crashenv.py`, `golden_crash.py`, `lift_crash.py` (SSA lifting with the standard layout); golden files `crashcorner`, `crashrng`, `crashramps`, `crashclassify`, `crashmachine`, `crashspin`, `crashstep` (150, 60, 120, 160, 260, 220, 200 cases) and `crashowner` (the loaded real object, the base of the machine rows); `specs/checks/check_crash_state_registry.py` and `check_vehicle_crash_state.py`. The interpreter gained `rep stosd` / `rep movsd`, `idiv` / `div`, the 16-bit `bp` / `sp` registers and an exact `fild`. **Known gaps of the oracle:** the unwritten fourth lanes above; the flip handler's roll step reads a stale stack word when its delay differs from the flip delay (the shipped data has both at 0, so it never happens; the port uses the inertia it computes freshly); the angular damping's fourth-lane factor reads a stack lane (0 in the interpreter, 0 in the port).

### 13.10 Phase F: the multi-phase handlers, the draft feed, the box push and the chassis callback (`crash_roll.rs`, `chassis_callback.rs`, `draft.rs`, `handling.rs`) **[obs]**

**Yaw then roll, states 8-13 (`0x8cb190`, `crash_roll::yaw_then_roll`).** Records at `owner + 0x1794 + 0x74 s` (`While yawing` rev limits +0x00, `While rolling` ramp +0x10, `Min trigger speed` +0x40, `Cancel speed` +0x44, `Min yaw speed for yaw sign` +0x48, `Initial angular velocity scale` +0x4c, `Initial yaw revs` +0x50, `Number of yaw half rotations` +0x54, `Min sideslip for roll` +0x58, `Angular scale at transition` +0x5c, `Initial roll revs` +0x60, maintain roll +0x64..+0x6c, ground-axes bytes +0x70 / +0x71). The phase is `st+0x10`: **0** (speed over the trigger) picks the yaw side (`ev.side_x` for a collision, `-sign(local.z local.x)` of the explosion point, else the yaw rate or, under `Min yaw speed`, the lateral component of the velocity), scales the angular velocity and adds the yaw spin; **1** counts the stretches where the velocity lies within `Min sideslip` of the car's lateral plane (`st+0x24` count, `st+0x28` in-stretch flag) and after `Number of yaw half rotations` rescales the angular velocity, spins the car about its forward axis signed by the sideslip, switches to the rolling ramp; **2** maintains the roll with `0x8cabf0` and advances `st+0x7c`; **3** (speed at or under `Cancel speed`) is the end and does nothing. A phase above 3 does nothing.

**Rolls with a flip, states 16-21 (`0x8cbf60`, `crash_roll::roll`).** Records at `owner + 0x173c + 0x78 s`. Like the flips of states 14-15 (`Flip delay` +0x6c, `Roll delay` +0x70) plus the **flip damping**: between `Flip damping delay time` +0x5c and `maximum time` +0x60 the angular velocity is taken to the body frame (`to_body_frame`, the dot product runs y, z, x there where `0x8ca1b0` runs x, z, y), its pitch lane is multiplied by `1 - min(1, scale dt 60)` and the vector is rotated back; when the pitch lane is under `Flip damping off revs` times 2 pi the flag `st+0x78` stops it. The roll starts when `st+0x83` is clear and the time passed `Roll delay` (or on entry with a zero delay) and also launches the car (the up vector turned about the forward axis by `90 - Launch angle`, speed `Launch speed`).

**Corner rolls, states 22-24 (`0x8cca40`, `crash_roll::corner_roll`).** Records at `owner + 0x131c + 0xa8 s`. On entry: velocity and angular velocity scaled (+0x30, +0x34), yaw spin as in states 2-7, a sideways shove (`Slide speed` +0x74), a flip about the lateral axis (`Initial flip revs` +0x68, sign from `Forward flip` +0xa4). Then every update: the three spins (flip, yaw, roll) maintained with the thresholds +0x78..+0x98; the yaw spin ends when the look direction has turned `Maintain yaw - damp at ...` (+0x9c) away from the pre-crash velocity (`st+0xb0`, the velocity copied while driving normally), after which the angular velocity decays by `Maintain yaw - damping` (+0xa0); the car is pushed back towards the pre-crash course at `ContinuationTargetSpeed` (ramp +0x38, `Acceleration (mph per s)` +0x48); once (`st+0x7c` is then non-zero) when the velocity is still near the old course (+0x4c), the look is away from it (+0x50) and the velocity is more than +0x54 degrees off the look direction, the angular velocity is scaled by the global 0.9 (`0xd489bc`, **not** the `RollStart/Angular velocity scale` records +0x58..+0x60, which no code reads) and the roll spin starts. Known oddity: on entry `st+0x6c` (the yaw to maintain) is multiplied by the side but never set from `Initial yaw revs`, so it stays 0 after a reset and the yaw maintain ends at once.

**Replay.** Each handler is replayed bit for bit on 360 / 420 / 520 cases (`tools/vehicle/golden_handlers.py`, `crashyawroll`, `crashroll`, `crashcorner2`) with `HIST=1` printing (state, phase in, phase out) buckets; the dispatcher with the new states is replayed on 260 more rows (`crashmachine2`, the same generator as `crashmachine` with another state pool; the eight earlier files are byte-identical). Fourth lanes read from stack words that nothing writes are 0 in the interpreter and in the port **[?]** (the corner roll's lane 3 after the 0.9 scaling is the stale last spin threshold or the damped lane, reproduced).

**The end of a crash [obs].** Nothing in the dispatcher exits a crash motion. The only writers of the state word are the constructor `0x8cafb0`, the reset `0x8c9270` (respawn path `0x8bd0a0`, creation `0x8bc810`) and the rewind restore `0x8c8490` (from `0x8bc730`); `check_vehicle_crash_state.py` asserts that no other code stores `0x1d` into a state object. A crash ends in a respawn or a time rewind; while in a crash state the ground state is forced to 5.

**Draft feed `0x8d1510` (`Draft::feed`).** Offers another car (delta vector, cosine, the two speeds, id): kept when `Distance from opponent` min 1 / max 30 (squared), both speeds over `Speed in mph (min)` 60, `acos(cos)` (the CRT function `0x757e40` is `fpatan(sqrt((1+x)(1-x)), x)`, hooked with that formula) within `Half Cone angle` 15 degrees, and closer than the vector stored at `+0x28`; then `+0x28`, `+0x18` take the vector and `+0x14` the id. The four tweaks are the `RaceSetup/Scoring/Drafting/*` globals `0xd36c40..0xd36c68`. Caller `0x8c3b30` (proximity pass over all cars) is not ported.

**Box push `0x8d1700` (`handling::box_push`).** Holder `+0x30` kind (0 slow-down), `+0x34` speed limit, `+0x38` minimum speed, `+0x3c` rate override (0: tweak `DecelerationRate` / `AccelerationRate`); a slow-down box pushes `-(rate speed_mph)` along the forward axis above the limit, an acceleration box `rate arg speed_mph` below it and above the minimum, through `0x8bdef0` (`force_and_spin`). `0x8d1b10` (a per-wheel world ray at the box position, `0x79e8d0`, re-reading the surface) and the box detection (`0x8d18e0` from `0x8beb20`) are not ported: no level data feeds boxes yet; the holder word `+0x24` stays -1.

**`0x8bf170`** was already ported as `dicking_about`; what stays open is the meaning of the race-wide table byte it takes as an input.

### Chassis collision callback `0x8c7570` and its siblings (`chassis_callback.rs`, `chassis_response.rs`, `chassis_filter.rs`, `ss-driving::chassis_feed`)

**What it is.** Slot 2 of the chassis callback vtable `0xc362e8` (slots: destructor `0x8c6520`, response `0x8c6e10`, event `0x8c7570`, empty `0x8881c0`, reaction `0x8c6760`, filter `0x8c67f0`). `this+8` is the owner token compared with `body+0xc0` of both bodies, `this+0xc` the vehicle, `this+0x10` an enable byte. Arguments (`ret 8`): the Havok contact record and a result record whose `+0xc` points at the contact-point properties (floats; `+4` and `+0x14` are read, `+0x10..0x18` is a direction).
Contact record fields read: `+0x00` direction (vec4), `+0x20` / `+0x24` bodies A / B, `+0x50` / `+0x60` the point velocities of A / B, `+0x70` the contact position, `+0x80` a float, `+0x90` / `+0x94` sub-shape ids, `+0x98` / `+0x9c` layers, `+0xa4` gate byte, `+0xa8` a dword. The direction points **towards body A** (the classifier's `-(a-b).direction` is then the approach speed and `is_crash`'s up test reads a ground normal as +y): the port rebuilds it as `-normal` of the A-to-B normal of `ss-physics`.

**Order.** The allocator `0x8bbfc0` (pool `0x8d0330`, record initialised by `0x8d02f0`: `+0 = 0xdeaddead`, `+4 = 0x20`, `+0xc = 3`, `+0x24 = -1`, gate byte 1) links the record at the head of the list `veh+0x10` (older at `+0x90`) *before* anything can fail, so an event survives every early return. Then: `+0x50 <- c+0x70`, `+0x70 <- c+0x00` (negated, w = 0, when the chassis is B), `+0x60 <- c+0x80`, `+0x8c <- c+0xa4`, `+0x24 <- c+0xa8`, `+0x30 / +0x40` the velocities of the chassis / of the other, `+0x20` the other body, `+4` the layer of the other body, `+8` the type of the 32 x 32 table `0xd830c0[la * 32 + lb]` (jump table `0x8c81a4`, types 1..10; 7 and 8 exit).

| type | what is done |
|---|---|
| 2 (scenery, e.g. layers 3/9) | counters `veh+0x1c`, `+0x20` +1, timers `veh+0x8c`, `+0x90` = 0; `0x8c6640` fills `+0x10..0x18` (contact position in the chassis frame: row 0 and 1 `(x, z), y`, row 2 `(x, y), z`) or sets `+4 = 2` for layer 9 with a flagged sub-shape id; `+0xc` = material of the triangle (`0x8c6550`, 25 by default); when `veh+0x1854 > 0` (wheels on the ground), state `0x1d` and ground state 1 or 3, and `0 < n.up < 0.5` and `|n.row0| > 0.5` (rows of the ground frame `veh+0x1824`), the direction property `+0x10..0x18` of the result is made perpendicular to the ground up and unit (`0x8c6380`); then the tail |
| 5, 10 | type 5 bumps the same counters and timers; the property direction (negated when the chassis is B) loses its ground-up component when `|d.up| < cfg+0x11c0` (0.7 by the Chassis constructor `0x8deee0`; +0x9c / +0xa0 are not registered, so no file overrides them), is normalised and stored; type 5 with a kind-4 game object asks the object registry for `+0xc`; `+0x80` = the other body's game object; `0x8c6640`; the tail |
| tail | when `|props+0x14| < 0.2`: with the tweak byte `0xd48884` (1) `props+4 = body+0x134 - 0.3` (`0xd4888c`), else `props+4 += tweak 0xd48874` (-1.0, skipped when 0) |
| 4 | game object of body A with kind `0x11`: byte `+1` = 1, dword `+4` = `veh+0x1754`; `+4 = 0x10` |
| 6 | `+4 = 0x11` |
| 9 | `+4 = 0x1f`; for a kind-`0x12` object with byte `+0xe` set: counter `veh+0x28`, timers `veh+0x88`, `veh+0x1934` = 0, props `(p - org) + org` per lane and `+ -0.3` (`0xd4887c`) on `+4` when `|props+0x14| < 0.2` |
| 1, 3 | see the addendum below |

The result record the callback edits is the Havok contact-point property record: `ss-physics` has no counterpart, so the edit is computed and dropped.

**Port.** `ss-vehicle/src/chassis_callback.rs` (`record`, `VehicleSim::on_chassis_contact`), replayed bit for bit on 600 cases (`tools/vehicle/golden_callback.py`, `specs/data/vehicle-golden-callback.tsv`; the allocator, the material lookup and the object registry are scripted, everything else is the original bytes), `specs/checks/check_vehicle_callback.py`. Coverage per type, side (chassis A, chassis B, neither) and property branch is histogrammed by `golden_callback.py hist`. Known gaps: the stale fourth lanes (not observable), type 1 and 3, the response and the filter, pool exhaustion.

**World side.** `ss-driving`: `chassis_feed::ChassisListener` queues the `contact_confirmed` events of the car body; the continuous-collision impacts (`World::toi_events`) never reach the listener (a fast car hits the wall by TOI), so `Car::feed_contacts` also synthesises one event per TOI (point = the car box face towards the other body **[inf]**, no impulse). `Car::enable_contacts(world)` + `Car::enable_crash(config)`; the point velocity of the car is the previous update's (the solver has already changed the live one) **[inf]**. `ss-driving::crash_params::CrashText` parses `Generic.params`; its `CrashConfig` equals, word for word, the object the original's loader leaves (`vehicle-golden-crashowner.tsv`).

**When the three callbacks run.** The vtable `0xc362e8` slots are the contact-point-added callbacks of the collision-callback manager: the **filter** `0x8c67f0` (slot 5) first, then the **response** `0x8c6e10` (slot 1) and the **event** `0x8c7570` (slot 2), and on removal the **reaction** `0x8c6760` (slot 4). The filter clears the gate byte `contact+0xa4` when it rejects, which the event copies to `ev+0x8c`, so a rejected point still produces an event that `is_crash` refuses. The counters that the event raises (`veh+0x1c`, `+0x20`, `+0x24`, `+0x28`) are lowered by the reaction when the point disappears: a car sliding along a wall keeps `veh+0x1c` above 0 for as long as the points live.

**Event, type 1 (`0x8c7740`, car against car).** Needs the other body's object (`ud+4` = the other vehicle). Counters `veh+0x1c`, `+0x24` +1, timers `veh+0x8c`, `+0x84` = 0; the byte `veh+0x1868` of a car that is not in state `0x1d` is set (also the other's); `ev+0x8c` = 0 when the other car is not in `0x1d`; `ev+0x10..0x18` = the contact position in the chassis frame with the operand order `(z, y), x` / `(y, x), z` / `(y, x), z` (not the order of `0x8c6640`); `ev+0x88` = the vehicle that the callback map `[0xd710b0]+4` (`0xa4d8e0`, keyed by `body+0xc0`) gives for the other collidable; when both cars are in state `0x1d` and have four wheels down the property direction loses its ground-up component (`0x8c6380`, normalised).
**Event, type 3 (`0x8c7e7a`, debris and kinematic bodies).** `ev+4 = 2`; a kind-1 object gets the chassis velocity at `ud+0x20..0x2c` and 0 at `+0x30`; a kind `0xf` / `0x10` object is asked through the registry (`0x7ad960`) and a hit calls `0x8d2600(veh+0x59c, value, position, direction)` (a world effect, returned as `DebrisCall`); then the property direction is flattened like type 5 with the limit `cfg+0x11bc` (0.7). No counters, no tail.

**Response `0x8c6e10` (`chassis_response::response`).** Argument handling as the event (the direction is negated when the chassis is body B). The friction goes through `0x665a10` (a float; `ss-physics` stores it as the index of the first table entry that is at least the value) and the restitution is `(int)(x * 128)` stored as a byte at `record+8+5`.
| type | restitution byte | friction | other |
|---|---|---|---|
| 2 (chassis skin against scenery) | 0 when the ground state is 2 or 4; `crash record +0x94` when the car is not in `0x1d`; else `cfg+0x1158` | `veh+0x6c8` (the crash wheel-friction ramp) when not in `0x1d`; else `cfg+0x115c` if the contact is not steep (`0x8c65c0`: `n.up < 0.7`, `n.y < 0.7`, ground state not 2 or 4) else `cfg+0x1160` | debug draw `0xb0aa80` when the BSS byte `0xd97b5c` is set |
| 5 | as 2 with `cfg+0x1168` | `veh+0x6c8`, else `cfg+0x116c` / `cfg+0x1164` | |
| 3, 4, 6 | `cfg+0x1170` | `cfg+0x1174` | mass scales (0.1, 2000.0) on (chassis, other) |
| 1 | `cfg+0x117c` | `cfg+0x1178` | mass scales by category pair (below) |
`cfg+0x1158..0x116c` and `+0x1174` are unregistered Chassis-block words: the constructor `0x8deee0` leaves them at 0 (`+0x1170` is 0.1), so a car's skin has **no friction and no restitution** against scenery unless the car is in a crash motion. Type 1 mass scales (inverse-mass modifiers `0xb0a950`, `(chassis, other)`): boss/drone pairs use the nine `CarCarCollisions` words at `cfg+0x1180..0x11a0` (boss vs drone `0x60` and `0x6c`, standard vs drone `0x64` / `0x70` or, against a crashed drone (ground state 5), `0x68` / `0x74`); any other pair goes through the general rule: a car with the flag byte `veh+0x1758` that is crashed or hit (`0x1868`) gets `0x78` and the gate cleared; otherwise when only one car has the flag the other is made lighter by `max(1, m_other * 1.25 / m_self)`; and when the flags `veh+0x1759` differ the gate is cleared and the pair scaled by 1.75 or 1/1.75.
`ss-physics` has no per-pair mass modifier, so the scales are recorded (`chassis_feed::Shared::mass_scales`), not applied.

**Filter `0x8c67f0` (`chassis_filter::filter`).** Reject writes 1 through the first output pointer and clears the gate. Order: the BSS byte `0xd97b74` (reject all); then for types other than 2, `dir.y * sign < 0.7071` together with a crashed car (`0x8beae0`: state `0x1a` or a game object whose race-table byte is set, only when the state is not `0x1d`) or `veh+0x1867` rejects and writes 1 through the second pointer; type 8 and type 1 are refused for `veh+0x189c > 0.25 s` (the kick timer, set to 0.25 by the rejection itself); type 1 also by `contact+0x80 > 0.3 && |dir.y| > 0.75`, type 8 in state `0x1a` with `veh+8` and mode 3; then the **wall rule** for type 2 (byte `0xd488f4`): car free (ground state not 2, 4, 5, not crashed), speed over 5 mph, `dir.y` under 0.03 or over 0.97, material not 14..23, and the contact point in the chassis frame beyond the plane through three tweak points (`0x57a490`, points `(0, .36, 2.35)`, `(1.59, .36, .23)`, `(-1.59, .36, .23)`, the first coordinate being a BSS tweak = 0): reject and write 0 through the second pointer. The spark / sound emitter (`0x575140`, `0x8da530`, `0x8da980`) does not change the answers and is not ported.

**Reaction `0x8c6760`.** `ty` 1: `veh+0x24` then `veh+0x1c` lowered (never below 0); 2 and 5: `veh+0x1c`, `veh+0x20`; 9: `veh+0x28`; the others nothing.

**World side.** `ss-physics` has the hooks: `ContactListener::contact_added(&mut ContactEvent)` may write `reject`, `friction` and `restitution`, and `contact_removed` is the reaction. `ChassisListener` runs the filter and the response there from a vehicle snapshot that `Car` refreshes at the end of each update (the material of the triangle is not known to the listener: the default 25 is used), queues the event with the gate byte, and `Car::feed_contacts` runs the callback and the reactions at the start of the next update. The impacts resolved by continuous collision have no contact point: they are synthesised from `World::toi_events` and are not filtered or answered; their reaction is applied one update later **[inf]**. Wall test: a slow touch records `veh+0x1c = 3` (three points) and rebounds at about -0.26 of the approach speed (the car body keeps its Havok restitution of 1.0 for the TOI path).

### 13.11 Phase G (task R3): the vehicle remainder **[obs]**

**Proximity pass `0x8c3b30` (`proximity::pass`).** For every ordered pair of occupied slots of the vehicle manager (outer slot ascending, inner descending, 32 slots, `from != to`): the offset `d = pos_from - pos_to` (`veh+0x175c..0x1764`), its length `sqrt((dz^2 + dy^2) + dx^2)`, skipped under 1e-6 (`0xbc3d08`); `cos = (fz nz + fy ny) + fx nx` with `f` the forward axis of the `from` car (`veh+0x179c..`) and `n = d / |d|`, skipped when negative; then `Draft::feed` of `to` (`veh+0x5d8`) with `(d, cos, speed_to * 2.2374146, speed_from * 2.2374146, from)`. Replayed on 120 manager images (`vehicle-golden-proximity.tsv`). The manager is the table of the race: wiring it needs one entry per racer, which only the AI session (`ss-sandbox`) has.

**Debris `0x8d2600` (`CollisionState::debris_hit`).** Not a world effect: it adds one to the light-class hit count (`collision +8`), keeps the largest of `clamp(-0 - dir . forward, 0, 1)` in `+0x14` and sums it in `+0x20`; `0x8d2720` (`collision.rs`) consumes them (it already read the three classes). `on_chassis_contact` now calls it with the debris direction and the frame's forward axis (200 golden vectors).

**Spark records (`chassis_filter::spark_record`, `spark_queued`).** What the first block of the filter `0x8c67f0` does, and what the documents called "emitters": `0x575140` is the rigid inverse of a 3x4 matrix (it prepares the wall rule), `0x8da530` zeroes a 36-byte record, and `0x8da980(slot, record)` queues it with `0x8da8b0` into a per-vehicle list (`manager + 0x30 + 0x920 slot`: a count, then 36-byte records of position, normal and the other body). A record is made when the effects manager exists, the layer-table type is not 1, 3, 4 or 6, and a type-10 contact has a mass of at least **2000** (`0xd48924`) on the other body; it is queued when the slot is below 32, the other body is keyframed or fixed (`body+0xd8` 6 or 7) or its owner has kind `0x12` with a flag or its layer is `0x18`, and the slot state is not `0x40`. The consumer is `0x8dbcf0` (per frame, one call of `0x8db310` per vehicle): it merges records closer than 1 cm (squared distance 1e-4, `0xc516d8`) with the same other body, averages position and normal, and `0x8daab0` decides to emit when the other body moves (squared speed over 0.001, `0xba1648`) and the mean normal is outside a cone of 50 degrees (`0xd48ed8`); `0x8da740` draws the spark direction from its own generator (`0xd97c98`, the same seed `0x075bcd15` and multiplier as the crash classifier's) scaled by 8.0 (`0xd48f08`); `0x8dbc50` builds the manager (32 queues of 0x920 bytes, 32 trail records of 0x1a00 bytes at `+0x12430`). `ss-driving::chassis_feed` collects the records (`Car::take_sparks`); the effects and the sound are not driven by them yet: the sandbox's impact feed still estimates an impact from a speed change of 3 m/s.

**The race-wide table byte of `0x8bf170` and `0x8beae0`** is the first byte of the first of 16 trail entries (0x1a0 bytes each, positions at `+0x164`) in the vehicle's 0x1a00-byte record of that manager (`manager + 0x12430 + 0x1a00 slot`); the same byte is read by step 5 (`0x8c0e72`) and by the trail direction code `0x8da580` (first and last entry whose byte is 0). Written only by the trail code (not decoded), so the meaning of "set" (the racer is out / the trail was cut) stays **[inf]**; `crashed()` and `dicking_about` take it as an input.

**Handling boxes (`handling::CurrentBox`, `resample`).** `0x8d1810` (a car enters a box trigger) copies the trigger's id, kind, speed limit, minimum speed and rate into the holder when `+0x24` is -1 and `0x8d1870` clears it when the same id leaves; `0x8d18e0` and `0x8beb20` are debug overlays (the strings "Slow to speed", "Wheels in box", "Available friction"). `0x8d1b10` runs from `0x8d1ce0` only while a box is active (`+0x24 != -1`, `+0x40` set): per wheel a ray from the wheel hub to 50 m (`0xbc4590`) along the wheel's box direction against the box volume; a hit sets the wheel's flag (`+0x14 + 4k`) to 1, stores the hit material and re-reads the friction `+4 + 4k` from the surface slot of that material (0 for a wheel in the air). The pure part is `resample`; the rays need trigger volumes in the level data (none decoded), so the holder word stays -1 in the sandbox.

**Car-car mass scales (`ss-physics`).** `0xb0a950` is `hkpResponseModifier::setInvMassScalingForContact`: for the rest of the constraint the inverse mass and the inverse inertia of each body are multiplied by the given factor in the solver rows (the effective mass and the velocity change both use them). `ContactEvent::inv_mass_scale` (A, B) is writable in `contact_added`; the manifold keeps the last non-unit value and its rows (normals, tangents, twist) carry `scale`; `chassis_feed::judge` fills it from the response's `0xb0a950` calls (chassis side mapped to A or B). Unscaled rows are bit-identical to before. Test: an inverse mass scaled to 0 on A leaves A's speed at 4.9 m/s or more in a head-on contact that would slow it below 4 m/s.

**Continuous-collision impacts.** Havok reports a TOI contact through the same added-callbacks, so the original asks the filter and the response about them. `chassis_feed::judge` is factored out of the listener and `Car::filter_toi_impacts` runs it on the impacts synthesised from `World::toi_events`; it is **off by default** because the stand-in car is one box: the wall rule (type 2, the contact beyond the plane of the three nose points) rejects the nose-face point the synthesis puts on the box, and the 62 mph wall scenario no longer starts the crash motion. With the original's chassis shapes the rule is meant to reject only skin points; until those are modelled the flag documents the gap.

## Port update (2026-10-18): where the vehicle stands

- **The numerics are measured, not assumed (task R3, §4.1).** The x87 transcendentals were run on the host machine (`tools/vehicle/x87_golden.c`, 24,155 vectors, an Intel i7-12700H, control word `0x007f`; `specs/data/x87-golden.tsv`): results stored at once with `fstp` match the C library rounded to `f32` (no difference in 20 million), while results kept on the stack for the next `fmul` differ in 23 % of the cases (`sin*k`, `atan2*57.29578`, `acos*57.29578`), and the nudge exponential `0x8d3170` differs in 67 % by up to 6 ulp **[obs]**. `ss-vehicle::x87` reproduces the hardware once rounded to `f32`; it is applied at every trigonometric site, and 0x758980 is `asin`, not `acos` (the heading at `veh+0x1800` is `asin(direction.x)`).
- **Assembled and on a real level.** `VehicleSim` (27 steps) drives a car on the `ss-physics` world over the collision of a level, and with the AI on, up to eight cars in the same world (`docs/36`, `44`). The vehicle code itself runs the original's update order; the surrounding plumbing (stand-in collision box, wheel phantom box) is **[inf]** as listed in `docs/36` §2.
- **Open questions that closed since the table of §11 was written:** items 1 (the arithmetic), 5, 6, 11, 12, 13 and 15 are marked resolved above; items 2 (the block helpers), 17 and 18 stay open, and the continuous-collision impacts are filtered by the callbacks only behind a flag that is off by default (§13.11).

## Mistakes recorded while writing this chapter
- The first reading of the 0x7d4740 object as the cars' model (inherited from chapter 6) came from the `9.81` literal and the motion-slot calls; the chain of §1 contradicts it.
- A linear sweep of a function stops before a final `ret` when the function ends in a jump table (`0x8bf520`: 1,541 bytes, not 1,538); a callee-pops-N stack model needs the real end.
- An unbalanced `push` before a callee that pops fewer bytes (`push edi; push ecx` before the `ret 4` of `0x8be590`) shifts every later `[esp+N]` of the caller by 4: a slot written as `[esp+0x1c]` there is `[esp+0x18]` later. The speed slot of §5 and the arguments of the low-speed call were read wrongly until the shift was applied.
- The Rust modules of the first half of phase B were written before their check assertions; the check (`check_vehicle_update.py`, assertions on bounds, `ret N`, call sequences, constants) was added afterwards and found two wrong expectations in the check itself (capstone prints `[eax + 4]`, not `[eax + 0x4]`; the call-site range started after the instructions it asserts) but also one real gap in the code (position versus centre of mass in the interface, found in review). Rule kept: the check first.
- `symx.py` has no model of `f2xm1` / `fscale` / `frndint`: the exponentials of the nudge appear as `-1 + 1`; the raw disassembly is the reference there.
- A comparison written `comiss a, b; ja` and a clamp written with both bounds hide the operand order: the Rust port keeps `if lo > v { lo } else if v > hi { hi }` as in the code.
- A label reset that also resets the symbolic stack pointer renames locals across the function; the same stack slot then looks like two variables (the speed slot of §5).
- The function `0x8cd730` was called "the per-wheel dispatcher" for two phases: its `this` is `veh+0x670` (the mode state object), as the call site `lea ecx, [esi+0x670]` of `0x8c0e30` shows; the "wheel" label came from reading `0x8c0e30` as "the wheels" in the call-order list and never opening it.
- A `[esp+N]` reference after an unbalanced `push` is `N - shift`: four slots of the tyre routines (`wheel+0x4c`, `+0x58`, `+0x5c`, `+0x98`) were first read from the wrong local, and the symbolic transcription (`symx.py`) made it worse by merging both branches of a clamp into one value. The interpreter's bit-exact replay caught the remaining error (the front wheels' `a7 = 1.0`, a `fld1` before the call).
- The collision's "speed" argument is the signed `fwd_mph` slot (shared with the brake's fifth argument), not `speed_mph`: the stack slot of the call (`esp+0xa4` with 0x18 pushed bytes) and of the brake (`esp+0x90` with 4) are the same local.
- `functions.tsv` ends `0x7d4740` six bytes early (2,880 instead of 2,886): the last three instructions are `mov esp, ebp; pop ebp; ret 4`, not a bare `ret`, so the size extension of `disasm.function_size` did not apply.
