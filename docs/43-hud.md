# 43 — The in-race HUD: Flash movies, an engine feed, and a CPU rasteriser

**The question.** The original draws its race HUD by running Scaleform movies and feeding them typed commands from the engine; the executable is the only specification of that feed, and the movies' pixels are in archives whose naming is not documented. To reproduce the HUD without the original renderer, three things have to be recovered: **which assets make it, which calls the engine sends them, and how to draw the result** so that it can be compared with a screenshot of the original.

> Provenance: written by Claude under human direction (task P12). Tags: **[obs]** measured (check: `specs/checks/check_hud.py`), **[inf]** inferred, **[?]** not verified, **[ctx]** general historical knowledge never measured here (**[ctx?]** when uncertain). Code: `ss/ss-hud` (new crate), `ss/ss-gfx-vm/src/render.rs` (display-list snapshot), `ss/ss-render/src/overlay.rs` (overlay pass), `ss/ss-sandbox/src/hud.rs` (feed from the sandbox `Hud`). Tools: `ss/ss-hud/examples/{render_hud,race_frame}.rs`, `tools/ref/hud_fit.py`. The VM that runs the movies is [31](31-gfx-vm-crate.md).

**The constraint.** **[ctx]** Scaleform GFx let a studio author interface movies in Flash tools and play them inside the game's own renderer, so the interface logic lives in ActionScript inside the movies. **[obs]** The exe drives the HUD movies with named typed commands (324 in all, none carrying a speed; section 3). **[inf]** The engine side is therefore a list of calls, and the port needs the movies, that list and a renderer, not a reconstruction of the HUD logic.

## 1. The HUD is five movies drawn by a CPU rasteriser, and one block is fitted to 1 px

**[obs]** The in-race HUD is five GFx movies of `resident.ark`, executed by `ss-gfx-vm` and drawn by a CPU rasteriser (`ss-hud`) into a layered canvas that `ss-render::overlay` blends over the colour target. With the feed of section 3 the infobar shows `8E /8` and `TR 1/3` with the red and cyan glows of the original; on one original screenshot (2560 x 1600) the bright core of the position block has the bounding box x 973..1029, y 1236..1283 and the render x 968..1029, y 1236..1284 after fitting the placement on that same frame (a fit, not an independent check). The bitmaps (brackets, backers, the power ring art) were first missing: the pixels of `ui/hud/textures/hud.textures` are in `ui/hud/textures/hud.streamtex` (update after section 4, and docs/47 section 5.1); with them the brackets and the ring segments are drawn. The 2D message (`À 25.7s DE LA 7E PLACE`) does not render (section 7).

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
- `hud.gfx` messages: `ShowNewMessage` measures text through `textWidth` / `_width` (return 0 in the VM), so the backers draw and the text does not.
- The countdown is not in the HUD movies (no countdown function in any of them); the red/green lights are in the level.
- Power-play prompts (`powerplayicons.gfx`, `Hud2DPPHighlight`), timers and the split-screen sections are not fed.
- The loops draw the HUD since C34 (section 9); no window or web canvas was looked at.
- Original screenshots with the `DÉRAPAGE` label were not found among the captured frames; the label is rendered but not compared.

> **Update (P17, `docs/47`):** the `DICT` offset is self-relative and the strings are now read from the files (section 4 of docs/47); `textWidth`, `_width` and bitmap fills exist for the `FE_*` banks.
>
> **Update (R2, `docs/47` section 5.1): the HUD bitmaps are found.** The 116 real-size images are the `u32 size | DDS` entries of `ui/hud/textures/hud.streamtex`: the exe (`0xb1c190`) opens `<dir>/<name>.streamtex` next to every doubled bank (`UI/HUD/Textures` + `Hud`). `ss_frontend::screens::load_bank([path::HUD])` decodes them (116 images), `HudMovies::attach_bitmaps` binds 86 bitmaps in the three movies, and `ss-sandbox` `HudLayer` does it at start-up. On the 2560 x 1600 offscreen render (`ss-frontend/examples/race_hud`, CPU) against `scratchpad/ref/f_001.png`: the position and lap blocks gain their brackets and backer, the figures, glows and placement are unchanged; the power ring now has its real art but at power 0 every lit segment still draws (the original shows only faint arcs there), so the ring's initial state and its own placement are open **[?]**. 56 bitmap fills are now drawn in the infobar frame. One of the 56 references of `hud.gfx` (`HUD_message_interlacing`) is in no bank.

## 9. The HUD in the interactive loops (C34)

**The question.** The HUD was drawn by the offscreen path only. **What does a loop have to call each frame so that the race HUD and the mode HUDs follow the live `Sim`, and does the power-bar arc belong in every layout?**

**The call [obs].** `ss_sandbox::hud::HudLayer::frame(device, queue, view, size, sim, dt)` is the whole interface. It calls `update_sim` (the race data of `Sim::hud()`, then the mode feeds of docs/51: Elimination countdown, Time Trial target time and race time, Survival countdown, large score and overtake message), rasterises the movies on the CPU at the surface size (`HudLayer::canvas`) and draws the overlay pass over the scene, before the letterbox bars as on the offscreen path. It returns without drawing when `Sim::hud()` is `None` (a free-drive sim). The native loop builds the layer in `load_game` from `Options::game_mode` and `SS_LANG` (default English), the web loop in `launch` (English labels: the lap worker is not told the page language). `dt` is the wall time between two renders, capped at 0.1 s. The overlay textures are rasterised at 30 fps (the rate of the movies) and redrawn from the texture in between, because one canvas costs 14.4 ms at 1280 x 720 in a release build (native CPU; the wasm build and larger windows are slower and unmeasured) **[obs]**.

**The power-bar arc [inf].** The layouts of Time Trial and Survival turn `Power Bar Turned On` off, yet the offscreen frames showed the cyan arc (docs/51 section 6.14). Read in the exe: `SwitchOnDials` is unconditional (event 3 of `cPowerBarElement`, posted once by `0x567160` from the component's activation `0x568040` and from the HUD message switch `0x559420`; neither reads the flag), so the A33 guess about the movie was right. The flag acts elsewhere: the power-level feed `0x4c6840` returns when the getter `0x7cdc10` (`[config + 0x94]`) is clear, so no `SetPowerLevel` is ever sent, and `0x55a300` hands the flag to `cPowerBarComponent` (`0x568060`, `[component + 0x90]`), whose per-frame slot 5 `0x568080` (placement and draw of the component) returns at once when it is clear. `HudMovies` therefore neither feeds nor renders the power movie when the layout turns the bar off. With the flag on, `PowerBarShow` is posted by `0x567030` from the element's enable bytes (event 5, else event 6) **[obs]**. That the draw path is skipped is read from the code, not compared with an original frame **[?]**.

**Measured [obs]** (`tests/hud_loops.rs`, 1280 x 720, resolved over black, `downtown` and `nem_downtown`, the autopilot, no GPU):

| Layout | Lit pixels | Cyan (arc) | Top-centre band (overlay) | Lower half (infobar) |
|---|---|---|---|---|
| Plain race, 6 s of racing | 6,636 | 179 | 0 | 5,887 |
| Elimination, 20 s | 11,550 | 77 | 7,187 | 3,710 |
| Time Trial, 6 s | 10,180 | 75 | 0 | 10,180 |
| Survival, 12 s | 12,795 | 64 | 7,219 | 5,576 |

The residual cyan of the layouts without a power bar is text and glow, not the arc. Since T36 (docs/38) the power ring is no longer fed at power 0, so the autopilot, which charges nothing in these runs, leaves the ring dark in every layout: the cyan counts fell from about 3,900 (the ring lit at zero) to 77 and 179, and only the plain race still stands apart (179 against at most 77); the earlier figures (12,997 / 3,934 / 12,248 and 17,911 / 3,832 / 10,071 for the race and Elimination, 10,831 / 7,229 / 3,602 for Survival) are those of the lit ring and of the previous feed. A free-drive sim feeds nothing. Locked by `specs/checks/check_c34_hud_loops.py`.

**Open [?].** Update (V35): the HUD was drawn in a native window and in a browser for every mode, see docs/45 section 13 (the pass costs about 25 ms per frame below 30 fps). Until then nothing was drawn in a window (headless rule): the surface path (`Overlay` over the swap chain, format and alpha) is the offscreen one, but a real window and the web canvas are unseen. The per-frame canvas is a full-size CPU pass (a dirty rectangle is the upgrade). The web HUD language follows no page setting.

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
