# 47 — Front-end menus and the settings screen (task P17)

Code: `ss/ss-frontend` (new), `ss/ss-settings` (new), `ss/ss-hud` (bitmap fills, localizer, `FontLib::draw_text`), `ss/ss-gfx-vm` (`_width`, `_height`, `textWidth`), `ss/ss-pad` (raw events), `ss/ss-sandbox/src/menu.rs`, `ss/ss-native` (`--menu`, `pads.rs`). Tools: `ss/ss-hud/examples/{fe_survey,fe_stems,fe_texts,fe_place,fe_fonts}.rs`, `ss/ss-frontend/examples/{render_menu,menu_flow}.rs`, `tools/ghidra/{DecompileVtable,FindVcalls}.java`. Check: `specs/checks/check_frontend.py`. Marks: **[obs]** measured, **[inf]** inferred, **[?]** not verified.

## 1. Result in one paragraph

**[obs]** The front-end is a stack of 22 screens (one class and one 3D layer each) driven by one controller with a command queue; each screen receives a 10-byte input record, and the movie receives Flash key codes. The title and the main menu are drawn offscreen by the CPU renderer of `ss-hud` with the strings of the `DICT` tables (whose offset rule is now solved), the real pixels of the `FE_*` texture banks, and `textWidth` / `_width` answered by the host. Compared with the original screenshots: the press-start line, the main-menu title, its help line and the two prompt-bar buttons carry the original strings in the five languages; the 3D scene behind them is read from `frontendmapv2.xml` and drawn offscreen by `ss-sandbox` (section 2.6: logo, podium, the cards with their video and their Flash text, the car of the vehicle screen; unlit, without glass shards, particles or reflections). The port adds a settings screen (rate, adapter, resolution, fullscreen, touch, per-pad rebinding with a raw-code learn mode) persisted in `split-second-port.ini`, and a `--menu` flow in `ss-native`: title, main menu, quick play (mode, circuit, vehicle), race.

## 2. The front-end state machine

```mermaid
flowchart LR
  boot["bootup.gfx + Bink videos<br/>autosave notice"] --> title["FE_title_screen (7)<br/>+ FE_pressStart_Overlay"]
  title -->|"accept"| main["FE_main_menu (9)"]
  main -->|"back"| title
  main -->|"item 1"| qp["FE_quick_play (10)<br/>mode, then circuit"]
  main -->|"item 0"| ep["FE_episode_select (0x36)"]
  ep --> ev["FE_event_select (0x37)"]
  qp --> veh["FE_vehicle_select (0x2d)"]
  ev --> veh
  veh --> race["start game (0x35)<br/>loading screen, race"]
  main -->|"6 / 7 / 8"| opt["options (0x1e) / controls (0x38) / more (0x1c)"]
```

### 2.1 Screens **[obs]**

The first argument of the base constructor `0x456a40` is the screen id; the layer name is the literal next to it. All 22 rows are in `ss-frontend/src/flow.rs` (`SCREENS`) and locked by the check against the constructor code.

| Id | Layer | Class | Constructor | | Id | Layer | Class | Constructor |
|---|---|---|---|---|---|---|---|---|
| 7 | `FE_title_screen` | `cTitleScreenLayer` | `0x44d810` | | 0x2d | `FE_vehicle_select` | `cVehicleSelect` | `0x472b90` |
| 9 | `FE_main_menu` | `cMainMenu` | `0x47e660` | | 0x37 | `FE_event_select` | `cEventSelect` | `0x47bcc0` |
| 10 | `FE_quick_play` | `cNewQuickPlay` | `0x479770` | | 0x36 | `FE_episode_select` | `cEpisodeSelect` | `0x47dfd0` |
| 0x31 | `FE_quick_match` | `cQuickMatch` | `0x474690` | | 0x1e | `FE_options` | `cOptions` | `0x470c80` |
| 0x30 | `FE_create_match` | `cCreateMatch` | `0x478910` | | 0x38 | `FE_configure_controls` | `cConfigureControlsPC` | `0x44f530` |
| 0x1b | `FE_online_play` | `cOnlinePlay` | `0x478cc0` | | 0x1d | `FE_stats` | `cStats` | `0x468c40` |
| 0x2e | `FE_lobby` | `cLobby` | `0x4764a0` | | 0x0f | `FE_leaderboards` | `cLeaderboards` | `0x46ee10` |
| 0x35 | `FE_start_game` | `cStartGameLayer` | `0x474d70` | | 0x1c | `FE_more` | `cMore` | `0x46fdf0` |
| 0x10 | `FE_decals_viewer` | `cDecalsViewer` | `0x46d770` | | 0x2f / 0x24 / 0x29 / 0x28 / 0x0d | popup, PC profile, friend, invite selection, credits | | `0x46cb60`, `0x46b900`, `0x4696f0`, `0x46aa30`, `0x468450` |

The press-start overlay is a separate layer object: `cPressStartLayer` (`0x4809d0`) loads `Resident|UI/Frontend/Flash/FE_pressStart_Overlay.gfx` with the name `FE_Press_Start`.

### 2.2 The controller and its command queue **[obs]**

`cController@Frontend` (vtable `0xbaafc0`) builds the front-end in `0x454150`: the map (`0x462100`, review/10 section 6), the prompt bar, the sound, the dynamic-menu objects. The screens live in an array at `+0x0c` (slots), a screen stack at `+0x24` (count) / `+0x28` (ids). `0x451cd0(id, camera)` pushes a screen (the camera name is a literal such as `QuickPlayCamera`), `0x451b60` pops one. `0x454460` drains a double-buffered queue of 0x540-byte records at the start of the frame; the record's first dword is one of 12 commands (switch at `0x454460`): 0 show, 1 refresh current, 2 show and make current, 3 show with a pre-call (vtable `+0x2c`), 4 and 5 back to the previous or to a given id (frees intermediate screens, vtable `+0x38` / `+0x28`), 6 and 7 add and remove, 8 unwind to an id, 9 and 10 enable / disable input (vtable `+0x24`), 0xb deferred call. Every screen implements the same vtable (cMainMenu `0xbb0f1c`, title `0xbaa2fc`, press start `0xbb1264`); slot 11 is `onInput(record)`.

### 2.3 The input record **[obs]**, and what reaches the movie

Every `onInput` receives a 10-byte record (`char[10]`, 0 or 1). Byte meaning from the three handlers read (`0x47edd0` main menu, `0x44fd30` controls, `0x4dca10` the movie bridge):

| Byte | Role | Flash key code sent by `0x4dca10` |
|---|---|---|
| 0 | accept (also byte 8) | Enter `0x0d` |
| 1 | back (also byte 9) | Space `0x20` |
| 2, 3 | option 1, option 2 (controls screen: reset to default; `Tab`, `Espace` on screen captions) | Shift `0x10`, Ctrl `0x11` |
| 4, 5 | left, right | `0x25`, `0x27` |
| 6, 7 | up, down | `0x26`, `0x28` |

`0x4dca10` sends a single arrow per call (up, then down, left, right in that order of priority) and then the key codes of the other bytes, as `{type 5, key}` events through vtable `+0x8c` of the movie wrapper: the movies handle navigation themselves through key listeners **[inf]**. `ss_frontend::flow::flash_keys` is that function. **[?]** The producer of the record (DirectInput actions to the 10 bytes) was not traced: the call `onInput` is reached through the queue code only. The 45 gameplay rows of `XBOX360_PAD` (docs/18 section 8) are the nearest known source; the port maps the six menu actions itself (section 6).

### 2.4 Main menu **[obs]**

`0x47edd0` switches on the selected item (`+0x140` list, last element) when accept is set; back (byte 1 or 9) calls `0x451db0(7)` (title). Targets, `MAIN_MENU_TARGETS`: item 0 episode select (`0x36`, with a first-visit flag at `+0x144`), 1 quick play (camera `QuickPlayCamera`, mode 3), 2 online (profile check, then `0x4260d0(0x26)` or the wait popup `TEXT_PC_WAIT`), 3 an online variant (`0x47ec70`), 4 profile selection (`0x24`), 5 split screen (second controller, mode 2, otherwise popup `TEXT_INSERT_SECOND_CONTROLLER`), 6 options (`0x1e`), 7 controls (`0x38`), 8 more (`0x1c`), 9 quit confirmation (`TEXT_CONFIRM_QUITGAME`). **[?]** Which card of the screen is which index: the cards come from `cMainMenuDynamicMenuConfigObject` (vtable `0xbb0f0c`, slot 1 `0x47e2c0`), which calls the card movie's `SetActive` with the card's localised text and the selected flag; the order is in the exe's parallel tables (section 2.6): SEASON, QUICKPLAY, ONLINE, LAN, PROFILE, SPLIT_SCREEN, OPTIONS, CONTROLS, EXTRAS, QUIT, which is why the screenshots read `SAISON`, `JEU RAPIDE`, `EN LIGNE`, `RÉSEAU LOCAL`. The target list above is a different table (`MAIN_MENU_TARGETS`, by item index in the handler) and its pairing with the card names was not compared.

### 2.5 Screen flow in the original captures **[obs]**

`scratchpad/ref/walk_*`, `quick_*`, `nav_*`: bootup (Disney logo, `ui/bootup/bootup.gfx` and the Bink videos of `data/movies/bootup`), autosave notice (`SAUVEGARDE AUTOMATIQUE`), a loading screen with a tip, the title (`APPUIE SUR ENTRÉE POUR DÉMARRER`), the main menu (`MENU PRINCIPAL`; cards `SAISON`, `JEU RAPIDE`, `EN LIGNE`, ...), then either the season path (`CHOIX DE L'ÉPISODE`, `CHOIX ÉVÉNEMENT` with its briefing line `CRASHE 20 CONCURRENTS DANS CET ÉPISODE POUR DÉBLOQUER L'ÉVÉNEMENT BONUS`, `CHOIX VÉHICULE`) or the quick path (`CHOISIR LE MODE DE JEU` with `COURSE` and a difficulty, `CHOISIR LE CIRCUIT`, `CHOIX VÉHICULE`). The bottom prompt bar reads `ESC RETOUR`, `Retour/Entrée SÉLECT.`.

### 2.6 The 3D layers and their surfaces

Code: `ss-frontend/src/map.rs` (parser), `ss-sandbox/src/frontend3d.rs` (loader, camera, renderer, swaps), `ss-native` `--fe-layer <layer> [--fe-camera <viewpoint>] [--fe-frame <n>] [--car <car>]` (offscreen, `llvmpipe`). Check: `specs/checks/check_frontend_3d.py`. Renders: `scratchpad/Y3/out/`.

**[obs]** The exe builds the front-end world in `0x462100`: `UITweaks.params`, `Resident|UI/Frontend/Flash/Textures/Flash`, a `ReflectionMap`, `frontend.powerplays` (`frontendpowerplays.ark`: not read here); `0x4630f0` builds an environment object (`0x88bf20`) from `UI/Frontend/Models` + `timeofday_01`, then `FrontendMapV2.xml` (`0x570e40`). The model element reader is `0x458990`: `fileName` (prefixed `Resident|UI/Frontend/Models/`), `localOffset`, `localRotation`, `animAxis`, `animSpeed`, `arcAngle`, `oscillator`, then `TextureSwap` children (`target`, `replacement`, `id`; a `gfx` replacement is prefixed `Resident|UI/Frontend/Flash/`, a `bink` one `data|Movies/`), then nested `Model`s.

```mermaid
flowchart LR
  X["frontendmapv2.xml<br/>22 Layer"] --> L["Layer: world matrix,<br/>CameraViewPoint (pos + quaternion),<br/>Model tree, Placeholders, DynamicMenu"]
  L --> M["Model: ui/frontend/models/name.model + .textures<br/>world = local x parent x layer (row vectors)"]
  M --> S["TextureSwap<br/>gfx: Flash movie drawn on the surface<br/>bink: video frame on the surface"]
  L --> D["DynamicMenu: one template Model per list item<br/>at the slots left / selected / right"]
  D --> S
  C["cameras.xml FriendlyName -> Cameras/Data group:<br/>FieldOfView16To9"] --> V["camera = viewpoint + FoV"]
```

- **Map [obs]**: 22 layers, 4,002 models of 63 files, 22 viewpoints (15 names), 67 placeholders, 14 dynamic menus, 65 texture swaps (48 `gfx`: 17 `GLOW` and 31 `default`; 17 `bink`: 11 `MMBinkMovie`, 6 `movie`, all with the replacement `null`, so the video is chosen by the screen class). 62 of the 63 files have `ui/frontend/models/<lower case name>.model` and all 63 have `.textures` in `resident.ark`; `FE_Asset_LeadrBrd_Billboard` has no `.model` under that name (the leaderboard layers draw without it **[?]**). The models are r0108 meshes with their own `.shaderinst`, `.fxc`, `.shaders`, loaded by the same scene renderer as the level (`ss-scene`).
- **Composition [obs against a screenshot]**: world = `local * parent * layer` with row vectors, offset in row 3, `localRotation` carrying the scale. `FE_title_screen` seen from `TitleCamera` (viewpoint position and quaternion `X Y Z S` as basis rows, FoV `FieldOfView16To9` through decision C4, race view matrix including its mirrored right row) puts `SPLIT` above and left and `SECOND` below, with `ND` on the right, at the size and angle of `scratchpad/ref/walk_04_right.png`.
- **Camera [obs / inf]**: the viewpoints are the cameras' rest positions; the `Cameras/Data` group of a camera (`FixedToSubjectCamera`: `Offset`, `Orientation`, `FieldOfView16To9`, `Range`) is found by its `!directory:` header inside the text entries, not by name (`CarouselCamera` 65, `Carousel_SmallCamera` 60). **[inf]** that the camera looks from the viewpoint with that field of view, without the subject-relative offset or the `FrontendFreeCamBehavior` sway; the near and far planes (tweak variables `UI/Frontend/Cameras/RenderNearClip`...) are not read and the race values are used.
- **Cards [obs / inf]**: a `DynamicMenu` holds one template `Model` (`FE_Asset_MediaModule` with swaps `MediaModule_ScaleFormTexture_Dev` <- `FE_MediaModule03_Movie.gfx`, `ScaleFormTexture` <- Bink, `FE_selected_glow` <- `FE_Glow.gfx`) and a behaviour with 3 slot matrices (`left`, `selected`, `right`, `maxItemsOnLeft` 3, `maxItemsOnRight` 4). **[obs]** The three target names exist in the card's own bank. **[inf]** Placing item `i` at `selected`, the following ones at `right` and then repeated by the distance between `selected` and `right` (x, y), the preceding ones likewise from `left`: the exe's gap between cards is the tweak `UI/Frontend/Dynamic Menu/Media Module Gap` (default 0.35 in `.data`), its use was not traced. The render (`fe_fe_main_menu.png`) shows the selected card with its video at the left and three neighbours at the right, as in `walk_05_enter.png`; `SAISON`, `JEU RAPIDE`, `EN LIGNE`, `RÉSEAU LOCAL` come from the card movie driven through `SetActive`.
- **Videos per item [obs]**: the screen classes initialise static arrays of `(index, path)` records in `.data` (`check_frontend_3d.py` reads them): main menu `0xd0fda0` (next to the name table `0xd0fd00` and the help table `0xd0fd50`): `FE_MM_Generic` 1, 2, 3, 7, 8, 4, 5, 9, 6, 10 for the ten cards; sub-menu tables `0xd0f080` (2: 1, 2), `0xd0f710` (4: 2, 3, 5, 4 beside `TEXT_DECALS_VIEWER`, `TEXT_STATISTICS`, `TEXT_TUTORIAL`, `TEXT_Credits_NAME`), `0xd0f8ec` (3: 1, 2, 3 beside `TEXT_PUBLIC_RACE`, `TEXT_PRIVATE_RACE`, `TEXT_PC_VIEW_INVITES`); quick-play modes `0xd0f998` (Race, TimeTrial, Nemesis, Chopper_Survival, Chopper_Revenge, Eliminator); quick-play tracks `0xd10188` (15, `FE_QP_Track` 10, 8, 11, 9, 1, 2, 5, 4, 3, 12, 13, 6, 15, 14, 7) beside the 15 track names `0xd0f9f8` (`airport_test_03_A` ... `nem_warehouse_A`); event select `0xd0fa70` (15 `FE_EVS_Track` then `EpisodeStatic`); episodes `0xd0fbd0` (`Episode01..12`, then `EpisodeStatic`). **[inf]** That the n-th record of a video table belongs to the n-th record of the name table beside it (parallel arrays of one class initialiser); the three screenshots agree for the main menu. `FE_Locked.bik` is in no table (no pointer to it was found in the exe).
- **Selected and deselected [obs]**: `0x47e2c0` plays `PlaySelectedLoop` / `PlayDeselectedLoop` on a `default`-typed card, but on an `MMBinkMovie` card it sets the card's video by index (`0x456550`) when selected and attaches the shared `FE_MM_Static.bik` movie (`DAT_00d6f868`, `0x4565d0`) when not. The port feeds the selected card its `FE_MM_Generic<n>` frame and the others the noise frame (`--fe-frame`).
- **Vehicle select [obs / inf]**: layer `FE_vehicle_select`, `VehicleSelectCamera`, 15 top-level models and a placeholder named `car`. The car is `vehicles/frontend/bodies/<car>/<car>.model` (the exe formats `frontend/bodies/%s/%s.model`) placed at the matrix of `car` **[inf]**: the render shows it standing on the lit square of the podium, centred in the view.
- **The podium car, B5 [obs]**: the body's own bank (`vehicles/frontend/bodies/<car>/<car>.textures`, 3 KB) holds only the table; 21 of the textures the body asks for (Y3 reported 23; the same load counted 22 in this pass and 21 once the livery sampler was bound) are entries of `vehicles/generic/textures/generic.textures` (56 entries, one full-size and one 32 x 32 container), so the loader now searches the car's own bank, `vehicles/bodies/<car>/<car>.textures`, `<car>_whls.textures`, the generic bank and `fe_merged`: 0 missing textures (`check_frontend_live.py`). The black body was the unset paint and livery: the car scene is given what the race car gets (`visual::car_look`): the livery composed for race number 1 as `vehicle_diffuseMap`, palette entry 0, the rig's vehicle ambience and kicker, and the analytic paraboloid environment. The render shows the Musclecar_01 in blue and white with the number plate, red calipers and rim textures. **[?]** Which race number, palette entry and livery stages the exe gives the podium car was not traced (the original shows a Tornado numbered 99 with its own colours; the port shows the selected row with number 1); the Supercar_04 livery renders as grey camouflage whose source was not checked.
- **Lighting, B5 [obs] location, [?] values**: the exe's front-end environment object takes its light rig from `0x4630f0`, which passes the name `timeofday_01` and the directory `Resident(noassert)|UI/Frontend/Models` to `0x88bf20`; that constructor reaches the file-name format `%sLightRigs/%s/%s.params` (`0x88bf20` to `0x8276f0` to `0x851930` to `0x84d750`). The files are therefore `ui/frontend/models/lightrigs/timeofday_01/timeofday_01.{params,lights,fxc,shaders,shaderinst,textures}`, six entries of `resident.ark` under the models folder (the earlier search looked for `timeofday_01` as a rig of a level archive). The rig is dim and cold: sun rotation -0.3846, elevation 0.6591, diffuse ramp 0.04 to 0.5 (blue slightly above red and green), kicker 0.4 grey, vehicle ambience 0.125, sky 0.298, no sky file, light-scattering extinction 0.9977, `Post Process` file `PostProcess.params`. `ss-sandbox` loads it with `Rig::from_params` and runs the race lighting stage on the layer (`Loader::with_light`, no shadow, no scattering). **[?]** Two values are chosen by eye because nothing located them: `sslighting_reflectionConstants.x` is 20 (with the race value 1 the floor and the back of the cards turn white; the shared value is the `k` of the baked light packing, docs/40 section 5) and the exposure is fixed at 0.5 (the adaptive one scales the mostly black picture up by 4); `SS_FE_K` and `SS_FE_EXPOSURE` override them. The lit picture is darker than the original on the title (no reflection map, no bloom, no flare, no post chain).
- **Animation, B5 [obs]**: the runtime model constructor `0x45c610` copies `animAxis`, `animSpeed`, `oscillator`, `arcAngle` from the map model (`+0x15c`, `+0x160`, `+0x164`, `+0x168`) to `+0x98`, `+0x9c`, `+0xa0`, `+0xa4`, and the update `0x45bdd0` (argument: the frame time in seconds) advances a phase `+0xac` by `animSpeed * dt * 30`. A spinning model wraps the phase at 2 pi and uses it as the angle; an oscillating one wraps at `4 * arcAngle` (degrees to radians 0.017453) and swings by `arcAngle * sin(2 pi * phase / (4 * arcAngle) - pi/2)`. Axis 1, 2 and the other value call the rotation builders `0x577190`, `0x577200`, `0x577360` on the working matrix at `+0x118`, whose translation row stays the base one. In the map 3,922 models carry an axis from 1 to 3: 3,921 spinning `FE_glass_*` shards (speeds 0.0008 to 0.02, that is 0.025 to 0.6 rad/s) and one oscillator, the `selected` poster of `FE_Asset_EpisodeSelectPoster` (arc 1.5). The port evaluates the angle in closed form from the menu clock (`frontend3d::pose`) and builds the y and z matrices in the pattern of the x one **[inf]**; the product order (rotation applied before the local matrix) is **[inf]**, and children of an animated model do not follow it.
- **Glass shards, B5 [obs] cause, [?] pass**: the shards' draws carry the pass key `a54b25b6` (`ss_water`), for which the exe has no render-state setter (docs/35), so the scene builder skipped all 220 of them on the title. Mapped to the forward `alpha` pass (scene flag `water_pass`, opt-in, so the levels are unchanged) they appear with the placement and the spin of the capture, but pale grey: the water shader's refraction source is not bound **[?]** (`SS_FE_WATER` = `alpha`, `decal_add`, `opaque`, `none`).
- **Live path, B5**: `ss-native --menu` draws the layer of the current stage behind the Flash menus (`frontend3d::Backdrop`, `MenuLayer::attach_backdrop/prepare/draw`): title `FE_title_screen`, main menu `FE_main_menu`, mode and circuit lists `FE_quick_play`, vehicle `FE_vehicle_select` (the selected car), season lists `FE_episode_select` and `FE_event_select`, settings `FE_options`. A layer is loaded on the first visit (models, banks and translated shaders are shared: the shared bank was parsed once per instance, 183 times on the main menu, and that was the 29 to 31 s; the same load is now 1.8 s on an RTX 3070 Ti through DX12, 0.2 to 7 s per layer in the walk), and kept. On a change of layer the camera glides from the previous viewpoint to the new one in 1 s (position, orthonormalised rows, field of view; the duration is **[inf]**), the main-menu cards slide to their new slots in 0.25 s as the selection moves (the card faces are refilled in place through `Scene::overwrite_texture`), the main menu's flat cards are not drawn (only its prompt bar), and the vehicle layer is rebuilt for each car (one vehicle layer is kept; a change of car stalls for the load, 2 to 7 s). `SS_FE_FLAT=1` keeps the earlier flat menu. `ss-native --menu-shots <dir> [--menu-keys enter,right,...] [--fe-frame <frames per step>] [--size WxH]` draws the same session offscreen on the chosen adapter and writes `menu_NN.png` after the start and after each key; the window path (`ss-native --menu`, RTX 3070 Ti, DX12, 1280 x 720) ran 150 frames on the title layer at 29.3 frames per second under the 30 Hz cap **[obs]** (no key was sent to the window; the later layers were drawn through `--menu-shots`, which shares the draw calls).
- **Against the original, B5 (captures `scratchpad/B5/ref/cap_{title,main,vehicle}.png`, one run of the original, closed afterwards; ours `scratchpad/B5/fin/`)**: title: the logo has the same size, angle and place; the original adds the orange streak, the lens flare, the highlights on `ND` and the shards in front of the letters. Main menu: the selected card is at the same place and size (centre at 0.51 of the width in the original, 0.52 here), the three cards to its right in the same steps; the original has the dark glossy floor with the reflection of the cards, the fire and smoke, and richer shards. Vehicle: the original car is about twice as large in the frame (the camera is closer or narrower) and has the stats panel and thumbnails (Flash, not drawn here); the podium floor is the same dark patterned surface. **[?]** The vehicle camera: the viewpoint is the rest pose, and the exe's follow-up (subject-relative offset, `FrontendFreeCamBehavior`) is not read.
- **What is still not drawn**: the fire and smoke particles of the main menu, the floor reflection (`ReflectionMap`, `UITweaks.params` `Render/Reflection`), the lens flare and streak sprites, shadows, the post-process of `PostProcessDB.params`, the video frames beyond frame 0 on the cards (the selected card shows its first frame; the Bink decoder is sequential and its frames are not cached), the motion of the other layers' cameras within a screen.

## 3. The movies and what drives them

| Movie (`ui/...`) | Stage | Driven by (names in the movie) | Port |
|---|---|---|---|
| `frontend/flash/fe_pressstart_overlay.gfx` | 1280 x 720, 30 fps | `SetActive(bool)`: label `on` (fade in, 12 frames) or `fadeout`; static text `TEXT_PRESS_START` | `screens::Title` |
| `frontend/flash/fe_mediamodule03_movie.gfx` | 256 x 256, 60 fps | `TransIn()`, `TransOut()`, `SetActive(text, active)` (sets `mc_MMText...txt.text`, `textAutoSize shrink`), `SetNew(flag)` (`TEXT_NEW`); FSCommands `TransInDone`, `TransOutDone`; one instance per card | `screens::MainMenu` |
| `commonui/prompt_bar.gfx` | 1280 x 720, 30 fps | no named function; frame labels `On` / `Off` on `main`, `ScrollOn` / `ScrollOff` / `MessageOn` on `main.bar_mc`; texts `title_mc.helpText1_txt` (screen name), `help_mc.helpText1_txt` (help line), `buttonA_mc` / `buttonB_mc` (`text_txt`, `icon_mc` with frame `PC_GenKey` and `keyText_txt`); FSCommands `PBTransitionInFinished` / `OutFinished`, `FadeInSaveIcon` | `screens::PromptBar` |

**[obs]** The exe drives the prompt bar through variables, not functions: the object at `DAT_00d66b40` has a `SetVariable(id, name, value)` at vtable `+4` (`PB_RepeatHelpText`, `PB_HelpText`, `PB_ButtonText`, `PB_Buttons`), a call `0x4dade0("TEXT_SELECT;TEXT_BACK;;;")` sets the five button captions and `0x4d9c90(mask)` the visible buttons (mask 3 = two buttons). The port sets the text fields by path instead. **[obs]** The static texts of the movies are the keys themselves (`TEXT_PRESS_START`, `TEXT_NEW`, `TEXT_SCREEN_NAME`): the engine's translator replaces them, which `Movie::set_localizer` reproduces at draw time.

**[obs]** Card kinds: the configuration object tests the item's type against `default` and `MMBinkMovie`: a Bink card plays `PlaySelectedLoop` / `PlayDeselectedLoop` on its video object instead of `SetActive` (`0x47e2c0`). The ten `data/movies/screens/mainmenu/FE_MM_Generic*.bik` files are those videos.

## 4. Strings: the `DICT` offset rule (solved)

```text
+0x00  "DICT" | u32 8192 | u32 seed 0xf5e9b889 | u32 19 | u32 2144 | n + 1 = 2,145 slots of 12 bytes from +0x14 | NUL | string pool
slot   u32 hash | u32 off | u32 0
hash   Bob Jenkins' lookup2 of the lower-cased key, golden ratio 0x9e3779b9, init = seed        (exe 0xa180b0, key lower-casing 0xa15ac0)
value  file position = (file position of the slot's `off` field) + off + 1  =  0x19 + 12 * slot + off   (NUL-terminated UTF-8)
```

**[obs]** The slot's `off` is **self-relative**: it counts from the address of the field itself, which is why it did not index the pool linearly (docs/43 section 3 said so; correction below). The exe's lookup (`0xa15bf0` then `0xa151d0`) hashes the key, probes the table with `hash % size` and linear probing, and returns the stored pointer; the loader turns each self-relative offset into a pointer. When the lookup fails or the string is empty the exe copies the key itself (`strcpy_s` of the key into a thread-local buffer), so `Dict::text` returns the key.

How it was found: the untranslated table (`879ad671`) stores the keys themselves as values, so each slot could be paired with a known string; the offset differences between consecutive keys equal the string length minus 12, the size of a slot. Verified on the French table: 1,787 occupied slots, all inside the file and valid UTF-8 (94 empty), and the known strings of the screenshots: `TEXT_BACK` `RETOUR`, `TEXT_SELECT` `SÉLECT.`, `TEXT_MAIN_MENU` `MENU PRINCIPAL`, `TEXT_SEASON_HELP` `DEVENEZ UN CONCURRENT DE L'ÉMISSION TÉLÉVISUELLE SPLIT/SECOND.`, `TEXT_LAP` `TR`, `TEXT_POSITION_{1..4}_SUFFIX` `ER E E E`, `TEXT_DRIFT` `DÉRAPAGE`. Same 1,787 slots in the seven files:

| File (`_unnamed/`) | Language | Check strings |
|---|---|---|
| `9ffa88c5.txt` | French (`LANG=2` of this install) | `RETOUR`, `SÉLECT.` |
| `69b0ab81.txt` | English (default `LANG=1`) | `BACK`, `SELECT`, `PRESS ENTER TO START` |
| `0bbc887d.txt` | Spanish | `VOLVER`, `SELECCIÓN` |
| `332da382.txt` | German | `ZURÜCK`, `AUSWÄHLEN` |
| `5bc9e3ea.txt` | Italian | `TORNA`, `SELEZIONA` |
| `1c505fd5.txt` | default table: empty values, English fallbacks | |
| `879ad671.txt` | key table: every value is its key | |

The numbering of `LANG` beyond 1 and 2 (3 Spanish, 4 German, 5 Italian in `Language::from_lang`) is **[inf]**. `ss_frontend::screens::hud_labels` now builds the HUD `Labels` from the table; `Labels::french()` stays as the offline fallback.

## 5. Bitmaps

**[obs]** A movie's `ExternalImage` names `<stem>.tga`; the texture bank holds `<stem>_DXT5`, `_DXT1` or `_RAW` (SXET tail names): stripping the suffix and comparing in lower case resolves **425 of the 525** external images of the 33 front-end movies, `prompt_bar`, the boot and in-game movies. Of these 425, 388 live in banks whose images are **embedded** (plain containers; `8ffc02ac` holds 132, `b51ef6db` 56, 80 small ones hold 1 to 38 each) and 37 live in **doubled** containers (`2b22bbe5`, `773cf831`, `1f6c2d04`) whose embedded images are 1 x 1 stubs: **all 425 now have pixels** (section 5.1); 100 (60 distinct names) are in no resident bank (section 5.2). `ss_frontend::Bank` decodes embedded and streamed images (BC1, BC3, A8R8G8B8; DXT4 is un-premultiplied) and `ss_hud::Movie::attach_bitmaps` binds them to the movie's bitmap ids; the fill matrix of the movie maps bitmap pixels to twips, so `inverse(view * matrix)` samples the image directly. `Assets::load` loads seven banks (`ss_frontend::screens::path`: flash, demo, HUD, InGame1 to 3, vehicleselect; 298 images); the others can be added by path (`screens::load_bank`).

### 5.1 The full-size images: the `.streamtex` entry next to the bank **[obs]**

The "doubled" container of `ui/hud/textures/hud.textures` (232 entries: 116 stubs and 116 entries with the real sizes, entry `j` and `j + 116` sharing the hash) is half of a pair: the pixels of the real-size entries are in **another `resident.ark` entry whose path is the bank path with `.textures` replaced by `.streamtex`**: `ui/hud/textures/hud.streamtex` (hash `1481c1cc`, 2,939,856 bytes, extracted as `_unnamed/1481c1cc.bin`). It is `u32 size | DDS` repeated to the end of the file, 116 images, in the order of entries `n/2 .. n` (format, width, height and mip count agree for all 116). The earlier searches (docs/43, first version of this section) had the file and discarded it: it was one of the "87 resident DDS `.bin`", looked at by its first image and by size, never as a concatenation, and no name of it was tried.

```mermaid
flowchart LR
  UI["0x79aa70 in-game UI set-up<br/>(dir, name) = ('UI/HUD/Textures', 'Hud')<br/>('UI/InGame/Textures', 'InGame1..3')"] --> C["0xb1c4b0 bank constructor"]
  C --> O["0xb1c190: 'Resident(noassert)|' + dir/name + '.streamtex'<br/>open (0x402260), size via vcall +0x1c"]
  O --> S["stream-texture object 0x38 B (0x48aa70)<br/>descriptors from the .textures container (0x48aac0)<br/>size rounded up to 128 B"]
  S --> L["0xb1c380 on first use: DataStream::cLoaderJobPooled<br/>(0xabe570, 0xabe2e0, queue 0xa146a0) reads the file"]
  T[".textures: 232 entries<br/>j: stub 1x1 (embedded) | j+n/2: real size"] --> S
  L --> G["images n/2..n in file order"]
```

- **Loader (Ghidra, addresses of the exe)**: `0x79aa70` builds the in-game UI and creates its banks as `(directory, name, slot)` records passed to `0xb1c4b0`: `UI/InGame/Textures` + `InGame1`, `InGame2`, `InGame3` (slots 5, 6, 7), `UI/HUD/Textures` + `Hud` (slot 3), `UI\InGame\CarUnlock\%s\Textures` (slots 10 and 11); the container itself is requested by `0x533d50` (`Resident|UI\InGame\Textures\InGame`). `0xb1c190` formats `%s(noassert)|%s/%s.streamtex` (`0xc6f804`) with the `Resident` archive prefix, opens it with `0x402260` and asks the size by the virtual method at `+0x1c`; only if the file exists and is not empty does it create the 0x38-byte stream-texture resource (`0x48aa70`), read the descriptors of the container (`0x48aac0`) and store the 128-byte-aligned size at `+0x10`; `0xb1c380` posts the read as a `DataStream::cLoaderJobPooled` the first time the bank is needed. Same pattern elsewhere: `%s(noassert)|%s/%s/%s.streamtex` and `.model.stream` (`0xba59f4`, `0x424160` / `0x4244a0`: models, directory / name / name), `%s|%s.streamtex` (`0xc191b0`, sector loader `0x7c6140`: the level `.stream.ark`) and `%s.%03d` (`0x7c3d60`).
- **Names found**: `ui/ingame/textures/ingame1.textures` is `36d94ac6` (stream `ce234659`), `ingame2` is `2b22bbe5` (`6307f91a`), `ingame3` is `1f6c2d04` (`f7ecabdb`), `ui/ingame/vehicleselect/textures/vehicleselect.textures` is `773cf831` (`9a35464e`): the three "unnamed doubled banks" of the first survey. **[obs]** `ui/ingame/textures/ingame.textures` (`89f63bd5`), `flash`, `commonui`, `bootup` and the other plain banks have no `.streamtex`.
- **All 87 resident doubled containers**: halves share hashes in 87 of 87, and the resident `bin` entries that are `u32 size | DDS` repeated are exactly 87 (889 images, 191,020,524 bytes): one `.streamtex` per doubled container. For the 47 containers whose path is known the entry is found by the rule and its images equal entries `n/2 .. n` in (format, size, mips) (47 of 47); the 40 unnamed ones (car texture sets of identical shape) cannot be paired with their file without the path. The level containers use the other pairing (interleaved entries and the `.stream.ark`, docs/23 section 5.2).
- **Result**: the HUD bank holds 116 decoded images; 86 bitmaps are bound in `dialsinfo`, `dialspower` and `hud.gfx`; `Assets::load` binds 298 images (was 171). `ss-sandbox`'s `HudLayer` loads the HUD bank through the same function. Check: `specs/checks/check_texture_banks.py`; test `the_streamtex_files_give_the_doubled_banks_their_full_images`.

### 5.2 The 100 external images in no bank **[obs]** names, **[inf]** cause

None of the 100 references (60 distinct stems) appears in any `.textures` name tail of the install (resident and the eleven level archives), in the stream entries, in a movie or in `data/ui` (three XML timelines): none of the 60 stems occurs in the exe either (case-insensitive byte search), so no string formats them. They are the pictures that the front-end shows **outside** the Flash movie: `FE_MMStatic1..16` (15 references, `fe_episode_select_poster`), `FE_MediaModule_Static1_2..5` (the `_1` is in `ingame2`), `FE_EpisodePoster_*` and `FE_EpisodeSelect*` backers, `FE_LeaderboardsMenuBar(Sel)`, `FE_Options_*`, `FE_SM_*`, `FE_TrackPoster_Set1/2`, `FE_Event_Trks`, `FE_EventImage_*`, `FE_SelectRing01..05`, `FE_VehSelectCarUnlock1/2`: the posters and billboards of the 3D page layers (section 2.6), whose surface is a Flash movie drawn into a render target (`gfx` swap) or a Bink video (`bink` swap) **[obs]** for the surfaces, **[inf]** for these pictures; the console button glyphs (`Button_PS3_*`, `Button_XBox_*`, `msg_button_*`, `Button_Y`, `Button_Triangle`) which the engine picks by pad type; `RaceResults_*`, `FE_Loading_Bar`, `NetworkBusy_Bolt`, `FE_NextTimeBanner`, `SS_Demo_*` (demo-only). Another 13 stems of the unnamed movie `b9b4a81d` (`HUD_infobar_frame`, `HUD_powerbar_stage1_full`...) are an older HUD layout that no code references. `hud.gfx` itself is missing one image (`HUD_message_interlacing`) of its 56.

**[?]** The hash of an SXET entry is neither `h*31`, CRC-32, lookup2 (seed of the DICT header), FNV nor djb2 of the name with or without the suffix, in any case; it is not needed here because the tails give the names.

**[obs, Y3]** The 100 references are in 26 movies; 16 of them are the `replacement` of a `gfx` swap (the poster and billboard movies) and the others are loaded by the screens by name. By the pattern of the name **[inf]** (the exe has no string for any of them): 36 references (20 stems) are static-noise frames (`FE_MMStatic1..16`, `FE_MediaModule_Static1_2..5`, `FE_episodePoster_Static`), which matches the noise video `FE_MM_Static.bik` (256 x 256, ~450 frames) that the exe attaches to every deselected card; 6 are console glyphs and the loading bar (`button_triangle`, `button_y`, `Msg_Button_PS3_X`, `Msg_Button_Xbox_A`, `networkbusy_bolt`, `FE_Loading_Bar`); 5 are track pictures (`FE_trackPoster_set1/2`, `FE_event_Trks`, `FE_eventImage_docks1`), whose counterparts are the `FE_QP_Track` / `FE_EVS_Track` videos; the other 53 (30 stems: `FE_episodeSelectBkgd`, `FE_leaderboardsMenuBar`, `FE_Options_*`, `RaceResults_*`...) are backgrounds and bars whose source is not found: no video table or swap names them **[?]**. The fully listed counts are in `check_frontend_3d.py`; nothing here was drawn for them, the movies leave those fills empty.

### 5.3 What the original shows and the offscreen renders

`ss-frontend/examples/race_hud` (HUD) and `render_menu` (title, main menu) on `llvmpipe`/CPU, no window. HUD at 2560 x 1600 on a flat background against `scratchpad/ref/f_001.png`: the position and lap blocks now have their **brackets** (`Dials_Info_Brackets`, 128 x 128) and the dark interlaced backer, the red and cyan glows and the figures keep their earlier placement; the **power ring** is drawn with its real segment art (cyan `LargeSegment` plates, the thin green and grey arcs, the outer tick ring), which the original shows only as faint arcs under the car at zero power: with the feed `power = 0` the ring still draws every lit segment **[?]** (the movie's initial state, no `SetPowerLevel` call has hidden them), and its placement is the infobar's, not the ring's own **[inf]**. Title: only the press-start line (`APPUIE SUR ENTRÉE POUR DÉMARRER`) because the logo, the shards and the backdrop are the 3D layer; main menu: the five cards are the Flash glow of the media module without the 3D card body and its video, the labels (`SAISON`, `JEU RAPIDE`...), `MENU PRINCIPAL`, the help line and the prompt bar (`ESC RETOUR`, `ENTER SÉLECT.`) are in place; the key cap glyphs of the prompt bar are among the 100 missing images.

### 5.4 Bink videos **[obs]**

The install has **94 `.bik` files** under `data/movies` (2.44 GB, 57,446 frames), all **Bink 1 revision `i`** (`BIKi`), no alpha, no grey flag, 0 to 7 audio tracks (DCT-coded, 44.1 kHz except the four tutorial shots at 48 kHz, `0x7000` stereo or `0x5000` mono; docs/42 section 10):

| Group (`data/movies/...`) | Files | Size | Used by (exe) |
|---|---|---|---|
| `screens/mainmenu/fe_mm_generic1..10`, `screens/all/fe_mm_static`, `fe_placeholder` | 12 | 256 x 256, 29.97 fps, ~450 frames, no audio | `CMMBinkMovie` (main-menu cards; `0x4788f0`, `0x469670`), static noise looped through `0x4565d0` into a 256 x 256 texture (`DAT_00d6f86c`) **[inf]** |
| `screens/quickplay/fe_qp_track1..15` (320 x 256), `fe_eliminator`, `fe_chopper_*`, `fe_nemesis`, `fe_race`, `fe_timetrial`, `fe_locked` | 22 | 256 or 320 x 256, 450 frames (600 for the modes) | quick-play cards (mode and track pictures) |
| `screens/eventselect/fe_evs_track1..15`, `screens/episodeselect/episode01..12`, `episodestatic` | 28 | 640 x 352 (360), 30 fps | event and episode select |
| `season/comingup/CU_Episode1..12`, `season/nexttime/NT_Episode2..12` (`%d` formats `0x47d190`, `0x416eb0`), `season/EndSequence` | 24 | 1280 x 720, 640 to 1816 frames, 5 to 7 audio tracks | season movies |
| `bootup/intro` (`0x4185d0`), `bootup/disbr`, `demo/ss_demoteaser`, `ss_demotutorial`, `tutorials/gametutorial/shot_1..4` | 8 | 1280 x 720 | boot, demo, tutorial |

- **Cards, not cut-scenes, are the front-end use**: 62 of the 94 are 256 to 640 pixels wide texture sources for the menu cards; the 1280 x 720 ones are full-screen. The cards are fed by `Blink::cMovie` (`0x57b720`): `BinkOpen` (`0x57acd0`) with flags `0x400` (+ `0x4000000` from memory, `0x2000`, `0x100000`, `0x1000000` I/O size) and up to 10 retries ("Failed to open Bink movie"), `BinkSetSoundTrack`, then **`BinkRegisterFrameBuffers`**: the engine allocates the planes itself (`0x57bde0`, a 0x88-byte plane set, widths and heights checked as multiples of 16), so no `BinkCopyToBuffer` and no CPU colour conversion: the Y, Cr, Cb planes are textures and the conversion is a shader **[inf]**. The imports are `BinkSetSoundSystem`, `OpenWaveOut`, `SetMixBinVolumes`, `RegisterFrameBuffers`, `GetFrameBuffersInfo`, `GetError`, `Open`, `SetSoundTrack`, `SetIOSize`, `Pause`, `Goto`, `ShouldSkip`, `NextFrame`, `DoFrame`, `Wait`, `Close` (`binkw32.dll`, 171 KB, never run). Which video each surface shows is in section 2.6: the `bink` swaps name no file (`null`) and the screen classes' tables do; which Flash image name a video replaces inside a movie is still **[?]** (section 5.2).
- **Container and decoder in Rust**: `ss_gfx_formats::bink` (header, audio tracks, frame table, packets) and `bink_video` (revision `h` and `i` video, YUV 4:2:0), docs/28 section 2.7. `ss-hud/examples/bink_frames` writes PNG frames; the decoded cards are the trailer footage the original shows on its menu cards (explosions, the airport, cars), at the right colours.
- **Cards in 3D [obs]**: the decoded frame of the item's video is uploaded as the card's `ScaleFormTexture` (`ss_sandbox::frontend3d`, `--fe-frame`); the YUV to RGB conversion is the CPU one of `Frame::to_rgba` (the exe's shader constants were not read **[inf]**). The renders show the video at the right colours.
- **Audio [obs]**: `ss_audio_formats::BinkAudio` decodes the DCT tracks (flag `0x1000`; `0x7000` stereo, `0x5000` mono; all 146 shipped tracks): frame length 2048, overlap 128, 25 bands, quantiser `exp(0.15289 i) * root`, coefficients in runs of 8 to 64 with a 4-bit width, DCT-III, linear cross-fade of the overlap. The bit layout (least significant bit first, 2 bits skipped at the start of a block, floats of 5 + 23 + 1 bits) was read from the data; the output equals FFmpeg's `binkaudio_dct` on `bootup/intro.bik` track 0 (stereo) and track 2 (mono) to float rounding (largest difference 2.7e-7 and 7.8e-8 on peaks of 0.71 and 0.22, 264,600 samples per channel). The DCT is an FFT since I24 and `ss_audio::movie::MovieSound` plays a track from its own audio clock (docs/42 section 10). **[?]** The RDFT variant (no shipped file), which of the 5 to 7 tracks of a movie the exe selects (`BinkSetSoundTrack` argument not read), the mixing into FMOD and the wiring of the PCM to an output device: not done. `ss-gfx-formats` stays I/O-free; `ss-audio-formats/examples/bink_pcm` writes the PCM of a track.
- **Not done**: alpha videos (none shipped), revisions `b`, `f`, `g`.

## 6. Renderer additions

| Change | Where | Effect |
|---|---|---|
| `_width`, `_height` of a clip | `ss-gfx-vm` `clip.rs`, `MovieDef.bounds` | union of the character bounds of the visible children, scaled and translated (rotation and skew ignored **[inf]**); `hud.gfx` reads `textMask._width + 50` |
| `TextField.textWidth` / `textHeight` | `Host::text_metrics` (default `None`), `Metrics` in `Recorder` | `ss-hud` installs a closure over the movie's fonts: sum of the `DefineFont3` advances at the field's size; the movie lays out its own backers with it (`SetActive` shrink) |
| colour transform without multiply terms | `def.rs` `alpha_percent` | SWF `HasMultTerms = 0` means 256, so a placement that carries only an add term (or nothing) returns the clip's `_alpha` to 100; before this the press-start text stayed at alpha 0 after the frame-13 reset |
| bitmap fills | `ss-hud` `Paint::Bitmap` (nearest or bilinear, clamp or repeat) | 1,466 external image references can now be bound |
| `TEXT_*` localiser | `Movie::set_localizer` | replaces a text that is a key when it is drawn |
| `FontLib::draw_text` | `ss-hud` | one line in a library font; used by the list and settings pages |

**Comparison with the originals** (qualitative, `scratchpad/P17/*.png`, 1920 x 1080 and 1280 x 720): title: the press-start line sits at 0.86 of the height in both, same text, cyan glow; the logo and shards are the 3D layer **[not drawn]**. Main menu: `MENU PRINCIPAL`, the help line and the two buttons are positioned as in the original (bottom third, left title, buttons right); the key caps carry `ESC` / `ENTER` where the original shows `ESC` / `Retour/Entrée`; the card carousel is a flat approximation (the original projects the cards on polygons and plays a Bink video in each; the cards here show the movie's own frame and gradient). Cost on the CPU at 1280 x 720 in release: 5 to 12 ms per frame, 33 ms for the carousel (filters); the canvas is rebuilt every frame (ceiling, as in docs/43).

## 7. Settings

### 7.1 Why a native model and not the original movies

The original `cOptions` / `cConfigureControlsPC` movies exist (`fe_options_*`, `fe_configure_controls_*`) but they are driven by typed commands and a 12-action control list (`TEXT_WIN32_ACTION_*`) that were not read, and they cannot express an adapter list, arbitrary display rates, unknown pads or touch options. The port therefore keeps the logic as data (`SettingsScreen`: rows, cursor, keys; headless-testable, identical on native and wasm) and draws it with the original font on the same canvas and prompt bar as the other menus, so it looks like the rest of the front-end. No `egui`.

```mermaid
flowchart LR
  ST["Storage trait<br/>file / localStorage / memory"] -->|"text"| SET["Settings::parse<br/>tolerant, warnings"]
  SET --> SCR["SettingsScreen<br/>rows, keys, learn"]
  ENV["Env: caps, adapters,<br/>resolutions, pads"] --> SCR
  RAW["RawEvent<br/>pad, code, value"] --> SCR
  RAW --> TR["PadTracker + Profile"] --> DR["Drive / Nav"]
  DR -->|"PadEvent"| GAME["EventInput (unchanged)"]
  SCR -->|"save on change"| ST
```

### 7.2 The file `split-second-port.ini`

Separate from the original `config_ss.cfg` (65 bytes, binary, read at start) and from the profiles `Documents/Disney Interactive Studios/Split Second/_<hex>.sav`, neither of which this code reads or writes; `FileStorage::store` refuses any path containing `disney interactive studios`. Location: `$SS_CONFIG`, else `$XDG_CONFIG_HOME` / `%APPDATA%` / `$HOME/.config` plus `split-second-port/`; the web build uses `ss_web::settings::LocalStorage` over `localStorage` (key = the file name) on the page and `PostStorage` in the worker, which has no `localStorage`: it holds the text the page gave it at start and posts every store back as a `settings` message, which the page writes (docs/45 section 10). **[obs]** Neither can panic: a blocked `localStorage` is `Err` on store and `None` on load (the settings then stay at the defaults). UTF-8 text, `[section]` or `[section "name"]`, `key = value`, `#` comments; unknown sections and keys are ignored and bad values keep the default with a warning, so a damaged file never blocks start-up.

```text
[meta]    format = 1
[display] fullscreen = false | width = 1280 | height = 720        (0 x 0 = the window's own size)
          rate = original | match | uncapped | <Hz>               ss_display::RateSetting::parse   (C9, default original = 30)
          adapter = auto | <index> | <name substring>             ss_display::Pref::parse          (C10)
[touch]   mode = auto | on | off | scale = 0.5..2.0 | opacity = 0.1..1.0 | left_handed | haptics = false   (C8)
[pad "045e:028e"]   vendor:product in hex, or name:<lower-case name>
          name = ... | bind.<action> = btn:N | axis:N:+|-[:rest] | key:NAME, ...   (alternatives, strongest wins)
```

Actions: `throttle brake steer_left steer_right handbrake rewind respawn look_back pause menu_up menu_down menu_left menu_right menu_accept menu_back`. An axis binding counts away from its `rest` value (a raw trigger idles at -1), clamps to 0..1, and has no dead zone (the original applies none); a button or axis is pressed above 0.5 (the original's digital threshold).

### 7.3 Pads and the learn mode (C7)

Every pad starts with `Profile::default_standard()` over the standard-layout codes (the mapping the sandbox reads today). `ss-pad` now also emits `RawEvent`s with the device's own code (`raw_event`) and standard-code events (`std_events`) and reports `PadInfo` (name, vendor, product, whether gilrs has a layout; `info`). A pad gilrs has no layout for (gilrs `MappingSource::None`: its buttons were previously dropped as `Button::Unknown`) or one with a learned profile is a **custom** pad: `ss-native/src/pads.rs` `PadRouter` withholds its standard `PadEvent`s, feeds its raw events through its profile and writes `Drive` (steer, throttle, brake, handbrake, rewind, respawn, look back, pause) back as the `PadEvent`s of a standard pad, so `EventInput`, `Pad::to_di` and the sandbox are unchanged. The settings screen lists the pads (`unknown layout: rebind it`), and `Rebind every action` runs a `Learner`: one action after the other, the first control moved past 0.6 of travel from its first reported value (rest) is bound, a control still held cannot bind the next action, Enter skips an action, Esc cancels, the keyboard can be learned too. Reset removes the profile.

### 7.4 Tests

`cargo test -p ss-settings` (20): defaults are the original, round trip of every field, broken input, config folder rules, file storage and the refusal of the save folder, default profile, learn mode (rest -1 trigger, small travel ignored, held control, other device, skip), negative axis, keyboard sources, drive and menu edges, rate cycling through `offered_rates` with a 143.9 Hz monitor, adapter / resolution / fullscreen, touch clamps, rebinding an unknown wheel and saving, back navigation. `cargo test -p ss-pad` (7), `-p ss-native` (the learned wheel drives through its profile), `-p ss-frontend` (10 unit + 6 on the real data), `-p ss-sandbox --test menu` (the lists from the archive, GPU overlay on `llvmpipe`, a race selection).

## 8. The menu flow in the sandbox

`ss-native --menu --game-dir <folder>` (or `SS_GAME_DIR`): title (Enter), main menu (arrows, Enter; items quick play, options, quit), quick play: `TEXT_CHOOSE_GAMEMODE` (the game mode list: race), `TEXT_CHOOSE_TRACK` (the five levels of docs/34), `TEXT_PLAYER_X_SELECT_VEHICLE` (the 84 cars of `vehicles/vehicledatabase.xml` in `CarSelectOrder`), then the level and car are loaded with the existing `Session` / `Visual` and the race starts (`load_game` in `main.rs` is the former inline code). Keys: arrows or WASD, Enter or Space accept, Esc back; pads through the router (default menu actions). Language: `SS_LANG` (1 English, 2 French...). Settings are read at start, headless `--png` and `--replay` runs included (`display.rate` and `display.adapter` unless a flag or `SS_ADAPTER` is given; `fullscreen`, `width`, `height` at window creation) and saved when the settings screen is left with changes. The menu canvas is 1280 x 720 and the overlay pass scales it to the window (no aspect correction). `ss_frontend::flow::Flow` is the pure state machine (tests: the walk to the race, back unwinding, settings, quit).

`cargo run -p ss-frontend --example menu_flow -- out/resident out/p17 2` writes a PNG per step without a GPU.

## 9. Not verified / open **[?]**

- The 3D layers beyond section 2.6: particles, the floor reflection, flare and post chain, the value of the baked-light constant and the exposure, the shards' shading, the vehicle camera framing, card videos beyond frame 0, the other layers' screens (only the title, the main menu, quick play and the vehicle screen were looked at), the later layers in the window path (drawn offscreen with `--menu-shots`).
- The producer of the 10-byte input record and the keyboard defaults of the menu rows; the original options and controls screens.
- The source of the 53 backgrounds among the 100 external images (section 5.2), the Bink track the exe selects and the audio output (section 5.4); the other small `FE_*` banks are not loaded by default.
- `Language::from_lang` beyond 1 and 2; the settings screen strings are English literals (only the title uses the table).
- The window path was run on `llvmpipe` for 90 frames (no crash, 4 fps in debug); no real display, no real pad, no wheel, no touch device; the settings screen runs in `ss-web` (docs/45 section 10) but not on a real display with a real pad.
- Rate, adapter, fullscreen and resolution take effect at the next start, not live.
- **[obs]** The touch options `mode`, `scale`, `opacity`, `left_handed` and `haptics` are read from the stored settings by the `ss-web` overlay (docs/45 section 10); `scale` and `left_handed` live in `ss_engine::LayoutOptions`. **[obs]** `left_handed` was driven in Windows Chrome (saved through the settings screen, the overlay mirrored: a touch at the old button A spot reads no button, at the mirrored spot `buttons=0x1`); `scale` and `opacity` are only unit-tested / not observed in a browser. **[?]** `haptics` calls `navigator.vibrate` behind a `'vibrate' in navigator` guard (present in desktop Chrome, `true`); no phone was available, so no vibration was felt or measured. The web settings screen shows no pad rows (the Gamepad API pads are not routed to the learn mode) and its resolution and fullscreen rows do nothing in a page (the canvas follows the window).
- `hud_labels(&Dict)` exists, but the sandbox HUD still builds its labels from `Labels::french()` (wiring it touches `visual.rs`).
- `tools/ghidra/FindVcalls.java` matches `call [reg + disp]` only and misses the usual `mov reg, [reg + disp]; call reg` form: use the `insns` table of `analysis.sqlite` for virtual calls.

## 10. Corrections to earlier documents

- docs/43 section 3 ("the meaning of the entry's offset field is not solved") and section 4 ("bitmaps [?]", "`textWidth` returns 0") are superseded by sections 4 to 6 here; the DICT has 2,145 slots, 1,787 occupied, not "2,144 entries".
- docs/31 section 8 and docs/43 section 6 listed `textWidth`, `_width` and the `FE_*` bitmaps as missing: done here (`loadMovie` and several movies in one VM are still not).
- docs/47 section 5 (first version) and docs/43 section 4: "the HUD pixels are in no archive entry" was wrong; they are in `ui/hud/textures/hud.streamtex` (section 5.1). docs/23 section 5.2: the resident doubled containers pair by halves with a `.streamtex` entry.
