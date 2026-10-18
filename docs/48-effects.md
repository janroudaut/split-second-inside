# 48 — Effects: particles, motion blur, depth of field, and what the shaders show of flares, light shafts and local lights (task P5h)

Code: `ss/ss-particles` (new crate), `ss/ss-scene/src/{particles.rs,particles.wgsl,effects.rs,effects.wgsl}`, `ss/ss-sandbox/src/fx.rs` and the call-sites in `session.rs`, `visual.rs`, `offscreen.rs`, `powerplay.rs`. Tools `tools/particles/{fields.py,dump.py}`, `tools/ref/exe_read.py`; table `analysis/particle-fields.tsv`; check `specs/checks/check_particles.py` (27 statements); tests `ss/ss-particles` (4) and `ss/ss-sandbox/tests/fx.rs` (6). Follows docs/37 (scene renderer), docs/40 (lighting, post chain), docs/46 (powerplays).

**Marks.** **[obs]** locked by `check_particles.py` or a test on the exe or the data; **[inf]** deduced, not confirmed by a second source; **[?]** open. "Stand-in" is a value or rule of mine that no measurement supports; each is listed in section 9.

## 1. Result

| Question | Answer | Mark |
|---|---|---|
| Where is the particle data? | Anonymous `.bin` entries (no name in the table): one vehicle class file in `resident.ark` (29 classes), 70 standard class files over the 11 level archives (2,606 class records in all); the vehicle emitter placements are `vehicleparticles.controllertemplate` | [obs] |
| Can a class record be read field by field? | Yes: the exe's own visitors name 161 fields with their offsets and slider ranges (`0xaeb670`, `0xaed6b0`, `0xaeb090`); 316,486 values over all records sit inside those ranges except 12 distance settings of three graveyard classes | [obs] |
| What are the particles of a car? | 29 vehicle classes: `SMOKE_SLIDE`, `SMOKE_SPIN`, `SAND_*`, `WATER_SPLASH`, `GRAVEL_*`, `CRASH_SPARKS_S/L/CRAZY`, `SPARKS_CRAZY*`, `SMOKE_CRASH`, `CRASH_CAR_PARTS`, `Drift_blue_light`, `slip_stream`... Their emission is modulated by five car inputs: wheel speed, wheel spin, wheel slide, engine rpm, boost time | [obs] |
| What do powerplay timelines play? | Effect types 0 standard, 1 light, 3 geometry, 14 lens flare, 15 screen (the factory table of docs/46 had them mislabelled); 8,642 standard entries name a class, 7,642 of them (88.4 %) find it in the level's class files, the other 1,000 name classes that exist nowhere in the data | [obs] |
| What is drawn now? | Car: tyre smoke from the wheel slip, impact sparks from the chassis contacts (`SS_FX`). Powerplay: the standard particle entries as soft billboards. Post: camera motion blur (`SS_MB`) and depth of field (`SS_DOF`) ported from their shader bytecode | [obs] pictures, [inf] feeds |
| Not drawn | Class textures and materials (procedural sprite instead), light / geometry / flare / screen entries (counted), the low-resolution particle target, particle shadows and lights, per-object motion blur, lens flare, light shafts, local lights, light scattering | section 9 |
| Findings that close questions | `TiledLighting_LightConstants` is declared by 144 light pixel shaders and read by none; the light-shaft shaders have no tweak, constant name or code reference in the exe (dead library code); only `dof_24bit` is named by the exe | [obs] |

```mermaid
flowchart LR
  subgraph data["archives"]
    VC["vehicle class file<br/>29 x 896 B"] --- CT["controllertemplate<br/>29 names + attach objects"]
    SC["70 level class files<br/>736 B records"]
    TL["timelines: Effect_Type 0 / 1 / 3 / 14 / 15<br/>Effect_Name = class name"]
  end
  VC -->|"Params::from_record"| SIM
  SC -->|"by name, case-insensitive"| SIM
  CAR["car tick: wheel slip angle / ratio, speed,<br/>chassis contacts (passive tap)"] -->|"Inputs, Placement, burst"| SIM
  TL -->|"runner Start / End events"| SIM
  SIM["ss-particles System<br/>fixed 1/60 s, xorshift per emitter"] -->|"DrawSprite far to near"| FXS["sandbox fx.rs<br/>colour x light x emissivity"]
  FXS --> PASS["ss-scene ParticlePass<br/>billboards, depth test, soft fade"]
  PASS --> HDR["color (HDR) after the forward phase"]
  HDR --> EFF["ss-scene Effects: depth of field, motion blur"]
  EFF --> POST["post chain (docs/40 section 12)"]
```

## 2. The exe's particle system

The middleware namespace is `Icleparts` (engine) and `Icleparts_Game` (the game's part). Addresses are those of the RTTI table and the decompiler output; the tweak and string tables are `analysis/strings.tsv`.

| What | Where | Mark |
|---|---|---|
| Trait families, each with a system factory, emitter factory, data group and class template | environment, flare, geometry, light, screen, standard timeline, vehicle (`cVehicleParticleTraits`) | [obs] RTTI |
| Vehicle system | created by `0x7bb3d0` (called from `0x4ad090`): `FUN_007b9530("standard_vehicle", 200, 0x1e, 0x96, ...)`, class file `Resident|Vehicles/Particles/Standard/VehicleParticles`, controller template `...controllerTemplate` (`0x8271d0`, manager `0x826c60`) | [obs-dec] |
| Vehicle data group (vtable `0xc18210`), nipple handler (`0xc18218`), standard data group (`0xc18250`), class (`0xc1825c`) | the group visits three structs of a 896-byte record: `0xaeb670` at +0x10 (emission, motion, envelopes), `0xaed6b0` at +0x200 (five modulations), `0xaeb090` at +0x2e0 (draw block); visit by `0x7b8410`, set-by-name by `0xaec6e0`, `0xaeb320`, `0xaedb60` | [obs] |
| Standard renderer | `cStandardParticleRenderer` (vtable `0xbb5074`), constructor `0x4a42d0` registers 34 shader constants `StandardParticle_*` (colour tint, fade distances, soft constants, scene depth, light amount, shadow amount, spot / point light data, previous view-projection...) | [obs] |
| Jobs | `cInGameParticlesUpdateJob` (`0xbaafa0`), `cInGameParticlesPrepDrawDataJob` (`0xbaafb0`), geometry prep (`0xbb63fc`), `JobStandardParticleUpdate`, `JobTimelineParticleUpdate`, `GeometryParticleJobUpdate`; the statistics strings count particle data, active emitters, render particles, active particles | [obs] RTTI, strings |
| Timeline entries | type 0 `cParticleEntry` (factory `0x57d4a0`, constructor `0x589580`), 1 `cLightParticleEntry` (`0x57d6d0` / `0x58a430`), 3 `cGeometryParticleEntry` (`0x57d7f0` / `0x58ac80`), 14 `cFlareParticleEntry` (`0x57d5c0` / `0x58a0e0`), 15 `cScreenParticleEntry` (`0x57d910` / `0x58b4b0`); only 0 and 15 look a class up (`0x7cfc20`) | [obs] |
| Low-resolution particles | target `lowres_color` / `lowres_depth` at 3W/4 x 3H/5 (docs/37 section 2.2), composite shader `LowResParticleLightComposite` (constants albedo, local light, particle, scene textures, `rcpOverDrawDiv`, `AlphaPower`; setup `0x48f090`), class flag `RenderLowRes`, tweaks `UI/Render/Low Res Particles`, `Particles/LowResParticles/*`, data group `SSLowRes` (Enabled, Blur Amount 1, Blur Threshold 0.1, Blur Width 0.002) | [obs] names, [?] semantics |
| Vehicle tweaks | `Particles/Vehicles/{Exhausts, ExhaustsDuration, TranslateSmoke, Drafts, CarSpace, SparkEnableDistance, SelfStream, DamageSmoke, Debris, Sparks, InvisibleSparks, AddFire, CrashTimelines/EnableDebug}`, `Particles/Vehicles/Wheel/{Enable, Spin, Slide, Speed}`, `Particles/VehicleForce/*`; `ParticleOverrides/*` (spark light tint, corona tints, local light fall-off and intensities, sun and ambient colours) | [obs] names |
| Surface to particle names | `PARTICLE_{I_PLASTIC, I_FENCE, I_GRASS, GRAVEL, SAND, DIRT, RUMBLESTRIP, GRASS, METAL, TRAIN_TRACKS, WOOD, WET_CONCRETE, CONCRETE, TRACK, NONE}` (`0xc1ac38..0xc1ad40`): the material of the ground picks a class of the family | [obs] strings, [?] use |
| Particle audio | `audio/xml/particles.xml`: `dust`, `explosion`, `red_barrel`, `fire` (two instances), `debris`, `debris_xtreme`, `sparks`..., each with a position source (`listener` or `car`), radius and FMOD event (docs/42) | [obs] |

**Coronas.** The light sprites of a car (head, tail and brake lights) are not particle classes: the forward phase draws a `Corona` pass (docs/37), per car `vehicles/bodies/<car>/coronas.params` places them and `vehicles/generic/coronascommon.params` (`/Vehicles/Coronas/Common`) gives the shared law: per light kind (`Brakelight`, `Headlight`, `Taillight`) a `Direction fade power` 4.3, a distance scale (`amount`, `power`, `range`: tail 0.38 / 240 / 4,079, head 1.68 / 287.5 / 4,859, brake 0.75 / 200 / 1,712), a `Depth bias` group (linear 15..70 m, non-linear 1..40 m, power 9.5, oblique angle cosines 1 and 0.17) and the rotation scales 0.55 and 0.02; the tints are the `ParticleOverrides/VehicleCorona{Brake,Tail,Head}lightTint` tweaks and the shader constants `uvrotate_*_globalCoronaTint`. Read, not drawn **[?]**.

**Attach points.** A table at `0xd02670` (8 bytes per entry: index, name) lists 49 vehicle points: 0..8 chassis, 9..16 wishbone and hub to wheel (`ptHUB_TO_WHEEL_FL..BR` = 13..16), **17 / 18 `ptPARTICLE_EXHAUST_BL / BR`**, 19 / 20 `ptPARTICLE_SPOILER_BL / BR`, 21 / 22 `ptPARTICLE_VEH_SPACE_L / R`, 23..48 `ptTIMELINE_*` (body, wings, bumpers, screens, windows, doors, lights, wheels, generic) [obs]. The controller template stores, per class, a list of objects that hold one of these indices, a 4x4 offset matrix and a small side index (1 or 2); its layout is a relocatable object graph (a table of offsets at the end) that is only partly read **[?]**. The sandbox places the wheel emitters at the tyre contact instead.

## 3. The class record

```text
 record (stride 896 vehicle, 736 standard; 0x20 header bytes before the first record, count at +0x10, size word = count x stride + 12)
   +0x000  4 unused words, then the fields of 0xaeb670 from +0x010 (102 fields up to 0x1e8)
   +0x200  Modulation_1..5: Src, Dst, Envelope Start/Hold/End values, Attack, Hold, Decay      (vehicle records only; 0xaed6b0, 40 fields)
   +0x2a0  id string, 32 bytes ("seconds.signed")  (standard records: +0x200)
   +0x2c0  class name, 32 bytes                     (standard records: +0x220)
   +0x2e0  draw block of 0xaeb090, 19 fields up to 0x328   (standard records: +0x240, i.e. 0xa0 lower)
   +0x32c  rest to 0x380: 1.0 patterns, a 32-bit key at +0x370 shared by the smoke and sand classes (a material key [?]), a small count at +0x378 (1..3) [?]
```

The 161 fields (6 bool, 24 enum, 131 float) are in `analysis/particle-fields.tsv` with offset, type, slider range and enum labels; `tools/particles/fields.py` regenerates it from the decompiled visitors, `tools/particles/dump.py FILE STRIDE NAME` prints one class. Groups:

- **Emission** `LifeSpan`, `LifeSpanRandomise`, `Rate` (per second), `EmitOnConstruction`, `EmitterVolumeType` (point, box, sphere) with `EmitterVolume_x/y/z`, `EmitterSurfaceVel` (face normal, controller up), `EmitterSurfaceVariance`.
- **Velocity** `InitialVelocityBase`, `InitialVelocityRand`, `VelocityFromEmitter`, `Spread_x/y` (radians), `FixedVelocity_xyz`, `Accel_xyz` (gravity is `Accel_y` -4 to -14 on sparks and debris), `Drag` and `DragDirection_xyz`.
- **Look** `SizeRangeX/Y` (min, max), `RotationRange`, `RotationDir` (random, clockwise, counter clockwise, velocity), and six envelopes: `SizeEnvelopeX`, `SizeEnvelopeY`, `RotationEnvelope`, `AlphaEnvelope`, `ColorEnvelope` (rgb), `EmissivityEnvelope`, `TintAmount` (+ `TintMode`).
- **Three LFOs** (`Type` sin, sawtooth, triangle, square, noise, qnoise; `Dest` one of 39 names; `Rate`, `Amount`, `Amplitude`, `PhaseOffset`), collision settings (`CollProbability`, `CollDamping`), `AttachToController`.
- **Modulations** (vehicle): source `off`, `wheel speed`, `wheel spin`, `wheel slide`, `engine rpm`, `boost time`; destination the same 39 names as an LFO (`rate`, `life span`, `size envelope x end`, `drag`...).
- **Draw block** `LightMode` (None, NormalBased, Volumetric, UnlitTinted, EmissiveTinted), `AnimTexOverLife`, `LightAmount`, `FadeInDistance`, `FadeOutDistance`, `NearClipDistance`, `FarClipDistance`, `Shadowed`, `ShadowAmount`, `SoftRendered`, `SoftScale`, `RenderLowRes`, `BlendMode` (Alpha, AlphaTest, Additive, Subtractive), `SortType`, `SpriteType` (viewplane aligned, viewpoint aligned, axis aligned, controller aligned, world velocity aligned, 3D, screen velocity aligned, screen space), `LightAttenuation`, `SpriteUpAxis_xyz`.

**Envelope meaning [inf].** Start, hold and end values with three times; reading the times as cumulative fractions of the life (`attack <= hold <= decay`: start to hold over `[0, attack]`, hold until `hold`, hold to end until `decay`) fits the data: the alpha of `SMOKE_SLIDE` (attack 0, hold 0.46, decay 1) fades from 0.4 to 0 exactly at the end of the life, a duration reading would not finish inside it. 18,268 of 18,335 envelopes obey the order; the other 67 (modulation steps such as `SAND_SPIN` hold 0, decay 0) evaluate as steps with the same code. A modulation envelope is read with the source value (0..1) in place of the age and scales its destination: `SMOKE_SLIDE` modulation 1 (wheel slide, rate: 0 at 0, full at 0.1) means no smoke without sliding **[inf]**.

**Standard classes.** Records of 736 bytes use the same fields without the modulation block; the 70 level files hold 2,606 records (duplicates by name exist: the same class name can appear with different values, the first one is used). The kind 1 files (strides 512 and 576) hold the light and flare classes (`lit_*`, lens flare); their 3D variant of the fields (`RotationEnvelopeX/Y/Z`, `SizeScale`, `HavokRigidBodyRate`, visitors `0xaee170`, `0xaeee90`, `0xaedf70`) is named in the exe and not decoded **[?]**.

**Textures [?].** `vehicles/particles/standard/vehicleparticles.textures` holds seven images (DXT1/DXT4, 128..256 px; two are 16 and 64 slice volumes), `vehicleparticles.shaderinst` 40-odd materials named by 32-bit keys with inputs such as `uvslideshow_*_frames/skip/speed`, `standardparticle_viewplane_align_*_AspectRation`, `alphablend_rg_*_texture` (the images carry data in red and green), `volume_alphablend_rg_3_volumetex`; the class-to-material key is not decoded, so the pass draws a procedural round sprite.

## 4. The simulation (`ss-particles`)

Pure Rust, no I/O, wasm32, `forbid(unsafe_code)`. `data` reads the container and the field table, `class::Params::from_record` decodes a class (envelopes, LFOs, modulations, draw block), `sim::System` runs emitters and particles. A step is one fixed 1/60 s tick, emitters carry a xorshift stream seeded by the caller, so the sprites depend only on the sequence of calls and tick count: the digest of the live sprites after 400 ticks is identical at 30, 60, 144, 240 Hz and uncapped (test `the_particles_do_not_depend_on_the_display_rate`).

- Emission: `rate x modulation x LFO` per second with a fractional accumulator; box and sphere volumes; spread as a cone (elliptical with `Spread_x/y`) around the surface normal; speed `base + rand x u`; `VelocityFromEmitter` adds the carrier's velocity; life `LifeSpan x (1 +- LifeSpanRandomise)`.
- Particle: `v += accel dt`, drag `v *= exp(drag x 10 dt)` along `DragDirection`, position `+= (v + FixedVelocity) dt` (the drag law and its 10 Hz unit are stand-ins), size = range x envelope, rotation range plus envelope in the random direction.
- Output: far-to-near sprites with colour, alpha, emissivity, blend and sprite type; fade between `FadeInDistance` and `FadeOutDistance`, hidden beyond `FarClipDistance`.
- Not simulated: collisions with the world (`CollProbability`), the LFO destinations other than rate, life, velocities, spread, size, rotation, accel, drag, `AttachToController`, anim textures, sorting by `SortType`, the pool cap of the exe (`standard_vehicle` takes three numbers 200, 30, 150 whose meaning is **[?]**; the pool here holds 4,000 vehicle and 6,000 powerplay particles).

## 5. Drawing

`ss-scene::particles::ParticlePass` blends camera-facing quads (or quads stretched along the velocity, or viewplane quads turned to the screen-space velocity for `RotationDir = velocity`) into `color` after the forward phase: premultiplied alpha, depth test against the scene depth without writing, soft fade `saturate((z_scene - z) / (SoftScale x size))` from `depth_linear` (the same `1/z = d c24.x + c24.y` as the lighting stage). The colour of a sprite is `colour envelope x gain`: lit modes (NormalBased, Volumetric) take the sun ramp end and a share of the sky ambience of the rig (`0.6 sun + 0.3 sky`, a stand-in), unlit modes multiply by the emissivity envelope (the sparks start at 10 and settle at 2.4: HDR).

## 6. Post effects

### 6.1 Camera motion blur (`SimpleMotionBlur`, block `0xd6081d7e`) [obs] shader, [inf] feed

The vertex shader makes four tap points per pixel from `a = 1 - v.z x depthScale x v.w`: the pixel is scaled about the focus point by `a^-1.25`, `a^1.5625`, `a^-1.953`, `a^2.441` (powers of -1.25, so zoom in and out alternate) and shifted along the lateral velocity by -1, -0.5, +0.5, +1 times `(v.x, -v.y) x lateralScale / viewport`. The pixel shader reads the scene alpha at each tap, computes `w = saturate(alpha - depthNormalised)` with `depthNormalised = saturate((depth c100.x + c100.y) c100.z)` of the centre pixel, samples the scene at `uv + w (tap - uv)` and averages the four samples. This is a radial plus lateral blur of the whole frame driven by the camera's own motion; the per-object variant `MB_*` (blocks `0x124e7cd1`, `0xdaea5fb4`: source image, depth, 32 matrices `MB_matMotion360` = 128 registers selected by the object id of the source alpha, viewport and blur parameters) is not drawn: it needs the object ids of `gbuffer_MotionID` (fed a constant 1 here) and 32 previous matrices.

`ss-scene::effects::MotionBlur::from_cameras(prev, cur, size, gain)` is the stand-in feed: lateral velocity = screen displacement of a point 100 m ahead between the two frames, zoom term = distance moved along the view axis over a 30 m reference depth, both times `gain` (the data's `Velocity Multiplier x Blur Amount` = 8 x 0.5 = 4 in the base post file, `SS_MB=<gain>`); the alpha of the exe's scene texture is not reproduced, every tap counts as alpha 1 (the weight is then `1 - depthNormalised`, nearer pixels blur more) and the depth scale is the raw depth with `(1, 0, 1)`. The enable flag and the settings live in two places: the base post file (`PostProcess/SSMotionBlur`: Enabled true, Velocity Multiplier 8, Blur Amount 0.5, Max Texture LOD 2.25, Sampling Level 0), the `PostProcessDatabase` states (`Overwrite Motion Blur Configuration`, Start Grid), and **per camera shot** (`Cameras/Data/<id>.params`: `SSMotionBlurEnabled`, `Amount`, `VelocityMultiplier`, `SamplingLevel`, `MaxTextureLOD`, `TextureLODMultiplier`, `MaxSampleBiasDepth`; classes `cSSMotionBlurBehavior` `0xc5b5e0` and `cSSMotionBlurLinearBehavior` `0xc5b610`); the chase camera files carry none. The 600 frames of the original captured while the car idled show very strong directional blur of the ground (`scratchpad/ref/A_134.png` and its neighbours), much stronger than the feed above gives at 60 ticks per second; at the original's 30 Hz the per-frame displacement doubles.

### 6.2 Depth of field (`dof_24bit`, block `0x08a0b486`) [obs] shader, [inf] constants

`t = saturate((z - c100.yz) x c101.yz)`, `blend = max(t.x, t.y) x c101.x`, `out = lerp(scene, blurredScene, blend)`: two ramps (near and far) from the depth and a blurred copy of the scene. The exe names only the 24-bit variant (`dof_24bit_*`); the 16-bit shader `dof_16bit` (which decodes the depth from two 8-bit channels) is in the library only. The data (`PostProcess/DoF`: Focus Near 2, Mid 1 3, Mid 2 5, Far 10000, Blur Amount, Blend Amount; base file disabled, `Start Grid` state enabled with Blur Amount 1.6) is mapped as `c100.yz = (Mid 1, Mid 2)`, `c101.y = -Blur / (Mid 1 - Near)`, `c101.z = Blur / (Far - Mid 2)`, `c101.x = Blend` **[inf]**; with those numbers only things nearer than 3 m blur and the far ramp is flat (10,000 m). `Dof::from_focus` and `SS_DOF=1` (Start Grid numbers) or `SS_DOF=near,mid1,mid2,far,blur`. The blurred copy is a half-resolution separable 9-tap Gaussian, two passes (stand-in).

### 6.3 Lens flare [obs] shaders and tweaks, not drawn

Passes `LensFlare_Downsample_Threshold` (`0x7bec527f`: `1 - saturate(|uv| c100.x + c100.y)`, a radial mask), `LensFlare_Aberration_Pass1` (`0x28ba274a`) and `Pass2` (`0xb1b376f0`): a quad rotated by the angle in `kFlarePosAngle.w` and placed at the sun's projected position (`ViewProj` rows applied to `c68.xyz`), seven ghost taps of the source texture tinted `cMir, cR, cY, cG, cC, cB, cMuv` (chromatic aberration: each channel at its own distance `dist_0/1` along the flare axis, `kSeperation` offsets), faded by the distance from the centre; `LensFlare_FinalBlend` (`0x384f9484`: `scene + flare x kExposure`, a texkill under 1/255). The data: `SSLensFlare` (a_Angle, a_SepU1/V1/U2/V2, Sun Tracking, f_Exposure, Blur Amount, Enable), `Config` (ModGrad MUL/ADD for threshold and alpha, blur passes and downsamples), `Pass1/Pass2` (RGB and Dist per ghost), `Sun` (Scale, Dist, Elevation, Rotation: the flare position when not tracking); classes `cSSLensFlareEffect` (`0xbb3f9c`), `cSSLensFlareParams`; shader constants set at `0x4957f0` / `0x4987f0`. **R5 (sun position [obs]):** `0x499220` places the sun flare source model (`environment|LensFlare/FlareSun`, with `FlareKicker` and `FlareEnvironment` loaded by `0x4957a0`) at `camera + D x Sun Flare Dist` with `D = (-sin r cos e, sin e, -cos r cos e)`, `r = Sun Flare Rotation x pi/2` and `e = Sun Flare Elevation x pi/2` (both in units of pi/2, the same formula as the reflection sun of docs/40 section 18), scaled by `Sun Flare Scale`; the `Sun` group is therefore the real feed, and the mismatch with the rig's sun noted in docs/40 section 12.6 is units plus authoring: midday_03's rotation -1.45 x pi/2 = -2.278 rad against the rig's -0.3613 x 2 pi = -2.270 rad agree, its elevation 0.198 x pi/2 does not (0.31 against 0.63 rad). The render function is `0x499fb0` (sources into a target `0x499220`, a blur `0xae0890`, the passes below, the final blend); the five passes are still not drawn. The same machinery exists for particles (`SSParticleFlare` with the same Config / Pass1 / Pass2 groups, `cSSParticleFlareEffect` `0xbb39b0`). docs/40 section 12.6 found no sun disc in the dome texture: the visible sun is this flare. Not implemented: five passes with their own targets and a sun position that is itself an unmeasured convention.

### 6.4 Light shafts [obs] dead library code

`LightShaftsBrightPass` (`0x9d0f736a`: threshold, scale, tint), `LightShaftsAdd` and tone-mapper variants that add a `LightShaftsAdd_LightShafts` texture exist in `global_shader_combos.fxc`, but the exe holds no string for them (no handle, no tweak group, no pass name) and `PostProcess` has no light-shaft group: nothing in the executable can request them. Not drawn, and nothing to reproduce.

### 6.5 Local lights, tiled lighting, light scattering

- `gl_local_light` (bit 5 of the feature mask, docs/40 section 4.1) adds **nothing** to the light pixel shaders: `TiledLighting_LightConstants` (c53, 96 registers) is in the constant table of 144 of the 294 blocks and no pixel shader reads c53..c148 [obs]; the vertex shader declares `TiledLighting_PerTileLightDesc` (c29, 64) and the block with only the local-light flag has 25 pixel instructions. The constant tables are a leftover of a shared header: the layout cannot be decoded because nothing uses it. The exe's local lights are a separate accumulation (`deferred_lighting_LocalLightTex`, spot and point light volumes with stencil and optional shadows: `Lighting/LocalLights/*` tweaks, `cSpotLight`, `cPointLight`, `StandardParticle_SpotLightData`, `PointLightData` for lit particles); the placement data of `ss-level` is decoded, the volume pass and its composite are not.
- Light scattering is a block of the light shaders (`gl_light_scattering`, e.g. `0xf7902e33` for sun + sky): after the lit colour it computes the distance past `c28.w` (the `Start Distance` of the rig's `Lighting/ATV_LS` group), a transmittance `saturate(c27^d)` per channel, an in-scattered amount `1 - (1 - c28.x)^d` coloured by a blend of `c30` (from) and `c29` (to) by the alignment of the view ray with the sun (`max(-v.L - c28.z, 0) / (1 - c28.z)` raised to `2 c28.y`), and returns `lit x T + inscatter`. **[obs] (R5)** The CPU feed is `0x8944a0(rig + 0x5f8, stage + 0xa8)`, called every frame from `0x88a3e0` (docs/40 section 16.3): `c27 = 1 - (1 - Extinction Tone) x Extinction Rate x 0.001`, `c28 = (Inscattering Rate x 0.001, Intensity, Focus, Start Distance)`, `c29` = Colour To, `c30` = Colour From. It is drawn (the scattering combinations are chosen by default, `SS_NO_LS=1` removes it); the feature-mask choice of the exe stays **[?]**.

## 7. Wiring

- **Car (`SS_FX=1`).** `Session` owns an `Fx`: four wheels x two emitters (`SMOKE_SLIDE`, `SMOKE_SPIN`) at the tyre contact with the inputs `wheel slide = |slip angle|` (the wheel object's `+0x60`, slip angle over 90 degrees, already in 0..1), `wheel spin = slip ratio` (`+0x5c`, 0..1), `wheel speed = mph / 150`; engine rpm and boost are 0 (no engine model, no boost). At the launch the rear tyres give a slip ratio of 0.6 and the smoke starts; in the first-lap script 8 to 27 particles live. **Sparks:** a passive contact listener (`Tap`, reads only; installing it leaves the replay byte for byte the same, test `the_contact_tap_does_not_change_the_replay`) records the new contact points of the car body; with the closing speed of the previous tick, `CRASH_SPARKS_S` (above 3 m/s) or `CRASH_SPARKS_L` (above 12 m/s) bursts `4 x speed` particles (8..60), at most two bursts a tick. The exe starts its spark and sound emitter from the filter `0x8c67f0` through `0x575140`, `0x8da530`, `0x8da980` (docs/36); those functions and the `SparkEnableDistance` rule were not read, so the thresholds are mine. `SS_FX_DEMO=1` forces rear-wheel smoke and a spark burst every 40 ticks for looking at the pass.
- **Powerplays (`SS_FX=1` with `--powerplay`).** `Layer::tick` hands the runner's `Start` and `End` events to `PpFx`: a standard entry (type 0) finds its class by the name after the last `\` without `.cat` (case-insensitive) in the level's class files and spawns an emitter at the entry's placement with the entry's up axis as surface normal, stopped by the matching `End`; types 1, 3, 14 and 15 are counted. Offscreen frames add the sprites (`offscreen.rs`); the window loop of `ss-native` has no hook for them yet (the car effects need none: they travel with `Session::frame`, but neither was run on a display).
- **Motion blur and depth of field** (`SS_MB`, `SS_DOF`): `Visual::render` submits the scene, runs `Effects` on `color`, then the post chain.
- Without `SS_FX`, `SS_MB`, `SS_DOF` nothing runs: the particle pass is created (pipelines only) and draws an empty list; the first-lap replay and the display-rate tests are unchanged. `tools/win-run.sh` forwards the switches to the Windows build.

## 8. Pictures (looked at)

`scratchpad/P5h/` (git-ignored), 1280x720 unless noted.

| File | Adapter | What it shows |
|---|---|---|
| `b/frame_0060.png` | llvmpipe | downtown grid, the car from behind-left at 1 s with `SS_FX_DEMO`: orange-yellow spark streaks around the rear bumper, some hidden behind the body (depth test), a faint grey haze under the rear tyres |
| `win/frame_0060.png` | RTX 3070 Ti (DX12) | the same frame; the two adapters agree by eye |
| `c/frame_0210.png` (960x540) | llvmpipe | `PA01_Collapsing_Building` at tick 210: the flying brick chunks of docs/46 now wrapped in brown-grey soft dust puffs of different sizes in front of the building and the street |
| `mb2/frame_0250.png` (960x540) | llvmpipe | `SS_MB=4`, rendered every frame: radial smear on the road in the foreground, distant buildings and the car sharp |
| `dof/frame_0120.png` | llvmpipe | `SS_DOF=1`: the foreground road below the camera softened, the car and the scenery sharp (only things nearer than 3 m blur with those distances) |
| `base/frame_0300.png` | llvmpipe | the same view as `mb/` without effects |

Against the original (`scratchpad/ref/A_*.png`, the idle car's ground-level camera): the original's blur is a strong directional smear of the whole ground, the sandbox's is subtle; edge density (`tools/ref/compare_look.py`, 800x400): original 10.5, sandbox without blur 11.8, with blur 10.3. The smoke is fainter than expected (alpha 0.4 on 0.5 s puffs at 50 per second); the original's smoke and sparks were not captured in any reference frame, so there is nothing to compare them with. Qualitative only; no pixel-identity claim.

## 9. Stand-ins, open points

Stand-ins (mine): envelope time reading, drag law and unit, volume extents, speed `base + rand x u`, wheel input normalisation, spark thresholds and counts, particle light colour, procedural sprite, motion-blur feed and depth scale, depth of field distance mapping and blur. Open: class textures and materials (key at +0x370), controller template objects, light / geometry / flare / screen entries, low-resolution target and composite, particle shadows (`particle_shadow_map`, `Shadowed`), particle lights (the spot and point light arrays), sort types, collisions, the surface classes (`SAND_*`, `WATER_SPLASH`, `GRAVEL_*` selected by the ground material), exhaust, spoiler and slip-stream emitters, boost, the other 25 vehicle classes, per-camera and per-state motion blur settings, per-object motion blur, lens flare, light scattering, window-mode wiring of the powerplay particles, a hardware check of `SS_FX` in the window.

## 10. Verification

`specs/checks/check_particles.py` (27 statements; about 70 s): vtables, visitor calls and offsets, every field name as a string of a visitor, enum tables, attach table, entry classes, class census over the resident and 11 level archives, ranges over 316,486 values with a second implementation, controller template names equal to class names, the shader facts of section 6, then `cargo test` of the crate and of `tests/fx.rs`, the wasm32 build and the absence of `unsafe`. Annex row in `docs/review/17-annexes.md`.

## 11. Mistakes of this task

1. **Effect type names taken from the docs/46 factory table.** It said 1 flare, 3 light, 14 geometry; the entry classes behind the factories and the authoring directories of the effect names (`Lights`, `Geometry`, `LensFlare`, `Screen`) say 1 light, 3 geometry, 14 flare. Found when the resolution by name put type 1 on `lit_*` classes. Fix: section 2, docs/46 corrected.
2. **First guess of the container**: the size word taken as file size minus a constant; the records only fit `count x stride + 12`. Fix in `data::parse`, locked by the check.
3. **A 14 KB word dump printed while looking at the controller template** (and a 144-line block listing): count first, print filtered.
4. **A debug test image taken with `--every 100`** made the motion blur see cameras 100 frames apart and smear half the picture; the effect compares consecutive rendered frames. Fix: look at `--every 1` renders; the feed is documented as per rendered frame.
5. **A `rm -f` of a glob was refused by the sandbox**; a fresh output folder per run instead.
6. **A shared commit swept in my uncommitted hunks**: the audio agent's snapshot of `powerplay.rs` included my `fx` field before `fx.rs` existed, so one commit did not build. Fixed by committing my files at once; shared files are edited with small hunks and committed as soon as possible.
