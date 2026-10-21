# 40 — Lighting: how a deferred 2010 frame becomes a lit picture, and the corrections it took

**The question.** Chapter [37](37-scene-renderer.md) draws the G-buffer; this note is about turning it into the image on screen. **What does the original's lighting stage compute from the light rig, the sky and the car, in what colour space, and how close does a port that reads it from the bytecode get to a captured frame?** The constraint is the one of every note here: no source, so the shader is read instruction by instruction (63 instructions for the sun and sky combination), the constants are traced to the writers in the executable, and the result is compared with frames captured from the running original. Because each measurement exposed an earlier mistake, the note is a sequence of corrections, and it is organised that way on purpose: the table below says which section holds what is true now.

> Provenance: written by Claude under human direction, task by task (P5e to C22). Tags: **[obs]** measured by the check or a test on the exe or the data; **[inf]** deduced from shader code or data ranges, not confirmed by a second source; **[?]** open; **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). Follows [37](37-scene-renderer.md) (scene renderer) and [39](39-first-lap.md) (first lap).

**[ctx]** In 2010 a PC pipeline written for Direct3D 9 treated display output as gamma 2.2; where a shader had no hardware sRGB write, it applied the power itself. **[obs]** This exe does both: it writes `pow(c, 1/2.2)` in a shader and converts its vehicle colours with `pow(c, 2.2)` (sections 24 and 25). **[ctx?]** A paraboloid map was a common way to give a car a dynamic reflection on hardware of that generation; section 18 measures the exe's own.

## How to read this note

| Sections | Task | What it settled |
|---|---|---|
| 2 to 11 | P5e | the car body is a cage of 291 points in a vertex texture; the rig names, the sun and sky combination `ss_global_light_pass`, the engine constant bank, the sky object |
| 12 | P5f | the P5e picture was the unlit branch; wheels, post chain, cascaded sun shadow, the lit flag |
| 13 | P5g | final overlay, motion blur and depth of field read, car paint, environment map, comparison harness |
| 14 to 15 | P15, P5h | one light rig of six; effects status after docs/48 |
| 16 to 20 | R5 | the per-frame writer `0x88ac50`, the sun axis, light scattering, livery compositor, reflection map, post-process state machine |
| 21 to 23 | X1, A1, B3 | the lens flare; the original's car is the Ryback Tornado; the by-unit sampler bug; the white speckle is shadow acne |
| 24 to 26 | C1, E1, C22 | the lavender body is a missing `pow(c, 2.2)`; where the exe reads and writes sRGB; the exposure, bloom and tone chain |
| 27 to 28 | K25, N26 | rule G1 on seven conditions; the rig's `Set Name` picks the colour cube, `Emissive Scale` feeds the materials, the sky-box gaps lie inside the port's pose range |

## Corrections that supersede the text below

> **Corrections (R5, sections 16 to 20):** the sun axis of section 3 was wrong (the exe's formula is `(sin r cos e, -sin e, cos r cos e)` with `r` in turns of 2 pi), the writer of the lighting constants of section 5 is located (`0x88ac50`), the light scattering is fed and drawn, the livery is composited (section 12.5, 17), the body reflects a real paraboloid map rendered around the car (section 13.3, 18), and the post-process states fade and are chosen by the game state (sections 13.1, 19).
>
> **X1 (section 21):** the offscreen `--hud` hang of R5 was the physics step (fixed by R6), not the post-process state loop; the Start Grid fade was looked at in the offscreen path; the lens flare is drawn.
>
> **C22 (section 26):** the exposure, bloom and tone constants are read from the exe: `A = Key` with no `Max^-rate` stand-in, the filmic curve is always on (`Filmic Enabled` is dead data), the luminance is a centre-weighted blurred measure with +-1/32 taps, the bloom sigma is `Blur Amount` and the bright pass reads the 1/8 level; the tables of sections 12.3, 13.1 and 19 below are corrected there (EMD 0.050 to 0.026 against the original idle frame).
>
> **N26 (section 28):** the rig's `Set Name` (not its own name) picks the colour-cube directory **[inf]** (season event 4, `sunset_02`, had no cube: saturation 0.259 to 0.459 against 0.435 in the original), `Emissive Scale` feeds `sslighting_constants1.z` of the material shaders **[obs]**, and the K25 sky-box luma gaps of section 27.3 lie inside the port's own range over 24 camera poses **[obs]**: not attributable to rig inputs from these frames, camera heading being the likely cause **[inf]**.
>
> **Correction (P5f, section 12):** the P5e picture was the *unlit* branch of the lighting shader (albedo only): the level never had `gbuffer_MotionID` or `sslighting_reflectionConstants` fed, and a zero flag byte means unlit. Sections 1, 4.2, 5, 7, 8 and 9 below describe P5e as written; section 12 states what is true now (lit, shadows, wheels, post chain).

Code: `ss/ss-assets/src/deform.rs`, `ss/ss-scene/src/lighting.rs` and the additions to `scene.rs` (`set_deform_points`, `set_engine_constant`, split G-buffer / forward phases, `Targets::depth_linear`), `ss/ss-sandbox/src/{rig.rs,visual.rs,lum.wgsl,resolve.wgsl}`. Check `specs/checks/check_lighting.py` (22 statements), tests `ss/ss-sandbox/tests/lighting.rs`. Marks: **[obs]** measured by the check or a test on the exe or the data; **[inf]** deduced from shader code or data ranges, not confirmed by a second source; **[?]** open. Follows docs/37 (scene renderer) and docs/39 (first lap).

## 1. The first-lap picture is lit by the exe's own shader (superseded in part by section 12)

**[obs]** The first-lap picture is now lit: the G-buffer of docs/37 goes through the exe's own lighting shader (`ss_global_light_pass`, the sun+sky combination), the sky object is drawn into the G-buffer, the car body mesh renders with its paint colours, and a log-average exposure maps the half-float `color` target to the screen. Software adapter (llvmpipe) and RTX 3070 Ti (DX12) give the same picture by eye (figures in section 9). **What is stand-in:** the sun direction axis convention, the diffuse ramp spacing, the tone curve, the wheel models (chosen by size, section 2.3), the car's paint mask, and no shadows, reflections, local lights, light scattering, bloom or motion blur (section 8).

## 2. The car body is a cage of points, not a mesh of positions

### 2.1 The vertex shaders returned only the translation because their positions come from a texture **[obs]**

The body is a variant B `r0108` (docs/17 section 5.5) of 22 nodes and 35 draws. Its vertex streams are **not positions**: the declaration of the opaque pass reads `float16x4` position, `float16x4` texcoord 0, `float16x4` texcoord 1, `float16x2` texcoord 2, and the vertex shader (79 instructions) uses them as a *cage frame*:

```
P = Pc + v0.x (Pa - Pc) + v0.y (Pb - Pc) + normalize((Pa - Pc) x (Pb - Pc)) v0.z
n = same frame applied to v1.xyz        (a, b, c) = (v1.w, v2.x, v2.y)
```

`Pa, Pb, Pc` are three **texels of the vertex texture** `DeformVertexPosition_DeformTexture` (register `s2`), addressed `u = index * c48.x + c48.y`, `v = 0.5`. With the texture bound to the 1x1 black placeholder (docs/39 section 7) every `P` was zero, so only the model matrix reached the output. The aux streams of variant B (docs/17) are copies of `(v0.xyz, 1, v1.xyz, 0)` per vertex, not the cage.

### 2.2 The cage is the file `<car>.deform` **[obs]**

The texture holds the points of `<Resident>|<dir>/<name>/<name>.deform` (`0xad6380`, magic `0x44464d02`, packet diagram in `deform.rs`): 291 points of `(x, y, z, 1)` for Musclecar_12 after an 8-word header. `0xac0000` (the texture setter, called from the deform pass `0xad59c0`) writes `DeformTextureProperties = (1/W, 0.5/W, 0, 0)` with `W` the texture width (`fdivr [0xba0ec4]`, 0.5), so `u = (index + 0.5) / W`: one texel per point, `W x 1`. The deform pass renders damaged positions into that texture with `shaders/deform.ovs/.ops`; at rest the texture is the file's points **[inf]**. `ss-scene` uploads them as `Rgba16Float` (half-float precision, error below 1e-3 m) and feeds the constant. **Proof without a GPU:** rebuilding the 16 meshes of the body from the formula above fills the node boxes of the model within 0.0005 m (`tests/lighting.rs`, `car.worst_box_error_m`), so the layout, the index order and the file offset are right.

### 2.3 Placement, wheels, paint

- The body scene is drawn with `Scene::set_camera_model`: `Trans` is the car matrix, `NormalTrans` its rotation, `TransViewProj` includes it. The red collision box of docs/39 is drawn only when the body does not load.
- **[obs]** Wheel centres are the four triples of `<car>.rdata` (front +x, front -x, rear +x, rear -x; y = 0.318 front, 0.339 rear, i.e. the radius). **[?]** The wheel model names are not in `ark-names`: no string of the exe gives a path (the vehicle record has `%s.model`, `%s(noassert)|%s/%s/%s.model.stream`, `Vehicles/Bodies/%s/%s.rdata|.xml|.mainColl` only) and 24 candidate stems times 8 directories matched nothing. 43 `r0108` models of `resident.ark` with seven nodes use the texture `60990f94`, which `musclecar_12.textures` holds; of those, sizes 0.36 x 0.64 and 0.36 x 0.68 match the two radii. **[inf]** The slice draws `1f008d6c` at the front and `09ca4190` at the rear (override: `SS_WHEEL=<front hex>,<rear hex>`); wheels are static at the rest position of `.rdata` (no spin, steering or travel). The left side is the right model turned 180 degrees about the vertical.
- **[obs]** Paint: `Vehicles/ColorPalettes/Musclecar_12/00` of `vehicles/vehiclecolors.params` (paint 0.055 grey, lacquer 0.114 grey, flake 0.52/0.15/0.19) feeds `VehiclePaintAndDamage_paintColour/lacquerColour/flakeColour`, so the car is black. The livery (`<car>_bodyPaint.textures`, composited at run time from `Vehicles/Compositing/Stickers`) is not built. **[?]** `sslighting_reflectionConstants.z` multiplies the diffuse-texture alpha that selects "texture instead of paint" in the car pixel shader; with 1 the body is the white base texture, with 0 the paint shows. The slice uses 0.

## 3. The light rig is a `.params` file named by `subtracklightrigs.txt` **[obs]**

`resident/environments/subtracklightrigs.txt` (`level:SUBTRACK:rig`) names the rig; the level archive holds **`lightrigs/<rig>/<rig>.params`** (the `.gbx` of docs/34 section 8 holds only local ambient boxes: nine `Ambient Light` entries, no sun). Names are hashed in lower case (`skydome/skydome_midday.model` is the entry of `Skydome_Midday`). Groups read by `rig.rs`:

| Group of the rig | Used for |
|---|---|
| `Lighting/sun`: `rotation` (-2..2), `elevation` (-1..1), `*spec offset`, `specular` colour | `sslighting_light_dir`, `sslighting_light_dir_spec`, `sslighting_specular` |
| `Lighting/sun/diffuse` `0`..`5` (six colours, 0 black, 5 brightest) | the ramp texture `deferred_lighting_NDotLTex` |
| `Lighting/Sky`: `Filename`, `Rotation` (deg), `Height` | the sky object (section 6) |
| `Lighting/Radiosity`: `Tweak Color`, `Tweak` | `sslighting_radiosityTweaks` (section 5) |
| `Lighting/ambience_vehicle` and `ambience`: `ambient`, `sky`, `ground` | `sslighting_ambient/sky/ground` of the car |
| `Lighting/kicker`: `diffuse`, `rotation`, `elevation` | `sslighting_diffuse2`, `sslighting_light_dir2` of the car |
| `Lighting/Emissive`: `Sky Emissive Scale` | `sslighting_constants1.w` (unlit scale) **[inf]** |
| `Lighting/sun shadow`, `Lighting/ATV_LS`, `Lighting/ReflectionMap/*`, `PostProcess` file | shadows, light scattering, reflections, post (section 8) |

**[inf]** Units and axes: `rotation` in multiples of pi radians about the vertical, `elevation` in multiples of pi/2; the light travels along `-(cos e sin r, sin e, cos e cos r)`. Nothing in the exe or the data confirms the axis convention; the visible sun disc of the sky texture is the cross-check still to do.

Downtown subtrack A is `midday` (sky `Skydome_Midday`, rotation 247, sun rotation -0.361, elevation 0.402, specular 0.987/0.698/0.464).

### 3.1 Which rig a race uses **[obs]**

`subtracklightrigs.txt` lists several lines per subtrack (`airport_test_03:A:sunrise`, `airport_test_03:A:midday`); the line is a time of day, chosen by the season event, not by the level.

- **Resolver `0x790950(database, &subtrack, &rig)`**: walks the lines of the environment (stride 0x50) with two byte-exact compares (`0x530880`, no case folding). A line matching the subtrack and the rig name wins; else the first line of the subtrack; else line 0. It writes the line's names back and returns the **line index among all lines of the level**, which is the `k` of the sector models `<sector>_rig<k>` (docs/37 section 7). Callers: the game setup `0x4133e0`, the auto-cycle driver `0x415e90` and the environment loader `0x4ae930`, which feeds it the race setup fields `+0x1e0` (subtrack) and `+0x2f0` (rig name) and stores the index at `+0x2ec`.
- **Season race**: `0x414050` reads the rig name of the current (episode, event) with `0x772ab0` -> `0x775350`, i.e. the `LightRigName` attribute of the `Event` in `ui/logic/season.xml` (field `+0x9c`, registered by the event reader `0x77a020`), and stores it at `+0x2f0` of the race setup. The same event supplies the track and the subtrack.
- **No event (quick play, command line)**: the tweaks `game_setup/sub_track` and `game_setup/light_rig` default to `A` and `default` (`0x412fc0`); no line is named `default`, so the first line of the subtrack is taken (`sunrise` on airport_test_03 A).

All 72 events of the season name a (subtrack, rig) pair that is a line of their level; 30 of them are not the first line of the subtrack (for example airport_test_03 A `midday` x3 of the 7 events on that subtrack, downtown A `sunset_02`, docks C `midday_03`). Per-event table and per-level quick-play defaults: `specs/data/g1-rig-choice.tsv`. The first event of episode 1 is airport_test_03 A `midday`: this is the event of every original capture of A1/C1 (section 24.1); K25 added events 2 to 4 of episode 1 and three quick-play levels: the rule holds on all seven conditions (section 27.1). **[?]** The lookup of the environment by name (`0x7902e0`, a keyed map) was not traced; the port compares level names without case, as the season writes `Downtown` and the file `downtown`.

Port: `Rig::pick` (rule above), `Rig::index_requested` / `load_requested` (`SS_RIG` still overrides), `Options::light_rig`, `Season::rig_request` (subtrack letter and rig name of an event); `ss-native` passes both when a season event starts. Check `specs/checks/check_g1_rig_choice.py`.

## 4. The lighting stage `0x88c180` draws one full-screen quad per view

### 4.1 The shader is one of 294 combinations, named by a CRC-32 **[obs]**

`0x88c180` binds the target, sets the pass flags (`0x8936d0`: eighteen BSS bool tweaks, all zero by default), selects the effect `ss_global_light_pass` and draws a full-screen quad per view (`0x893920`). The effect's programs are the 294 blocks of `resident/global_shader_combos/global_light_shader_combos.fxc` (hash `0x26f00709`). The block name is `"0x%08x"` of the **CRC-32 (table `0xbc53d8`, standard polynomial, initial value and no final xor) of the combination string** built by `0x89eb80`:

`"GlobalLight OutputDepth"` [`" SplitScreen"`] followed, for each set bit of the feature mask in bit order, by a space and the feature name: bit 0 `gl_light_scattering`, 1 `gl_msaa_edge`, 2 `gl_shadow`, 3 `gl_sun_light`, 4 `gl_sky`, 5 `gl_local_light` (table at `0xd47970`); `" gl_shadow_max"` is appended when shadow and sun are set at key 1. The rule reproduces 146 of the 147 distinct names when the `Error` and `Debug` base strings and `gl_shadow_max` are included (a scratch run; `light.names_matched` = 128 counts the two plain bases only); the remaining one was not identified. Each block exists twice (device variants `0` and `2`). The slice uses block `0x6ad80284` = **sun + sky** (mask 24, variant 0 **[inf]**: variant 2 differs by 88 bytes, not analysed).

| Combination (mask) | Extra pixel inputs over sun+sky |
|---|---|
| `gl_shadow gl_sun_light gl_sky` | `WorldCameraPos`, `sslighting_constants2`, `ShadowMap_Poisson`, `_FilterScale`, `_SplitDists`, `_matProjections`, samplers `ShadowMap_texRotate`, `ShadowMap_texProjection0` |
| `gl_sun_light gl_sky gl_local_light` | `WorldCameraPos`, `TiledLighting_LightConstants` |
| `gl_light_scattering ...` | `lightscattering_extinction_per_metre`, `_ls_constants`, `_inscattering_color_to/from` |
| `gl_msaa_edge ...` | none |

### 4.2 What the shader computes (read from its 63 instructions) **[obs]**

Inputs: `s0..s2` the three G-buffer targets, `s3` the depth, `s4` the `NDotLTex` ramp (1 x N, row 0); constants `c21` `sslighting_specular`, `c22` `light_dir`, `c23` `light_dir_spec`, `c24` `constants1`, `c26` `reflectionConstants`; the vertex shader makes the uv and a view ray from four frustum-corner constants (`QuadRenderer_uvScaleOffset` c24, `QuadRenderer_FrustumCorners` c25..c28; bottom-right, bottom-left, top-right, top-left).

```
emissive = min(RT2.rgb k / (1 - RT2.rgb), 31)            k = c26.x          (inverse of the x/(x+k) packing)
z        = 1 / (depth c24.x + c24.y);  view = normalize(z ray)
n        = RT1.rgb * 2 - 1;  flags = RT1.a * 255 - 128;  unlit when floor(flags) != 0
albedo   = RT0.rgb^2;  power = RT2.a * 64;  specmask = 2 RT0.a
u        = (1 - n.c22) / 2;  ramp = NDotLTex(u, 0)
spec     = pow(sat(-(reflect(view, n).c23)) 0.999 + 0.001, power) specmask ramp.a
lit      = emissive + c21 spec + 2 albedo ramp.rgb
unlit    = albedo (RT0.a + 1) c24.w
out.rgb  = unlit ? unlit : lit;  out.a = flags / 255;  depth out = depth
```

The G-buffer packing is therefore (**[obs]** from the two most used static opaque pixel shaders of downtown (15,600 entries), the car body shader and the sky): RT0 = (sqrt(albedo), specular/2), RT1 = (normal/2 + 0.5, (128 or 0) + `gbuffer_MotionID.x`, over 255), RT2 = (baked light `x/(x+k)`, specular power / 64). This replaces the guesses of docs/37 section 2.3 (specular and motion are not in separate channels).

### 4.3 Feeding it (`lighting.rs`)

| Register | Value | Basis |
|---|---|---|
| `c21` | rig `sun/specular` | **[inf]** name and use |
| `c22`, `c23` | direction the light travels (diffuse, specular offsets added) | **[obs]** sign from `u = (1 - n.c22)/2` and `-(R.c23)`; axes **[inf]** |
| `c24.xy` | `(1/m14, -m10/m14)` of the projection, so that `1/z = depth c24.x + c24.y` | **[obs]** shader, derived from the matrix |
| `c24.w` | `Lighting/Emissive/Sky Emissive Scale` (1.33) | **[inf]** |
| `c26.x` | 1 | cancels with the packing constant `sslighting_reflectionConstants.x` of the material shaders; any positive value gives the same picture |
| frustum corners | `forward +- right tan(fovx/2) +- up tan(fovy/2)` in the world frame | **[obs]** (the normal is a world normal) |
| ramp | six diffuse colours at `u = 0, .2, .4, .6, .8, 1`, linear in between; alpha = luminance relative to colour 5 | **[inf]** spacing and alpha |

`wgpu` cannot sample a depth texture with a filtering sampler, so a copy pass writes the depth into `Targets::depth_linear` (`R32Float`, needs `FLOAT32_FILTERABLE`, now requested next to BC compression by `ss-render` and `ss-native`). The pass writes `color` and the depth (`oDepth0`) with the depth test off; the forward phase (`alpha`, `corona`) then loads `color` and the depth.

## 5. The engine constant bank (writer found in section 16)

Fed by `Scene::set_camera_model` (computed) or `Scene::set_engine_constant` (by name). "Writer" is the exe code that stores the value; **[?]** where I stopped at the registration of the handle. The handles of the lighting classes are created by constructors at `0x89b360` (`sslighting_ambient`, `_sky`, `_ground`), `0x89b450` (`NDotLTex`, `_specular`, `_light_dir`, `_light_dir_spec`, `WorldLightDir`), `0x89b670` (`_light_dir2`, `_diffuse2`), `0x89b720` (`_constants1`, `_constants2`, `_reflectionConstants`, `_radiosityTweaks`, `_uvOffsetAndScale`, `_matInvViewProj`, `_reflection_color`), `0x89b970` (light scattering); the vehicle constants by the constructor `0xac13d0` of `cVehicleShaderInterface` (also `Trans`, `NormalTrans`, `TransViewProj`, `ObjectCamera*`, the paint and damage names). The functions that write the floats behind those handles were not located.

| Constant (frequency on downtown) | Read by | Meaning **[obs]** from the shader | Fed with | Status |
|---|---|---|---|---|
| `TransViewProj` 71,158, `Trans`, `NormalTrans`, `WorldCameraPos` | vertex | matrices | camera and model | **[obs]** docs/37 |
| `sslighting_radiosityTweaks` 62,006 | static vertex | `o.rgb = vertexcolour3^w * c.rgb`: baked radiosity; becomes RT2 | `(Tweak Color rgb, Tweak)` of the rig | **[inf]** which rig value is the exponent; zero makes RT2 black |
| `sslighting_reflectionConstants` 61,542 (`x`) | static pixel | `k` of `x/(x+k)` in RT2; car: `y`, `z` also used | 1 (car: 1, 1, 0) | `x` **[obs]** cancels; `y`, `z` **[?]** |
| `MB_MipBiasConsts` 62,012 | static vertex | texture bias `(1 - w c46.x) c46.y` | 0 | **[obs]** zero gives bias 0 |
| `gbuffer_MotionID` 59,568 | pixel | added to the flag byte of RT1 (`c33.x`) | 0 | **[obs]** 0 = lit material |
| `gPackedOutput` c16..c20 / c37.. | vertex | extra interpolators (`o3.w`, `o4.zw`), flag test compares clip positions | 0 | **[obs]** no effect on RT0 with 0 |
| `Detail_FadeIn_nearDistance/fadeRange`, `_Far_` | vertex | distance fade of the detail texture | 0 | **[?]** not exercised by the first frames |
| `sslighting_ambient/sky/ground`, `_diffuse2`, `_light_dir2`, `_constants1/2` | car pixel | hemisphere ambient `ground..sky` by `n.y` plus a second light, written into RT2 | `ambience_vehicle`, `kicker` | **[inf]**; `constants1/2` stay 0 |
| `VehiclePaintAndDamage_*`, `ss_deferred_gbuffer_globalFace` | car | paint, lacquer, flake, dirt, undercoat, base metal; normal sign | palette 00; dirt 0; face 1 | paint **[obs]**, rest **[inf]** |
| `DeformVertexPosition_DeformTextureProperties` | car vertex | section 2.2 | `(1/W, 0.5/W)` | **[obs]** writer `0xac0000` |
| `sslighting_specular/_light_dir/_light_dir_spec` | light pass | section 4 | rig | section 4.3 |
| `WorldLightDir`, `ObjectLightDir`, `lightscattering_*`, `uvrotate_*_globalCoronaTint` | few shaders | not read by the combination in use / coronas | 0 | **[?]** |
| `ParaboloidEnvMap_paraboloidBasis` and sampler | car pixel | reflection of the paraboloid environment map | 0, white placeholder | **[?]** not built |

## 6. The sky object is drawn inside the G-buffer **[obs]**

`0x78ba90` draws the dome of `Lighting/Sky/Filename` inside the G-buffer after the alpha-test section (docs/37 section 2.6): `skydome/<Filename>.model` of the level archive (`variant A`, one node, 317 vertices) with `skydome/<Filename>.textures`. Its vertex shader moves the vertex to `w = z` (depth 1.0 whatever the distance); the pixel shader writes `RT0 = (sqrt(tex.rgb), tex.a Sky_0_brightness)`, `RT1 = (0.5, 0, 0.5, 0)` (flag 0 minus 128, so unlit) and `RT2 = 0`; the lighting shader's unlit branch then gives `tex^2 (a + 1) c24.w`. The slice places the dome at the camera (`Trans = rotY(Rotation) * T(eye + (0, Height, 0))`; **[inf]** the sign of the rotation and that `Height` is added to y). The black sky of docs/39 was the cleared G-buffer; the `skydome` key entries of the level models are separate (docs/35).

## 7. Exposure and tone as first written (superseded by sections 12.3 and 26) **[inf]**

The exposure of the game is adaptive (`LogLuminance`, `ExpLuminance`, docs/29) with `PostProcess/SSToneMapper` (`Exposure Key` 0.19, `White Luminance` 1, `Min/Max Average Luminance` 0.045/5, filmic toe/shoulder) taken from the `PostProcess_<Level>_<Rig>.params` named in the rig. The slice computes the log-average luminance of `color` (16 x 16 cells of 8 x 8 taps, then the mean; `lum.wgsl`), scales by `0.19 / average` (clamped 0.045..5) and applies `c (1 + c) / (1 + c)` followed by `pow(1/2.2)`. No adaptation over time, no bloom, vignette, colour cube, lens flare or motion blur. The `ss-render` post chain (docs/29) is not connected: its `PostParams` correspondences are still open.

## 8. Not done, and what blocks it

- **Shadow maps.** The sun's `gl_shadow` combination needs `ShadowMap_*` constants and two samplers (section 4.1); docs/37 section 2.2 leaves the shadow target sizes open (kind 2 declares 1 x 3 dummies, no other code declares a `DepthMap`). Blocking: the cascade split and projection setup (`Lighting/sun shadow/single player`: range 350, split weight 0.72, fade 120, three bias/slope sets) and the callers `0xac5aa0`, `0x4648f0`, `0x78b260` are not decoded. A depth-only pass with the `shadow_opaque` entries exists in `ss-scene` (pipelines build); no light camera is set up.
- **Reflections.** `reflection1/2` and the car's paraboloid environment map need the reflection camera (`Lighting/ReflectionMap/*`: files `SunLight`, `PointLight`, `Skydome_*`, `Env`) and the compositing; the car reflection samples a white placeholder.
- **Local lights, light scattering, coronas as sprites, particles:** combinations and constants listed in section 4.1; the light placement data (`ss-level` timelines) is decoded, the tiled-light constant layout is not.
- **Writers of the engine constants** (section 5): registration sites found, the code storing the floats not.
- **Docks black asphalt** (docs/39 figure 3): **not reproduced.** With this build the grid and the road of docks (slots 1 and 5, llvmpipe and RTX) are grey asphalt in the albedo view as well as in the lit view. The picture of docs/39 was made at a different start orientation (the view looks the other way along the road); the black surface is therefore on a part of the road not in view now. Hypothesis, unverified: a material whose RT0 depends on a constant that was zero then, or a mirrored-start render; no per-constant test of that material was made.
- Wheels by name, wheel motion, livery, tail-light coronas, the sampler LOD bias, sRGB handling, split screen.

## 9. Pictures

Rendered by `ss-native --level <level> --png N --every N --size 1280x720 --out <dir>` (`out/p5e/`, git-ignored):

| File | Adapter | What it shows (looked at) |
|---|---|---|
| `out/p5e/l2/frame_0120.png` | llvmpipe | downtown, start grid, behind the car at 2 s: blue midday sky with thin clouds and distant mountains, the Space Needle, warm grey concrete, painted road marks, the grid decal lines in red; the black muscle car with red tail lights, no visible wheels at this angle, no shadows under it |
| `out/p5e/win_downtown/frame_0240.png` | RTX 3070 Ti (DX12) | the same road at 4 s: palm tree and red arch left, guard rails, lane lines, car ahead |
| `out/p5e/d1/frame_0120.png`, `out/p5e/win_docks/frame_0120.png` | llvmpipe, RTX | docks: overcast sky with clouds, orange and blue gantry cranes, container stacks, a ship, grey asphalt; both adapters agree by eye (no pixel diff) |
| `out/p5e/d5/frame_0120.png` | llvmpipe | docks, `--view 5` (albedo): same scene without lighting; sky bright and flat |

Against the original screenshots of `scratchpad/ref/` (Episode 1 airport and docks-like waterfront, `Aend.png`, `Bend.png`; not the same level): the original has a warmer sun cast, strong bloom and motion blur, white lane lines blown out, and a livery on the car; the slice has the same layout of light (blue sky with clouds, shaded concrete) but is flatter and cooler, with no bloom or shadows. Qualitative only.

## 10. Verification

`check_lighting.py` (exe tables and instruction bytes, data files, CRC naming of the combinations, `cargo test -p ss-sandbox --test lighting`, wasm32, no `unsafe`). `check_first_lap.py` and the replay and render tests still pass (the render test requests `FLOAT32_FILTERABLE`). Not measured: pixel agreement between adapters, the sun direction against the sky texture, any browser.

## 11. Mistakes of this task

1. **Header offset of `.deform`.** The first reader started the points at 0x1c (seven header words); the first point was a denormal. Fix: eight header words, points at 0x20, after reconstructing the body from the points and comparing node boxes.
2. **Two names for the same list.** The `Library` of the level archive was used for the car (35 entries "missing material"); the car's materials are in `resident.ark`.
3. **Names matched without the variant prefix.** The first CRC comparison against the combination names failed because the stored names carry a variant digit and `x` (`0x...`, `2x...`); stripping one character instead of two compared `x7b7ad8ee` with `7b7ad8ee`.
4. **Probe printed hundreds of lines.** A listing of 927 models and 147 combination names went into the context unfiltered. Fix: count first, print a filtered list.
5. **A probe test left in `tests/`.** `ss-scene/tests/car_probe.rs` panicked on a missing environment variable and failed `cargo test -p ss-scene` for everyone; removed (a copy is in `scratchpad/P5e/`), the facts it found are in `tests/lighting.rs`.
6. **`SS_GAME_DIR` forgotten in a fresh shell** three times (the binary exits quietly before loading); a wrapper in `scratchpad/P5e/run.sh` sets it.
7. **Misread opcode.** `fdivr` (`d8 3d`) was first written as `fdiv` (`d8 35`) in the check; the check failed and was corrected, not weakened.

## 12. P5f: the picture was unlit; wheels, post chain, shadows and the lit flag

Code: `ss/ss-sandbox/src/{visual.rs,post.rs,textures.rs,rig.rs}`, `ss/ss-scene/src/shadow.rs` (+ `lighting.rs`), `ss/ss-render` (`graph.rs`, `post.wgsl`, `tests/gpu.rs`), `ss/ss-sandbox/tests/wheels.rs`. Check `specs/checks/check_visuals_p5f.py`. Debug switches: `SS_ORBIT=<yaw deg>,<distance>,<height>` (camera circling the car), `SS_NO_POST`, `SS_NO_SHADOW`, `SS_WHEEL_LOD=<high|mid|low|xlow>`.

### 12.1 A zero flag byte means unlit (correction of 4.2 and 5) **[obs]**

In the light combinations the last instruction is `cmp_pp oC0.xyz, -abs(flags), unlit, lit`: `cmp` takes its first value when its argument is `>= 0`, which for `-abs(x)` means `x == 0`. A pixel is **unlit when the flag is zero** and lit when it is not. The flag is `N - 128` for a byte `N >= 128` (bit 7 is stripped), else `N`, with `N = RT1.a * 255` and `RT1.a = (cmp(...128 or 0) + gbuffer_MotionID.x) / 255` in the material shader. So a lit material needs `gbuffer_MotionID.x != 0`; docs/40 section 5 said "0 = lit" and fed 0, so every level pixel took the albedo branch (the car too). With any non-zero value the sun term, the ramp, the specular and the shadow factor act. Second missing feed: the level scenes never got `sslighting_reflectionConstants`, whose `x` is the `k` of the baked-light packing `x / (x + k)` in `oC2` (register c63 of the static pixel shaders): with 0 every packed value is 1 and the emissive term saturated at its cap of 31. The slice feeds `gbuffer_MotionID = 1` and `reflectionConstants = (1, 1, 0, 0)` to the level, the body and the wheels. The cause of the P5e mistake: the check measured that the combination exists and that the constants have those names, not that the picture depends on the light direction; the test that exposed it was setting the light direction to zero and finding a byte-identical image.

### 12.2 Wheels **[obs]**

The rule is in the vehicle model-set loader `0xac92b0` (called through the cache `0xac9ca0` from `0xac61a0`, the vehicle constructor): the path is `Vehicles/Bodies/%s/%s_%s` with (car, car, key), key `fw` (`0xbbbb6c`) for the two front wheels and `bw` (`0xbbbb68`) for the rear pair, then `%s_%s.model` with the LOD name from the table at `0xd54354` (`High`, `Mid`, `Low`, `XLow`, `Off`; the debug tweak `PlayerLOD/dev/03;wheelGeomLodOverride` overrides it). So Musclecar_12's wheels are `vehicles/bodies/musclecar_12/musclecar_12_fw_high.model` (`c3d65b94`, 0.35 x 0.63) and `..._bw_high.model` (`09ca4190`, 0.36 x 0.68); P5e's pair was `1f008d6c` = `_fw_mid` and `09ca4190`. One model serves the two wheels of an axle (the cache key is identical): the left wheel is the model turned half a turn about the vertical (the tyre lettering reads outwards on both sides, checked from both sides). The wheel textures are the container `<car>_whls.textures` (a second function of the same loader builds the path, appends `.textures`, and prints "Looks like vehicle '%s' still has old wheels data. You won't see any wheels." when it is missing); 47 of 47 cars with an `.rdata` have the two models and that file. The same texture name (`60990f94`) is in `<car>.textures` and `<car>_whls.textures` with different images, so `Textures::scoped(<container>)` looks in the model's own container first (the body uses `<car>.textures`). `_whls` entries named `x738e52c3_whls` in the name table are spline files, not this container (a weak template match, not related).

Pose from the car state (`visual::wheel_poses`): hub = the suspension ray start `susp.local[k]` lowered by the suspension length of the report (the ray starts `spring length` above the rest hub, the hub is `length` below its start, docs/36), yaw = `steer_angle` on the front pair (radians, positive to the right of the car, `rot_y`), spin = `wheel.angle / WheelRadius`: the object's `+0x44` integrates the rim speed in metres (`0x8cdaa0`: velocity is clamped to 80.45 / divisor, i.e. a speed), so the angle is a rim distance and the radians need the radius (0.37 from the suspension group; the model's own radius is 0.32 **[inf]**, the original's divisor is not known). Test `tests/wheels.rs`: after 4 s at 36 mph all four angles are positive (78.8 and 140.6 rad: the rear spins faster under power), the front pair steers by the same angle, the hubs stay within 0.2 m of the `.rdata` centres. Not interpolated between ticks (last tick state).

### 12.3 The post chain on `color` **[inf]**

`Visual` copies `color` into the `Scene` target of `ss_render::RenderTargets` and runs `PostChain` (down-sample chain, `LogLuminance`, mean, `ExpLuminance`, bright pass, blur, tone mapper with bloom and gamma) into the view. Settings: the rig's `Lighting/Params/Post Process` names a file that is `params/<name lowercased>` of the level archive (28 of 28 rigs, `check_visuals_p5f`); its `PostProcess/SSToneMapper` and `SSBloom` groups feed `post::params_of`:

| Register | From | Basis |
|---|---|---|
| `LogLum.lo/hi` | `Min/Max Average Luminance` | **[inf]** same names, same range |
| luminance reduction (new pass `LumMean`, slot 6 of docs/29) | mean of the 16 x 16 log texels into `AL_Two_` | **[inf]**: the data setting `Average Luminance Blur Passes` (2 or 8) is the number of blur passes of the 16 x 16 texture, whose limit is the mean; the exe's passes are not read |
| `ExpLum.rate` | `Exposure Speed` | **[inf]** |
| `ExpLum.mix, add` | 1, 0 | **[?]** |
| `ExpLum.mul` | `Max Average Luminance ^ -rate` | **[inf]** the previous texel is fed back as a log luminance, so the fixed point of the adaptation is `mul^(1/rate)` times the average; this value maps the average range onto the `[0, 1]` clamp of the shader output and keeps `A = key / Max` equal to the exposure `key / average`. With `mul = 1` the clamp made lit scenes (average above 1) 3 to 5 times too bright |
| exposure `A, B` | `Exposure Key / Max`, `Exposure Scale` | **[inf]**; `B` blends between no automatic exposure and automatic exposure |
| tone curve | the filmic form `K Y^g / (Y^g + w)` with `g = Filmic Toe`, `w = Filmic Shoulder`, `K = (W^g + w) / W^g` | **[inf]**: with `White Luminance` 1 the other curve, `Y (1 + Y/W) / (1 + Y)`, is the identity, so it cannot be the default |
| bright pass | `SSBloom` Threshold, Tone rgb, `Exposure Scale` | **[inf]** |
| blur | `Blur Passes`, sigma = `Blur Amount / 2` (13 taps) | **[?]** taps and weights of the exe not read |
| bloom curve | `SSBloom/Curve` | **[inf]** |

**Superseded by section 26 for the rows `ExpLum.mix, add`, `ExpLum.mul`, exposure `A, B`, tone curve, bloom curve, blur and luminance reduction (all read from the exe).** The chain now runs one `ExpLuminance` step at rate 1 before the first picture, as the exe's first frame does (`PostChain::adapt`; it primed 90 steps before C22). Adaptation is per rendered frame like the data's speed implies at 30 fps; at higher display rates it is faster than the original (not rescaled). Test `settled_exposure_follows_key_over_average` (grey 0.8 settles to `key / (1 + key)` through the curve). Output must not be an sRGB format (docs/29); then the old resolve path is used. Colour **cube**, vignette and gradient are not drawn: the final overlay shader `color_cube + colourgrad + vignette` exists, and the cube lookup is decoded (**[obs]** from the bytecode, `check_visuals_p5f`): the cube is a strip of 32 slices of 32 x 32 (1024 x 32); with `S = c105 = 31/32`, `c103 = 1/32`, `c102 = 32`, `c104 = 0.5/1024`: `k + f = 32 * b * S`, `u = (k + r * S) * c103 + c104` and `u + c103` for the next slice, `v = g * S`, the two lookups are blended by `f`, the result is `mix(src, graded, c101)`. The cube textures are `colorcubes/<set>/<state>.textures` of the level archive (state `default`, `start_grid`, `pause_menu`, `race_finished`, `crash`, `powerplay_takedown`, `results_screen`), chosen and blended by the `PostProcessDatabase` states (`postprocessdatabase/postprocessdatabase.params`: `Color Cube Texture0/1`, `Blending`, `Input Blending`, each state also overrides DoF, bloom and more); the base file has `Color Cube Blending 0`. The warm saturated look of the original screenshot at the start grid (`scratchpad/ref/N_004.png`) is partly the `Start Grid` state's cube (and the livery, the shadows and the bloom); it is not reproduced.

### 12.4 Cascaded sun shadow **[inf]** (shader layout **[obs]**)

The `gl_shadow gl_sun_light gl_sky` block (`0xff0e4b65`) is used when shadows are on. Its structure (`check_visuals_p5f`): `SplitDists` c40 (x, y: cascade ends, z: the range, no shadow beyond), `FilterScale` c39 per cascade, three matrix rows per cascade at c41, c45, c49 (u, v and the light depth from the world position, `w = 1`), the atlas row offset 0, 1/3, 2/3 (the atlas is the `1024 x 3072` depth map of the kind-1 builder `0xb20db0`, three cascades of 1024 stacked), eight Poisson taps c31..c38 rotated by an angle from the alpha of a noise texture (`ShadowMap_texRotate`, s5) sampled at `uv * depth * (640, 360)` (as written in the shader), each tap compared against the stored depth with a step function (no hardware compare, so the map is read as a float; no bias in the shader: the bias is in the caster pass), the sum of eight times 1/8 is faded to 1 by `saturate(z * c25.z + c25.w)`. The values come from `Lighting/sun shadow/single player` (`range` 350, `split weight` 0.8, `fadeout range` 120 to 140, `filter scale` 1.56 texels).

Stand-ins: cascade fit = bounding sphere of the frustum slice (practical split, near 0.2, weight from the rig), light view along the sun with the right axis negated like the scene view (so the caster pipelines keep their culling), 300 m behind the sphere, texel snapping; receiver bias 1.5 texels of depth (the original's `bias0..2` and `slope` of the `ps3` group are polygon-offset values of the caster pass, which `ss-scene`'s pipelines do not carry); Poisson taps are a standard 8-tap disk and the noise is a 64 x 64 LCG texture (the exe fills both elsewhere, not read). The atlas is drawn by `ShadowTargets::render` with the level, the body and the wheels (`shadow_opaque`, `shadow_alphatest`), one submission per cascade because a scene's constants are written per submission (223, 339 and 1612 draws on downtown at the start), then copied to an `R32Float` texture. Unit tests: splits grow, a point of each slice lands inside its cascade's `[0, 1]^3`, nearer to the light means smaller depth. Not done: shadow edge/mask passes (`shadow_edge`), the 512 x 512 local shadows, particle shadows, the two-map mode, the per-draw cull mode of the light settings.

### 12.5 Car paint and livery **[?]**

Palette entry `00` of Musclecar_12 is a very dark paint (0.055), a lacquer 0.114 and a red flake; with the lit shader the body shows as a light matt grey, not black, so the paint constants are not what drives the body colour yet (open; the `reflectionConstants.y/z` and the base texture mask, section 2.3). The livery is composed at run time by the vehicle compositor from `vehicles/compositing/gamecompositinginfo.params` (542 KB: per car 32 `StickerSlots/Slot_NN` records with `Achievement` (`Number` or an achievement name), `Being Used`, `Force Placeholder`, `Position X/Y` and `Size X/Y` in -1..1, `Rotation (in degrees)`), `achievementsdatabase.params` (`VehicleCompositor/Achievements/Achievement_NN`: name, up to ten stage textures `Decal_NN`) and the 16 MB `stickers.textures`, written to `<car>_bodyPaint` (the loader `0x796b00` builds `%s/%s_bodyPaint`). The number decals sit in slots of that file (Musclecar_01 slot 0: x -0.20, y 0.39, 180 degrees, size 0.1). Not built: the compositor's render pass and the player's livery choices.

### 12.6 Sky and sun **[?]**

With the camera turned to the direction opposite the rig's sun travel (elevation about 36 degrees on downtown A) the sky texture shows no sun disc: smooth blue with thin clouds. The visible sun of the original is therefore not in the dome texture; it is the lens flare (`PostProcess/SSLensFlare/Sun`, `Sun Tracking = 1`), whose `Sun Flare Elevation/Rotation` values do not match the rig's (midday_03: 0.198 / -1.45 against 0.402 / -0.361; sunset 0.28 / -0.6 against 0.3475 / -0.1065), so they are not a cross-check either. The sun axis convention stays **[inf]**; the shadows of section 12.4 follow it by construction and look plausible (long shadows to the left of the road on downtown, towards the camera on docks); against the original's start-grid screenshot (different level) nothing can be measured.

### 12.7 Pictures (looked at)

Rendered by `ss-native --level <level> --png N --every N --size 1280x720` (llvmpipe) and `tools/win-run.sh` (RTX 3070 Ti, DX12); files in `scratchpad/P5f/` (git-ignored).

| File | What it shows |
|---|---|
| `scratchpad/P5f/d/frame_0120.png` (llvmpipe), `scratchpad/P5f/win/frame_0120.png` (RTX) | downtown, behind the car at 2 s: warm sunlit concrete, a hard diagonal shadow of the left gantry and a soft one under the right flyover, blue sky with thin cloud, the Space Needle; the two adapters agree by eye (the dithered shadow edges differ in the pattern) |
| `scratchpad/P5f/a/frame_0020.png` | the car from the front-left (`SS_ORBIT`): grey matt body with the spoked black rims, red hub nuts, the tyre lettering "SPLITSECOND"; the car's shadow on the road; the paint is not the palette's black (12.5) |
| `scratchpad/P5f/a/frame_0160.png` | the car turning right: the front wheels yawed, the rear straight |
| `scratchpad/P5f/c/frame_0240.png` | docks: orange and blue cranes, ship, containers, overcast sky with sun breaking through, long shadows on the asphalt |
| `scratchpad/P5f/c/frame_0120.png` (airport) | the airport level: overcast sky, plane and terminal, gantry; flatter light |
| `scratchpad/P5f/d/map.png`-style dump (not kept) | the shadow atlas: three stacked views from the sun, nearer geometry darker |

Against the original's screenshots (`scratchpad/ref/N_004.png`, airport start grid): the original is warmer, more saturated, with strong bloom around bright surfaces, motion blur, a livery, reflections on the body and a car shadow; the slice now has the same structure of light and shadow but is flatter in colour (no colour cube), has weak bloom (the bright pass rarely exceeds the threshold after exposure) and a plain grey body.

### 12.8 Still open

Colour cube / vignette / gradient / `PostProcessDatabase` states; motion blur, depth of field, lens flare and light shafts; reflections and the paraboloid environment map of the body; local lights and light scattering; car paint source and livery; real shadow bias and noise, edge/mask passes; the sun axis; wheel spin divisor and interpolation of wheel state between ticks; adaptation rate at other display rates; per-draw wheel LOD choice (`PlayerLOD`).

### 12.9 Mistakes of this task

1. **"Lit" claimed for an unlit picture (P5e).** See 12.1: the flag branch was read backwards in section 4.2 and `gbuffer_MotionID`/`reflectionConstants` were never fed to the level. Fix: both fed; check added for the `cmp` direction.
2. **ExpLuminance register guess.** `mul = 1/Max` made the adaptation decay to the clamp (fixed point `mul^(1/rate)`), the first post picture was pure white. Fix: `mul = Max^-rate`, and a GPU test of the settled exposure.
3. **Search of a name with a dictionary before reading the loader.** About 3 CPU-minutes of hash search (11,390 words) found nothing; reading `0xac92b0` gave the rule in minutes.
4. **A test image identical for two different settings** was first read as "the effect is small"; it meant the pass did not use the input. A byte comparison is the first test of a new input.
5. **Printed the colour-cube shader names unfiltered** (a 60-line list); count first.

## 13. P5g: colour cube, vignette, gradient, paint, environment map and a comparison harness

Code: `ss/ss-render` (`post.rs` `Grade`, `post.wgsl` `fs_cube_blend` / `fs_grade`, `graph.rs`), `ss/ss-sandbox/src/{post.rs,envmap.rs,rig.rs,visual.rs}`, `Scene::set_missing_texture/set_missing_view`. Check `specs/checks/check_visuals_p5g.py` (9 statements). Tool `tools/ref/compare_look.py`. Debug switches: `SS_POST_STATE="Start Grid"`, `SS_POST_SKIP=Tone,Bloom,Color,Gradient,Vignette` (ignore a state's overwrite flags), `SS_CUBE_SET`, `SS_CUBE`, `SS_CUBE_BLEND`, `SS_GRADE_OFF`, `SS_RIG=<rig>`, `SS_PAINT=<9 floats: paint, lacquer, flake>`.

### 13.1 The final overlay **[obs]** (shader), data mapping **[inf]**
Shader `ss_gradient_and_vignette` + `color_cube` (registers c101 blend, c102 32, c103 1/32, c104 0.5/1024, c105 31/32, c106 gradient rgb+alpha, c107 height and power, c108 vignette colour, c109 u/v scale, inner, outer, c110 viewport offset and scale): cube lookup of section 12.3, `mix(cube, gradColour, alpha)`, a smoothstep band of the given height from the top of the screen raised to the power (the tint stays at the top: the screen v axis direction is **[inf]**), then a vignette `length((uv - 0.5) * (uScale, vScale))` between inner and outer distance mixed to the vignette colour. The cube has no half-texel in v (replicated). `color_cube_blending` lerps two cube slots into the 1024x32 `ColorCubeRenderTarget`. Order in the chain **[inf]**: tone mapper (with gamma) into `FullScreenPingPong`, cube blend, overlay into the output. Cubes: `colorcubes/<set>/<state>.textures`, all 66 in downtown, airport, docks, graveyard are one 1024x32 A8R8G8B8 image (BGRA bytes, x = red, y = green, slice = blue; identity distance 0.068 for `default`, 0.132 for `start_grid`). The set is the rig name here **[inf]**; airport has sets `morning` and `midday` but its first rig is `sunrise`, so the cube is off (the sunrise file has input blending 0) unless `SS_CUBE_SET` is given.
Data: base file groups `PostProcess/{ColorCube,Gradient,Vignette}`, state groups `PostProcessDatabase/<state>/...` taken when the state's `Overwrite ... Configuration` flag is true (Start Grid: tone mapping, bloom, colour cube, motion blur; `Filmic Enabled` false there was read as the Reinhard branch: wrong, the exe never reads that flag, section 26.2). The state is applied at full strength (fades not modelled). Rig choice fixed: `subtracklightrigs.txt` has several lines per subtrack (time-of-day variants), the first whose file is in the level archive wins (airport A listed `sunrise` first and `midday` second; before the fix a missing first entry meant no rig).

### 13.2 Motion blur and depth of field (read, not drawn) **[obs]**
`MB_*` shader (12 variants, 452388 in `global_shader_combos.fxc`): reads `MB_motionBlurSourceImage` whose alpha carries the object id (`gbuffer_MotionID`), selects one of 32 matrices `MB_matMotion360` (c96..c223) by that id, with the depth texture and `MB_viewportParams`: an object-and-camera velocity blur, not a camera-only blur. `SimpleMotionBlur` (scene depth, texture, zBufferScale) is the camera-only variant. DoF: `dof_16bit` / `dof_24bit` (blur texture, depth, focal constants 1 and 2). The base level files have DoF disabled (`Enabled = false`); only states switch it on (Start Grid has data but does not overwrite). Neither pass is implemented: the id buffer is fed a constant 1 and previous-frame matrices are not kept.

### 13.3 Car paint and environment map
**[obs]** The body pixel shader: `c63.z` (`sslighting_reflectionConstants.z`) multiplies the diffuse alpha (selecting the texture over the paint) and also scales the whole albedo, so the P5f value 0 zeroed the paint; with 1 and the diffuse alpha 1 the body was the white base texture. The diffuse map `vehicle_diffuseMap` (s10) is the compositor's `<car>_bodyPaint` (alpha = decals): now a transparent 1x1 stands in (no decals), `c63.z = 1`. Test with `SS_PAINT`: lacquer colour paints the body, paint colour the vertex-masked panels, flake the second mask (red, green, blue each showed). With palette 00 the body is a dark-grey lacquer lit by the sun, not black: lacquer 0.114 is brighter than the road's ambient share **[?]** whether palette values are linear.
**[obs]** Paraboloid map layout (shader): one texture holds a front disk (centre 0.25, 0.5) and a back disk (0.75, 0.5), `u = 0.25 + 0.25 x/(1+z)`, `v = 0.5 - 0.5 y/(1+z)`; basis rows c103..c105. `envmap.rs` paints an analytic sky, sun glow and dark ground from the rig (axis = world up) **[inf]**; the exe renders the surroundings (`Lighting/ReflectionMap/Files`: Skydome, SunLight, PointLight, SpotLight, Env). Not built: that render, `reflectionConstants.y`, the glass constants.

### 13.4 Comparison with the original: global figures only, no pixel claim
`tools/ref/compare_look.py ORIGINAL RENDER [--grid 3x3] [--tsv f]`: mean RGB, luminance, HSV saturation, 8-bin luminance histogram (earth-mover distance), fractions above 230 and below 26, Sobel edge density, per region. **Reference identified:** `scratchpad/ref/d6.png` / `e0.png` (2560x1600, race grid) is airport_test_03 at the start grid (plane, WELCOME sign, gantry); the picture is the chase camera at rest (docs/27 section 9.5; the car, the subtrack layout and the window aspect differ from the sandbox), so regions do not line up: only the global figures mean something. Measured on `d6` vs ours at 640x400 (original mean luminance 113.7, RGB 117/115/98, saturation 0.417), airport slot 0, base tone settings, rig and cube chosen by flags:

| Render | d lum | d R, G, B | d sat | EMD |
|---|---|---|---|---|
| sunrise, no cube (data default) | +3 | +6, 0, +13 | -0.23 | 0.046 |
| sunrise, `midday` default cube, blend 1 | +3.7 | +33, -9, -9.5 | 0.00 | 0.038 |
| midday rig, `midday` default cube | +9.9 | +37, 0, -9.5 | +0.03 | 0.078 |
| midday, `midday` start_grid cube | -42 | -53, -42, -11 | 0.01 | 0.186 |
| midday, Start Grid state at full strength | +47 | +33, +50, +70 | -0.20 | 0.200 |

Facts: the cube restores the original's saturation (0.42) and the best histogram match is sunrise + default cube, but every cube render is too red by about 30 levels; the Start Grid state's tone settings taken at face value overexpose by 47 levels while its cube alone underexposes by 42, so the meaning of the state's exposure (and its fade) is **[?]**. Bright-pixel fraction (>230) is 3.5 points below the original in all renders and dark fraction 4 to 6 points below: the original has more contrast and glow than the bloom parameters give; bloom was not re-tuned because no same-camera pair exists. Not pixel-identical, no such claim.

### 13.5 Not done
Motion blur, DoF, lens flare, light shafts (13.2); the bloom retune; livery compositing (`<car>_bodyPaint` stays transparent); the real reflection render; (the original's "grid camera" does not exist: the chase camera at rest, docs/27 section 9.5); state fades and the state machine choosing states during a race (only `SS_POST_STATE`); gradient direction check; RTX picture of the new grade.

### 13.6 Mistakes of this task
1. **A Pillow montage of RGBA PNGs read as a renderer bug.** `resize` of RGBA screenshots into an RGB canvas produced saturated posterised images; three rebuilds and runs were spent before `convert('RGB')`. Fix: convert first.
2. **First rig of a subtrack assumed to exist.** `name_for` took the first `level:A:rig` line; airport A lists `sunrise` and `midday`. Looking for the reference level by eye across 40 renders also cost time before the grid screenshots `d6`/`e0` were recognised.
3. **A P5f constant misread.** `c63.z = 0` was taken as "paint shows"; it zeroes the albedo (read from the shader after a test with `SS_PAINT` showed no effect).

## 14. P15 removed five of six stacked light rigs (docs/37 section 8)

**[obs]** Before P15 the level scene drew all six light-rig copies of every sector on top of each other (the static models are `<sector>_rig<k>l|md.model`, one rig per race). Compared on llvmpipe at the downtown grid (frames 60, `scratchpad/P15/base` and `v1`): the lane markings and the white edge line of the road, partly lost in the stack, are now continuous; the grid lettering and gantries are the same; the Space Needle disappears because it belongs to the geometry of routes B and C (rigs 1, 2, 4, 5), not to A (rigs 0 and 3); the light and shadow structure is unchanged. The docks asphalt, black in the earlier notes (docks run with rig 0, `midday`), is a grey road now: the black was a stack of six materials of different rigs. The `Detail_FadeIn_*` vertex constants are fed (they were zero). Still open from section 12: colour, bloom, livery, reflections; the rig of a race is the first listed for the subtrack (`k` = its line index), the time-of-day choice of the original is **[?]**.

## 15. P5h: status of the effects (docs/48)

**[obs]** Effects that sections 12.8 and 13.5 listed as open, status after P5h (details and marks in docs/48): motion blur: the camera-only `SimpleMotionBlur` shader is ported and drawn behind `SS_MB` (feed is a stand-in), the per-object `MB_*` variant stays read-only; depth of field: `dof_24bit` ported behind `SS_DOF` (the exe names only that variant); lens flare: five passes decoded from the bytecode and the tweaks, not drawn; light shafts: the shaders have no tweak, constant name or code reference in the exe (dead library code); local lights: `TiledLighting_LightConstants` is declared by 144 light pixel shaders and read by none, so the layout of section 4.1's `gl_local_light` row is vestigial (the exe's local lights are light volumes accumulated into `deferred_lighting_LocalLightTex`, not drawn); light scattering: the shader of the `gl_light_scattering` combination is decoded (`lit x saturate(c27^d) + inscatter` past `Start Distance` of `Lighting/ATV_LS`), the CPU mapping of the rig keys to `c27..c30` was not found, not drawn. Particles: `ss-particles` and the billboard pass in `color` before the post chain.

## 16. R5: the writer of the lighting constants is `0x88ac50`, and the sun axis was wrong

Code: `ss/ss-sandbox/src/rig.rs` (`travel`, `Rig::light.scatter`, `ReflectionRig`), `ss/ss-scene/src/lighting.rs` (`LightRig::scatter`, registers c27..c30), `ss/ss-sandbox/src/visual.rs` (the four light combinations). Check `specs/checks/check_r5_render.py`, tests `ss-sandbox/tests/lighting.rs`, `rig::tests`.

### 16.1 `0x88ac50` is the per-frame writer **[obs]**

It runs once per frame from `0x4b7bb0` (before the reflection and the draws) with `esi` = the current lighting state `*[0xd6f860]` (the loaded rig; the loader `0x84eef0` / `0x84d850` registers every key with its field offset) and `edi` = the lighting stage object. It computes the sun vectors and calls one setter per constant handle; a handle is six dwords (present flag, value pointer, change counter, twice: vertex and pixel stage), and the objects that hold them are built by `0x89c0d0` (effect `ss_default`) and `0x89c360` (`ss_global_light_pass`): the five constructors place the groups at `+0x4c`, `+0xac`, `+0xf4`, `+0x184`, `+0x1b4`, `+0x25c`, `+0x2d4`, `+0x3c4`.

| Setter | Handle (offset in the object) | Fed from | Meaning |
|---|---|---|---|
| `0x889370`, `0x889480`, `0x889590` | `+0xac`, `+0xc4`, `+0xdc` (`sslighting_ambient`, `_sky`, `_ground`) | rig `+0x00`, `+0x10`, `+0x20` | hemisphere colours |
| `0x889760` | `+0x124` (`sslighting_specular`) | rig `+0xe4` (`Lighting/sun/specular`) | |
| `0x889870` | `+0x13c` (`sslighting_light_dir`) | stage `+0xa8` | sun travel vector |
| `0x889a70` | `+0x154` (`sslighting_light_dir_spec`) | stage `+0xb8` | same with the specular offsets |
| `0x889b80`, `0x889c20` | `+0x184`, `+0x19c` (`_diffuse2`, `_light_dir2`) | rig `+0x16c`, kicker turns `+0x164`, `+0x168` | the kicker |
| `0x889dd0` | `+0x1cc` (`sslighting_constants2`) | `(1 - rig+0x30, 1 - rig+0x34, 1/(c8 - cc), ...)` | **[inf]** `+0x30` / `+0x34` are the `/occlusion factor` and `/occlusion reflection factor` keys of the ambient boxes (`0x84d290`) |
| `0x889ee0` | `+0x1e4` (`sslighting_reflectionConstants`) | `(+0x468 Unlit/Sigmoid offset, +0x63c ReflectionMap/Emissive/Emissive scale, +0x46c ReflectionMap/Debug/Render vehicle paint, 0)` | resolves docs/40 section 5: `y` is the factor of the alpha channel of the reflection map (300 on downtown), `z` is 1 |
| `0x889ff0` | `+0x1fc` (`sslighting_radiosityTweaks`) | `(Tweak Color rgb +0x74.., Tweak +0x70)` | confirms the P5e mapping |
| `0x88a210` | `+0x244` (`sslighting_reflection_color`) | `/ShaderSettings/ReflectionColor` `+0x188` | |
| `0x8944a0` | `+0x25c..+0x2bc` (`lightscattering_*`) | rig `+0x5f8` and stage `+0xa8` | section 16.3 |

`constants1` (`+0x1b4`) has no setter in this function (its writer is another one, not located **[?]**). N26 located it: the stage method `0x88aba0` calls the setter `0x889cc0` with `Emissive Scale` and `Sky Emissive Scale` in `z` and `w` (section 28.1).

### 16.2 The sun axis **[obs]**

`rig+0xf4` (`sun/elevation`) and `rig+0xf8` (`sun/rotation`) are multiplied by `[0xbaba60]` = pi/2 and `[0xba0c10]` = 2 pi, and the stage stores `(sin r cos e, -sin e, cos r cos e)` at `+0xa8..+0xb0`: the direction the light **travels**. The specular vector uses `(e + elevation spec offset, r + rotation spec offset)`, the kicker uses `+0x164` / `+0x168` with the same formula. P5e had `r x pi` and `-(cos e sin r, sin e, cos e cos r)`: the rotation unit was half, and x and z had the wrong sign. `rig::travel` is now the exe's formula.

Independent confirmation in the same data: the reflection sun of the rig (`ReflectionMap/Sun`, rotation 0.63 turns, elevation 0.29) is placed by the exe at `eye + 1500 D` with `D = (-sin r cos e, sin e, -cos r cos e)` (`0x7a2ed0`); for downtown midday the azimuth of `D` is 46.8 degrees and the azimuth of the main sun (`-travel`) is 50.0 degrees: the two authored suns agree within 3 degrees, the elevations differ (26 and 36 degrees, an artist's choice). With the old formula the two would be about 110 degrees apart. Picture (looked at): `scratchpad/R5/sun/frame_0120.png` against `scratchpad/R5/base/frame_0120.png` (downtown grid, llvmpipe): the light now comes from behind the camera: the left gantry and the pillars cast their shadows towards the camera, the right flyover shades the far road, the left rail face is lit from the front; before, the shadows fell the other way.

### 16.3 Light scattering **[obs]** feed, **[inf]** use

`0x88a3e0` calls `0x8944a0(rig + 0x5f8, stage + 0xa8)` every frame. With `p` = the floats from `rig+0x5f8` (`p[0]` Extinction Rate, `p[1..3]` Extinction Tone rgb, `p[5]` Inscattering Rate, `p[6]` Intensity, `p[7]` Focus, `p[8..10]` Colour To, `p[12..14]` Colour From, `p[16]` Start Distance; offsets by the loader):

| Handle (shader register) | Value |
|---|---|
| `lightscattering_extinction_per_metre` (c27) | `1 - (1 - tone_i) x rate x 0.001` per channel, 1 |
| `lightscattering_ls_constants` (c28) | `(inscattering rate x 0.001, intensity, focus, start distance)` |
| `lightscattering_inscattering_color_to` (c29) | `(To rgb, 1)` |
| `lightscattering_inscattering_color_from` (c30) | `(From rgb, 1)` |
| `lightscattering_ls_light_dir` | the sun vector `stage+0xa8` (not read by the combinations that exist: they use `sslighting_light_dir`) |

Downtown midday: start 70 m, extinction `1 - 0.52 x 0.096e-3` per metre (almost none), in-scattering rate 0.0035 per metre (82 % at 500 m), intensity 2.33, focus 0.08, colour from (0.039, 0.077, 0.110) to (0.094, 0.117, 0.145). `Rig::light.scatter` computes them, `LightPass` writes c27..c30, and `visual.rs` picks the combinations `gl_light_scattering [gl_shadow] gl_sun_light gl_sky` (`0xf7902e33`, `0x83866436`). **[inf]** The exe computes the registers every frame; whether a normal race selects the `gl_light_scattering` bit of the feature mask was not found (the mask is chosen by the table built at `0x89eb30` from three debug byte sets and a per-view choice not decoded), so the slice uses scattering by default (`SS_NO_LS=1` switches it off). Measured on the downtown grid (frame 120): mean absolute change 0.7 of 255 levels, up to 41 where the far road and gantry get hazier (upper half 1.0, lower half 0.35, 4 % of the pixels above 3 levels): a distance haze that cannot be seen at the grid but at the horizon.

## 17. The vehicle compositor composes the livery **[obs]** data and blend, **[inf]** defaults

Code `ss/ss-sandbox/src/livery.rs`, `Scene::set_forced_view`, tests `ss-sandbox/tests/livery.rs`, check `check_r5_render.py`.

- **The base layer exists as data**: `vehicles/bodies/<car>/<car>_bodypaint.textures` for 47 cars (a name that `ark-names.tsv` lacks): one DXT1 image of 1024 x 2048 with 12 mips, named after the car (`Musclecar_12`); 92 % of its texels have alpha 0 (Musclecar_12: red stripes, the GameStop banners, the number panel, lamp and mirror pictures on a transparent ground). It is the first quad the compositor draws (`0x41f2a0` adds it when `param_2 != 0`, the loader `0x796b00` opens `%s/%s_bodyPaint.textures`). The player's paint colours do not come from here: the shader selects the livery over the paint by the alpha (`lrp(c63.z x alpha, texture, paint)`, section 13.3).
- **Target and blend**: `0x41ed40` creates a 1024 x 2048 A8R8G8B8 target (format 0x15) and a 128 x 128 one for the number plate; each quad is drawn by `0xa1f110` with `SRCALPHA / INVSRCALPHA`, no depth, the whole target cleared to the request colour (`+0x28..+0x34` of the 0x1f0-byte request, taken as transparent black here **[?]**). The result is copied into the car's DXT1 texture (1024 x 1024 or 1024 x 2048 by the level setting, `0x7966c0`).
- **Quads**: an entry is `{texture, x, y, size x, size y, rotation, 0, 1}`; the corners are `centre + a r0 + b r1` with `r0 = (sx cos t, sx sin t)`, `r1 = (-sy sin t, sy cos t)` in the target's `-1..1` space (sizes are half extents, not corrected by the texture size: `0xa1edf0("ss_default", 1)`), `(u, v) = ((a + 1) / 2, (1 - b) / 2)`: a zero rotation is upright, a positive angle turns counter-clockwise, `t = degrees x 0.01745`. The slot records of `GameCompositingInfo` (`Position`, `Size`, `Rotation (in degrees)`) feed them in slot order (`0x41f2a0`: used slots only).
- **Slot content**: `Force Placeholder` draws `Placeholder`; `Generic` takes the last of the generic achievements earned (stage 1 texture); `Number` is the plate of the race number; a named achievement `A`..`H` takes the texture of the earned stage (`Texture for Stage k` of `AchievementsDatabase`, `Decal_NN` of `stickers.textures`, whose 69 images have their names in the container tail) and nothing when no stage is earned. The plate (`0x41f990`): one digit `Number_d` at `x = 0` with half extents `(0.5, 1)`, two digits at `x = -0.5` and `0.5`, a negative number `-1..-9` the badge `Badge_n`; the glyphs are the 128 x 128 images, the plate is a transparent 128 x 128.
- **Defaults of the slice [inf]**: no profile, so no stage is earned (`SS_LIVERY_STAGES=n` earns `n` stages of everything to see the decals); the race number is the grid slot (`SS_NUMBER=n`); `SS_NO_LIVERY=1` keeps the transparent stand-in; `SS_LIVERY_DUMP=<png>` writes the composed map. The source of the real race number (`+0x38` of the request) was not found.
- **Pictures (looked at)**: `scratchpad/R5/liv_s.png` (the composed map over green, stages 1: the base layer plus the number and some forty decals in their slots), `scratchpad/R5/car0` (no livery: matt grey body), `scratchpad/R5/car1` (livery: GameStop on the doors reading left to right, the red bonnet stripe, decals on the roof and bonnet; the text is not mirrored, which settles the v direction and the rotation sense).
- Self-check: a quad of zero alpha leaves the target unchanged, an upright quad lands top-left, a quarter turn moves the top-left corner to the bottom-left (`livery::tests`); with no stage earned the opaque fraction of the map is 8.5 % (the base layer plus the plate), 11.5 % with one stage everywhere (`tests/livery.rs`).

## 18. The reflection map is a paraboloid rendered around the car **[obs]** structure, **[inf]** details

Code `ss/ss-sandbox/src/envmap.rs` (`EnvMap`), `ss-scene` (`Pass::OpaqueNearReflection`, `OpaqueFarReflection`, `SkyReflection`, `SpriteReflection`, `Scene::reflection`, `draw_distance`, constants settable through `&self`), `Rig::light.reflection`. Replaces the analytic stand-in (kept as the fallback and for `SS_NO_ENVMAP=1`).

- **When**: `0x4b7bb0` calls, per view and per frame, `0x7a23b0` (camera position and the car's 3 x 3 matrix) and `0x7a3660`, which renders two disks into `reflection1` (768 x 384 A8R8G8B8 in the exe's two quality modes, docs/37 section 2.2) with `0x7a2ed0`: the camera sits 2.5 m above the car (`Lighting/ReflectionMap/Cam offset y`), takes the car's axes, near clip 0.45, far clip 10,000; the front disk is the left half (`viewport 0, 0, 0.5, 1`), the back disk the right half. The target keeps a four-level chain (`0x810830`), which the car shader reads with `texldd` (`0x7a4040` binds the `ParaboloidEnvMap_paraboloidEnvMapFront` sampler).
- **What**: the models of `Lighting/ReflectionMap/Files` in the level archive (names new to `ark-names.tsv`): `reflectionmap/environments/<Env>.model` (downtown `environment_A`: 578 nodes, 478 `opaque` and 100 `opaque_far`; drawn within 100 m for the near group and 400 m for the far group of the node centre, `0x810fb0`), `reflectionmap/skydomes/<Skydome>.model` (one dome centred on the camera, no rotation), `reflectionmap/sunlights/<SunLight>.model` (one sprite placed at `eye + 1500 D`, `D` from `ReflectionMap/Sun` turns, rows `S (up x D)`, `S ((up x D) x D)`, `S D`), and point and spot light sprites (`Lights/`, not drawn here: their placements are per light). The materials of those models hold dedicated reflection shaders (`ReflectionMap_FarClipAndXMultiplier` c68, `_XMultiplier`, `_NearClip` c101, `_ReflectionMapEmissiveContrib` = (sun, lights, sky, environment contributions), `ReflectionMapLight_LightDiffuse`); their vertex shaders compute the paraboloid projection `(x, y) / (|v| + z)` with the depth `(|v| - 1) / (far - 1)` and the pixel shaders `texkill` the hemisphere behind. The passes are keyed `opaque`, `opaque_far`, `skydome` and `default`.
- **States**: the sky is drawn after the environment (colour and depth cleared to 0 and 1, or depth only when a sky exists), blend off, colour mask RGBA; the sun sprite blends colour `SRCALPHA / INVSRCALPHA` and alpha `ONE / ONE / ADD` (`0x50a2b0`, `0x50a320`).
- **Alpha is the HDR scale**: the environment writes alpha 0, the sky writes `emissive x skydome contribution` (0.03 on downtown), the sun `texture alpha x emissive x sun contribution`; the car shader multiplies the map by `1 + alpha x c63.y` with `c63.y = ReflectionMap/Emissive/Emissive scale` = 300 (`0x889ee0`, section 16.1), so a sky texel of alpha 8/255 is brightened tenfold and the sun far beyond. The slice now feeds `reflectionConstants = (1, 300, 1, 0)` for a car with the real map (`x` cancels with the light pass as before).
- **Orientation**: the exe stores the transposed 3 x 3 of the car matrix as `ParaboloidEnvMap_paraboloidBasis` (`0x7a2550`) so that the shader reads the reflection vector in the camera frame. The slice renders the front disk with the frame `(right, up, forward)` and the back disk with `(right, up, -forward)` and `xmult = 1` for both, so that the texel the shader computes for a direction (`u = 0.25 | 0.75 + 0.25 x / (1 +- z)`, `v = 0.5 - 0.5 y / (1 +- z)`) is the one the render wrote: physically consistent whatever axis is the car's forward; the exe's own signs (`xmult = -1` front, `+1` back, a camera rotated by pi) were not reproduced because its view-matrix convention was not read **[?]**.
- **Not done**: the light sprites, the dynamic lights, per-view cost control (rendered every frame at full size), `Render environment / sky / sun` toggles other than their default 1, the planar reflection of water (kind 2).
- **Pictures (looked at)**: `scratchpad/R5/env.rgb.png` and `env.a.png` (the map and its alpha at the downtown grid: two fisheye disks, road and gantries at the bottom, blue dome at the top, the billboards seen from behind as large dark quads, the road lettering mirrored as in a fisheye of the road behind; alpha 0 on the geometry, 8 on the sky, higher on the sun); `scratchpad/R5/env1/frame_0020.png` (the car from the front left: with livery, the roof and bonnet now show the blue sky, the white of the sun glint, the gantry and the dark of the road: the body reads as lacquer with strong reflections, not the flat grey of `car1`); not compared with an original screenshot of the same car (none exists).

## 19. The post-process state machine is chosen by the game state **[obs]** logic, **[inf]** wiring

Code `ss/ss-sandbox/src/post.rs` (`StateMachine`, `blended`, `Post::step`), `Session::post_weights`, `CarPlacement::clock` and `::post`. Unit tests in `post::tests`.

- **Slots**: 36 static states in a table of 0x4c-byte records at `0xd6fcb8`, in the order of their initialisers: Crash, Hud Message, Area Of Effect, Powerplay Button Active, Respot, High_Speed, Jump, Start Grid, Race Finished, PowerPlay Triggered Small / Large Explosion / Non Explosive, Powerplay Takedown, Rubberneck, Powerplay Route Changer, Pause Menu, Results Screen, Danger State, Damage, Explosion Flash, Car Porn Mode, Frontend 01..15 (the order of the `ForceXxx` debug flags of `0x48c310` confirms it). Their configuration lives at `+0x3c0` (name), `+0x408` Fade In, `+0x40c` Fade Out, `+0x410` Wait In, `+0x414` Wait Out and the ten overwrite flags `+0x418..+0x421`.
- **Targets**: `0x4a8550` fills a weight per state each frame at `[0x111 + slot]` (dwords of the view record): (the names of the conditions are inferred from the state each one feeds **[inf]**) Crash 1 when the player's vehicle state is 2 or 0xb, Start Grid 1 while the game mode (`*(*(*(this+4)+0xe4)+0x10)`) is 1 or 3, Jump 1 for vehicle state 4, Race Finished 1 on the finished flag, Takedown 1 for state 5 with a flag, Rubberneck for state 8, Pause Menu in its own branch, Results Screen with the results branch, Danger State and Explosion Flash from values, High_Speed from the spline `High Speed Post Process Effect: Velocity vs Intensity` (clamped to 0..1; this state overwrites nothing). `0x48e680` runs the update per view from the last slot down to the first, so a lower slot is applied last, and picks the colour-cube state: scanning down, a state that overwrites the cube takes over when its target weight is strictly larger than the best so far or when it is fading out.
- **Fades**: per state and view a phase (0 idle, 1 wait in, 2 fade in, 3 on, 4 wait out, 5 fade out) and a timer: `0x54da10` (target above 0) and `0x54daf0` (target 0) move between the phases (a fade-in cut short fades out from the factor it reached: the timer becomes `(1 - t / fade in) x fade out`), the timer then grows by the frame time and `0x54ffa0` gives the factor: `t / fade in` while fading in, the kept weight (at most 1) while on or waiting out, `(fade out - t) / fade out` while fading out.
- **Blending** (`0x54e5c0`): for each group the state overwrites, floats go to `v + (state - v) x factor`, booleans are ORed, integers (blur pass counts) are copied; so `Start Grid` (fade in 0, fade out 1.078 s) is on at once at the start grid and fades over 1.08 s after the green flag. This replaces "applied at full strength" of section 13.1 and section 12.3's `Filmic Enabled` taking the state's value: a boolean is ORed, and the level files do not set it (**[obs]**, C22: the builder `0x48d8f0` sets the filmic byte to 1 and the exe never reads `Filmic Enabled`, section 26.2; the sentence about ORed booleans is superseded).
- **Wiring [inf]**: the sandbox takes the weights it has: Start Grid during the countdown and the cinematic that precedes it, Race Finished once the race is over; the others need systems it lacks (powerplays, damage, camera modes, pause). The state machine runs on game time (`clock` = ticks plus the interpolation fraction, in sub-steps of 1/60 s), so offscreen shots every N frames see the same fades as a real-time run. Without `--hud` / `--race` (the free-drive slice) no state is active. `SS_POST_STATE=<name>` keeps the old fixed full-strength state (for measurements). The colour cube is the level's default cube blended towards the dominant state's cube by the factor **[inf]**; how the exe maps `Color Cube Texture0/1` and `Color Cube Blending` onto its two cube slots was not read.
- **Exposure of the Start Grid state [inf]**: with the lerp, the state's `Exposure Key` 0.77 against the level's 0.19 and its minimum average luminance 0.238 against 0.045 act at full weight only while the countdown runs and fade out in 1.08 s; docs/40 section 13.4 measured the state at full strength 47 levels too bright against the one original start-grid screenshot, whose capture time relative to the green flag is unknown: it may well have been taken after the fade began, so the 47 levels cannot be attributed to the exposure mapping. No same-camera pair of original and slice frames exists (the original start sequence is a scripted camera; reproducing it frame by frame with `SequencePlayer` needs the capture time of each screenshot), so the bloom parameters were not re-tuned.

## 20. R5: status

Done: sun axis, scattering feed and draw, livery compositor, real reflection map, state machine (section numbers 16 to 19). Open: light sprites of the reflection, the lens flare (drawn since X1, section 21), `constants1` and `constants2`'s occlusion factors (the ambient boxes' `/occlusion factor` values), the feature-mask choice for scattering, the real race number and achievement state of a car, the bloom retune, the front-end's `Frontend NN` states, the exe's sign convention of the paraboloid cameras.

## 21. X1: the offscreen `--hud` hang, the Start Grid fade seen, the lens flare

Code `ss/ss-sandbox/src/post.rs` (`substeps`), `ss/ss-sandbox/tests/race.rs`, `ss/ss-scene/src/flare.rs`, `ss/ss-sandbox/src/flare.rs` (docs/48 section 6.3). Check `specs/checks/check_lens_flare.py`.

**The hang [obs] (hand runs; no check statement measures it).** R5 reported `--hud` frames that ran for hours on one core and blamed the post-process state loop. A build of `442c798` (it has the `bcd789f` sub-step fix, not the R6 fix `af99d96`) renders no frame of `--level downtown --hud --png 400 --every 50` in 150 s, and `--png 400 --every 100` without `--hud` does not finish in 120 s either; `--png 5 --every 1` works. The current build renders 900 `--hud` frames of downtown in 18 s and 600 consecutive frames in 93 s. The hang is therefore the physics step of the idle car (the EPA face explosion of docs/44 section 5, fixed by R6), present with or without the race state and the HUD; the state loop is not involved. An f32 replay of the earlier accumulating loop (`while at < dt`) terminates for every frame time that the sandbox produces, so a stall of that loop was never reproduced **[?]**. `Post::step` now takes `substeps(dt)` sub-steps (1 to 600 for any `dt`, NaN and infinity included; test `the_substep_count_is_bounded_for_any_frame_time`), and `tests/race.rs::an_idle_race_session_keeps_stepping_and_posing_on_downtown` ticks an idle race session 600 times with `frame()` under a 240 s watchdog (1.6 s); appended to the `442c798` tree it fails after the 240 s (run once by hand), so it locks the bug.

**The Start Grid fade, looked at [obs].** 600 consecutive downtown frames with `--hud` (480x270, llvmpipe): the mean luminance holds at 145 to 146 from tick 40 to the green flag (tick 180), falls to 140 by tick 212 and 111 by tick 242, then holds at 111 (the state leaves 1.078 s x 60 = 65 ticks after the flag). The fall is not linear in time (5 levels in the first 32 ticks, 30 in the next 30): the blended colour cube and exposure settings act on the picture non-linearly and the exposure adapts. `scratchpad/X1/fade_montage.png` (ticks 170, 212, 250): the bright, cyan-tinted grid picture, the picture half way, the warm normal grade. So the weights do reach the offscreen path and the fade of section 19 runs there; the check measures the same drop at 320x180 (146.5 at tick 176, 102.5 at tick 248).

**Bloom [?].** Not retuned in X1 (no same-camera pair then); the pair exists since A1 and the result is in section 22.6.

**The lens flare.** Drawn: sun sprite, threshold mask, blur, two aberration passes, additive final blend, from the exe's shaders, constants and defaults (docs/48 section 6.3). With the rigs' own sun placement it shows in the start cinematics (downtown tick 150, powerplant tick 500, graveyard tick 650 of `--intro`), not at the start grid where the suns are above or behind the chase camera. The flare adds light to the HDR colour before the tone mapper, so the auto-exposure reacts: a frame with a bright flare loses 3 to 6 levels elsewhere **[inf]** (the position of the effect in the exe's chain was not read).

## 22. A1: the original's car is the Tornado, a sampler bug hid the body, and the first same-camera pair exists

Code `ss/ss-scene/src/scene.rs` (`set_named_view`), `ss/ss-sandbox/src/{visual,post,sim}.rs`, tests `ss/ss-sandbox/tests/{car_samplers,airport_route}.rs`, check `specs/checks/check_a1_visuals.py`. Marks: **[obs]** measured by a test, the check or a looked-at frame, **[inf]** chosen, **[?]** open. Frames are in `scratchpad/A1/` (git-ignored); the original's frames are `scratchpad/P9c/A1cap_*.png` (2560x1600 client area reduced to 1280x800 by `go.py --scale 2`).

### 22.1 The original's car is the Ryback Tornado **[obs]**

The season walk (docs/38) ends on a vehicle screen that reads `RYBACK TORNADO` (number 99, blue and white). The English and French `DICT` tables of `resident.ark` answer `TEXT_<car>` for every body folder of `vehicles/bodies/`: `truck_03` is RYBACK TORNADO, `musclecar_01` is RYBACK BRAWLER (the quick-play default of docs/38) and `musclecar_12` RYBACK BRAWLER GSX (the sandbox default). The earlier statement that the original's car was `Musclecar_01` (docs/38, "inferred") was wrong: that car is a coupe, the Tornado is the pickup with the wing and the carbon diffuser that the captures show from behind. Every port frame compared with the original must use `--car truck_03`.

### 22.2 Why the port's body looked unlike the original's **[obs]**

Three causes, in order of weight: the car was another model; the livery map was bound to the wrong samplers (section 22.3); the paint and reflection stand-ins (section 22.4). The livery itself was right: the composed map of `truck_03` (base layer: silver stripes and carbon on a transparent ground, number 99 on the doors and 66 upside down on the deck) lands on the body, and the palette entry 00 of `Truck_03` is the original's dark blue (paint 0.084, 0.127, 0.290).

### 22.3 The by-unit binding **[obs]**

`vehicle_diffuseMap` (the composed livery) and `ParaboloidEnvMap_paraboloidEnvMapFront` are samplers that the engine feeds, but each shader puts them on a different unit, and the unit is shared with the shader's own textures. In the shaders of `truck_03_high` the livery is on unit 10 of the body shader only, the reflection map is on unit 12 (body), 10 (glass) and 11 (glass with damage map), and 19 materials have their own texture on unit 10 (`VehicleGeneric*_colour`, the chassis, undercarriage and diffuser atlases, whose alpha is a `texkill` mask). The scene stored the stand-in per unit and forced it for the whole car, so the livery map (92 % transparent) replaced the colour texture of every chassis part: their cut-outs discarded most of the geometry (the diffuser and the underbody fell to floating fragments, the wheel faces and tyres were pitted) and the glass shader read the livery as its reflection map (windows blown to white).

Fix: `Scene::set_named_view(name, view)` binds an engine-fed sampler by its name in the material (`Source::Engine` samplers carry the CTAB name); `load_car` uses it for the two names; the by-unit stand-in of unit 10 stays only for materials without their own texture and without a named view (value 0, no force). The test `car_samplers.rs` pins the unit table above. Measured on the rear view of `truck_03` (orbit 180 degrees, 4.2 m, 1 m, tick 60, 1280x800, mean absolute difference over the underbody crop rows 600-780, columns 300-980) between the picture with the livery and the one with `SS_NO_LIVERY=1`: 48.8 levels before the fix, 7.8 after (the underbody no longer depends on the livery). Looked at: `scratchpad/A1/f180/` (carbon diffuser with four fins, the exhaust pairs, solid tyres), `f125/` (dark glass reflecting the sky, carbon sills, number 8 on the door).

### 22.4 What still differs on the body **[obs]**, causes **[?]**

Against `scratchpad/P9c/A1cap_089.png` and the same-camera frame of section 22.6: the top of the body is a pale lavender where the original is a deep navy (the palette is dark enough; the lit result is too light and too reflective, the body reads as a mirror with banded reflections, which points at the reflection scale `reflectionConstants.y/z` and the 768x384 8-bit map, not at the paint); a white speckle noise covers the body and the road (the shadow taps, section 12.4; absent in the original); the original's rear deck is deep blue with a smooth gradient and a halo on the tail lamps (bloom); the original hides the diffuser from its higher camera.

### 22.5 The airport span: the "tan ground" is a missing road deck **[obs]**

The tan ground after about tick 330 of a drive on `airport_test_03` is not an asphalt texture or a sector visibility failure: the car leaves the road. Facts: the main route (track nodes) runs level at y 8.3 to 8.5 m from the node (-44.8, 302.4) to the node (-30.5, 224.7), a link 79.0 m long with no node between; the collision world under that line (rays along z at x -48 to -32) holds 8.4 m up to z 300 and then falls smoothly to -0.3 m at z 215, so a car at x -40 drops 4 m by tick 450 and ends at the lower route (y 0 to 5.5); the tan area below is the terrain and a service road, drawn with their own textures (cracked concrete, tyre marks). The sector models are not hiding it: with `SS_ALL_MODELS=1` or `SS_NO_SECTOR_RULE=1` the cut stays, and a scan of the triangles of the 1,160 static models finds none in the box x -46 to -30, z 255 to 285, y 7 to 9.5 (centroids), the 28 models of the level archive hold 13 there (all in the 5 MB far-scenery model `363118e7`, node 830: slender vertical triangles 0.3 m wide, y 6.6 to 12.7, z 295 to 297.5, a lamp post, not a deck), and the terminal's pre and post models hold none (box and triangles checked). The original has a continuous deck there (frames 36-56 of `A1drive`: gantry, WELCOME sign, radar tower, elephant billboard, guardrails on both sides).

What fills it (corrected in task B2, docs/46 section 6.1): the animated model `RCA00_AT_roadanim2_A` of the terminal powerplay (`RCA00_AirportTerminal_P`, timeline `rca00_airportterminala03_t.xml`), standing at the first pose of its clip, with the keyframed collision proxies `RCA00_Stage1Col_I` and `RCA00_Stage2Col_I`. The first reading of this section named the four slabs `RCA00_AT_roadFirst/Second/Third/Forth_A` (33.96, 15.35, 24.70 and 19.65 m long, 93.7 m in all against the 79.0 m span): that was wrong, the skinned vertices of those four end at z 226 or below, `roadanim2` spans z 221 to 303 (a model is skinned around its `ModelOffset`, docs/46 section 3.3, which the first attempt to draw them did not know). The timeline's own pre and post models (`rca00_airportterminala03_mpr<k>`, `_mpo<k>`) are the terminal building around z -93 to 90, not the road. The sandbox ran powerplays only as an offscreen layer started by hand; `Sim::attach_rest` and `Layer::load_rest` now stand the systems in a race (docs/46 section 6.1) and `tests/airport_route.rs` is inverted: the level world alone still pins the gap, with the systems all 15 samples of the link lie on a body and a car stays on the road.

Without the systems, a drive from slot 1 with full throttle and no steering (`--script "0:0,1,0"`) shows it at tick 360; so does the default first-lap script at tick 480 (car at y 4.8 m at the lower route node (-37.7, 5.5, 250.8)).

### 22.6 The first same-camera pair and the bloom **[obs]** figures, **[inf]** choices

Pair: the original's idle car on the plate (chase camera at rest, `A1cap_089`) against `ss-native --car truck_03 --slot 1 --size 1280x800 --png 180 --every 180` with `SS_SPAWN_AHEAD=5` (the car 5 m ahead of slot 1: gantry width 435 px in the original, 415 px at 5 m, 515 px at 10.6 m; the offset is a fit by eye **[inf]**; the plate is 10.6 m ahead of slot 1, docs/38), free drive, no HUD, rig `sunrise` (index 0). Frames: `scratchpad/A1/final/frame_0180.png` against `orig_idle.png`. Same object, same framing within a few percent; the HUD and the number plate texts differ.

| Frame | R G B | luma | saturation | above 230 | below 26 | edges | histogram EMD |
|---|---|---|---|---|---|---|---|
| original | 117.4 115.4 98.0 | 114.0 | 0.428 | 7.6 % | 11.2 % | 17.6 | |
| port before A1 (no cube) | 124.0 115.1 113.4 | 117.6 | 0.228 | 1.9 % | 2.0 % | 13.1 | 0.082 |
| port now (Morning cube, file blend 0.77) | 138.7 109.9 107.9 | 118.3 | 0.287 | 2.4 % | 3.3 % | 14.4 | 0.065 |
| port, midday rig, Midday cube (file blend 1.0) | 144.7 108.4 101.1 | 118.4 | 0.337 | 1.5 % | 2.5 % | 14.7 | 0.093 |

Luma percentiles (1, 5, 25, 50, 75, 95, 99): original 0, 5, 60, 111, 160, 242, 254; port now 12, 36, 79, 120, 150, 212, 250. The original uses the whole range and has twice the contrast around the median; the sky is teal (84, 119, 117 in the top middle cell) where the port's is blue-grey with red at least as high as blue.

Finding fixed: the default rig is `sunrise`, and no level names a colour-cube set `sunrise`, so the default run had **no grade at all** (cube absent, `input_blend` forced to 0). `post.rs::cube_set` now takes the `Morning` set for `sunrise` when the rig's own set is missing **[inf]** (the two sets the level ships are `Midday` and `Morning`, and the two rigs are `midday` and `sunrise`); saturation 0.228 to 0.287, EMD 0.082 to 0.065. The rig files (`PostProcess_Airport_<Rig>.params`, found by the rig's `Post Process` line; the level's `postprocess.params` is another file) hold: sunrise key 0.20, toe 1.42, cube input blend 0.77, bloom threshold 0.36, tone 1.0, curve 2.24, blur 8.85 texels, bloom exposure scale 0.63, no gradient; midday key 0.22, toe 1.36, blend 1.0, threshold 0.87, tone 0.44, curve 1.49, blur 3.58, gradient alpha 0.65.

Not retuned: bloom, toe, shoulder, exposure. The toe was tried (with the file's 1.42: median 120; 2.0: 77; 2.6: 48; the mean falls with it because the exposure adaptation does not compensate), and no single constant brings the percentiles of the port to the original's while the sky and the sunlit surfaces are wrong before the tone mapper (section 22.4, the sky colour above, the rig of the original unknown **[?]**: sunrise or midday cannot be told from one frame, midday gives more saturation and a worse histogram). The bloom parameters of both rig files are applied as read; the original's halo on the tail lamps and the glow of the sign LEDs are stronger and larger than the port's, and the bright-pixel fraction is 3 to 5 times lower in the port; the cause cannot be separated from the missing contrast with this one pair. The level file's `Edge Render` group is enabled in both rig files and is not drawn **[?]**.

`SS_SPAWN_AHEAD=<metres>` moves the car along the slot's axis (a frame at a given place without driving there); `SS_CUBE_BLEND` now overrides the cube input blend after each state step too (before, only with a fixed `SS_POST_STATE`).

### 22.7 Mistakes of this task

1. **The inferred car taken as fact.** The first captures and comparisons used `Musclecar_01`; the vehicle screen of an earlier walk already said Ryback Tornado. Fix: the DICT lookup of 22.1 and the check.
2. **`SS_CUBE_BLEND` seemed to work.** Two renders with 0.5 and 1.0 were identical to the default and read as "the cube is applied"; the override was overwritten by the per-tick rebuild and the default had no cube at all. Fix: apply it in `step`, print the cube lookup once, then `cube_set`.
3. **The level's `postprocess.params` read as the rig's post file** (key 0.45 where the run used 0.20): the rig names its own file. Found by printing the curve constants.
4. **A ray test with filter `0xffffffff` returned no hit**: the filter word is a collision-filter info, 0 sees every body. Found by running the same scan with 0.
5. **Debug prints removed with a slice that took the vertex-buffer insertion with it.** The crate still compiled; the diff review caught it before any run. Fix: restored, and the diff of `scene.rs` read hunk by hunk.
6. **A 1.4 GB extraction of `resident.ark` and 70 MB of the level archive** into `scratchpad/A1` to find a dictionary key: a hash probe of the names would have been enough.

## 23. B3: the white speckle is shadow acne, and the lavender body is something else

Code `ss/ss-scene/src/shadow.rs` (`RECEIVER_BIAS_TEXELS`), check `specs/checks/check_b3_launch_shadow.py`. Same camera as 22.6 (`--level airport_test_03 --car truck_03 --slot 1`, `SS_SPAWN_AHEAD=5`, 1280x800, tick 180). Frames in `scratchpad/B3/` (git-ignored): `r_base`, `r_fin`, `r_nosh`, `car_cmp.png`, `fin_cmp.png`. Marks as in section 22.

### 23.1 The white noise **[obs]**, the bias value **[inf]**

With `SS_NO_SHADOW=1` the speckle on the body and the road is gone; with the shadow on and the receiver bias raised from 1.5 to 4, 6 and 8 texels it falls and vanishes on the body while the penumbra noise of the rotated 8-tap filter stays at the shadow edges. So the speckle is self-shadowing (acne) of curved, sun-grazing panels, not the Poisson taps or the rotation noise. The exe's caster pass carries a polygon offset (the `bias0..2` and `slope` of the `ps3` group, section 12.4) that the pipelines of `ss-scene` do not; the receiver-side constant stands in for it. Measured as the mean absolute Laplacian of luma on two crops of the body (rear deck 560-740 x 420-450; bumper 560-740 x 455-475): 31.2 and 37.9 with 1.5 texels, 13.2 and 25.9 with 6, 11.8 and 22.0 with no shadow at all. The exe's own values are in the level rig (`Lighting/sun shadow/single player`, tweaks registered at `0x84d850` and `0x84eef0`): per cascade a depth `bias0/1/2` of -0.00004, -0.00008, -0.00016 with `slope0/1/2` 2.5 in the `ps3` group (-0.00002, -0.00004, -0.00008 with slopes 3.5, 1.5, 1.5 in the other group), i.e. a polygon offset of the caster pass in depth units; `ss-scene` has no per-pass polygon offset on the shadow pipelines, so the receiver constant stands in and was sized by eye. Changed: 1.5 to 6 texels **[inf]**; applying the exe's offset and slope on the caster pipelines is the exact fix and is not done (done in section 24.3: slope 2.5, receiver bias 3 texels). Looked at: `fin_cmp.png` (before left, after right): the body and the road are smooth, the car's own shadow on the road is kept with the same shape.

### 23.2 What the lavender is not **[obs]**, cause **[?]**

The pixel shader of the body (`truck_03_high.fxc`, 4,308 bytes) writes the G-buffer: `oC0.xyz` = square root of the albedo, `oC1` the normal, `oC2.xyz` = `x / (x + c63.x)` where `x` = ambient hemisphere term times albedo plus the reflection (`env x (1 + alpha x c63.y)` weighted by a lacquer brightness and a vertex occlusion factor), `oC0.w` = 0.5 and `oC2.w` the specular brightness over 64. Experiments with the same frame:

| Change | Body (upper panel) |
|---|---|
| `reflectionConstants.y` 0, 30, 300 (alpha boost of the map) | unchanged: lavender |
| reflection map replaced by black (analytic map scaled by 0, then 0.3) | unchanged: lavender |
| `SS_GRADE_OFF=1`, `SS_NO_POST=1` | unchanged: lavender (not the colour cube) |
| rig index 1 (other sector rig) | other sky, body still pale blue-lilac |

So the paler body is neither the reflection map (the 768 x 384 8-bit map, its alpha scale or Fresnel factor), nor the post chain: it comes from the light terms of the G-buffer (ambient hemisphere times albedo, sun diffuse and specular). Facts that remain: the palette entry 00 of `Truck_03` is paint 0.084 / 0.127 / 0.290, lacquer 0.108 / 0.130 / 0.290 and a light blue flake 0.218 / 0.420 / 0.647, so any share of the flake mask (`v0.z`) or of the specular brightness turns the navy light; the constants the shader reads that the sandbox does not feed are `sslighting_constants2` (c62), `ambient_occlusion_color_2_AO_adjust` and `_color_adjust` (c123, c124) and `VehiclePaintAndDamage_dirtLevel` (c46) (all 0 in the port); they make the port darker, not lighter, so they do not explain the colour. Not done: reading the specular and flake terms (the rig's `Lighting/sun/specular` and the vertex mask), a banded reflection was not separated from the facet shading **[?]**. No colour or reflection constant was changed. Resolved in section 24: the palette was fed unconverted.

### 23.3 Mistakes of this task

1. **A launch from rest assumed from `A1drive`.** The frames show a rolling start; fixed by comparing with `--flying-start` (docs/38 B3).
2. **`ss-native` without `--level` is downtown.** A first set of port frames showed a viaduct and red lines instead of the airport gantry; caught by looking at the sheet.
3. **An automatic edge-correlation match** of original frames to port ticks gave scores of 0.2 to 0.3 and random ticks; discarded for matching by eye.

## 24. C1: the lavender body is a missing `pow(c, 2.2)`

Code `ss/ss-sandbox/src/{rig,visual,frontend3d}.rs` (`palette`, `surface_colours`, `SRGB_EXPONENT`, `reflection`), `ss/ss-scene/src/{state,shadow,lighting}.rs` (`SHADOW_SLOPE_BIAS`, `RECEIVER_BIAS_TEXELS`, `LightRig::packing`), test `ss-sandbox/tests/lighting.rs` (`the_car_colours_are_linearised_like_the_exe`), check `specs/checks/check_c1_paint_shadow.py`. Same camera as 22.6 (`--level airport_test_03 --car truck_03 --slot 1`, `SS_SPAWN_AHEAD=5`, 1280x800, tick 180); the original is `scratchpad/A1/orig_idle.png`. Frames in `scratchpad/C1/` (git-ignored). Marks as in section 22.

### 24.1 The original's frame is lit with the `midday` rig **[obs]**, the selector is the event (section 3.1)

The no-event default rig of `airport_test_03` is the first line of its subtrack in `subtracklightrigs.txt`, `sunrise`; the file lists `sunrise` and `midday`. Mean colour of three patches of the original frame and of the port with each rig (same paint feed):

| Patch (columns x rows) | original | port `midday` | port `sunrise` |
|---|---|---|---|
| sky (500-800 x 20-120) | 45 96 97 | 51 92 95 | 93 96 116 |
| road, left foreground (100-300 x 560-600) | 144 124 100 | 135 110 81 | 194 136 117 |
| rail, left (100-300 x 360-380) | 34 37 35 | 57 61 48 | 143 107 86 |

The original's sky is the teal of the midday dome; the sunrise sky is violet and the sunrise road is red by 50 levels. `compare_look.py` against the whole frame: saturation 0.428 original, 0.294 port before this task (sunrise), 0.381 now (midday); histogram EMD 0.060 to 0.050; the mean red is still 19 levels high. The original was in the first season event, which names `midday` (section 3.1): the rule is the event's `LightRigName`, the first line of the subtrack is only the no-event default, so the port keeps `sunrise` for a bare `--level airport_test_03` and takes `midday` through the event (`SS_RIG=midday` still forces it).

### 24.2 Why the body was lavender **[obs]**

The exe never feeds a palette colour raw to a shader. `0x484b50` (the vehicle's render data) reads the palette entry (`0x41e5e0`: paint at `+0x00`, lacquer `+0x10`, flake `+0x20`) and passes each through `0xac2c40`, which stores the three components and, when the byte `0xd722a4` is set, raises each to the double at `0xc15670`, **2.2**. The byte is the tweak `game_setup/enable_srgb` (registered by `0xb6fe90`), loaded by `0x402a10` from `[0xcf71ac]`, which is 1 in the file. `0xac5070` does the same for three more colours (nine `pow` sites: the tweaks at `+0x00`, `+0x30`, `+0x60` of its object are converted into `+0x20`, `+0x50`, `+0x80`, then copied into the shader state); the render data of `0x484b50` is what the per-frame writer `0xac09c0` copies to the shader handles (**[inf]**: the offsets of that structure were not matched field by field). The port fed the values of `vehiclecolors.params` as they are stored: paint 0.084 / 0.127 / 0.290 is a display colour (a navy of 21, 32, 74 on 255), not the linear albedo that the shader squares-roots into RT0. Squared by 2.2 it is 0.0043 / 0.0107 / 0.0658.

The same writer's other three colours were not fed at all (zero): `VehiclePaintAndDamage_dirtColor` (c100), `_undercoatColor` (c101), `_baseMetalColor` (c102), the tweaks `Dirt color`, `Undercoat color`, `Base metal color` of `/Vehicles/SurfaceDamage/Common` in `vehicles/generic/surfacedamagecommon.params` (0.133 / 0.074 / 0.045, 0.671 grey, 0.5 grey; registered by `0xad2030` in that order), converted the same way. **[inf]** The pairing of the three objects with the three handles follows the read order of `0xad2030` and the names; the handle offsets in `0xac13d0` were not traced one by one. The body shader reads them where `vehicle_damageMap` or the livery alpha selects the undercoat or the base metal.

`rig::palette` and `rig::surface_colours` now return the converted colours (`SRGB_EXPONENT` 2.2) and `car_constants` feeds all six. Deck of the Tornado (columns 540-740, rows 448-470 in the port; 540-740 x 505-540 in the original, whose camera sits lower):

| Frame | R G B | note |
|---|---|---|
| original | 21 52 97 | navy |
| port, raw palette, `sunrise` (before) | 151 133 163 | lavender |
| port, raw palette, `midday` | 127 123 135 | pale grey-violet |
| port, converted palette, `sunrise` | 47 53 85 | navy, red high by the sunrise sun |
| port, converted palette, `midday` | 30 57 80 | navy |

Looked at: `scratchpad/C1/cmp3.png` (before the rig finding) and `cmp4.png`: the wing and the deck are deep blue, the lower body panels read white-silver, the grey of the fins is salmon in the port (the sun at the rig's colour). **What the switch also gates [obs] by code, [?] by effect.** `0xd722a4` has 25 readers. `0x50a4b0` writes render state `0xc2` (194, `SRGBWRITEENABLE` in the numbering of docs/35) with the byte as its value when its argument is set (`0x493040` calls it with 1); `0x516ce0` calls the device method at `+0x114` (`SetSamplerState`) with state `0xb` (`D3DSAMP_SRGBTEXTURE`) and a per-texture flag (`+0x58` of the texture object, stages above 15 remapped by `+0xf1`); `0x507350` tests it together with `0xd722ac`. So the exe also reads textures as sRGB (converted to linear on sampling) and writes some targets as sRGB, none of which the port does: **the port honours only the constant-colour half of the switch**; the livery, the reflection map and every model texture are sampled as plain `UNORM`, and the 8-bit maps (the 768 x 384 reflection map above all, written and read as sRGB in the exe) keep their darks in the exe's finer steps. Which textures carry the flag was not traced.

Not the cause, as section 23.2 found: the reflection map, the cube, the post chain. Closed here: `sslighting_constants2` (c62) is `(1 - occlusion factor, 1 - occlusion reflection factor, ...)` and both factors are 1.0 in the rigs of the level (`ambience_vehicle`), so c62.xy = 0 as in the sandbox. Still unfed: `ambient_occlusion_color_2_AO_adjust` / `_color_adjust` (c123, c124; the writer was not found) and `dirtLevel` (c46, 0 at the start of a race).

### 24.3 The shadow offset **[inf]**, the eye bias **[obs]** 6 to 3 texels

What the rig holds: `Lighting/sun shadow/single player/ps3` and `.../xenon` (console groups) with `bias0..2` (negative, normalised depth) and `slope0..2`; the `ps3` group has slope 2.5 on all three cascades in 41 of the 43 rig files of the 11 levels (the others 4.9 and 6.3 on the first cascade), `bias0 > bias1 > bias2` in 41 (airport: -0.00004, -0.00008, -0.00016; two graveyard rigs have the order reversed). The loader `0x84d850` / `0x84eef0` registers them at `+0x114..+0x140` of the rig; **[?]** the consumer was not found (no caller of `DepthBias` `0x50a1a0` reads them, the `shadow_opaque` tables write no state, and the readers of those offsets that were found are structure copies), and which of the two groups the PC build uses is unknown: `ps3` is taken.

Applied: the shadow passes carry `SLOPESCALEDEPTHBIAS` 2.5 (`Pass::state`, `SHADOW_SLOPE_BIAS`); a pipeline cannot vary by cascade, so the constant part `bias0/1/2` goes on the receiver row (`z[3] - bias - rig.bias[k]`): moving the casters by `c` is the same comparison as moving the receiver by `-c`. With the exe's negative sign this moves the receiver away from the light, i.e. slightly towards more acne (the sweep above: -0.00004 gave 34.6 where 0 gave 34.2 and +0.00008 gave 32.5); it is the exe's `DEPTHBIAS` semantics only if the exe's caster depth runs the same way as the port's, which is not established **[?]**. In the port's normalised depth the three values are 1.5, 3.8 and 16 cm on the three cascades (lengths 373, 474 and 1,014 m).

Measurement (mean absolute Laplacian of luma, bumper crop 560-740 x 455-475, `midday`, car 40 m ahead of the plate where no gantry shadow falls on it; shadow off 12.3):

| Setting | bumper |
|---|---|
| receiver 0 texel, no offset | 46.7 |
| receiver 1.5 texel (before B3) | 41.1 |
| receiver 6 texels (B3) | 28.2 |
| slope 2.5 only | 34.2 |
| slope 2.5 and receiver 3 texels | 27.9 |
| slope 2.5 and receiver 6 texels | 19.6 |

(In these runs the constant -0.00004 was on the pipeline; the final build puts `bias0/1/2` on the receiver and reads 27.2 with 3 texels.)

The exe's offset replaces about half of the eye bias at equal measure (3 texels = 21 cm on the first cascade, against 43 cm): `RECEIVER_BIAS_TEXELS` is 3. It cannot be removed: slope 2.5 alone leaves the grazing, sun-turned-away panels at 34 against 12 without shadows. At the plate-camera of section 22.6 the bumper reads 37.2 (6 texels) then 27.9 (now), the deck 22.4 then 22.0; with the default rig 18.9 (deck) and 13.2 (bumper) against 16.4 and 10.8 with the shadow off, i.e. no visible acne.

**Correction to section 23.1 [obs]**: not all the grain of the body is acne. With the rig `midday` the car at 5 m sits in the lattice shadow of the start gantry (with `filter scale` 0 the shadow is a set of hard diagonal stripes on the bumper and the road; with the car removed from the caster passes the grain stays; with only the alpha-test casters it is gone; a receiver bias of 60 texels (2.3 m) leaves it and 2,000 removes every shadow). That part is a true shadow with the soft 8-tap rotated filter, and the original's car shows none at the same place **[?]** (the gantry's casters or the sun azimuth differ).

### 24.4 The packing constant and the reflection **[obs]** feed, **[?]** banding

`sslighting_reflectionConstants.x` is `Lighting/Unlit/Sigmoid offset` (0.1 in all 43 rig files), the `k` of `x / (x + k)` in RT2 for the material shaders and `c26.x` of the lighting stage (section 5 said it cancels and fed 1; it cancels in value, not in the 8-bit quantisation of `A8R8G8B8`). `LightRig::packing` now carries it to the light pass and `visual.rs` feeds it to the level, the wheels and the car. The front-end keeps 1 (`frontend3d.rs`: its `SS_FE_K` was tuned by eye against a unit packing). Measured effect on the deck: 86 distinct colours in the 100 x 25 crop against 83: none to speak of.

`Layer::set_packing` feeds the same constant to the powerplay and rest models (the deck of `roadanim2`), which the light pass would otherwise unpack with the wrong `k`; looked at: `scratchpad/C1/rest_after/frame_0180.png` (car on the deck, normally lit asphalt). The body no longer reads as a mirror once the albedo is the exe's: the reflection term (`env x (1 + alpha x c63.y) x lacquerEnvMapBrightness 0.8`, `c63.y` 300) is the same as before and is now in proportion to a dark paint. What remains of the bands: the deck is three or four panels of different normals in both frames (the same model), so the steps between panels exist in the original too; the original grades smoothly inside a panel where the port has dither (the shadow grain above); the alpha of the map is 8-bit and multiplied by 300 (one step of alpha is a factor of about 2.2 in brightness), and the exe reads and writes that map as sRGB (24.2) where the port does not **[?]** which of the two makes visible steps was not isolated.

### 24.5 Mistakes of this task

1. **The palette read as linear albedo (docs/40 section 22.2: "the palette is dark enough").** The first reading of `0xac13d0` / `0xac09c0` saw a straight copy; the conversion is one level up (`0x484b50`, `0xac2c40`). Found by squaring the three colours by hand, which turned the deck navy, then looking for the `pow` in the exe.
2. **`SS_GRADE_OFF=1` produces a pixel-identical frame** (the grade struct is dropped but the cube stays set), so the "unchanged" of section 23.2 for that switch says nothing; `SS_NO_POST=1` does change the picture.
3. **A Laplacian over the body mixed acne with real shadows**: the first variants all looked equal because the gantry's shadow dominated at 5 m; the series was redone at 40 m, and the receiver-bias sweep to 60 texels found the shadow was not acne.
4. **Debug hooks in `scene.rs`, `shadow.rs`, `state.rs` and `visual.rs`** (`SS_DBG_BIND`, `SS_SHB`, `SS_FS`, `SS_SHADOW_DUMP`, `SS_SHADOW_NOCAR`) were added for the measurements and removed before the commit.
5. **A wrapper that ended with `tail -3`** swallowed the stderr that the next command grepped for; the log is now written to a file.
6. **The packing constant changed without the powerplay scenes** (`powerplay.rs` still fed 1 while the light pass unpacked with 0.1): the car crops and the check boxes would not have shown it; found by review before the merge, fixed with `Layer::set_packing`.
7. **`check_a1_visuals.py` failed after the paint change** (underbody with and without livery: 20.3 against 15): the livery's base layer holds opaque carbon panels, so with a navy paint the two renders differ for a real reason; the check's two renders now hold the paint at the stored palette, which gives 8.2 (the documented 7.8).
8. **Two runs of the checks without `TMPDIR`** wrote `/tmp/c1_paint` and `/tmp/b3_launch.tsv` (the checks fall back to `/tmp`); both removed, every later run passed `TMPDIR` under `scratchpad/C1`.

## 25. E1: where the exe reads and writes sRGB, and what the port does with it

Code `ss/ss-sandbox/src/{visual,envmap}.rs` (`LIVERY_FORMAT`, `EnvMap::view`), `ss/ss-render/src/{post.wgsl,post.rs}` (`srgb_encode`), check `specs/checks/check_e1_srgb.py`. Same camera and rig as section 24 (`SS_RIG=midday`, `SS_SPAWN_AHEAD=5`, truck_03, slot 1, 1280x800, tick 180) against `scratchpad/A1/orig_idle.png`; frames in `scratchpad/E1/` (git-ignored), offscreen only. Marks as in section 22.

### 25.1 Which textures are read as sRGB **[obs]**

The switch `game_setup/enable_srgb` (`0xd722a4`) does not make albedo textures sRGB. Two flags exist and both default to 0:

- the sampler block's `+0x58` (`SRGBTEXTURE`), applied by `0x516a80` / `0x516ce0` only when `0xd722a4` is set; the block constructor `0x506780` clears it and the setter `0x506800` (case 11) writes it. The loader of data samplers (`0x514fe4`) maps the IRDS keys (`0 1 2 4 5 6 7 9`, never 10) to `D3DSAMP` types, so **no material texture of the levels or the models carries the flag**: they are read as `UNORM`, which is what the port does;
- the texture object's byte `+0x80`, set by `SetSRGB` (`0x510f30`, vtable slot 13 of `cTextureDynamic`) and applied by `0x511100` / `0x511490` on every bind (`0x5114e0` writes 0).

The flag is set in four places only:

| Site | What | Under `0xd722a4` |
|---|---|---|
| `0xac26a0`, `0xac2704`, `0xac2769`, `0xac27ce` (constructor `0xac13d0` of the vehicle material) | four sampler blocks of the vehicle's engine-fed samplers, one anisotropic 4 (`vehicle_diffuseMap`, the livery) | no (type 11 = 1) |
| `0x7a27f0` / `0x7a3660` (`DynamicReflection`) | the reflection render target: flag 0 while it is rendered (`0x7a3660`, called from `0x4b7bb0`), 1 when it is read (`0x7a27f0`) | yes |
| `0x776bb6` (`cRenderTexture` constructor `0x776a90`) | the UI render texture (A8R8G8B8) | yes |
| `0x9202d7` | Scaleform image creation | not traced |

The other `SetSamplerState(.., 11, ..)` writers (`0x535be6`, `0x535da5`, `0x5114e0`, `0x844067`, `0xad53ca`) write 0. **[?]** The assignment of the four vehicle blocks to samplers: by the order of the constructor and the names it registers they are `vehicle_diffuseMap`, `vehicle_damageMap` and the paraboloid map(s); only the first is fed by the port as a named view, the damage map is not modelled. The G-buffer, the lighting stage inputs and every other post target are read as `UNORM`.

### 25.2 Where it is written as sRGB **[obs]**

`SRGBWRITEENABLE` (state `0xc2`) is enabled by `0x50a4b0` (value 1 when its argument and `0xd722a4` are set), and that function has one caller: `0x493050` in `0x492f50`, a method of `cSSBloomEffect` (vtable `0xbb3678`). `0x492f50` runs the bloom passes, then enables the state, draws one pass (`0x491f10`) and pops the state (`0x50a670`). The G-buffer, the lighting pass and the reflection target are written linearly. The shader combos named by the class are `SSToneMapper`, `SSFilmicToneMapper`, `SSBloomAdd`, none with a gamma token, and the bytecode holds the 1/2.2 power as a constant (`c0.w`, 0 or 0.454545; `check_render_chain.py`). **[inf]** With `enable_srgb` on the power is off and the hardware curve (piecewise sRGB) takes its place in the final pass; the alternative (the shader power and the hardware curve together) would give a much brighter picture than the original. **[?]** Whether the final pass is the tone-mapper draw itself or a later one was not traced (the class is selected by the render path `Deferred` when `enable_srgb` is 1, `DeferredNoGamma` otherwise: `0x402a10`).

### 25.3 What the port does now, and the measure **[obs]** figures

- the livery (`vehicle_diffuseMap`) is an `Rgba8UnormSrgb` texture (`LIVERY_FORMAT`);
- the reflection map (`EnvMap::view`) is sampled through an `Rgba8UnormSrgb` view of its `Rgba8Unorm` target (the render and the mip blits still write `Unorm`, as the exe writes it without the write flag);
- the final pass encodes with the piecewise sRGB curve instead of `pow(c, 0.454545)` (`GAMMA` override of `fs_tonemap`, `srgb_encode` in the CPU reference). The G-buffer packing and the palette conversion (section 24) are unchanged.

| Frame (`midday`) | saturation | EMD | luma percentiles 0/5/25/50/75/95/99.9 | sky | road |
|---|---|---|---|---|---|
| original | 0.428 | | 0 / 5 / 60 / 111 / 160 / 242 / 254 | 45 96 97 | 144 124 100 |
| section 24 (power 1/2.2) | 0.381 | 0.051 | 0 / 18 / 73 / 122 / 179 / 231 / 254 | 52 94 96 | 137 112 83 |
| livery and reflection map sRGB, power | 0.380 | 0.050 | not kept | 52 94 96 | 137 112 83 |
| plus the piecewise sRGB final pass | 0.391 | 0.050 | 0 / 12 / 72 / 123 / 180 / 232 / 254 | 49 95 97 | 137 113 83 |

The first two changes are small: livery and reflection map change the whole frame by about 1 and 0.5 levels on average and the body crop looks the same in `scratchpad/E1/cmp_car.png` and `cmp_env.png` (the livery is mostly near-black carbon and near-white panels, where the decode moves little; the reflection term is faint at this angle). The sRGB final pass brings the darks, the saturation and the sky closer (5th percentile 18 to 12 against 5, saturation 0.381 to 0.391 against 0.428, sky within 4 levels); the road and the percentiles above the median are still 10 to 20 levels bright, and the rail 55 58 46 against 34 37 35.

Looked at: `scratchpad/E1/cmp_final.png` (original, `midday`, default rig). The sunrise rig is still the no-event default; the season event picks `midday` (sections 3.1, 24.1) and its frame stays violet and dark.

**Bloom, toe, shoulder and exposure not retuned [obs] (here; read from the exe in section 26).** The remaining differences are in regions the curve does not own: the rail and the road differ by light and shadow (the sun azimuth and the gantry shadow, section 24.3), the camera framing differs, and the original frame carries the HUD. Changing the curve to match the global percentiles would be fitting to those. A1's settings stay.

### 25.4 Mistakes of this task

1. **Premise "colour textures are sRGB, normals and masks are not"** (the brief): the data never sets the flag, so there is no such split; found by reading the sampler block constructor and the loader, not by guessing from names.
2. **A first scan for the block's writers** matched thousands of unrelated `+0x58` stores; the useful key was the constructor `0x506780` and the setter `0x506800`.
3. **A check claim "one variable-type caller of `0x506800`"** was false (several callers pass a register); replaced by the list of constant type-11 sites.

## 26. C22: the exposure, bloom and tone chain, read from the exe

Code `ss/ss-render/src/{post.rs,post.wgsl,graph.rs}`, `ss/ss-sandbox/src/post.rs` (`blended`, `Post::encode`), check `specs/checks/check_c22_tone_exposure.py` (byte-level statements on the exe, the data of the midday rig, the sources, tests, wasm32 and the offscreen measure). Same camera and rig as sections 24 and 25: `SS_RIG=midday`, `SS_SPAWN_AHEAD=5`, truck_03, slot 1, tick 180, llvmpipe, offscreen (`--png/--out`), against `scratchpad/A1/orig_idle.png` (1280x800) and `scratchpad/ref/d6.png` (2560x1600, the same pose); frames in `scratchpad/C22/` (git-ignored). Marks as in section 22. The exe was read statically (capstone over the file); nothing was run.

### 26.1 The settings record and the shader registers **[obs]**

`0x550900` reads the `PostProcess` groups into a record; the builder `0x48d8f0` copies the record into the settings object of `cSSBloomEffect` (`+0x14` forced to 1, section 26.2); `0x491b10` writes the shader constants from that object each frame, `0xae0f80` those of the luminance object. Offsets are of the settings object `S`.

| Data name | `S` | Used as |
|---|---|---|
| `SSToneMapper/Enabled` | `+0x0c` | selects the pass variant (`0x491a20`) |
| `White Luminance` W | `+0x10` | Reinhard register z = W^2; filmic `K = (1 + w / W^g) m` (`0x757bb0` = pow) |
| `Filmic Toe` g, `Filmic Shoulder` w | `+0x18`, `+0x1c` | filmic registers z, w |
| `Exposure Key` | `+0x20` | filmic `A` = Key; Reinhard and bright pass `A` = Key m |
| `Min / Max Average Luminance` | `+0x24`, `+0x28` | clamp of `LogLuminance` (`0xa0b360`, `0xae0dc0`) |
| `Exposure Speed` | `+0x2c` | `ExpLuminance_Consts.x` (rate, `0xae0d80`) |
| `Exposure Scale` | `+0x30` | `ExpLuminance_Consts.y` (`0xae0da0`) and `B` of the tone mapper |
| `Average Luminance Blur Passes` | `+0x34` | passes of the 16 x 16 blur (`+0x2f8` of the luminance object) |
| `SSBloom/Enabled`, `Exposure Scale`, `Threshold`, `Tone` | `+0x38`, `+0x3c`, `+0x40`, `+0x44..+0x4c` | bright pass registers (Key m, Exposure Scale, Threshold, 1) and `Tone` |
| `SSBloom/Blur Passes`, `Blur Amount` | `+0x54`, sigma | passes and sigma of the bloom Gaussian |
| `SSBloom/Curve` | `+0x58` | `SSBloomAdd_Curve.x = max(Curve, 1)` (`0x491dd0`) |
| (none) | `+0x74` | `m = 2 x Settings/Brightness` (`0x491a80`; the options slider, minimum 0.05; the sample save of the player holds 0.5, so `m = 1`) **[inf]** that the slider value is that field |

`ExpLuminance_MulAdd` is `(1, 0, 0, 0)` and nothing else writes it (`0xae1121`, scan of `0xae0250..0xae2400`): **the exe has no `Max^-rate` stand-in**. The stored value is `clamp(adapted, 0, 1)`, so above a geometric-mean luminance of 1 the exposure stops at `A = Key`; below 1 it is `Key / Y`. The first frame of a view forces the rate to 1 for one `ExpLuminance` draw (`0xae1211..0xae1245`, flag `0x32c` set at construction), then the data speed applies per frame (no frame time). The luminance reduction is `Average Luminance Blur Passes` H+V pairs of a 13-tap box (the Gaussian builder `0xae0250` with sigma 0 gives equal weights, `0xae1b8c`) on the 16 x 16 target, and the tone mapper reads its centre texel: a centre-weighted measure, not the mean (the port had the mean, section 12.3). `LogLuminance` point-samples `EightScreenHDR` (clamp, see below) with four taps at `(+-0.5 w, +-0.5 h)` of `w = h = 1/16` (`0xaf2fd0`, called with `1/16` at `0xae1aba`), i.e. +-1/32 (the port used +-1/64), over the frame inset by 1/16 on each side (`0x491e83`: x + 1/16, y + 1/16, w - 1/8, h - 1/8 with the quad of `0x511ba0` taking its texture coordinates from the rectangle) **[inf]** that the offsets are not rescaled by the rectangle.

The sampler states of these textures are **[obs]**: the base-class constructor `0xae00d0` of every post effect builds two sampler blocks (`0x506780` defaults, then `0x506800` with D3DSAMP 1, 2, 6, 5, 7): `+0xc` = clamp, clamp, linear min and mag, point mip; `+0x10` = clamp, clamp, point min, mag and mip. `LogLuminance_texture`, `ToneMapper_AveLum`, `ExpLuminance_CurLum` and `ExpLuminance_LastLum` receive the `+0x10` block (`0xae1890..0xae18bf`, `0x4038c0`), and so does the source of the average-luminance blur (`0xae0700`) and of the bloom Gaussian (`0xae0890`, restored to `+0xc` afterwards): **the 16 x 16 box blur clamps** (wrap, the default of `0x506780`, gave mean luma 120.3 and EMD 0.035 on the measured frame, with the bilinear taps of the time) **and `LogLuminance` reads its four taps by point sampling**, which the port did bilinearly before this correction (point taps: mean luma 116.8, EMD 0.024 at 1280x800; 117.2, 0.028 at 2560x1600).

### 26.2 The filmic curve is always on **[obs]**

The five shader variants sit at `+0x16c` (no tone mapper), `+0x170` Reinhard, `+0x174` Reinhard and bloom, `+0x178` filmic, `+0x17c` filmic and bloom (`0x4929f0`, names at `0xbb3874..0xbb37f8`), chosen from the bytes `+0x38`, `+0xc`, `+0x14` of the settings (`0x491f3b`). The constructor `0x493170` clears `+0x14`, but the builder `0x48d8f0` stores 1 there (`0x48d92d`, `c6 47 14 01`) and no other code of that function touches it; the exe holds no string `Filmic Enabled` (the `i; Filmic Enabled = false` lines of every database state, and the levels' lack of it, are dead data), and the camera behaviour `FilmicToneMapperEnabled` belongs to the scripted cameras. So the filmic form `K Y^g / (Y^g + w)` is the curve of every race frame; sections 12.3, 13.1 and 19 spoke of the Reinhard branch for states with `Filmic Enabled false` and of the booleans being ORed: that is superseded (the identity at W = 1 was a reason to doubt the filmic branch, not to choose the other).

### 26.3 The bloom **[obs]**

Sigma is `Blur Amount` itself (`0x48d9d0` -> `0x492240(shift 3, sigma)` -> `0xae0250`, H and V per pass), in texels of the 1/8 target, 13 taps at integer offsets, weights `exp(-x^2 / 2 sigma^2) / (sqrt(2 pi) sigma)` renormalised; the port halved it. The bright pass reads `EightScreenHDR` (the third level of the down-sample chain) and writes `EightScreenHDR_1` (`0x4926f5..0x492707`, objects of `0x4928f0`), the blur starts and ends in `EightScreenHDR_1`, which the final pass reads (`0x49209b`); the port read the quarter-size level and ended in `EightScreenHDR`. `0x492f50` enables `SRGBWRITEENABLE` around exactly one draw, `0x491f10`, the tone-mapper pass (section 25.2's open question: the final pass is the tone-mapper draw itself).

### 26.4 What the port does now, and the measure **[obs]** figures

`params_of`: `A = Key`, `ExpLum = (Speed, Scale, mul 1, add 0)`, filmic always, sigma = Blur Amount, curve `max(1, Curve)`, `Average Luminance Blur Passes` from the data (4 when absent, the constructor's value), point taps at +-1/32, rectangle `(1/16, 1/16, 7/8, 7/8)`; `LumBlur` (13-tap box, clamp-to-edge) replaces `LumMean`; the first frame runs one `ExpLuminance` step at rate 1 instead of 90 steps; the bright pass and the blur use `EightScreenHDR` and `EightScreenHDR_1` as above.

| Frame | saturation | EMD | mean luma | luma percentiles 5 / 25 / 50 / 75 / 95 / 99.9 | sky | road | rail |
|---|---|---|---|---|---|---|---|
| original `orig_idle` (1280x800) | 0.428 | | 114.0 | 5 / 60 / 111 / 160 / 242 / 254 | 45 96 97 | 144 124 100 | 34 37 35 |
| port before (`4f580d3`) | 0.391 | 0.050 | 124.5 | 12 / 72 / 123 / 180 / 232 / 254 | 49 95 97 | 137 113 83 | 55 58 46 |
| port after | 0.408 | 0.024 | 116.8 | 10 / 67 / 113 / 170 / 225 / 254 | 44 88 91 | 126 104 76 | 51 54 42 |
| original `d6` (2560x1600, same pose) | 0.440 | | 113.5 | 3 / 57 / 109 / 163 / 244 / 254 | 45 95 97 | 143 124 99 | 34 37 34 |
| port before, 2560x1600 | 0.389 | 0.055 | 125.1 | 12 / 72 / 124 / 180 / 234 / 254 | 51 97 99 | 130 108 79 | 57 62 49 |
| port after, 2560x1600 | 0.407 | 0.028 | 117.2 | 10 / 66 / 114 / 169 / 227 / 254 | 45 90 93 | 120 100 73 | 53 58 46 |

Which change moved what (1280x800, each item taken out of the chain alone; run before the point-sampling correction of section 26.1, so the totals there are 117.8 and 0.026 instead of 116.8 and 0.024): the exposure constants themselves change nothing on this frame (the old `key / Max` with `mul = Max^-rate` and the exe's `A = Key`, `mul = 1` give identical percentiles: the geometric-mean luminance of the frame is at most 1, below the clamp); the bloom sigma and the bright-pass source change the picture by 0.02 and 0.00 levels on average (at the midday threshold 0.87 nothing is bright enough); the +-1/32 taps and the inset change 2.0 levels (mean luma 119.8 and EMD 0.033 without them); the centre-weighted blur against the mean accounts for the rest of the 6.7 levels of that state; point taps then took 1.0 more (7.7 in all, 124.5 to 116.8). The 5th percentile (10 against 5) and the 95th (226 against 242: the HUD of the original is in the frame) are not fitted.

Regions (3x3, `compare_look.py`): the mean luma difference of the top row went from -2.4, -0.5, +5.6 to -9.6, -8.3, -1.8: the sky patch got darker than the original while the global distribution got closer, so the improvement is not attributable to a better sky; that patch lies in the top 15 % where the gradient (alpha 0.65) acts and its direction is **[inf]** (section 13.1). The right column (+39) and bottom-left (-22) are the geometry and shadow differences of section 25.3. Looked at: `scratchpad/C22/sheet_full.png` (original, before, after) shows what the numbers cannot: the port's road is sand-coloured where the original's is grey asphalt, the body is the dark carbon without the livery colours, and the gantry differs; those are scene content (sections 22.4, 22.5), not tone mapping.

### 26.5 Open

- **[?]** Whether the idle chase camera is under a `ToneMapperBehavior` / `BloomBehavior` (`Cameras/Data/%s/ToneMapperExposureKey`, `BloomExposureScale`, ...): the chase registry (`analysis/chase-camera-registry.tsv`) has no such group, the scripted cameras do; not wired. The brightness factor `m` is fixed at 1 (`Settings/Brightness` is not fed to the post chain).
- **[?]** The camera rectangle with a sub-viewport (split screen) and the `> 1` branch of `0x794200` (fixed globals `0xd10670`, `0xd10678`, `0xd10680`); single view only.
- The bloom has no visible effect on the one frame measured, so the bloom constants are ported and tested against closed forms but not validated against the original's halos (none of the captured frames has a bright lamp in the same pose).
- Edge render (`PostProcess/EdgeRender`, enabled in the rig files), low-res and motion-blur passes are not drawn.
- **[inf]** The comparison assumes, as sections 22 and 25 did, that no post-process state is active in `orig_idle`; frames in state mode (Start Grid, `--hud`, `--race`) were not re-measured after this change, and the section 21 fade figures predate it.
- Adaptation is per rendered frame, as in the exe (no frame time in `0xae11f0`), so at a display rate above the original's it is faster in wall-clock time.
- The thresholds of claim 7 of the check are regression guards set after seeing the result, not an independent validation.
- Only one rig and pose of the original was captured at C22 time (the second capture `d6`/`e0` is the same pose at twice the resolution); K25 (section 27) added six conditions on three levels and left the constants unchanged: the gaps there are not attributable to the tone chain.

### 26.6 Mistakes of this task

1. **A first ablation of the exposure** (old `key / Max` with `mul = Max^-rate` against the exe's values) gave a frame 70 levels darker: the stand-in's fixed point is `mul^(1/rate)` times the average, so one step at rate 1 (the new first frame) does not reach it; the test only meant something with the 90-step priming it was built for. Found by recomputing the fixed point; the comparison was redone with the old priming and gave identical percentiles.
2. **A sweep of `Key` to estimate the frame's luminance** could not tell `Y > 1` from `Y < 1` (both give darker frames); replaced by the identity test of item 1.
3. **A stale binary**: the shader was restored after a wrap-mode experiment but `ss-native` was not rebuilt, so the background 2560x1600 render and the first run of the check's claim 7 measured the wrap variant (EMD 0.035 instead of 0.026); noticed because the numbers differed from the earlier run, rebuilt, every figure above re-run.
4. **The disassembly annotation read `fld qword [0xbfcee0]` as a float** (3.7e19); decoded as a double it is the float 2 pi widened, the constant of the normal density.
5. **"Filmic always on" first asserted from one byte store** without its callers: `0x48d8f0` has one caller, `0x48e62e`, in the per-view loop of `0x48e570` (view count from `0x794200`, no state weight), which the frame render calls at `0x4b85b5` after the `forward_alpha` / `lowresparts_composite` lookups; added to the check.
6. **Clamp against wrap left as an open question and bilinear taps assumed** until the sampler blocks of the post effects were read (`0xae00d0`: point and clamp for the luminance chain); the first measures used bilinear taps.
7. **Check statements with too short byte ranges** (a call at the end of a window), mnemonics with a trailing space (`fchs `) and a double compared exactly to `2 pi` failed at first; fixed in the script, not in the claims.

## 27. K25: the original on six more conditions, rule G1 and the tone constants

Code `tools/ref/{go.py,to_race.py,multi_event_look.py}`, check `specs/checks/check_k25_multi_event_look.py`, captures and method in docs/38 section 9. Port frames: `ss-native --level L --subtrack S --car truck_03 --slot 1 --png 180` with `SS_SPAWN_AHEAD=5` and `SS_RIG` set to each of the two lines of the subtrack, offscreen, 1280x800 and 2560x1600; originals: the idle frame of each event (HUD drawn). Poses differ (section 27.3), so everything below is a hue or a rule statement, not a pixel match. Marks as in section 22.

### 27.1 Rule G1 on seven conditions **[obs]**

The sky box of each original (a patch placed by hand on clear sky) against the same box of the port's render with the predicted rig and with the other line of the subtrack; distance = Euclidean on (log R/G, log B/G), so brightness is excluded.

| Condition | Rule gives | Original sky RGB | Predicted: sky, distance | Other line: sky, distance | Verdict |
|---|---|---|---|---|---|
| season ep 1 ev 1, airport A | `midday` | 35 101 111 | `midday` 57 92 89, 0.61 | `sunrise` 97 92 105, 1.13 | confirmed |
| season ev 2, downtown A | `midday` | 67 140 152 | `midday` 65 114 112, 0.20 | `sunset_02` 141 139 145, 0.76 | confirmed |
| quick play Centre Ville (downtown A) | first line `midday` | same frame as ev 2 | 0.20 | 0.76 | confirmed |
| season ev 4, downtown A | `sunset_02` | 250 236 229 (sun glow) | `sunset_02` 141 139 145, 0.09 | `midday` 65 114 112, 0.61 | confirmed, weak: the original patch is near-neutral, the test mostly rejects the teal sky |
| season ev 3, downtown C | `sunrise` | 137 123 145 | `sunrise` 194 189 197, 0.15 | `midday_03` 135 154 166, 0.26 | confirmed in hue |
| quick play Chantier (downtown C) | first line `sunrise` | 137 133 162 | `sunrise` 194 189 197, 0.16 | `midday_03` 135 154 166, 0.21 | confirmed, thin margin |
| quick play Terminal d'aeroport | first line `sunrise` | 99 111 154 | `sunrise` 97 92 105, 0.25 | `midday` 57 92 89, 0.51 | confirmed |

Model-free statements that need no port render: quick play Centre Ville and event 2 are the same picture (EMD 0.000), event 4 on the same subtrack is not (EMD 0.149), and the airport's default frame (violet-blue sky) is not event 1's (teal): the request of the event, not the level, changes the picture **[obs]**. The levels docks, graveyard, powerplant and nem_* are locked in the sample save and were not captured, so the 30 non-first-line events of those levels remain data-only **[?]**. The quick-play subtrack for Chantier (C) is read from the frames **[inf]**.

### 27.2 The whole-frame statistics are not a rig test **[obs]**

Histogram EMD (2560x1600) of the predicted / other render: ev 1 0.028 / 0.053, ev 2 0.163 / 0.133, ev 4 0.097 / 0.027, ev 3 0.081 / 0.182, Chantier 0.136 / 0.237, airport quick 0.070 / 0.078. Events 2 and 4 prefer the wrong rig: the original car stands on the plate, the port's at slot 1 + 5 m, so different stretches of road are in shadow. A render at slot 2 (the nearest pose to event 3 found, banner and bridge as in the original) gave EMD 0.102 against 0.081 at slot 1, so the pose is not the fine knob either. No pose was fitted for the downtown frames.

### 27.3 The tone constants of section 26 **[obs]** figures, **[inf]** reading

Mean luma original / port with the predicted rig: ev 1 113.5 / 117.2, ev 2 76.4 / 113.9, ev 4 111.1 / 98.9, ev 3 70.4 / 89.6, Chantier 58.2 / 89.6, airport quick 99.7 / 113.1. The sign changes (the port is darker on `sunset_02`, brighter on the others) and the large gaps sit where the pose differs (shadow area), so no single exposure or key constant explains them. Sky boxes only (less pose-sensitive): luma 82 / 81 (airport midday), 120 / 99 (downtown midday), 112 / 95 (airport sunrise), 130 / 192 and 137 / 192 (downtown C sunrise): the same exposure chain is too dark by 17 to 21 on two rigs and too bright by 55 to 62 on a third. **[inf]** That points at per-rig inputs (the rig file's sky radiance, sky object), not at the `Exposure Key` / `Scale` / toe / shoulder constants, which were validated on the midday airport frame (section 26.4) and are not contradicted anywhere here. Removing the colour grade and the light scattering changes the luma of the sunrise and `sunset_02` frames by under 0.2: not the cause. **No constant was changed**: the evidence cannot separate the tone chain from the sky radiance and the pose, and a fit would be invented. Section 28.4: the sky-box gaps lie inside the port's own range over 24 poses (heading the likely cause).

### 27.4 What is still unknown

- **[?]** Why the downtown C sunrise sky of the port is 55 to 62 levels brighter than the original's while the airport sunrise is darker (sky radiance, an unported effect such as the sun glow, or the lighting of the chase camera's state). Section 28.4 answers it for the luma: the original's value lies inside the port's pose range.
- **[?]** The warm glow around the low sun of event 4 (orange bloom of the sky near the tower) is absent from the port's `sunset_02` render: light scattering is fed but its use is `[inf]` (section 16.3).
- **[?]** Frames of docks, graveyard, powerplant, nem_* and of episodes 2 to 7 need an unlocked save; the game folder and the real save are not touched, so they were not made.
- A pose fit for the downtown frames (plate position per subtrack) would turn 27.2 and 27.3 into pixel comparisons.

### 27.5 Mistakes of this task

See docs/38 section 9 (walk script, briefing page count, whole-frame EMD read as a rig test, sky boxes on trees). One more here: the first reading of the downtown C comparison took the sky box on trees for a sunrise mismatch (distance 0.15 against 0.26 was right, the colour of the box was not); the boxes were moved and the table above is the second version.

## 28. N26: what the light rig feeds to the sky, the grade and the materials, and where the K25 sky gaps come from

Code `ss/ss-sandbox/src/{rig,post,visual,powerplay}.rs`, `ss/ss-scene/src/lighting.rs` (`constants1`, `LightRig::emissive_scale`), test `ss-sandbox/tests/lighting.rs::the_rig_names_its_cube_set_and_emissive_scale`, check `specs/checks/check_n26_sky_per_rig.py`. Frames and scripts in `scratchpad/N26/` (git-ignored): `m.py` renders the seven K25 conditions offscreen (`ss-native --png`, `SS_RIG`, `SS_SPAWN_AHEAD=5`, slot 1, 1280x800, tick 180) and prints the sky boxes of `tools/ref/multi_event_look.py`; `envelope.py` and `pose.py` repeat them over 24 poses. Marks as in section 22. Nothing was run of the original: the K25 captures are the only originals used.

### 28.1 What the rig carries, and what the exe does with it **[obs]**

| Rig input | Exe | Consumer | Port before | Port now |
|---|---|---|---|---|
| `Lighting/Sky` `Filename`, `Rotation` (degrees), `Height` | rig `+0x420` (rotation) and `+0x424` (height) read by `0x88b5c0`; the sky object `0x7fd0f0` turns by `Rotation x pi/180` about the vertical and sits at `eye + (0, Height x s, 0)` with `s = 1 / [field +0xc of an object returned by a virtual call]` (`0x7fd510`), the dome being scaled by the same `s` | `0x78ba90` draws it in the G-buffer | as exe, `Height` added to y unscaled on the radius-250 mesh | unchanged: the ratio `Height / radius` is the same if that field is the dome's radius, 250 **[inf]** (the field was not resolved) |
| `Sky_0_brightness` (material record of the dome: 1.0, 0.7 on airport `sunrise`) | pixel constant `c100` of the dome shader, from the record, not the rig | `RT0.a`, so `unlit = tex x (a + 1) x c24.w` | fed from the record | unchanged |
| `Lighting/Emissive/Sky Emissive Scale` (1.0 to 1.33) | rig `+0x184` -> stage `+0xd8` (`0x88ac50`, `0x88af2b..0x88af3c`) -> `sslighting_constants1.w` (stage method `0x88aba0` -> setter `0x889cc0`) | unlit branch of the light blocks (`c24.w`) | fed (section 5 had it **[inf]**) | confirmed from the writer |
| `Lighting/Emissive/Emissive Scale` (2.0 to 4.0) | rig `+0x180` -> stage `+0xd4` (`0x88af1f`) -> `sslighting_constants1.z` (`0x88aba0` -> `0x889cc0`) | **no light block** reads `.z` (the 294 read `.x`, `.y`, `.w`); 60 pixel blocks of the 59 CXF libraries of `downtown.ark` and 5 of `truck_03_mid.fxc` read `.z` alone: `x = pulse x brightness x c.z + colour x baked` | **not fed (0): the emissive term of those materials was zero** | fed to the level, car, wheels and powerplay layers |
| `Lighting/ColorCube/Set Name` | rig `+0x390`, a string, copied to stage `+0x1b8` (`0x88c00e`); the code that builds the `ColorCubes/%s` path from it was not traced (`0x491900` walks another record array, stride `0x52c`) | picks the directory of `colorcubes/` **[inf]**: 26 of 28 names match a directory, and the event 4 frame improves | the rig's own name, else `Morning` for `sunrise` **[inf]**: no cube at all for `sunset_02` and `midday_03` | the string of the rig (26 of 28 rigs have the directory; `nem_storm midday_v02` and `nem_warehouse sunset` name sets their level lacks) |
| `Lighting/Params/Post Process`, `Post Process DB` | strings of the rig, the second loaded by `0x48bd00` | tone, bloom, gradient, vignette, flare of the rig; the database of states | first read, second not | unchanged (section 28.5) |

**The writer of `sslighting_constants1`, open in section 16.1, is located [obs].** `0x889cc0` is the setter of the handle at stage `+0x1b4` (it tests the present flag `[+0x1b4]`, writes four floats through the value pointer `[+0x1b8]` and increments the change counter `[+0x1bc]`; second copy at `+0x1c0`..); its only caller is the stage method `0x88aba0` (up to its `ret 4` at `0x88ac41`, called from `0x45613a`, `0x4b7367`, `0x4b7eba`, `0x7a0851`), which passes `(1/f - 1/n, 1/n, stage+0xd4, stage+0xd8)` with `n` and `f` the near and far planes of the current view record (`+0xb8`, `+0xbc` of the record at `[0xd66000] + index x 0x2f4`); `0x88ac50` stores the rig's two scales there. So `z` is `Emissive Scale` and `w` is `Sky Emissive Scale`.

The domes are ellipsoids of seven-sided rings (radius 250 on x and z, 173 on y) whose texture coordinate `u` is linear in azimuth (`u = 0.5 - (azimuth - 13.4 degrees) / 360`, steps of 1/28) and whose `v` follows the rings: 0.998 at the horizon, 0.80 at 8.4 degrees, 0.605 at 16.5, 0.430 at 25.3, 0.272 at 35.1, 0.154 at 46.4, 0.088 at 59.4 degrees **[obs]** (vertex dump). The `sunset_02` dome has its sun disc at `u` about 0.49, `v` about 0.44, i.e. 25 degrees up, and with `Rotation` 324 at world azimuth 49.4 degrees (under the port's rotation convention, which section 6 holds **[inf]**; the exe's rotation matrix at `0x577200` has the same rows), within 5 degrees of the lens flare's sun (54 degrees, 25 degrees up) **[inf]**: the two authored suns agree. The alpha channel of that dome is 0 everywhere (0 to 62/255 on `midday`, 0 to 77/255 on `sunrise`), so `a + 1` is 1.

### 28.2 Two corrections, measured

1. **Cube set.** The port took the rig name as the cube directory: `downtown` has `sunset` but not `sunset_02`, so season event 4 had no cube (`cube_entry` found nothing and the input blending was forced to 0; the gradient and vignette stayed). The rig's `Set Name` is `Sunset`. Event 4, whole frame against the original (1280x800): EMD 0.098 to **0.072**, saturation 0.259 to **0.459** (original 0.435), mean luma 98.4 to 100.9 (original 111.5). Looked at: `scratchpad/N26/pair3.png` (original, port): the warm sunset grade now reads on the road and the concrete. Downtown `midday_03` (`Set Name` `Midday`) gets its cube the same way; no K25 frame shows it.
2. **`sslighting_constants1.z`.** Fed from `Emissive Scale`. At the idle grid the effect is small: event 1 mean luma 116.8 to 116.9, EMD 0.024 unchanged; the downtown C sky box 190 to 182 (the emissive surfaces now count in the exposure). It matters for lamps, signs and lit windows, which are few at the six frames.

### 28.3 The seven conditions, sky boxes before and after **[obs]**

Boxes of `multi_event_look.py`, port at slot 1 + 5 m, predicted rig (the figures of section 27.3 are the "before" columns).

| Condition | original RGB (luma) | before RGB (luma), chroma distance | after RGB (luma), chroma distance |
|---|---|---|---|
| event 1, airport `midday` | 35 102 112 (88.3) | 56 91 88 (83.0), 0.595 | 56 90 88 (82.8), 0.595 |
| event 2 and quick Centre Ville, downtown A `midday` | 68 141 152 (126.0) | 64 113 110 (102.2), 0.193 | 64 113 110 (102.1), 0.193 |
| event 4, downtown A `sunset_02` (sun glow) | 250 237 229 (239.0) | 140 137 144 (138.2), 0.088 | 179 133 121 (142.2), 0.248 |
| event 3, downtown C `sunrise` | 137 124 145 (128.0) | 193 188 197 (189.7), 0.138 | 187 179 194 (181.6), 0.099 |
| quick Chantier, downtown C `sunrise` | 138 133 162 (136.0) | 193 188 197 (189.7), 0.153 | 187 179 194 (181.6), 0.118 |
| quick Terminal, airport `sunrise` | 99 111 154 (111.7) | 97 92 105 (93.7), 0.250 | 96 91 105 (93.5), 0.250 |

Whole frame (EMD / mean luma / saturation, 1280x800, port before to after): event 1 0.024 / 116.8 / 0.408 to 0.024 / 116.9 / 0.408; event 2 0.159 / 113.4 / 0.456 to 0.160 / 113.4 / 0.456; event 4 0.098 / 98.4 / 0.259 to **0.072** / 100.9 / **0.459**; event 3 0.084 / 90.0 / 0.302 to 0.081 / 89.7 / 0.313; Chantier 0.137 / 90.0 / 0.302 to 0.136 / 89.7 / 0.313; Terminal 0.071 / 114.2 / 0.318 to 0.070 / 114.2 / 0.317. `check_k25_multi_event_look.py` (claim 5) pins the luma gaps of the renders kept in `scratchpad/ref/k25/port`, made before this task: it passes only because those frames are stale, and the next `multi_event_look.py --render` moves event 4 and the downtown C cases to the figures above. The event 4 box lies on the sun glow of the original, which the port's frame does not contain (section 28.5): its worse chroma comes from the grade now warming a patch that is white in the original, not from a worse sky.

### 28.4 The K25 sky-box gaps lie inside the port's own pose range **[obs]**; heading is the cause **[inf]**

The box is a fixed rectangle of the picture, so it sees the part of the dome the camera heading puts there, and the dome is far from uniform (the sun lobe, the horizon band). The yaw test isolates heading: the port's sky box of downtown A `midday` is 102.1 of luma at the default pose and 154.0 with the camera turned 20 degrees (`SS_CAM_YAW=-20`, a measurement switch of `Visual::render`, off by default). Over 24 poses (grid slots 0 to 7, 0, 6 and 12 m ahead, same rig, same box; a slot changes the position as well as the heading) the port's box takes these values:

| Condition | original luma | port luma over 24 poses: min / median / max | chroma distance over 24 poses: min / median | closest pose (slot, m ahead): port RGB (luma), chroma |
|---|---|---|---|---|
| downtown A `midday` | 126.0 | 103.0 / 126.7 / 172.3 | 0.196 / 0.296 | (3, 12): 83 134 133 (123.3), 0.259 |
| downtown C `sunrise` | 128.0 (Chantier 136.0) | 101.2 / 136.7 / 195.6 | 0.065 / 0.077 | (5, 0): 136 122 133 (125.6), **0.075** against 137 124 145 |
| airport `sunrise` | 111.7 | 90.7 / 104.0 / 135.4 | 0.142 / 0.169 | (2, 12): 109 113 139 (113.9), 0.145 |
| airport `midday` | 88.3 | 72.4 / 92.5 / 117.8 | 0.373 / 0.554 | (4, 0): 52 95 96 (85.7), 0.465 |
| downtown A `sunset_02` | 239.0 (sun glow) | 101.4 / 152.4 / 179.7 | 0.164 / 0.229 | (3, 6): 213 171 163 (179.7), 0.165 |

**The luma "too dark by 17 to 24" and "too bright by 55 to 62" of section 27.3 are inside the port's own pose range**: the original's value lies inside the range on all four conditions (it is the median of the port's on downtown `midday`), the closest pose is within 3 levels of luma on each (chosen on chroma plus luma), and on downtown C it is also within 0.075 of chromaticity. So these frames do not show the per-rig exposure inputs the K25 note suspected (sky radiance, `Key`, `Scale`) to be wrong, and none was changed; that pose, and heading in particular, produces the gaps is **[inf]** (the yaw test shows the effect, not that it is the whole of it). The sun glow of event 4 is outside the envelope (at the poses of the grid the sun is at the top edge of the frame or above it: 28 degrees over the axis of a camera whose half field is 29). The chroma distance does not close on the two `midday` rigs and on airport `sunrise` (minimum 0.196, 0.373, 0.142): **[obs]** the original's sky is bluer and greener than the port's at every pose reached (event 2: original 68 141 152, best port 83 134 133).

### 28.5 What the frames do not explain

In the order of how much they limit the result:

- **Start Grid and the per-rig database.** Whole-frame EMD of the original against the port without a state and with `SS_POST_STATE=Start Grid` (full strength): event 1 0.024 / 0.237, event 2 0.159 / 0.293, event 4 0.098 / 0.322 (before the cube set), event 3 0.084 / **0.052**, Terminal 0.071 / 0.233, Chantier 0.137 / **0.024**; mean luma 59.0 against 58.6 on Chantier. The two frames that prefer the state are the only ones of a rig whose file names its own `Post Process DB` (`PPD_Downtown_Sunrise.params`; the four others have an empty name: five rigs, two classes, no exception) **[obs]** correlation. In that file `Start Grid` has the same tone and bloom block as the resident database but a fade of 30 s in and 30 s out, no motion-blur overwrite and a cube input blending of 0 against 0.85. `0x48bd00` loads the named file and the resident `PostProcessDatabase.params` and then per-state override files (`Environments/Levels/%s/Params/PPD/%s.params`); how an empty name is handled was not read. The branch `test edi, edi; je` at `0x48bdb4` of `0x48bd00` decides whether loading only the resident database for a rig without a file of its own is faithful. **[?]** Nothing was changed: the free-drive path has no state, and the `--hud` path takes the resident database.
- **The sun is lower in the original than in the data [inf].** In the original event 4 the brightest patch of the sky is centred at (505 to 557, 180 to 200) of 1280x800 (smoothed luma peak 250 at (557, 178)). The port's sun (dome disc and flare, which coincide) lands at (534, 197) when the camera is pitched up 12 degrees (`SS_CAM_PITCH=12`; `scratchpad/N26/e4pitch.png`) and above the frame at the default pose. The same scene features (the gantry signs, the ridge of the dome's mountains) sit about 40 to 50 pixels lower in the port frame than in the original (event 2, `scratchpad/N26/mtn.png`), which makes the original camera pitched about 3 to 4 degrees further down **[inf]** (a distant ridge has one elevation). Both together put the original's glow near 10 degrees above the horizon where the rig's data give 25 degrees (dome 25.3, flare 25.2, reflection sun 26, main sun 31). Radial median luma around the glow, original / port at +12 degrees: 253 / 240 (20 px), 252 / 195 (60 px), 245 / 156 (90 px), 233 / 137 (130 px), 172 / 136 (180 px), 102 / 106 (330 px): the original's halo stays near white over 130 px and the port's is below 200 from 60 px. **[?]** The cause was not found. The port's bloom does not make a halo here: with `SS_CAM_PITCH=12` and the bloom switched off by a temporary override, event 4 changes by 0.15 levels on average (largest pixel 13) and the radial medians above are the same to 2 levels, so what the original's bloom would add is unknown; not `Sky_0_brightness` (1.0, material record), not the dome's alpha (0 on `sunset_02`), not the dome placement formula (rotation and height read above, section 28.1).
- **The colour cube lowers the blue of the sky and the original has more of it.** With `SS_CUBE_BLEND=0` the sky chroma distance falls on the three frames tried (event 1 0.595 to 0.522, event 2 0.193 to 0.126, Terminal 0.250 to 0.202) and the whole-frame EMD rises on event 1 (0.024 to 0.036) and Terminal (0.070 to 0.084), falls on event 2 (0.160 to 0.145): the cube is right for the ground (event 1 frame mean 107 117 111 without the cube, 128 116 93 with it, 117 115 98 in the original) and wrong for the sky. Inverting the `midday` cube of downtown on the original's sky gives the pre-grade colour the original would have had, 66 132 165 (event 2) and 41 99 123 on the airport (event 1), against the port's pre-grade 60 111 125 and 52 90 101: the original's is bluer by 32 and 22 percent. No cube of the level (`default` or `start_grid` of any set) maps the port's pre-grade sky nearer the original's than no grade (distances 34 to 170 against 23 to 44). The grade pass of the exe (block `0x5451cd79` of `global_shader_combos.fxc`) was read: it does not use the alpha of its source, so the sky is not masked out. **[?]**
- Hue and luma of the ground, the HUD of the original, the Space Needle (`backdrop` is not what the K25 frames compare) and the poses stay as in sections 27.2 and 27.3.

### 28.6 Mistakes of this task

1. **The brief's hypothesis taken as the plan**: "per-rig inputs" (sky radiance, ambient, directional intensity) were looked for first. The rig's sky inputs were all found to be fed already; only the 24-pose sweep, run late, showed that the box gaps are heading.
2. **`SS_GRADE_OFF` read as "the grade is absent"**: the frames were identical to the pixel because `Post::step` rebuilds the settings every frame and the switch is only applied in `Post::new`; found by a zero pixel difference.
3. **Throwaway Rust tests written under `ss/ss-sandbox/tests/`** (a tracked folder) to dump the dome materials and vertices instead of the scratchpad; deleted before any commit.
4. **The dome vertex dump first read `u`, `v` from the wrong floats** (offset 12 bytes off), giving a vertical table that looked monotonic and wrong; redone from the 32-byte layout after the normals were printed.
5. **A CPU model of the dome** (ring table, bilinear texture lookup) correlated at 0.48 with the port's own sky and was dropped; no statement above rests on it. **An edge-correlation pose fit** over slots and offsets scored 0.45 at best and was dropped.
6. **The glow peak taken for the sun and the horizon taken from the road's vanishing point** gave two contradictory elevations (12 and 25 degrees); the ridge of the dome's mountains gave a third reading (pitch) and the question stays open.
7. **Counts of 60 and 29 blocks first attributed to single libraries**: they were totals over several; the check pins 60 over the 59 libraries of `downtown.ark` and 5 for `truck_03_mid.fxc`.

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Why did the car body not render? | its vertex positions are three texels of a vertex texture (a cage of 291 points for Musclecar_12), and the placeholder was black | **[obs]** |
| Which shader lights the frame? | `ss_global_light_pass`, one of 294 combinations named by a CRC-32 of the combination string | **[obs]** |
| When is a pixel lit? | when the flag byte is non-zero; a zero flag takes the albedo branch | **[obs]** |
| Where do the lighting constants come from? | the per-frame writer `0x88ac50`; the sun axis is `(sin r cos e, -sin e, cos r cos e)` with `r` in turns of 2 pi | **[obs]** |
| Why was the body lavender? | the exe raises each vehicle palette colour to the power 2.2 when `game_setup/enable_srgb` is set; the port fed raw values | **[obs]** |
| Why the white speckle? | self-shadowing (acne) on sun-grazing panels | **[obs]** |
| Which car is the original's? | the Ryback Tornado (`truck_03`), not `Musclecar_01` | **[obs]** |
| Is the filmic curve conditional? | no: it is always on; `Filmic Enabled` is dead data | **[obs]** |
| How close is the port to the original idle frame? | EMD 0.050 to 0.026 after C22; not pixel-identical, and no such claim is made | **[obs]** |
| What makes the sky's luma differ per rig? | not shown to be a rig input: the K25 sky-box gaps lie inside the port's range over 24 camera poses (heading the likely cause); N26 did find two rig inputs the port lacked, `Set Name` (the colour-cube directory) and `Emissive Scale` (`sslighting_constants1.z`, the emissive term of the material shaders) | **[obs]**, cause **[inf]** |
| Is the sun halo of `sunset_02` missing from the port? | the port draws the dome sun and the flare, at the top edge or above the frame at the grid pose; the original's glow sits near 10 degrees where the data say 25, cause unknown | **[obs]** position, **[inf]** elevation, **[?]** cause |

**What is not known yet.** The time-of-day choice of the original for a given race; the cascade and reflection details listed in sections 8, 12.8, 13.5 and 26.5; whether the idle chase camera sits under a tone-mapper behaviour; the bloom against real halos (no captured frame has a bright lamp in the same pose); the meaning of the exe's paraboloid sign convention; and the sources of the remaining colour and geometry differences on the body (sections 22.4 and 22.5).
