# Chapter 6b — The per-vehicle update, instruction by instruction

**The question.** Chapter 6 settled that the cars are driven by the studio's own code and not by Havok's vehicle kit, and that 227 settings describe a car. It left the model itself open (§8 there:
"what the arcade model `0x7d4740` and the update `0x8c1450` compute"). This chapter opens that box: where the update sits in a substep, which object it works on, how the 71 configuration files reach it,
what it does in what order, and — for the pieces that could be read completely — the formulas, with the constants taken from the executable.

Tags: **[obs]** is measured by [`specs/checks/check_vehicle_update.py`](../../specs/checks/check_vehicle_update.py) (about 15 s, 79 assertions) or by a unit test of the crate `ss/ss-vehicle`; **[inf]** is inferred from names, tweak
strings or data flow; **[?]** is not known. Code excerpts are disassembler output, not original source. Offsets are bytes; `veh+K` is a field of the vehicle object, `body+K` a field of the Havok rigid body, `cfg+K` a field
of the configuration object (the offsets of `analysis/vehicle-registry-all.tsv`).

## Summary: what this chapter settled

| Question | Answer | Mark |
|---|---|---|
| Is `0x7d4740` "the arcade model of the cars"? | **No.** It is the update of the **Nemesis keyframed truck** component (`SplitSecondNemesis::cNemesisKeyframedPhysicsComponent`, component name string `GcNemesisKeyframedPhysicsComponent`), driven by its own 0x260-byte settings object `NemesisTruckPhysics`; chapters 3, 5 and 6 named it the cars' arcade model by mistake | [obs] |
| Where does the car update sit in a substep? | `0x8c4340` (32 slots, one call to `0x8c1450` each) runs **after** the Havok step `0x53a390`, after the wheel rays (`0x8c3d60`, `0x8c3ce0`) and the truck pre-step `0x7be150`, and **before** the truck model `0x7be400` | [obs] |
| What is the unit of work? | one vehicle object of **0x19a0 bytes** (constructor `0x8bc810`), 19 constructed members and 4 wheel objects of 0x390 bytes; its 15 settings holders receive `cfg + base` pointers from the binder `0x8bd830` | [obs] |
| How do the 71 files reach it? | file `Vehicles/Handling/Configs/<car>.params` -> cache lookup `0x8c3590` -> 0x14e0-byte object filled by the 18 registrar calls of `0x8da2e0` -> binder `0x8bd830` -> holder pointers inside the vehicle | [obs] |
| How does it write to the physics body? | only through four virtual slots of the body's `hkpBoxMotion`: `+0x40` set linear velocity, `+0x44` set angular velocity, `+0x58` force over a step, `+0x54`/`+0x5c` force at a point / torque; slot bodies read and listed in §4.3 | [obs] |
| What precision does the arithmetic run in? | `CreateDevice` is called with behaviour flags `0x44` (no `D3DCREATE_FPU_PRESERVE`): Direct3D 9 puts the x87 unit in **24-bit precision** [ctx], so every x87 operation rounds like a `float` operation | [obs] flags, [inf] effect |
| How much is transcribed? | the 27 steps of `0x8c1450` in order with their conditions (§5); 13 pieces to formula level (§6.1), with Rust functions and tests; further callees inventoried with their settings and tweaks, formulas open (§6.2) | [obs] |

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
Consequences adopted by the port: every x87 sequence is transcribed as `f32` arithmetic **in the operand order of the disassembly** (an `fmul`/`fadd` pair rounds twice, like two `f32` operations); `sqrt` is exact;
`atan2` (`fpatan`) and `sin` (`fsin`) are implemented by the x87 unit and may differ from Rust's in the last bit **[?]**; the Rust tests therefore use tolerances of 1e-4..1e-6 relative to the hand-computed values.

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
| 3 | `0x8c1520..0x8c154a` | `0x8be590(dt)` kinematics + ground state; `0x8bf520(dt)`; `0x8bf170(dt)`; `0x8bf2f0(dt)` | always | `ground::Ground::step_state` (tail of `0x8be590`) |
| 4 | `0x8c154f..0x8c1562` | `0x8d40d0` resets the input state at `+0x500` | `veh+0x67c != 0x1d` | `input_timer` (reset) |
| 5 | `0x8c1570` | `0x8c0e30(dt)`: the wheels (§7) | always | — |
| 7 | `0x8c1581..0x8c1608` | `fwd_mph`, `speed_mph` recomputed from the velocity as it is after the wheels: `speed = sqrt((x*x + z*z) + y*y) * K` | `veh+0x67c != 0x1d` | `kinematics::speed_mph_after` |
| 8 | `0x8c160c` | `ok = 0x8d1890(veh, &veh+0x18f0)` on `+0x7a0` | always | `gates::wheels_usable` |
| 9 | `0x8c1627..0x8c1708` | **lateral gravity**: force `F = (mass * col0.y * 9.81) * col0` (4 lanes), wake, motion slot `+0x58(dt, F)` | `ok` and `veh+0x186c` is 1 or 3 | `kinematics::lateral_gravity_force`, `motion::apply_force` |
| 10 | `0x8c170a..0x8c199a` | wheel geometry: contact point of wheel k `p_k = origin_k + dir_k * len_k` (`+0x340 + 16k`, `+0x420 + 16k`, `+0x400 + 4k`); front mid-point `(p_0 + p_1) * 0.5` and rear mid-point `(p_2 + p_3) * 0.5` (two 4-float locals); axle averages of the per-wheel float at wheel `+0x48` (`veh+0x928`, `+0xcb8` front; `+0x1048`, `+0x13d8` rear) | always | — |
| 11 | `0x8c19a2..0x8c19f0` | `0x8d1010(veh, &state, dt)` area of effect on `+0x620`; if `catchup_enabled`: `0x8d1dc0(body, &state, mph_hs, speed_mph, veh+0x1858)` catch-up on `+0x8c8` | `veh+0x1759 == 0` | `catchup::Catchup::update` |
| 12 | `0x8c19f5..0x8c1a04` | `0x8d4120(dt)`: update the four input timers | always | `input_timer::InputTimer` |
| 13 | `0x8c1a0c..0x8c1a3f` | `0x8d3000(body, &catchup, catchup_enabled, speed_mph, veh+0x186c == 4, dt)`: aero force on `+0x598` | always | `aero::force` |
| 14 | `0x8c1a44..0x8c1a64` | `veh+0x12e = veh+0x54c != 0`; if so `veh+0x12d = 0`; `veh+0x114 = veh+0x548` | always | — |
| 15 | `0x8c1a72..0x8c1ac6` | `0x8d38e0(...)`: **steering** on `+0x550`, with the front and rear wheel mid-points of step 10 | always | TODO (§6.2) |
| 16 | `0x8c1ad1..0x8c1bf3` | `veh+0x1724 = -veh+0x558`; body-roll inputs from the weight-transfer outputs: `roll = sign(a_lat) * max(\|lat term\|, \|a_lat\|)` (`veh+0xe8`, `+0xf0`), `pitch = sign(a_long) * max(\|long term\|, \|a_long\|)` (`veh+0xec`, `+0xf4`); `0x8d1f10(roll, pitch, veh+0x14c > 0, dt)` body-roll springs on `+0x84c` | always | TODO |
| 17 | `0x8c1bf8..0x8c1c58` | `0x8bd9e0(dt)`; `0x8d1ce0` handling modifiers per wheel on `+0x7a0`; `0x8bdbb0(&mid_points, dt)`; `0x8d1380(veh, veh+0x538, dt)` 4-state machine on `+0x5d8` | always | TODO / §6.2 |
| 18 | `0x8c1c71..0x8c1c9f` | `0x8d4270(&state, body, front_f48, rear_f48, speed_mph, fwd_mph, veh+0x12d, dt)`: **brake** on `+0x15c` | always | `brake::Brake::update` |
| 19 | `0x8c1ca4..0x8c1d02` | gate `g = max(0, -veh+0x14c)`; `0x8cf4f0(...)`: **weight transfer** on `+0xa0` with wheelbase `veh+0x4f0`, track `veh+0x4f4` | always | `weight_transfer::WeightTransfer::update` |
| 20 | `0x8c1d02..0x8c1d6f` | `0x8d12d0` / `0x8d0ea0` area-of-effect factor and flag; `0x8d4670` **drift** on `+0x130` | always | `gates::area_*`; drift TODO |
| 21 | `0x8c1d74..0x8c1db1` | `0x8bff30(dt)` drive torque to the wheels (Engine rear/front wheel power); `0x8bfd60(dt)` ground timers and wheel clearance; `0x8d0290(veh, dt)` chassis (`0x8cfe60`); `0x8d2490(veh, dt)` **high-speed** on `+0x830` | always | `ground::Ground::update_timers`, `high_speed::HighSpeed` |
| 22 | `0x8c1dc4..0x8c1ebc` | `0x8d2360(...)` low-speed on `+0x83c` (tweaks 30, 20, 20, -20, 40, 0.7, 15); `0x8d2720(...)` **collision** yaw/speed-loss correction on `+0x59c` | always | TODO |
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

### 6.2 Inventoried, not transcribed

Settings counts come from the pointer-tracking tool `tools/vehicle/xref_settings.py` and are **lower bounds** (reads through registers it does not follow are missed).

| Callee | Bytes | `this` | Reads found | Evidence for the role |
|---|---:|---|---|---|
| `0x8be590` | 1,203 | vehicle | — | copies position, rotation, velocity from the body into `veh+0x175c..`, speed `+0x17fc`, local velocity `+0x1804`, ground state (transcribed tail); calls `0x8bc000`, `0x8cf9d0`, `0x8be1d0`; CRT `0x758980` (inverse trigonometric) for `+0x1800` |
| `0x8bf520` | 1,541 | vehicle | — | tweaks `NudgingIntoCrash/001` (1.0 s, 1 m/s); calls `0x8bc1d0`, `0x8d0000`: crash nudge points |
| `0x8bf170` | 373 | vehicle | — | tweaks `CarDickingAbout/{SpeedThreshold 2, SpeedIncrease 40}`, `HorizontalUpComponentCrashDetection/RecentContacts 2` |
| `0x8bf2f0` | 229 | vehicle | Engine `RearWheelPower`, `FrontWheelPower` | tweaks `CarHungUp/{MaxSpeed 5, Timer 5}` |
| `0x8c0e30` | 1,559 | vehicle | `HighSpeedEffects/mHighSpeedMPH` | wheels: calls `0x8cd730` (per-wheel state machine, 8 state handlers `0x8c8200`, `0x8c9380`, `0x8cb190`, `0x8cb880`, `0x8cbf60`, `0x8cca40`, `0x8c9b00`, `0x8c8370` over `wheel+0xc`, 634 + 12,000 bytes), tweaks `HorizontalUpComponentCrashDetection/*` |
| `0x8d1010` | 689 | `+0x620` | `AreaOfEffect/DriftYaw` | area-of-effect state machine (timers `+0x2c`, `+0x3c`, `+0x30`) |
| `0x8d38e0` | 1,909 | `+0x550` | 15: `Steering/{MaxSteeringAngle, mMaxDriftBaseSteeringAngle, MaxSteeringRate, MaxCounterSteeringRate, MaxSteeringGrip}`, `Steering/OverSteer/*`, `NudgeInBehaviour/PersistentSteeringDependence` | steering update; helpers `0x8d3830`, `0x8d3170` (1,683), `0x8bdef0` |
| `0x8d1f10` | 433 | `+0x84c` | `BodyRoll/Roll/*`, `BodyRoll/Pitch/*` (13) | spring-damper body roll and pitch (two spring objects `0xb20600`/`0xb20650`, quaternion build `0x5768a0`) |
| `0x8bd9e0` | 455 | vehicle | — | tweak `MGF/doSuspensionPenetrationCode`; calls `0x8c5c60`, which rejects ray hits whose normal is too far from vertical (`MGF/CarWheelRaycasts/RejectWheelRaycastWithNonVerticalSurfacesCosLimit` 0.35) |
| `0x8d1ce0` | 184 | `+0x7a0` | — | per-wheel handling-modifier update; calls `0x8d1700`, `0x8d1b10` |
| `0x8bdbb0` | 828 | vehicle | — | calls `0x8d0af0` (875) -> `0x8d0530`, `0x8d0720` |
| `0x8d1380` | 260 | `+0x5d8` | — | 4-state machine; state 2 -> 3 only when three fields equal 99999.0 (`0xd48c08..10`); fed by `0x8d1510` from the proximity pass: draft/slipstream bookkeeping |
| `0x8d4670` | 2,536 | `+0x130` | 3: `Drift/SlipSpeedsToApplyEffects/*`, `Drift/Extra Torque/SkidAngleToNoGasTorqueCurve` | drift update (13 curves in `Drift/*`) |
| `0x8bff30` | 1,848 | vehicle | `Engine/RearWheelPower`, `FrontWheelPower` | drive torque: `0x8ce010` (1,903), `0x8ce780` (1,044), `0x8cdaa0`; literal 150.0 `0xd48a8c` |
| `0x8d0290` -> `0x8cfe60` | 21 + 403 | `+0x580` | chassis | `0x8cfe60` -> `0x8c64c0` |
| `0x8d2360` + `0x8d21b0` | 276 + 422 | `+0x83c` | — | low-speed block: tweaks 30, 20, 20, -20 (`0xd48cf8..04`), 40, 40, 0.7, 15 (`0xd48ce8..f4`): fake wheel spin (`GasToFakeWheelSpin` curve) |
| `0x8d2720` | 2,258 | `+0x59c` | `Collision/{TimeToApplyYawCorrectionOn*Collisions, UndersteerOnWorldCollisions, MinSpeedToApplySpeedLossAndYawCorrection}` | collision correction; tweaks `GameLogic/Nemesis/Debug/AOEOnTruckCollision/{CamShakeTime 2.5, MinTimeBetweenTruckAOEs 0.8}` |
| `0x8d5130` | 338 | `ecx = G` | — | effective mass along a direction at a point: `1 / (invMass + n . ((I^-1 (r x n)) x r))` (transcribed in outline from the disassembly; uses motion slot `+0x28` for the inertia) |
| `0x54bf40`, `0x6319d0`, `0x631a00`, `0x579a40` | 26, 38, 38, 153 | body | — | wake + angular velocity; set position; set rotation; rotation matrix to quaternion |

---

## 7. Wheel rays and contacts

- **Rays [obs].** `0x8c3d60` calls `0x8c0bf0` for each vehicle: for wheel k the ray starts at `p_k = origin_k + dir_k * len_k` and ends `50.0` further along `dir_k` (literal `0xc35238`); wheels for which the batch at
  `veh+0x1908` already reports a hit are skipped; unless the tweak `Switch Off Height Raycast` is on and `veh+0x67c != 0x1d`. The requests are written into the batch at `veh+0x190c` (from-points at `+0x24`, to-points at `+0x30`,
  stride 16). `0x8c3ce0` calls `0x8c0a20`, which casts them at once and flushes the queue `0x540c50`, or posts them to the ray-job queue depending on `[0xd73ebc]` (chapter 5 §11 row 9).
- **Self-hits [obs].** The two `cRejectRaycastChassisListener` classes (vehicle and keyframed truck) share slot 0 = `0x8c4c00`: `if ([event+4] == [this+4]) [event+8] = 1`, a 22-byte function that marks hits on the car's
  own chassis as rejected. (Its argument is a phantom-overlap event; `[this+4]` is the owner.)
- **From hits to forces [obs structure, ? formulas].** After the step, `0x8bfd60` turns the results into clearances (§6.1); `0x8c0e30` -> `0x8cd730` runs one state machine per wheel: `0x8c8e50` classifies the contact
  (`wheel+0xc`, from the ray result kind `[ctx+0x70]`) and a jump table sends the wheel to one of eight handlers. The handlers use the wheel curves (`LongSlipRatioToGripCurve`, `LatSlipAngleToGripCurve`,
  `VerticalLoadToLateralForce`, `SpeedToFrictionDownforceFactorCurve`) and the suspension spring settings; the arithmetic is the largest untranscribed block (about 12 KB). The weight-transfer loads of §6.1 are one input.
- **Grounded stick force [obs].** Step 25 applies, at each contact point, `F = -5.0 * m_eff * G` (slot `+0x54`), with `G = veh+0x1834..0x1840` and `m_eff` from `0x8d5130`; the origin of `G` is **[?]**.

## 8. The truck model `0x7d4740`

Documented here because it was misfiled until now; not transcribed. **[obs]** facts: 2,880 bytes; per slot (`this = model`): `[model+0x18]` enable byte; `[model+0xd4]` the truck's wheel/contact block (four entries
of 0x70 bytes at `+0x160` with a positive weight at `+0x1b4`); settings object `[model+0x120]` (0x260 bytes, `NemesisTruckPhysics`, registrar `0x82a2e0`, 5,730 bytes) with floats at `+0x0/+0x4/+0x8`, curves at
`+0xc/+0x54/+0x114` read through `0x579220`, floats `+0x15c..+0x16c`; the motion object of `[model]` (the truck's body) is written through slots `+0x40` and `+0x44`; a bicycle-model term `sin(angle) * speed / [model+0xc0]` (`fsin` on a low-passed angle in degrees, `0xba4c8c`) scales the vector at `body+0xf0` into an angular velocity **[inf]**; the correction branch uses `MaxOffCourse (25)`, `minoffCourse (2)` and `correctionAngVelScaler (0.5)`. The names of the 0x260 settings are available from `0x82a2e0` (not extracted here).
**TODO**: run the registrar extractor on `0x82a2e0`, name the fields, transcribe.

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
| 1 | Steering `0x8d38e0` / `0x8d3170`, drift `0x8d4670`, collision `0x8d2720`, low-speed `0x8d2360`, drive torque `0x8bff30`, body roll `0x8d1f10`, wheel state handlers (12 KB) | the tools in `tools/vehicle` (`symx.py`, `xref_settings.py`) give the straight-line skeleton; branches need manual reading |
| 2 | Names of the 0x260 truck settings; transcription of `0x7d4740` | registrar `0x82a2e0` |
| 3 | Meaning of `veh+0x67c` values (0x1d, 0x1a, ...) and of the controller queries `78f760` / `78f780` | the state object at `+0x670` (constructor `0x8cafb0`, helper `0x8c9270`) |
| 4 | Constructor value of absent settings | `0x8d9e20` |
| 5 | Order of the 12 surface materials (`HandlingModifiers/SurfaceMaterials`) and the surface type 11 rejected by `0x8d1890` | the 12 group names are alphabetical in the files; the slot order is not proven |
| 6 | `atan2` / `sin` bit-exactness against the x87 | outside static analysis |
| 7 | Origin of `G` (`veh+0x1834`) and of `veh+0x14c`, `veh+0x558`, `veh+0x564` | writers inside `0x8bf520`, `0x8bdbb0`, `0x8c0e30` |

## 12. Checks and code

- [`specs/checks/check_vehicle_update.py`](../../specs/checks/check_vehicle_update.py): 79 assertions (order, bounds, call sequence, object layout, binder, truck chain, motion slots, curve evaluator, device flags,
  constants, instruction patterns of every transcribed function, byte fingerprints, float32 recomputation of the test examples, generated settings in sync).
- Crate `ss/ss-vehicle` (pure, `#![forbid(unsafe_code)]`, builds for `wasm32-unknown-unknown`): `curve`, `params` (lookup trait), `settings` (generated by `tools/vehicle/gen_settings.py` from the registry: 18 structs,
  227 registry entries), `motion`, `kinematics`, `gates`, `ground`, `high_speed`, `catchup`, `input_timer`, `weight_transfer`, `aero`, `brake`, `in_air`, `rest`; 37 unit tests and 2 data tests (all 71 files load, 54 complete).
- Tools: `tools/vehicle/disasm.py` (section-aware reader; refuses BSS), `symx.py` (symbolic x87/SSE transcription of straight-line code), `xref_settings.py` (configuration reads of a method), `globals.py`, `refs.py`,
  `gen_settings.py`.

## Mistakes recorded while writing this chapter
- The first reading of the 0x7d4740 object as the cars' model (inherited from chapter 6) came from the `9.81` literal and the motion-slot calls; the chain of §1 contradicts it.
- A linear sweep of a function stops before a final `ret` when the function ends in a jump table (`0x8bf520`: 1,541 bytes, not 1,538); a callee-pops-N stack model needs the real end.
- A label reset that also resets the symbolic stack pointer renames locals across the function; the same stack slot then looks like two variables (the speed slot of §5).
