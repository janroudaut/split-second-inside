# 39 — The first lap: gluing eight crates into a car that drives on a drawn road (`ss-sandbox` and the `--level` mode of `ss-native`, task P10)

**The question.** By this point each subsystem exists on its own and was checked on its own: archives, vehicle physics, camera, level data, materials, shaders, scene renderer. **Do they compose? Put the real car on the real start slot of a real level, drive it for twelve seconds, and see whether the numbers stay deterministic, the picture agrees with the physics, and the controls turn the right way.** The sandbox adds no knowledge of the exe, only the glue and the measurements below, so the interesting results are the failures it exposed: a mirrored picture, an invisible car body, and an albedo-only image.

> Provenance: written by Claude under human direction. Code in `ss/ss-sandbox/` (library, no I/O, wasm32 builds), `ss/ss-native/src/sandbox.rs` (archives from files, command line, headless modes), additions to `ss/ss-scene/` (textures, sampler states, instance matrix, draw grouping) and `ss/ss-render/` (adapter limits, `render_with`). Check `specs/checks/check_first_lap.py`; tests `ss/ss-sandbox/tests/{replay,render}.rs` and the unit tests of `src/`. Tags: **[obs]** measured by the check or a test, **[inf]** chosen or deduced, **[?]** open, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). The sandbox integrates the crates of docs/27, 33, 34, 36 and 37 (see [34](34-level-crate.md), [37](37-scene-renderer.md)).

> **Update (docs/41):** the `ss-native` window now runs a race (countdown, laps, respawn, rewind; Y / R and Back / T); `Options::race` is off by default so the replay of this document is unchanged.

> **Update (docs/40):** the lit image, the car body mesh, the sky and the four stand-in wheels now exist; sections 5 and 7 below describe the state before that work, and `--view 0` now shows the lit image (`--view 5` the albedo). The docks asphalt of section 5 was not reproduced.

## 1. Result: it runs, and the picture is not yet the game's picture

**[obs]** `ss-native --level downtown --game-dir <folder>` opens a window, loads the 1,348 static models of the level with their textures (71,146 draws, 184 pipelines, no build error; 16 s on the RTX 3070 Ti, 25 s on the software adapter), builds the collision world of the level (157,303 triangles of the world and track meshes, no crop) and puts a Musclecar_12 on start slot 1, then runs the fixed 1/60 s simulation under `ss_game::DisplayLoop` with the vehicle model of docs/36 and a follow camera. Input comes from the keyboard (a virtual pad) and from the physical pads through `ss_pad::pump`. `--png N` renders N frames offscreen and writes a PNG, `--replay <file>` writes the car state of a scripted drive, one line per tick, without a GPU. On the Windows laptop (DX12, hardware GPU) the three modes run; the window mode held 20 fps and exactly 60.06 ticks per second at `--display-rate 60`. What is **not** a result: the picture is the albedo channel of the G-buffer, not a lit image (section 5), and the car is a red box where the body mesh should be (section 7).

```mermaid
flowchart LR
  A["ss-native<br/>FileArk, window, pads, keyboard"] -->|"Archives (dyn ArkSource)"| S["ss-sandbox::Session"]
  S --> Sim["Sim: ss-driving Level + Car<br/>1/60 s, Controls per tick"]
  S --> Ch["Chase: SpringToLocation<br/>(ss-camera)"]
  S --> V["Visual: ss-scene Scene + Textures<br/>G-buffer, car box, resolve"]
  L["ss_game::DisplayLoop<br/>ticks, alpha"] --> S
  Sim -->|"StatePair<Transform>"| V
  Ch -->|"Camera::lerp(alpha)"| V
```

## 2. Where things live: a library with no I/O and a native shell

| Part | Content |
|---|---|
| `Archives` | the four archives of a level as `&dyn ArkSource`: `resident.ark`, `<level>.ark`, `.static.ark`, `.stream.ark`; `ss-native` implements them over `std::fs` (read only) |
| `sim` | `Sim::new` (car configuration and `.rdata` from resident, start grid of the subtrack, `ss_driving::level::build` for the world, track and props files, `Car::spawn` at the authored slot), `Sim::tick` (Havok step then the update of the car, chapter 6b section 10) |
| `replay` | `Script::first_lap`, the TSV (`tick x y z qx qy qz qw mph forward_mph wheels steer_angle steer throttle brake`), `run` through the `DisplayLoop` |
| `session` | `Session`: simulation, chase camera, `StatePair<Transform>` of the car, `frame(alpha)` (decision C9: positions lerp, orientations slerp) |
| `chase` | follow camera, view and projection matrices |
| `textures` | texture hash to DDS bytes (section 4) |
| `visual` | `Visual`: level scene, car box, G-buffer resolve; `offscreen`: N frames to PNG; `png`: encoder and readback |
| `input` | `Controls` from the polled `InputState` |

Command line of `ss-native` (all optional but `--level` and the game folder): `--game-dir <path>` or `SS_GAME_DIR` (read only), `--level <name>`, `--subtrack <a..>`, `--car <name>`, `--slot <n>`, `--display-rate <v>`, `--adapter <v>`, `--png <frames> [--every <n>] [--size WxH] [--view 0..3] [--out <dir>]`, `--replay <file> [--ticks <n>]`. `tools/win-run.sh` builds the Windows binary and translates `SS_GAME_DIR` into a Windows path (`WSLENV` flag `/p`). Without `--png` and `--replay` the window opens at the display rate of `ss-display` (30 Hz by default, as the original). `--pad-debug` (one status line per second), keys: arrows or WASD, Space for the handbrake; pads: right trigger or A is the gas, left trigger or B the brake, X the handbrake, the left stick steers. Only every `--every`-th frame is rendered and kept; the others advance the simulation.

## 3. The simulation side is deterministic across display rates

**[obs]** The whole level mesh is used (no crop): loading takes 0.65 s, a tick of the car on 157,303 triangles about 3 ms in release (600 ticks in 1.8 s). **[obs]** The scripted drive (full throttle, steer 0.4 for 2 s to each side, then brake) is byte-identical between two runs and between the display rates 30, 60, 144, 240 Hz and uncapped (the replay host stops after exactly 720 ticks whatever the frame cadence): 170.6 m travelled in 12 s, peak 71.4 mph, four wheels down after the first 2 s. The replay file is `out/first-lap/replay.tsv` (git-ignored).

**[obs]** Frame check. The collision boxes of downtown, docks and nem_training lie inside the box of the union of the static model bounds (within 0.1 m; same axes, no sign flip; the render box is larger because it includes the backdrops), and the car spawned at the authored slot of downtown drives along the road that is drawn there (figure 1 of section 8). The start matrix is mirrored (docs/36 section 6) and is never applied as a render matrix.

**[obs]** Steering sign (corrected, section 6a). A positive `Controls::steer` turns the car to the **right** of the corrected picture (`replay.turn_toward_right_steer_pos`, 35-tick pulses of +-0.3, symmetric), so the stick maps straight to `steer` (`input::controls`, no negation). The first version negated the stick because the picture was mirrored (section 6a). **[?]** That +steer is right in the original's own input value is consistent with this but not read from the exe.

## 4. Textures: 618 distinct hashes, all of them reach the GPU

**[obs]** The sampler `texture` hash of a material record is the hash of an `SXET` entry (docs/17 section 6.1). `textures::Textures` indexes it over three sources: the `Manifest` of the level (`ss_assets::level`, which pairs the large half of each streaming entry with its `.bin` of the stream archive: the full-size image is preferred, the embedded one is the fallback), the container tables of every `SXET` of `resident.ark` (read by their first `0x28 + 0x40 n` bytes only, the container is decoded on first use) and nothing else. For downtown the 71,146 draws request 618 distinct hashes and all 618 reach the GPU. `ss_scene::texture` uploads a DDS as it is (**[ctx]** `Bc1/2/3` are the block-compressed formats that Direct3D 9 knew as DXT1, DXT3 and DXT5; `Bc1/2/3` to `Bc1/2/3RgbaUnorm`, `A8R8G8B8` to `Bgra8Unorm`, mip chains and cube faces in the layer-major order of the DDS), checks the upload with an error scope, and falls back to the 1x1 placeholder when the device has no `TEXTURE_COMPRESSION_BC` (`ss-render` and `ss-native` now ask for it), when a compressed base level is not a multiple of 4 (wgpu rejects it: the small embedded placeholders of 2x2 and 1x1 textures) or for compressed volumes; there is **no CPU block decoder**, so a browser without BC showed placeholders **[?]**. Superseded: [45](45-web-build.md) section 4 adds the CPU decoders (BC1, BC2, BC3, BC5), 618 of 618 uploaded without BC.

Samplers are bound by the pixel sampler register (`Binding::code_register`, IRDS `slot`), vertex samplers always get a black texture (the car's damage-deformation texture reads zero offsets), samplers the engine feeds (shadow, reflection, G-buffer inputs) keep the white placeholder. Sampler states: address raw 0 repeats and 2 clamps, the filters map to linear or nearest, anisotropy is used when the minification filter is 3 and all filters are linear **[inf]** (docs/33 section 5.2); the LOD bias of 65 samplers is dropped (WebGPU has none). Texture values are sampled as linear data, not sRGB **[inf]**: the D3D9 default without `SRGBTexture`; whether the shaders convert is not checked.

## 5. What the picture is: the albedo of the G-buffer, not a lit image

**[obs]** The lighting stage `0x88c180` and the engine constants it consumes are not decoded (docs/37 section 6), so the slice shows the **albedo channels of RT0 of the G-buffer** (`resolve.wgsl`; `--view 1`, `2`, `3` show RT1, RT2 and the alpha of RT0). This is a stand-in, not the original's image: no light, no shadows, no reflections, no sky object (the black above the horizon is the cleared G-buffer), no post chain. Engine constants fed: `TransViewProj`, `Trans`, `NormalTrans`, `WorldCameraPos` (docs/37 section 4); all the others stay zero (lighting, motion blur, mip bias, fades, `gPackedOutput`, vehicle paint). The albedo of the static models looks right with them zero (figure 1), but **no per-constant measurement was made**: which of the zeroed constants change RT0 is open **[?]**. Counter-example seen: on docks the asphalt of the grid is black (figure 3), probably a material whose output depends on a zeroed constant or on the lighting stage **[?]**.

**[inf]** Projection: the vertical angle of 55 degrees at 16:9, near 0.2 (the clip-plane behaviour raises smaller values to 0.2, docs/27 section 3), far 1,000 m. The far plane is a performance choice: with 3,000 m the first frame draws 48,680 entries and the window ran at 7 fps, with 1,000 m 25,763 and 20 fps (the original streams sectors up to 400 m, docs/34 section 3.2, and has its own backdrop pass); the Space Needle of the first figure is the last thing that survives. The draws of the depth-tested passes are grouped by pipeline and material once (`Scene::finish`), the camera constants of a material are patched in a CPU copy of its bank and written once per frame.

**[obs]** Superseded by P15 (docs/37 section 8): the far plane is no longer the performance lever. The slice loads one light rig of the six that the archives carry (downtown A: 226 models, 12,221 draw entries instead of 1,348 and 71,146, which were six stacked copies of every sector), draws each sector at the level of the exe's rule (distance, visibility row, frustum) and projects to `max(1000, 4/3 x Low LOD distance)` metres; the window runs at 100 fps on the RTX 3070 Ti where it ran at 7 on the same machine today.

## 6. The camera and the input

**[obs]** The follow camera is the game's own `cChaseCamera` (`ss_camera::chase`, docs/27 section 8), built from the `ChaseCamFile` of the car (MuscleChaseLowEnd for Musclecar_12, read from `resident.ark`) and fed each tick with a `Subject` taken from the simulated car. An earlier version used a `SpringToLocation` stand-in with inferred offsets (6 m / 2.2 m / 55 deg) on the wrong belief that the chase class had no data: the files were unnamed, not absent. The camera is updated once per tick and interpolated between the last two ticks with `Camera::lerp`, the car pose with `StatePair<Transform>` (decision C9).

**[obs]** `--intro` (race mode) plays the level's start cinematic before the countdown (`ss_sandbox::intro`, docs/27 section 9): the scripted cameras of `startline_p` for 5.0 s under a letterbox, then the chase camera (running underneath the whole time) takes over through the sequence's own blend. The sim holds the car (`Race::pre` = 300 ticks), so the replay of a run without `--intro` is untouched. `--camera chase|bumper|bonnet` picks the player's camera (files of the car's `BumperCamFile`/`BonnetCamFile`); the right bumper or key C cycles chase and bumper (docs/27 section 12). There is **no separate grid camera**: the `d6`/`e0` pictures of docs/40 are the chase camera at rest (docs/27 section 9.5).

**[obs]** The keyboard is a virtual pad (`PadEvent`s on pad 1000) polled with the physical pads through `EventInput`; the first pad drives. `ss_pad::pump` is called each frame as in the platform loops of docs/32.

### 6a. The pad directions looked wrong because the picture was mirrored

**[obs]** First interactive test (Xbox 360 pad, Windows): the directions did not look right. Cause: the view matrix was built as a plain left-handed look-at (**[ctx]** Direct3D's convention), which draws the level **mirrored in x** against the original. Evidence: the original's first frame of downtown (`scratchpad/ref/race_live.png`, same start) has the red arch and palm on the left and the concrete gantry with the light rig on the right; the slice showed them swapped. With the right row of the view negated (`chase::view`) the arch is on the left, the "SPLIT/SECOND" lettering of the grid gantries reads correctly and the grid markings match. Front faces stay clockwise: with `Ccw` the gantry panels show their backs (tried, rejected). This agrees with the mirrored start matrix (determinant -1, docs/36 section 6): the data frame is mirrored against what the original shows. Because the controls had been tuned against the mirrored picture, the stick was negated; with the corrected picture a stick pushed right gives `steer` +1 and turns right.

**[obs]** Not the cause, checked: gilrs on Windows (XInput backend) gives the left stick X over [-1, 1] (right positive), the right trigger as `RightTrigger2` analogue 0..1 (read live: 1.00 when pressed, 0.00 at rest), two pads listed (physical plus keyboard), the physical one first (ids sort, keyboard is 1000). Car forward is +z in the data frame and the start slot drives along the track. Keyboard arrows go through the same virtual pad (`LeftX` -1/+1), so they follow the same sign.

**Live diagnostic.** `ss-native --level <name> --pad-debug` prints one line per second: pads seen (keyboard included), first pad stick x/y, triggers, resulting steer, throttle, brake, speed and heading (`input::diagnostic`).

## 7. The car body does not render yet: the position never reaches the output

**[obs]** The body model of a car is `vehicles/bodies/<car>/<car>_high.model` (and `_low`; the frontend copy is `vehicles/frontend/bodies/<car>/<car>.model`), an `r0108` file of `resident.ark` found by hashing candidate paths; the textures are `vehicles/bodies/<car>/<car>.textures` (all named in `ark-names.tsv` by the P11 rules, `docs/03`). Loaded with the resident library it gives 35 draws (opaque 4, alphatest 9, posh_alpha 3, corona 6, shadow_opaque 13) and builds its 15 pipelines, but **nothing appears**, at any camera position, with culling off, with the model matrix inside or outside `TransViewProj`, with the paint colours set and with black or white vertex textures. Run through the interpreter with a zero vertex texture, the three opaque vertex shaders return only the translation of the model matrix whatever the input position and whatever the six values tried for `DeformVertexPosition_DeformTextureProperties`: the position does not reach the output through the paths fed. **[?]** The decoded positions of the body buffers are small (0.04 to 1.9 against body extents of 2 x 1 x 4.7 m), so the buffers probably need the variant B streams and bone data (docs/17 section 5.5) and the vertex-texture skinning path (`vertexTextureSkinning_packedData`) that `ss-scene` does not feed. The slice therefore draws the chassis collision box of the physics (docs/36 section 4: 4.75 x 1.86 x 1.69 m, bottom 0.25 m above the origin) in red into the G-buffer. The body loading code was removed; the paths above are the starting point.

## 8. Pictures

Rendered by `ss-native --png`; the files are in `out/first-lap/` (git-ignored, not published).

| File | Adapter | Content |
|---|---|---|
| `win_downtown/frame_0160.png` ... `frame_0480.png` | RTX 3070 Ti, DX12 | downtown, slot 1: figure 1 is the start, the last frame shows the car after the scripted turns against the barrier on the right |
| `win_docks/frame_0120.png` | RTX 3070 Ti, DX12 | figure 3: docks, black asphalt |
| `test_frame_120.png`, `test_frame_240.png`, `frame_*.png` | llvmpipe | the same scene on the software adapter (the pictures agree by eye; no pixel comparison between adapters was made) |

## 9. Verification

`check_first_lap.py`: the car model paths, the camera constants against the data, the Rust figures (replay determinism across display rates, steering sign, travelled distance, pipelines, textures, lit and changing frames), the native `--replay` bytes against the test's file, `--png` output, the error without a game folder, git-ignore, the wasm32 command of `specs/run.sh`, no `unsafe` and no I/O in the library, the rows of docs/18 and of the annex. Not measured: the window in use by hand (keyboard and pad were not touched; the window mode ran for 300 frames), the hybrid-adapter choice beyond the log line, any browser (the web build is [45](45-web-build.md)).

## 10. Not done

The lit image (lighting stage, light rigs `.gbx`, shadow and reflection cameras), the car body mesh, wheels, the sky object, the post chain and tone mapper, particles, props and powerplay models (instance transforms undecoded), the sector visibility rule (a sphere test and a far plane instead), a lap counter and checkpoints (`track.checkpoints` is decoded in `ss-level`, not used), AI cars, the contact-event processing and the mode state machine of the vehicle (docs/36 section 10), the original's chase camera, audio, a CPU block decoder for BC textures, sRGB handling, the sampler LOD bias, split screen, the settings screen (the CPU block decoder exists since [45](45-web-build.md) section 4).

## 11. Mistakes of this task

Recorded here for the supervisor to merge into `docs/mistakes.md`; the final report of the task carries the same list.

1. **Quaternion to matrix transposed.** The first `model_matrix` filled the rotation in its transposed form (a 90 degree yaw sent local +z to -x); caught by its unit test. Fix: standard rotation matrix, rows of the D3D matrix are its columns.
2. **A steering test measured a wall.** A pulse of 120 ticks at 25 mph ended with the car against the right-hand barrier, so +0.4 and -0.4 looked asymmetric (-0.36 against -0.05); the symmetric result needed a 35-tick pulse. Cause: a long input on a real track, not a model fault. Fix: short pulses, compared with the straight run.
3. **PNG on every frame in a probe.** A 200-frame probe encoded and read back every frame: 486 s on the software adapter. Fix: only every N-th frame is rendered (`Config::every`).
4. **The invisible car chased through the wrong layers.** Culling, the model matrix inside `TransViewProj`, paint constants and the vertex-texture placeholder were each tried one run at a time (about a minute each) before the interpreter showed that the position never reaches the output; the interpreter should have been the first step. Fix: the box stand-in and section 7.
5. **Debug switches left in the scene crate.** Environment switches for culling, the matrix experiment and test paint constants were added to `ss-scene` while probing; removed before committing (the constants stay zero).
6. **wgpu 30 readback.** `get_mapped_range` returns a `Result` in this version (compile error only).

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Do the crates compose into a drive? | yes: 1,348 models, 71,146 draws, 184 pipelines, 157,303 collision triangles, a Musclecar_12 on slot 1 | **[obs]** |
| Is the simulation deterministic? | yes: byte-identical across display rates 30, 60, 144, 240 Hz and uncapped, 720 ticks, 170.6 m, peak 71.4 mph | **[obs]** |
| Does the picture agree with the physics? | yes after one fix: the view matrix drew the level mirrored in x; with the right row negated the arch, palm and gantry lettering match the original screenshot | **[obs]** |
| Which way does +steer turn? | right, in the corrected picture | **[obs]** |
| Do all textures reach the GPU? | 618 of 618 distinct hashes of downtown | **[obs]** |
| Does the car body render? | no: the three opaque vertex shaders return only the translation; a red collision box stands in | **[obs]** |
| Is the image lit? | no: the albedo of RT0 (later superseded by [40](40-lighting.md)) | **[obs]** |

**What is not known yet.** Whether the zeroed engine constants change the albedo; why the docks asphalt is black; whether +steer is the original's own input sign (consistent with the data, not read from the exe); how the body buffers get their variant B streams and the vertex-texture skinning path; whether a browser without BC support is acceptable (answered by [45](45-web-build.md) section 4: a CPU decoder now exists).
