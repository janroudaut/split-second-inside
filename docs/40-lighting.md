# 40 — The lit picture: car body, light rig, lighting stage, sky (tasks P5e and P5f)

> **Correction (P5f, section 12):** the P5e picture was the *unlit* branch of the lighting shader (albedo only): the level never had `gbuffer_MotionID` or `sslighting_reflectionConstants` fed, and a zero flag byte means unlit. Sections 1, 4.2, 5, 7, 8 and 9 below describe P5e as written; section 12 states what is true now (lit, shadows, wheels, post chain).

Code: `ss/ss-assets/src/deform.rs`, `ss/ss-scene/src/lighting.rs` and the additions to `scene.rs` (`set_deform_points`, `set_engine_constant`, split G-buffer / forward phases, `Targets::depth_linear`), `ss/ss-sandbox/src/{rig.rs,visual.rs,lum.wgsl,resolve.wgsl}`. Check `specs/checks/check_lighting.py` (22 statements), tests `ss/ss-sandbox/tests/lighting.rs`. Marks: **[obs]** measured by the check or a test on the exe or the data; **[inf]** deduced from shader code or data ranges, not confirmed by a second source; **[?]** open. Follows docs/37 (scene renderer) and docs/39 (first lap).

## 1. Result in one paragraph

**[obs]** The first-lap picture is now lit: the G-buffer of docs/37 goes through the exe's own lighting shader (`ss_global_light_pass`, the sun+sky combination), the sky object is drawn into the G-buffer, the car body mesh renders with its paint colours, and a log-average exposure maps the half-float `color` target to the screen. Software adapter (llvmpipe) and RTX 3070 Ti (DX12) give the same picture by eye (figures in section 9). **What is stand-in:** the sun direction axis convention, the diffuse ramp spacing, the tone curve, the wheel models (chosen by size, section 2.3), the car's paint mask, and no shadows, reflections, local lights, light scattering, bloom or motion blur (section 8).

## 2. The car body

### 2.1 Why the vertex shaders returned only the translation **[obs]**

The body is a variant B `r0108` (docs/17 section 5.5) of 22 nodes and 35 draws. Its vertex streams are **not positions**: the declaration of the opaque pass reads `float16x4` position, `float16x4` texcoord 0, `float16x4` texcoord 1, `float16x2` texcoord 2, and the vertex shader (79 instructions) uses them as a *cage frame*:

```
P = Pc + v0.x (Pa - Pc) + v0.y (Pb - Pc) + normalize((Pa - Pc) x (Pb - Pc)) v0.z
n = same frame applied to v1.xyz        (a, b, c) = (v1.w, v2.x, v2.y)
```

`Pa, Pb, Pc` are three **texels of the vertex texture** `DeformVertexPosition_DeformTexture` (register `s2`), addressed `u = index * c48.x + c48.y`, `v = 0.5`. With the texture bound to the 1x1 black placeholder (docs/39 section 7) every `P` was zero, so only the model matrix reached the output. The aux streams of variant B (docs/17) are copies of `(v0.xyz, 1, v1.xyz, 0)` per vertex, not the cage.

### 2.2 The cage: `<car>.deform` **[obs]**

The texture holds the points of `<Resident>|<dir>/<name>/<name>.deform` (`0xad6380`, magic `0x44464d02`, packet diagram in `deform.rs`): 291 points of `(x, y, z, 1)` for Musclecar_12 after an 8-word header. `0xac0000` (the texture setter, called from the deform pass `0xad59c0`) writes `DeformTextureProperties = (1/W, 0.5/W, 0, 0)` with `W` the texture width (`fdivr [0xba0ec4]`, 0.5), so `u = (index + 0.5) / W`: one texel per point, `W x 1`. The deform pass renders damaged positions into that texture with `shaders/deform.ovs/.ops`; at rest the texture is the file's points **[inf]**. `ss-scene` uploads them as `Rgba16Float` (half-float precision, error below 1e-3 m) and feeds the constant. **Proof without a GPU:** rebuilding the 16 meshes of the body from the formula above fills the node boxes of the model within 0.0005 m (`tests/lighting.rs`, `car.worst_box_error_m`), so the layout, the index order and the file offset are right.

### 2.3 Placement, wheels, paint

- The body scene is drawn with `Scene::set_camera_model`: `Trans` is the car matrix, `NormalTrans` its rotation, `TransViewProj` includes it. The red collision box of docs/39 is drawn only when the body does not load.
- **[obs]** Wheel centres are the four triples of `<car>.rdata` (front +x, front -x, rear +x, rear -x; y = 0.318 front, 0.339 rear, i.e. the radius). **[?]** The wheel model names are not in `ark-names`: no string of the exe gives a path (the vehicle record has `%s.model`, `%s(noassert)|%s/%s/%s.model.stream`, `Vehicles/Bodies/%s/%s.rdata|.xml|.mainColl` only) and 24 candidate stems times 8 directories matched nothing. 43 `r0108` models of `resident.ark` with seven nodes use the texture `60990f94`, which `musclecar_12.textures` holds; of those, sizes 0.36 x 0.64 and 0.36 x 0.68 match the two radii. **[inf]** The slice draws `1f008d6c` at the front and `09ca4190` at the rear (override: `SS_WHEEL=<front hex>,<rear hex>`); wheels are static at the rest position of `.rdata` (no spin, steering or travel). The left side is the right model turned 180 degrees about the vertical.
- **[obs]** Paint: `Vehicles/ColorPalettes/Musclecar_12/00` of `vehicles/vehiclecolors.params` (paint 0.055 grey, lacquer 0.114 grey, flake 0.52/0.15/0.19) feeds `VehiclePaintAndDamage_paintColour/lacquerColour/flakeColour`, so the car is black. The livery (`<car>_bodyPaint.textures`, composited at run time from `Vehicles/Compositing/Stickers`) is not built. **[?]** `sslighting_reflectionConstants.z` multiplies the diffuse-texture alpha that selects "texture instead of paint" in the car pixel shader; with 1 the body is the white base texture, with 0 the paint shows. The slice uses 0.

## 3. The light rig **[obs]**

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

## 4. The lighting stage `0x88c180`

### 4.1 Which shader **[obs]**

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

## 5. The engine constant bank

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

## 6. The sky object **[obs]**

`0x78ba90` draws the dome of `Lighting/Sky/Filename` inside the G-buffer after the alpha-test section (docs/37 section 2.6): `skydome/<Filename>.model` of the level archive (`variant A`, one node, 317 vertices) with `skydome/<Filename>.textures`. Its vertex shader moves the vertex to `w = z` (depth 1.0 whatever the distance); the pixel shader writes `RT0 = (sqrt(tex.rgb), tex.a Sky_0_brightness)`, `RT1 = (0.5, 0, 0.5, 0)` (flag 0 minus 128, so unlit) and `RT2 = 0`; the lighting shader's unlit branch then gives `tex^2 (a + 1) c24.w`. The slice places the dome at the camera (`Trans = rotY(Rotation) * T(eye + (0, Height, 0))`; **[inf]** the sign of the rotation and that `Height` is added to y). The black sky of docs/39 was the cleared G-buffer; the `skydome` key entries of the level models are separate (docs/35).

## 7. Exposure and tone **[inf]**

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

## 12. P5f: wheels, post chain, shadows, the lit flag

Code: `ss/ss-sandbox/src/{visual.rs,post.rs,textures.rs,rig.rs}`, `ss/ss-scene/src/shadow.rs` (+ `lighting.rs`), `ss/ss-render` (`graph.rs`, `post.wgsl`, `tests/gpu.rs`), `ss/ss-sandbox/tests/wheels.rs`. Check `specs/checks/check_visuals_p5f.py`. Debug switches: `SS_ORBIT=<yaw deg>,<distance>,<height>` (camera circling the car), `SS_NO_POST`, `SS_NO_SHADOW`, `SS_WHEEL_LOD=<high|mid|low|xlow>`.

### 12.1 The picture was unlit (correction of 4.2 and 5) **[obs]**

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

The chain primes its adaptation with 90 steps before the first picture (a still frame shows the settled exposure; `PostChain::adapt`). Adaptation is per rendered frame like the data's speed implies at 30 fps; at higher display rates it is faster than the original (not rescaled). Test `settled_exposure_follows_key_over_average` (grey 0.8 settles to `key / (1 + key)` through the curve). Output must not be an sRGB format (docs/29); then the old resolve path is used. Colour **cube**, vignette and gradient are not drawn: the final overlay shader `color_cube + colourgrad + vignette` exists, and the cube lookup is decoded (**[obs]** from the bytecode, `check_visuals_p5f`): the cube is a strip of 32 slices of 32 x 32 (1024 x 32); with `S = c105 = 31/32`, `c103 = 1/32`, `c102 = 32`, `c104 = 0.5/1024`: `k + f = 32 * b * S`, `u = (k + r * S) * c103 + c104` and `u + c103` for the next slice, `v = g * S`, the two lookups are blended by `f`, the result is `mix(src, graded, c101)`. The cube textures are `colorcubes/<set>/<state>.textures` of the level archive (state `default`, `start_grid`, `pause_menu`, `race_finished`, `crash`, `powerplay_takedown`, `results_screen`), chosen and blended by the `PostProcessDatabase` states (`postprocessdatabase/postprocessdatabase.params`: `Color Cube Texture0/1`, `Blending`, `Input Blending`, each state also overrides DoF, bloom and more); the base file has `Color Cube Blending 0`. The warm saturated look of the original screenshot at the start grid (`scratchpad/ref/N_004.png`) is partly the `Start Grid` state's cube (and the livery, the shadows and the bloom); it is not reproduced.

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

## 13. P5g: colour cube, vignette, gradient, paint, environment map, comparison harness

Code: `ss/ss-render` (`post.rs` `Grade`, `post.wgsl` `fs_cube_blend` / `fs_grade`, `graph.rs`), `ss/ss-sandbox/src/{post.rs,envmap.rs,rig.rs,visual.rs}`, `Scene::set_missing_texture/set_missing_view`. Check `specs/checks/check_visuals_p5g.py` (9 statements). Tool `tools/ref/compare_look.py`. Debug switches: `SS_POST_STATE="Start Grid"`, `SS_POST_SKIP=Tone,Bloom,Color,Gradient,Vignette` (ignore a state's overwrite flags), `SS_CUBE_SET`, `SS_CUBE`, `SS_CUBE_BLEND`, `SS_GRADE_OFF`, `SS_RIG=<rig>`, `SS_PAINT=<9 floats: paint, lacquer, flake>`.

### 13.1 The final overlay **[obs]** (shader), data mapping **[inf]**
Shader `ss_gradient_and_vignette` + `color_cube` (registers c101 blend, c102 32, c103 1/32, c104 0.5/1024, c105 31/32, c106 gradient rgb+alpha, c107 height and power, c108 vignette colour, c109 u/v scale, inner, outer, c110 viewport offset and scale): cube lookup of section 12.3, `mix(cube, gradColour, alpha)`, a smoothstep band of the given height from the top of the screen raised to the power (the tint stays at the top: the screen v axis direction is **[inf]**), then a vignette `length((uv - 0.5) * (uScale, vScale))` between inner and outer distance mixed to the vignette colour. The cube has no half-texel in v (replicated). `color_cube_blending` lerps two cube slots into the 1024x32 `ColorCubeRenderTarget`. Order in the chain **[inf]**: tone mapper (with gamma) into `FullScreenPingPong`, cube blend, overlay into the output. Cubes: `colorcubes/<set>/<state>.textures`, all 66 in downtown, airport, docks, graveyard are one 1024x32 A8R8G8B8 image (BGRA bytes, x = red, y = green, slice = blue; identity distance 0.068 for `default`, 0.132 for `start_grid`). The set is the rig name here **[inf]**; airport has sets `morning` and `midday` but its first rig is `sunrise`, so the cube is off (the sunrise file has input blending 0) unless `SS_CUBE_SET` is given.
Data: base file groups `PostProcess/{ColorCube,Gradient,Vignette}`, state groups `PostProcessDatabase/<state>/...` taken when the state's `Overwrite ... Configuration` flag is true (Start Grid: tone mapping, bloom, colour cube, motion blur; `Filmic Enabled` false there gives the Reinhard branch). The state is applied at full strength (fades not modelled). Rig choice fixed: `subtracklightrigs.txt` has several lines per subtrack (time-of-day variants), the first whose file is in the level archive wins (airport A listed `sunrise` first and `midday` second; before the fix a missing first entry meant no rig).

### 13.2 Motion blur and depth of field (read, not drawn) **[obs]**
`MB_*` shader (12 variants, 452388 in `global_shader_combos.fxc`): reads `MB_motionBlurSourceImage` whose alpha carries the object id (`gbuffer_MotionID`), selects one of 32 matrices `MB_matMotion360` (c96..c223) by that id, with the depth texture and `MB_viewportParams`: an object-and-camera velocity blur, not a camera-only blur. `SimpleMotionBlur` (scene depth, texture, zBufferScale) is the camera-only variant. DoF: `dof_16bit` / `dof_24bit` (blur texture, depth, focal constants 1 and 2). The base level files have DoF disabled (`Enabled = false`); only states switch it on (Start Grid has data but does not overwrite). Neither pass is implemented: the id buffer is fed a constant 1 and previous-frame matrices are not kept.

### 13.3 Car paint and environment map
**[obs]** The body pixel shader: `c63.z` (`sslighting_reflectionConstants.z`) multiplies the diffuse alpha (selecting the texture over the paint) and also scales the whole albedo, so the P5f value 0 zeroed the paint; with 1 and the diffuse alpha 1 the body was the white base texture. The diffuse map `vehicle_diffuseMap` (s10) is the compositor's `<car>_bodyPaint` (alpha = decals): now a transparent 1x1 stands in (no decals), `c63.z = 1`. Test with `SS_PAINT`: lacquer colour paints the body, paint colour the vertex-masked panels, flake the second mask (red, green, blue each showed). With palette 00 the body is a dark-grey lacquer lit by the sun, not black: lacquer 0.114 is brighter than the road's ambient share **[?]** whether palette values are linear.
**[obs]** Paraboloid map layout (shader): one texture holds a front disk (centre 0.25, 0.5) and a back disk (0.75, 0.5), `u = 0.25 + 0.25 x/(1+z)`, `v = 0.5 - 0.5 y/(1+z)`; basis rows c103..c105. `envmap.rs` paints an analytic sky, sun glow and dark ground from the rig (axis = world up) **[inf]**; the exe renders the surroundings (`Lighting/ReflectionMap/Files`: Skydome, SunLight, PointLight, SpotLight, Env). Not built: that render, `reflectionConstants.y`, the glass constants.

### 13.4 Comparison with the original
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

## 14. What P15 changed in the lit picture (docs/37 section 8)

**[obs]** Before P15 the level scene drew all six light-rig copies of every sector on top of each other (the static models are `<sector>_rig<k>l|md.model`, one rig per race). Compared on llvmpipe at the downtown grid (frames 60, `scratchpad/P15/base` and `v1`): the lane markings and the white edge line of the road, partly lost in the stack, are now continuous; the grid lettering and gantries are the same; the Space Needle disappears because it belongs to the geometry of routes B and C (rigs 1, 2, 4, 5), not to A (rigs 0 and 3); the light and shadow structure is unchanged. The docks asphalt, black in the earlier notes (docks run with rig 0, `midday`), is a grey road now: the black was a stack of six materials of different rigs. The `Detail_FadeIn_*` vertex constants are fed (they were zero). Still open from section 12: colour, bloom, livery, reflections; the rig of a race is the first listed for the subtrack (`k` = its line index), the time-of-day choice of the original is **[?]**.

## 15. What P5h changed (docs/48)

**[obs]** Effects that sections 12.8 and 13.5 listed as open, status after P5h (details and marks in docs/48): motion blur: the camera-only `SimpleMotionBlur` shader is ported and drawn behind `SS_MB` (feed is a stand-in), the per-object `MB_*` variant stays read-only; depth of field: `dof_24bit` ported behind `SS_DOF` (the exe names only that variant); lens flare: five passes decoded from the bytecode and the tweaks, not drawn; light shafts: the shaders have no tweak, constant name or code reference in the exe (dead library code); local lights: `TiledLighting_LightConstants` is declared by 144 light pixel shaders and read by none, so the layout of section 4.1's `gl_local_light` row is vestigial (the exe's local lights are light volumes accumulated into `deferred_lighting_LocalLightTex`, not drawn); light scattering: the shader of the `gl_light_scattering` combination is decoded (`lit x saturate(c27^d) + inscatter` past `Start Distance` of `Lighting/ATV_LS`), the CPU mapping of the rig keys to `c27..c30` was not found, not drawn. Particles: `ss-particles` and the billboard pass in `color` before the post chain.
