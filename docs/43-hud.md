# 43 — The in-race HUD: Flash movies, an engine feed, and a CPU rasteriser

**The question.** The original draws its race HUD by running Scaleform movies and feeding them typed commands from the engine; the executable is the only specification of that feed, and the movies' pixels are in archives whose naming is not documented. To reproduce the HUD without the original renderer, three things have to be recovered: **which assets make it, which calls the engine sends them, and how to draw the result** so that it can be compared with a screenshot of the original.

> Provenance: written by Claude under human direction (task P12). Tags: **[obs]** measured (check: `specs/checks/check_hud.py`), **[inf]** inferred, **[?]** not verified, **[ctx]** general historical knowledge never measured here (**[ctx?]** when uncertain). Code: `ss/ss-hud` (new crate), `ss/ss-gfx-vm/src/render.rs` (display-list snapshot), `ss/ss-render/src/overlay.rs` (overlay pass), `ss/ss-sandbox/src/hud.rs` (feed from the sandbox `Hud`). Tools: `ss/ss-hud/examples/{render_hud,race_frame}.rs`, `tools/ref/hud_fit.py`. The VM that runs the movies is [31](31-gfx-vm-crate.md).

**The constraint.** **[ctx]** Scaleform GFx let a studio author interface movies in Flash tools and play them inside the game's own renderer, so the interface logic lives in ActionScript inside the movies. **[obs]** The exe drives the HUD movies with named typed commands (324 in all, none carrying a speed; section 3). **[inf]** The engine side is therefore a list of calls, and the port needs the movies, that list and a renderer, not a reconstruction of the HUD logic.

## 1. The HUD is five movies drawn by a CPU rasteriser, and one block is fitted to 1 px

**[obs]** The in-race HUD is five GFx movies of `resident.ark`, executed by `ss-gfx-vm` and drawn by a CPU rasteriser (`ss-hud`) into a layered canvas that `ss-render::overlay` blends over the colour target. With the feed of section 3 the infobar shows `8E /8` and `TR 1/3` with the red and cyan glows of the original; on one original screenshot (2560 x 1600) the bright core of the position block has the bounding box x 973..1029, y 1236..1283 and the render x 968..1029, y 1236..1284 after fitting the placement on that same frame (a fit, not an independent check). The bitmaps (brackets, backers, the power ring art) were first missing: the pixels of `ui/hud/textures/hud.textures` are in `ui/hud/textures/hud.streamtex` (update after section 4, and docs/47 section 5.1); with them the brackets and the ring segments are drawn. The 2D message (`À 25.7s DE LA 7E PLACE`) did not render when this was written; it draws since Y37 (section 10).

## 2. The assets: three driven movies, a shared font library, one streamed texture bank

| Item | Archive path (hash h*31) | Content |
|---|---|---|
| `ui/hud/dialsinfo.gfx` | `2eb23869` | infobar: position, lap, action, timers, scores (stage 1024 x 512 px, 30 fps) |
| `ui/hud/dialspower.gfx` | `9332dae0` | power-play gauge: three levels, ring of segments (768 x 384 px) |
| `ui/hud/hud.gfx` | `e20ad1ef` | 2D messages, wrong way, tutorial subtitle, debug (1280 x 720 px) |
| `ui/hud/timeroverlay.gfx`, `powerplayicons.gfx`, `hud_playername*.gfx`, `chopperbattleicons.gfx`, `debughud.gfx` | resident | other elements, not driven here |
| `ui/fonts/gfxfontlib.gfx` | `48533c4e` | **[obs]** the shared font library the movies import as `../Fonts/gfxfontlib.swf`: 20 `DefineFont3`, 243 glyphs each; `$HudFontB` = `PositecBold-Italic` (id 17), `$HudFontA` = `Positec-Italic` (id 20) |
| `ui/hud/textures/hud.textures` | `0fd414f3` | SXET of 116 `_DXT5` / `_RAW` names with 1 x 1 stubs; 116 more entries carry the real sizes, whose pixels are the 116 images of `ui/hud/textures/hud.streamtex` (`1481c1cc`, 2,939,856 bytes) |
| `ui/hud/params/3d_hud.params`, `gamemodehuds/*.params` | resident | placement data (section 5) |

**[obs]** Both names are new: `ui/hud/textures/hud.textures` and `ui/fonts/gfxfontlib.gfx` hash into `resident.ark` (they were found with the `%s.textures` rule of the exe strings `Resident|UI/Bootup/Textures/Bootup`, `UI/HUD/Textures`). This corrects docs/28 §2.1, docs/31 §8 and review/10 §3.1 ("gfxfontlib not shipped"): it is shipped, under `ui/fonts/`.

## 3. The engine drives the movies with named calls, and the strings need a hash to find

**[obs]** A command is a typed handle `Gfx..._T` (docs/review/10 §4) invoked by name on the movie; element constructors and update functions (Ghidra, `0x467c80` / `0x467dc0` / `0x45ab30` = push argument / invoke):

| Element | Constructor | Updater | What it does |
|---|---|---|---|
| position (`cPositionElement`) | `0x560c60` | `0x560ea0` (set position), `0x560f80` (set number of racers), `0x561050` (resend) | fields `+0x184` position, `+0x188` racers; formats the number with `%d` and the suffix key `TEXT_POSITION_%d_SUFFIX` (`0x4dd5e0`: the suffix is looked up by `0xa15bf0`); suffix cleared for language 7; calls `SetPosition(number, suffix)`, `SetNumRacers(n)`, `PositionShow` |
| lap (`cLapElement`) | `0x56b080` | `0x56b230` (current lap, field `+0x124`), `0x56b1e0` (laps total, `+0x98`) | `SetLap(n)`, `SetNumLaps(n)`, `LapShow`; the label is the movie's own `TEXT_LAP` placeholder, translated by the localiser |
| action (`cActionElement`) | `0x55f300` | `0x55fbf0` (per frame state machine over four sub-actions) | `SetActionText(str)`, `SetActionScore`, `ActionIn/Out/RePulse/Show/Hide`; keys `TEXT_DRAFT`, `TEXT_DRIFT`, `TEXT_JUMP`, `TEXT_EVADE` |
| power bar (`cPowerBarElement`) | `0x566370` | `0x565e40` (drains a ring of queued events at `+0x808/+0x80c`, a switch over event codes 1..0x1b, each one an invoke) | `SetPowerLevel1..3(0..100)`, `PowerBarShow`, `ChaseCamPowerBarShow`, `PowerUsedLevelN`, ... |
| infobar (`cInfoBarComponent`) | `0x568330`, `0x565090` | | `InfoBarShow`, `SetMode(0..4)` (`INFORBAR_MODE_NORMAL`..`FREESTYLE`), `SwitchOnDials` |
| message (`cMessageElement`) | `0x570570` | `0x5702e0`, `0x570900` | `Set2DMessageText`, `SetIsPositiveMessage`, `Show2DMessage`, `ShowNewMessage(text, mode)` |

`ss-hud::feed::HudMovies` reproduces the calls: start-up `SetMode 0`, `SwitchOnDials`, the hide calls of the elements the mode does not use (`GameModeHUDs/quickrace.params` `Enable ... Element`), the three `...PositionOverride(x, y)` of the Chase section (`Position 0.1375/0.5`, `Lap 0.6914/0.5`, `Action 0.25/0.5336`; the movie maps them to `_x = -256 + 512 x`, `_y = -128 + 256 y`), then per change `SetNumRacers`, `SetPosition`, `SetNumLaps`, `SetLap`, `SetActionText`, `SetPowerLevelN`. **[inf]** The set of hide calls and their order is not read from the exe. There is no numeric speedometer: none of the 324 commands carries a speed.

**[obs]** The local language comes from `ssversion.ini` `[LOCALISATION] LANG` (`0x78a500`, default 1; 2 in this install, French). Strings live in seven `DICT` files of `resident.ark` (`out/resident/_unnamed/{9ffa88c5,69b0ab81,0bbc887d,1c505fd5,332da382,5bc9e3ea,879ad671}.txt`, one per language): header `'DICT'`, 8192 (hash table size), seed `0xf5e9b889`, ..., 2,144 entries of 12 bytes, then the string pool. **[obs]** The key hash is Bob Jenkins' `lookup2` (golden ratio `0x9e3779b9`) over the lower-cased key with that seed (`0xa15bb0`, `0xa180b0`): 444 of the 488 `TEXT_...` keys of the exe have an entry. **[?]** The meaning of the entry's offset field is not solved (the offsets do not index the pool linearly), so the strings are not read from the files: `Labels::french()` holds `TR`, `E`, `DÉRAPAGE` taken from the original's screenshots, `Labels::english()` is a guess.

## 4. The renderer: coverage accumulation, three blend layers, one overlay pass

```mermaid
flowchart LR
  vm["ss-gfx-vm<br/>Vm::render_nodes"] --> n["Node: kind, world matrix, colour transform,<br/>blend, masks, filters"]
  n --> r["ss-hud Movie::render<br/>coverage accumulation, fills, strokes, glyphs,<br/>masks, glow / shadow / blur"]
  r --> c["Canvas: over (premultiplied), add, mul"]
  c --> o["ss-render overlay pass<br/>ONE / INVSRCALPHA, then ONE / ONE"]
```

- **VM side [obs]**: `Clip` now keeps the raw matrix (skew: 2,622 skewed placements in `dialspower`), the colour transform, blend mode, mask range (`clip_depth`) and filters of its placement (`PlaceState`); `dump_tree` and the golden traces are unchanged.
- **Shapes**: edges regrouped per fill style (fill1 forward, fill0 reversed), exact signed-area coverage (`raster.rs`, tests), nonzero winding approximated by `min(|sum|, 1)`. Solid, linear and radial gradients are drawn; strokes are quads of at least one pixel.
- **Text**: `DefineEditText` laid out with `DefineFont3` advances (em 20480 units), alignment, wrap, gutter 2 px; HTML tags are stripped by the VM.
- **Filters**: glow, drop shadow and blur (box blur, passes) on a private canvas; a filtered ancestor applies to each of its leaves **[inf]**. Glow `0xff0c00` blur 10 strength 2 passes 2 is what makes the red `8`.
- **Blend modes [obs]**: the shipped HUD movies use Normal (1) and Add (8) and one Screen (4); the 15 rows of docs/35 §9 map to three layers: Multiply to `mul`, Add / Subtract to `add`, the rest to `over`, with Screen, Difference, Invert, Overlay and HardLight drawn as Normal exactly as the exe's table does. Lighten, Darken, Alpha and Erase are approximated as Normal **[inf]** (no shipped movie uses them).
- **Bitmaps [obs, corrected]**: see the update below; the first finding read: `hud.textures` holds 1 x 1 stubs; its second half of entries has the real sizes (256 x 128 DXT5 ...) but the pixel data is in no extracted `.bin` (the 87 resident DDS files and the 3,025 `.bin` files were searched by size and by name hashes; the entry hash is not `h*31` of any name tried). `Options::bitmap_placeholder` draws a flat tint for layout checks; by default bitmap fills are left undrawn. 56 bitmap fills are skipped in the infobar frame, 50 in the power ring. (Since T36 the ring is not fed at power 0, so the render of the zero-power race HUD skips 20 fills in all and the ring test at power 100 / 60 / 0 skips 42.)
- **Overlay pass**: `ss-render/overlay.rs` uploads the two layers as RGBA8 textures and draws two fullscreen triangles; blend states follow the exe's Normal and Add rows. The canvas is rasterised on the CPU at the target size every frame (ceiling: at 2560 x 1600 this is a full-canvas pass; a dirty rectangle is the upgrade).

## 5. Placement: the infobar is a 3D quad in the original and a fitted rectangle here

**[obs]** The infobar is a 3D component (`3d_hud.params`, section `Chase/Infobar`: position mode 2, distance 0.5273, fixed scale 2.32, Y offset 0.6): in the original it is a textured quad behind the car, so it is projected. **[inf]** The sandbox does not project it: `hud.rs` places the 1024 x 512 movie with its centre at (0.5, 0.7753) of the frame and 1.76 / 1600 of the frame height per movie pixel, fitted on `scratchpad/ref/f_001.png` (a 2560 x 1600 chase view on the grid). Fit result **[obs]**: bright cores of the position block agree within 5 px in x and 1 px in y; the lap block is not compared (its Add-blend text is dimmer on a flat background). Perspective (Dial TiltOffset, Perspective Fake) is not modelled.

## 6. The front-end menus reuse the same pieces

The menus use the same format (`ui/frontend/flash/*.gfx`, 33 movies, plus the typed `as...` commands of review/10 §4); they need the pieces of this crate plus: the missing movie features of docs/31 §8 (`textWidth`, `_width`, `loadMovie`, several movies), the bitmaps of `FE_*` texture banks (`8ffc02ac`, `b51ef6db`: the latter holds `_RAW` images with pixels), keyboard focus and the `FSCommand` handlers. Navigation is a later task.

> **Update (Y3, `docs/47` sections 2.6, 5.2, 5.4):** the images fed by a video or a render target are the surfaces of the 3D page layers (`TextureSwap` records of `frontendmapv2.xml`: Flash movie or Bink video drawn on a model texture), the cards' videos come from the exe's per-class tables (`FE_MM_Generic` 1, 2, 3, 7, 8, 4, 5, 9, 6, 10 for the ten main-menu cards), and `ss-sandbox` draws a layer offscreen with the card video and the card movie as textures (`ss-native --fe-layer`). Of the 100 images in no bank, 36 references look like frames of the noise video `FE_MM_Static` **[inf]**, 6 are console glyphs, 5 track pictures and 53 backgrounds with no source found. The Bink audio is decoded (`ss_audio_formats::BinkAudio`, equal to FFmpeg). The in-race HUD movies use no video: their images are all in `hud.streamtex`.

> **Update (B5, `docs/47` section 2.6):** the main-menu cards are no longer drawn flat when a 3D layer is behind: the card movie is the `FE_MediaModule03_Movie.gfx` surface of the 3D card, refilled in place when the selection moves, and only the prompt bar (`prompt_bar.gfx`) is drawn over the layer. The vehicle screen's images are the car's livery (composed for the race number) and the 21 generic-bank textures of the body, not Flash images.

## 7. What stays open **[?]**

- Power ring initial state and placement (update above); the `DICT` offset semantics (solved, docs/47 section 4).
- `hud.gfx` messages: solved in part by Y37 (section 10): the text draws; the placement of the text against the decor and the wrong-way element stay open.
- The countdown is not in the HUD movies (no countdown function in any of them); the red/green lights are in the level.
- Power-play prompts (`powerplayicons.gfx`, `Hud2DPPHighlight`), timers and the split-screen sections are not fed.
- The loops draw the HUD since C34 (section 9); no window or web canvas was looked at.
- Original screenshots with the `DÉRAPAGE` label were not found among the captured frames; the label is rendered but not compared.

> **Update (P17, `docs/47`):** the `DICT` offset is self-relative and the strings are now read from the files (section 4 of docs/47); `textWidth`, `_width` and bitmap fills exist for the `FE_*` banks.
>
> **Update (R2, `docs/47` section 5.1): the HUD bitmaps are found.** The 116 real-size images are the `u32 size | DDS` entries of `ui/hud/textures/hud.streamtex`: the exe (`0xb1c190`) opens `<dir>/<name>.streamtex` next to every doubled bank (`UI/HUD/Textures` + `Hud`). `ss_frontend::screens::load_bank([path::HUD])` decodes them (116 images), `HudMovies::attach_bitmaps` binds 86 bitmaps in the three movies, and `ss-sandbox` `HudLayer` does it at start-up. On the 2560 x 1600 offscreen render (`ss-frontend/examples/race_hud`, CPU) against `scratchpad/ref/f_001.png`: the position and lap blocks gain their brackets and backer, the figures, glows and placement are unchanged; the power ring now has its real art but at power 0 every lit segment still draws (the original shows only faint arcs there), so the ring's initial state and its own placement are open **[?]**. 56 bitmap fills are now drawn in the infobar frame. One of the 56 references of `hud.gfx` (`HUD_message_interlacing`) is in no bank.

## 9. The HUD in the interactive loops (C34)

**The question.** The HUD was drawn by the offscreen path only. **What does a loop have to call each frame so that the race HUD and the mode HUDs follow the live `Sim`, and does the power-bar arc belong in every layout?**

**The call [obs].** `ss_sandbox::hud::HudLayer::frame(device, queue, view, size, sim, dt)` is the whole interface. It calls `update_sim` (the race data of `Sim::hud()`, then the mode feeds of docs/51: Elimination countdown, Time Trial target time and race time, Survival countdown, large score and overtake message), rasterises the movies on the CPU at the surface size (`HudLayer::canvas`) and draws the overlay pass over the scene, before the letterbox bars as on the offscreen path. It returns without drawing when `Sim::hud()` is `None` (a free-drive sim). The native loop builds the layer in `load_game` from `Options::game_mode` and `SS_LANG` (default English), the web loop in `launch` (the page language since Y37, section 10). `dt` is the wall time between two renders, capped at 0.1 s. The overlay textures are rasterised at 30 fps (the rate of the movies) and redrawn from the texture in between, because one canvas costs 14.4 ms at 1280 x 720 in a release build (native CPU; the wasm build and larger windows are slower and unmeasured) **[obs]**.

**The power-bar arc [inf].** The layouts of Time Trial and Survival turn `Power Bar Turned On` off, yet the offscreen frames showed the cyan arc (docs/51 section 6.14). Read in the exe: `SwitchOnDials` is unconditional (event 3 of `cPowerBarElement`, posted once by `0x567160` from the component's activation `0x568040` and from the HUD message switch `0x559420`; neither reads the flag), so the A33 guess about the movie was right. The flag acts elsewhere: the power-level feed `0x4c6840` returns when the getter `0x7cdc10` (`[config + 0x94]`) is clear, so no `SetPowerLevel` is ever sent, and `0x55a300` hands the flag to `cPowerBarComponent` (`0x568060`, `[component + 0x90]`), whose per-frame slot 5 `0x568080` (placement and draw of the component) returns at once when it is clear. `HudMovies` therefore neither feeds nor renders the power movie when the layout turns the bar off. With the flag on, `PowerBarShow` is posted by `0x567030` from the element's enable bytes (event 5, else event 6) **[obs]**. That the draw path is skipped is read from the code, not compared with an original frame **[?]**.

**Measured [obs]** (`tests/hud_loops.rs`, 1280 x 720, resolved over black, `downtown` and `nem_downtown`, the autopilot, no GPU):

| Layout | Lit pixels | Cyan (arc) | Top-centre band (overlay) | Lower half (infobar) |
|---|---|---|---|---|
| Plain race, 6 s of racing | 6,636 | 179 | 0 | 5,887 |
| Elimination, 20 s | 11,550 | 77 | 7,187 | 3,710 |
| Time Trial, 6 s | 10,180 | 75 | 0 | 10,180 |
| Survival, 12 s | 12,795 | 64 | 7,219 | 5,576 |

The residual cyan of the layouts without a power bar is text and glow, not the arc. Since T36 (docs/38) the power ring is no longer fed at power 0, so the autopilot, which charges nothing in these runs, leaves the ring dark in every layout: the cyan counts fell from about 3,900 (the ring lit at zero) to 77 and 179, and only the plain race still stands apart (179 against at most 77); the earlier figures (12,997 / 3,934 / 12,248 and 17,911 / 3,832 / 10,071 for the race and Elimination, 10,831 / 7,229 / 3,602 for Survival) are those of the lit ring and of the previous feed. A free-drive sim feeds nothing. Locked by `specs/checks/check_c34_hud_loops.py`.

**Open [?].** Update (V35): the HUD was drawn in a native window and in a browser for every mode, see docs/45 section 13 (the pass costs about 25 ms per frame below 30 fps). Until then nothing was drawn in a window (headless rule): the surface path (`Overlay` over the swap chain, format and alpha) is the offscreen one, but a real window and the web canvas are unseen. The per-frame canvas is a full-size CPU pass (a dirty rectangle is the upgrade). The web HUD language follows the page since Y37 (section 10).

## 10. The 2D message path and the award feeds (Y37)

**The question.** The race HUD showed its elements but none of its messages (`À 5.3s DE LA 7E PLACE` two seconds after go in the original, docs/38 T36). **Which ids does the exe post, who posts them, which clip plays them, and which can the port decode and draw?**

**Plumbing [obs].** The engine posts a message with `0x55a890(id, &data, flag)` (ids 0..0x98, jump table `0x55a130` / byte table `0x55a9cc`). The call fans out to three consumers: `0x559ba0` (the element handlers: lap `0x56b1e0` / `0x56b230`, position `0x560ea0`, Large Score `0x56af60`, action `0x55f1c0`, multiplier `0x56ab30` / `0x56ac40` ...), `0x559420` (the power bar events) and `0x5623e0`, whose jump table `0x564018` holds the 2D message texts (`TEXT_*` key, `sprintf` with the arguments, then `0x5619e0(text, id, flag, tone, duration)`; `0x561db0` clears the queue first). Message `0x73` reaches both the action element (`TEXT_OVERTAKE` and the points, docs/51 4.2) and the 2D handler (`TRUCK OVERTAKE : %d X %d`). The queue (`0x5619e0`) keeps the message of an id on screen and only changes its text (`0x570900` state 2); a message with no duration lives `UI/HUD/Time For Message to remain onscreen` (`0xd1cc34`, registered by `0xb72fe0` with the range 0..2, value 1 in the image). The movie side is `hud.gfx`: `Show2DMessage` once, then `ShowNewMessage(txt, zPositivity)` (0 positive, 1 neutral, 2 negative: the tone argument of `0x5619e0`), `OverrideMessage(txt)` while one shows and `Message2DAnimOut` at the end (`0x570a3e`; `Message2DClear` and the icon hides belong to hiding the element, `0x570870`). The first port drove `Set2DMessageText` / `SetIsPositiveMessage`, which the exe does not call for a message.

The ids of the 2D table with the function that posts them (`-`: no `0x55a890` call site found; the id is posted through another path or unused):

| Id | Key (text of the table, `%` = argument) | Poster |
|---|---|---|
| 0x03 | `TEXT_WAITING_FOR_PLAYERS` | `0x4b4f90` |
| 0x06 | `TEXT_BEST_ONLINE_FORM` | `0x4c83e0` |
| 0x0a | `TEXT_LAP_X` | `0x4c53c0` |
| 0x0c | `TEXT_FINAL_LAP` | `0x4c53c0` |
| 0x0d, 0x0e | online messages (`0x5621c0`) | `0x4c6b70`, `0x4c6c90`, `0x4c6ea0` |
| 0x11 | `TEXT_YOU_SWITCHED_ROUTES` | `0x4c5470` |
| 0x12, 0x13 | `TEXT_POWERPLAY` | `0x4c5470` |
| 0x14 | `TEXT_SHORTCUT` | `0x4c5470` |
| 0x15 | `TEXT_X_SWITCHED_ROUTES` | `0x4c3210` |
| 0x16 | `TEXT_CRASHED` | `0x4c59d0` |
| 0x1b to 0x20 | `TEXT_YOU_WRECKED_YOURSELF`, `TEXT_X_WRECKED_YOU` (`0x4c5c40`), `TEXT_YOU_WRECKED_X`, `TEXT_X_WRECKED_THEMSELF`, `TEXT_X_WRECKED_Y` (`0x4c5c40`), `TEXT_YOU_WRECKED_DEMOLITION_VEHICLE` | `0x4c5c40` |
| 0x21 | `TEXT_WRECKED` | `0x4c43f0` |
| 0x26, 0x29 | `GREAT DRIFT!`, `GREAT JUMP!` (literals) | `0x4c5f80`, `0x4c60d0` |
| 0x2d, 0x2e, 0x2f | `TEXT_X_METRE_DRIFT`, `TEXT_X_SECOND_DRAFT`, `TEXT_X_SECOND_AIRTIME` | `0x4c5f80`, `0x4c3280`, `0x4c60d0` |
| 0x37 | `TEXT_BLOWN_YOUR_COMBO` | - |
| 0x38 | `TEXT_NEAR_MISS` | `0x4c6390` |
| 0x3e, 0x3f | `TEXT_TOOK_X_PLACE` (0x3f: online) | `0x4c6400` |
| 0x40 | `TEXT_GO_FOR_POSITION_X` | `0x4c6400` |
| 0x54, 0x59 | `TEXT_HELICOPTER_DAMAGE_CRITICAL`, `TEXT_THREE_HITS_LEFT` | `0x4c69f0` |
| 0x55 to 0x57 | `TEXT_X_HAS_BEEN_ELIMINATED`, `TEXT_ELIMINATED`, `TEXT_DANGER` | `0x4c81a0` |
| 0x5a, 0x5c | `TEXT_X_SECONDS_TO_POSITION_Y`, `TEXT_X_SECONDS_TO_LAST_PLACE` (Elimination) | `0x4c81a0` |
| 0x5b | `TEXT_X_SECONDS_TO_POSITION_Y` | `0x4c7dd0` |
| 0x5d to 0x60 | `TEXT_TRIGGER_POWER_PLAY`, `TEXT_SUPER_TRIGGER_POWER_PLAY`, `TEXT_TRIGGER_SHORTCUT`, `TEXT_TRIGGER_ROUTE_SWITCHER` (tutorial prompts) | `0x4c4e30`, `0x4c4d80`, `0x4c4ce0`, `0x4c4c40` |
| 0x61, 0x62 | `TEXT_TRIGGER_BLUE_DEFLECTION`, `TEXT_DEFLECT_L2_CHOPPER_MISSILES` | `0x4c3d20` |
| 0x63 to 0x69 | helicopter texts (`NEMESIS_TRIGGERABLE`, `YOU_WIN`, `YOU_LOSE`, `PERFECT_WAVE`) | `0x4c47b0` |
| 0x6a to 0x6c | `TEXT_PERFECT_WAVE_WITH_SCORE`, `TEXT_WAVE_WITH_SCORE`, `TEXT_X_WAVE_STREAK` | `0x4c47b0` |
| 0x6d | `TEXT_TOO_SLOW` | `0x4c43f0` |
| 0x6f to 0x72 | `TEXT_5/10/20/30_SECONDS_REMAINING` | - |
| 0x73 | `TEXT_TRUCK_OVERTAKE_WITH_SCORE` | `0x4c43f0` |
| 0x74, 0x75 | `TEXT_TRUCK_OVERTAKEN` (`OVERTAKE TIME BONUS +%dS`), `TEXT_REPEATED_TRUCK_OVERTAKEN` | - , `0x4c43f0` |
| 0x78 | `TEXT_X_OVERTAKE_STREAK` | `0x4c43f0` |
| 0x85, 0x86 | `TEXT_X_WRECKS`, `TEXT_PLAYER_X_WINS` | -, `0x4c5760` |
| 0x87 | `TEXT_YOU_ARE_X_METRES_BEHIND` | - |
| 0x88 | `TEXT_YOU_ARE_X_SECONDS_AHEAD` | `0x4c7dd0` |
| 0x89, 0x8a | `TEXT_NEW_PERSONAL_BEST`, `TEXT_TARGET_MISSED` | `0x4c7570`, - |
| 0x8b | `TEXT_1_DRONE_REMAINING` | `0x4c6c90` |
| 0x8c | `TEXT_IDLE_KICK_MESSAGE` | `0x4cb4a0` |
| 0x8d to 0x94 | tutorial hints (`DRAFT_WIN_POWER`, `DODGE_MISSILES`, `DODGE_3_WAVES`, `THREE_PASS_MULTIPLIER`, `PASS_TRUCKS_COMBO`, `DODGE_BARRELS`, `USE_POWERPLAYS_WRECK_OPPONENTS`) | `0x4c3280`, `0x4c47b0`, `0x4c43f0` |
| 0x95, 0x96 | score strings `%d,%d,%d` | - |
| 0x97, 0x98 | `TEXT_REVENGE_DEFEAT_SHORTEST_TIME`, `TEXT_REVENGE_TRIGGER_L2PP` | `0x4c30e0` |

The per-frame driver is `0x4c83e0` (a loop over the local players calling the posters above). **[obs]** of the table: every row is a case of `0x5623e0` and its key is in the string table of the English and French files; the id-to-poster column is the immediate pushed before each `0x55a890` call (`specs/checks/check_y37_hud_messages.py` re-reads the claims on the instruction table).

**The gap-to-the-next-place message [obs].** `0x4c7dd0` (called by `0x4c83e0` per player) first asks `0x4c76a0` for two gaps: the race distances (`record + 0x24`) of up to eight racers are sorted ascending and the player is found in the list; the gap ahead is the next distance minus the player's and the gap behind the player's minus the previous one, `-1.0` (`0xba0d54`) on a side with no car. Conditions: race state 6 and no slot of the player in state 8, the Elimination flag of the component `0xd03978` clear (Elimination has its own, `0x4c81a0`), and more than one racer. The leader (`[player + 0x10] == 0`) tests the gap behind against `Distance Ahead before showing proximity message` (`+0x2cc`, 50 m); the others test the gap ahead against `Distance Behind ...` (`+0x2d0`, 100 m). While the test fails, the timer at `+0xac` of the player's stats block is set to `Time before intiial proximity message` (`+0x2d4`, 5 s); while it holds, the timer loses the frame time and, when it has run out, the message goes out and the timer is set to `Time before repeat proximity message` (`+0x2d8`, 30 s). The value is `max(gap / (mph x 1609 / 3600), 0.1)` seconds (`0xbb849c`, `0xbb8498`, `0xba0d5c`); the leader posts `0x88`, the others `0x5b` with the player's 0-based place, which the handler prints as an ordinal (`TEXT_POSITION_%d_SUFFIX`, then `%d%s`): the 8th car sees `7TH`, the place to take. Tones: `0x5b` negative, `0x88` positive, laps neutral, `0x3e` positive. No shipped params file contains the `Hud Controller` keys (searched in `out/resident`), so the defaults of `0x4c9af0` (50 m, 100 m, 5 s, 30 s) are taken **[inf]**. The strings are `%.1fs TO %s PLACE` and `À %.1fs DE LA %s PLACE`: the French message of T36 is the one this path produces **[obs]**. **[?]** The branch `[component + 0x98] == 1` that skips the message is read as a count of racers (the same field bounds loops over the racers) and the slot states 4 / 8 as driving / finished; the extra checks for online and split-screen games (`[ctx] == 6 or 7`) are not ported.

**Also decoded and ported.** Lap (`0x4c53c0`): on a new lap number above 1 and at most the total, `LAP n` (`0x0a`), or `FINAL LAP` (`0x0c`) on the last. Position (`0x4c6400`): a place gained into the first three after 15 s of racing (`[feeder + 0x2c8]`, `0xba7d5c`) posts `TOOK nTH PLACE!` (`0x3e`, single-player branch). The "+N" award (`0x4c5110` -> `0x55c7d0`): when the Survival countdown rises in state 6 the overlay receives `addTimeV2(TEXT_BONUS, +%d%s)` with `N = ceil(remaining - previous)` and `TEXT_SECONDS`; the multiplier element (`NemesisMultiplier*`, `Multiplier Element X / Y` 0.3671875 / 0.5179688 of `nemesis.params`) gets `FillPip(n)` per pass (`0x56ab30`, message `0x7a` posted with each overtake by `0x4c43f0`, three pips at most). **[inf]** The pips are filled per truck passed and never reset (the reset `0x56ac40` is message `0x79`, whose poster was not found); the starting multiplier is set to 1.

**What the port does.** `ss-hud::messages` holds the queue (one message at a time: a new id replaces, the same id changes the text, 1 s life), `gaps`, `Proximity`, the lap and place triggers and a `printf` for the table's `%d`, `%s`, `%.1f`; `HudMovies::post_message` runs the movie calls; `ss_sandbox::hud::HudLayer::update_sim` feeds them from the live `Sim` (`racer_distances`, `speed_mph`). The localisation follows the language of the layer: the string table of that language is read for every layout (the movies' own translator stays set only for the modes that had it). The lap worker of the web build is now told the page language: `lap_menu_start` stores its `lang` in `ss_web::lap::LANG`, which `launch` reads (a direct `lap_start` keeps English).

**Measured [obs]** (offscreen CPU rasteriser, 1280 x 720, `HUD_OUT` frames of `tests/y37_messages.rs`). A race on `downtown` with seven AI cars and the human holding a third of the throttle: in the French table the layer shows `À 96.4s DE LA 7E PLACE` at race time 28.0 s (the gap passed 100 m, then the 5 s of the initial time; the car is slow, hence the large figure). On the real `hud.gfx` with the bitmaps, the message element draws its text and the negative-tone decor, and leaves a second later (`tests/messages.rs`: 2,578 lit pixels at 0.33 s, 5,421 at 1 s, 0 from 1.7 s). The viewed frame shows the text on the upper edge of the frame (its field is placed 140 px above the decor bars) with the orange bars and the grey backer at about a quarter of the height; the frame before the post has none of them. **[?]** Whether the original draws the text between the bars: the authored text fields sit at a local y of -94 and the lines at about 0, and the VM text metrics (`textHeight`) that the movie's own layout reads were not checked against an original frame. The multiplier element is on in the Survival layout since this task, so the whole-frame cyan count of the Survival run rises (64 to 536: the pips and `x1`); `tests/hud_loops.rs` now counts the power-ring box apart (`ring`, under 120 with the bar off). In Survival, the offscreen frame with the award shows `BONUS +5s` under the countdown `40`, three cyan pips under `125000` with `x1`, and the `PASS` action text overlapped by the multiplier (the positions are the file's).

**What stays open [?].** Wrong way: `cWrongWayElement` (`ShowWrongWay` / `HideWrongWay` of `hud.gfx`, `Enable WrongWay Component` of `3d_hud.params`, `RaceSetup/HUD/Wrong Way Enabled`) is decoded and ported since I43 (the end of this section; the detector is `cTrackLogic`, `0x436580` and `0x43a6a0` are tweak registrars). `0x87` (`YOU ARE %d METRES BEHIND`) has no poster in the image. New best lap / personal best: `0x89` comes from `0x4c7570` (every frame, a points mode only: the player's points above a stored non-zero board value, once; a time race posts nothing), `TEXT_BEST_LAP` is a key of the exe that no string table holds and no code reads. E41 ported the watcher (`ss_hud::messages::PersonalBest`, `HudLayer::set_personal_best`, docs/49 section 5e.3); the native loop does not call it yet because the sim keeps no stored value of its own. The Elimination messages (`0x5a`, `0x5c`, `0x55`, `0x56`, `0x57`) and the wreck feed of the Survival layout (`0x21`, `0x79`) are fed since I43; the Opponent Score element (`0x4c61f0`, none in a single-player event), the streak message `0x78`, `GO FOR n` (`0x40`, not a queue message) and the crash / near-miss / powerplay texts are decoded and not fed. The order in which the exe serves several queued messages is not read.

**Wrong way, the Elimination messages and the wreck feed (I43).** The wrong-way warning is not a 2D message. The detector `cTrackLogic` (`0x437ae0`, accumulator `0x437920`) adds the frame time to its output `+0xc` while the car faces against its link XOR reverses; `cRespot` raises output `+0xd` above 2 s, `0x439d80` forces the respot above 6 s; `0x4c56b0` posts HUD messages `0x17` / `0x18`, which `0x559220` turns into `0x4c2850` on `cWrongWayElement` (`ShowWrongWay` / `HideWrongWay` of `hud.gfx`, drawn by `0x570b20`). The port drives it from `Wrecks::track_wrong_way`; a car turned round gets the element at 2.02 s and the respot at 6.02 s, and the element draws (16,566 lit pixels of a 1280 x 720 frame before, 75,389 forty frames after; the frame shows the glowing red cross of the movie). The detector, the follower and the numbers are docs/51 section 6.23. The Elimination feeder `0x4c81a0` alternates `X.Xs TO 7TH PLACE` (`0x5a`) and `DANGER` (`0x57`) while the player is in the zone, posts `X.Xs TO LAST PLACE!` (`0x5c`) on entering the margin and `ELIMINATED` / `X HAS BEEN ELIMINATED` (`0x56` / `0x55`); ported as `ss_hud::messages::ElimPoster` (docs/51 section 6.24: the countdown opens at 50.0 s, `ELIMINATED` at 60.1 s for a car that is last). The wreck feed of `0x4c43f0` posts `0x21` `WRECKED` and `0x79` (the multiplier pips drain): both are fed in the Survival layout. In the frames of the Elimination run the message text sits on the upper edge of the frame above the orange bars, as in Y37; the placement against the bars stays open **[?]**. Locked by `specs/checks/check_i43_hud_events.py`.

## 8. Mistakes

1. **"gfxfontlib.swf not shipped"** (docs/28, docs/31, review/10): the file is `ui/fonts/gfxfontlib.gfx` in `resident.ark`; found only when the `%s.textures` naming rule was applied to `UI/HUD/Textures`.
2. **Overlay compared on a screenshot that already contained the HUD**: the first fit picture double-drew; the comparison now uses the HUD on a flat background.
3. **Position fitted from red glow pixels**: the thresholded glow bbox is not the glyph; the bright core (min channel > 235) is used instead (`tools/ref/hud_fit.py`).

## What this note settled

| Question | Answer | Mark |
|---|---|---|
| Which assets make the race HUD? | five GFx movies of `resident.ark`, three of them driven (`dialsinfo`, `dialspower`, `hud`) | **[obs]** |
| Does a font library ship? | yes: `ui/fonts/gfxfontlib.gfx` (`48533c4e`), correcting docs/28, docs/31 and review/10 | **[obs]** |
| How does the exe drive the movies? | named typed commands from element classes (`cPositionElement`, `cLapElement`, ...); 324 commands, none carries a speed | **[obs]** |
| Where are the HUD bitmaps? | `ui/hud/textures/hud.streamtex`, 116 entries of a `u32` size followed by a DDS file | **[obs]** |
| Does the render match the original? | the position block's bright core agrees within 5 px in x and 1 px in y after a fit on the same frame | **[obs]** (a fit, not an independent check) |
| How are the strings found? | `lookup2` over the lower-cased key with a seed; 444 of 488 keys have an entry; offsets self-relative (docs/47 section 4) | **[obs]** |

**What is not known yet.** The power ring's initial state and its own placement; the hide-call set and order of the exe (reproduced, not read); the `hud.gfx` 2D messages (text measurement); the countdown (not in the HUD movies); power-play prompts, timers and split-screen sections; a screenshot of the original with the `DÉRAPAGE` label; the `HUD_message_interlacing` bitmap, which is in no bank.
