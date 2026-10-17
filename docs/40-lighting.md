# 40 — The lit picture: car body, light rig, lighting stage, sky (task P5e)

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
