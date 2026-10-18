# 47 — Front-end menus and the settings screen (task P17)

Code: `ss/ss-frontend` (new), `ss/ss-settings` (new), `ss/ss-hud` (bitmap fills, localizer, `FontLib::draw_text`), `ss/ss-gfx-vm` (`_width`, `_height`, `textWidth`), `ss/ss-pad` (raw events), `ss/ss-sandbox/src/menu.rs`, `ss/ss-native` (`--menu`, `pads.rs`). Tools: `ss/ss-hud/examples/{fe_survey,fe_stems,fe_texts,fe_place,fe_fonts}.rs`, `ss/ss-frontend/examples/{render_menu,menu_flow}.rs`, `tools/ghidra/{DecompileVtable,FindVcalls}.java`. Check: `specs/checks/check_frontend.py`. Marks: **[obs]** measured, **[inf]** inferred, **[?]** not verified.

## 1. Result in one paragraph

**[obs]** The front-end is a stack of 22 screens (one class and one 3D layer each) driven by one controller with a command queue; each screen receives a 10-byte input record, and the movie receives Flash key codes. The title and the main menu are drawn offscreen by the CPU renderer of `ss-hud` with the strings of the `DICT` tables (whose offset rule is now solved), the real pixels of the `FE_*` texture banks, and `textWidth` / `_width` answered by the host. Compared with the original screenshots: the press-start line, the main-menu title, its help line and the two prompt-bar buttons carry the original strings in the five languages; the 3D scene behind them (logo, glass shards, video thumbnails on the cards) is **not** reproduced. The port adds a settings screen (rate, adapter, resolution, fullscreen, touch, per-pad rebinding with a raw-code learn mode) persisted in `split-second-port.ini`, and a `--menu` flow in `ss-native`: title, main menu, quick play (mode, circuit, vehicle), race.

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

`0x47edd0` switches on the selected item (`+0x140` list, last element) when accept is set; back (byte 1 or 9) calls `0x451db0(7)` (title). Targets, `MAIN_MENU_TARGETS`: item 0 episode select (`0x36`, with a first-visit flag at `+0x144`), 1 quick play (camera `QuickPlayCamera`, mode 3), 2 online (profile check, then `0x4260d0(0x26)` or the wait popup `TEXT_PC_WAIT`), 3 an online variant (`0x47ec70`), 4 profile selection (`0x24`), 5 split screen (second controller, mode 2, otherwise popup `TEXT_INSERT_SECOND_CONTROLLER`), 6 options (`0x1e`), 7 controls (`0x38`), 8 more (`0x1c`), 9 quit confirmation (`TEXT_CONFIRM_QUITGAME`). **[?]** Which card of the screen is which index: the cards come from `cMainMenuDynamicMenuConfigObject` (vtable `0xbb0f0c`, slot 1 `0x47e2c0`), which calls the card movie's `SetActive` with the card's localised text and the selected flag; the order of the card list was not read.

### 2.5 Screen flow in the original captures **[obs]**

`scratchpad/ref/walk_*`, `quick_*`, `nav_*`: bootup (Disney logo, `ui/bootup/bootup.gfx` and the Bink videos of `data/movies/bootup`), autosave notice (`SAUVEGARDE AUTOMATIQUE`), a loading screen with a tip, the title (`APPUIE SUR ENTRÉE POUR DÉMARRER`), the main menu (`MENU PRINCIPAL`; cards `SAISON`, `JEU RAPIDE`, `EN LIGNE`, ...), then either the season path (`CHOIX DE L'ÉPISODE`, `CHOIX ÉVÉNEMENT` with its briefing line `CRASHE 20 CONCURRENTS DANS CET ÉPISODE POUR DÉBLOQUER L'ÉVÉNEMENT BONUS`, `CHOIX VÉHICULE`) or the quick path (`CHOISIR LE MODE DE JEU` with `COURSE` and a difficulty, `CHOISIR LE CIRCUIT`, `CHOIX VÉHICULE`). The bottom prompt bar reads `ESC RETOUR`, `Retour/Entrée SÉLECT.`.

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

**[obs]** A movie's `ExternalImage` names `<stem>.tga`; the texture bank holds `<stem>_DXT5`, `_DXT1` or `_RAW` (SXET tail names): stripping the suffix and comparing in lower case resolves **425 of the 525** external images of the 33 front-end movies, `prompt_bar`, the boot and in-game movies. Of these 425, 388 live in banks whose images are **embedded** (plain containers; `8ffc02ac` holds 132, `b51ef6db` 56, 80 small ones hold 1 to 38 each) and have real pixels; 37 live in **doubled** containers (`2b22bbe5`, `773cf831`, `1f6c2d04`) whose images are 1 x 1 stubs; 100 are in no resident bank (loaded elsewhere, **[?]**). `ss_frontend::Bank` decodes embedded images (BC1, BC3, A8R8G8B8; DXT4 is un-premultiplied) and `ss_hud::Movie::attach_bitmaps` binds them to the movie's bitmap ids; the fill matrix of the movie maps bitmap pixels to twips, so `inverse(view * matrix)` samples the image directly. `Assets::load` loads the two big front-end banks (171 images); the others can be added by path.

**[obs] HUD bitmaps are still missing.** `ui/hud/textures/hud.textures` (`0fd414f3`) is a doubled container of 232 entries: 116 stubs (embedded, 1 x 1) and 116 entries with real sizes that share the stubs' hashes (entry `j` and `j + 116`). Where the real pixels are was searched again: not in the 87 DDS `.bin` of `resident.ark` (only 10 of the 116 sizes occur there, each as a different format), not under `data/ui` (three XML files), and no entry of any extracted archive has the byte size of a 256 x 128 DXT4/5 image (with or without a 4-byte prefix or a 128-byte header). The names `BumperCam_bankedGlowBlue_DXT5` and the like are the stems of the movies' `.tga` references, and the hash of an entry is that of the stem (not `h*31` of the name, docs/23 section 5.2). **[inf]** The pixels are produced or fetched at run time (streamed by hash from a source not in the archives, or generated), or they are in `.bin` entries that the extraction stores under a hash this rule cannot reach; no further evidence. The 56 skipped infobar fills and 50 power-ring fills of docs/43 remain.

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

- The 3D layers (logo, shards, podium, projected cards), the Bink videos of the cards and the camera moves between screens.
- The producer of the 10-byte input record and the keyboard defaults of the menu rows; the order of the main-menu card list; the original options and controls screens.
- The HUD bitmap pixels (section 5); 100 external images that no resident bank names; the other small `FE_*` banks are not loaded by default.
- `Language::from_lang` beyond 1 and 2; the settings screen strings are English literals (only the title uses the table).
- The window path was run on `llvmpipe` for 90 frames (no crash, 4 fps in debug); no real display, no real pad, no wheel, no touch device; the settings screen runs in `ss-web` (docs/45 section 10) but not on a real display with a real pad.
- Rate, adapter, fullscreen and resolution take effect at the next start, not live.
- **[obs]** The touch options `mode`, `scale`, `opacity`, `left_handed` and `haptics` are read from the stored settings by the `ss-web` overlay (docs/45 section 10); `scale` and `left_handed` live in `ss_engine::LayoutOptions`. **[obs]** `left_handed` was driven in Windows Chrome (saved through the settings screen, the overlay mirrored: a touch at the old button A spot reads no button, at the mirrored spot `buttons=0x1`); `scale` and `opacity` are only unit-tested / not observed in a browser. **[?]** `haptics` calls `navigator.vibrate` behind a `'vibrate' in navigator` guard (present in desktop Chrome, `true`); no phone was available, so no vibration was felt or measured. The web settings screen shows no pad rows (the Gamepad API pads are not routed to the learn mode) and its resolution and fullscreen rows do nothing in a page (the canvas follows the window).
- `hud_labels(&Dict)` exists, but the sandbox HUD still builds its labels from `Labels::french()` (wiring it touches `visual.rs`).
- `tools/ghidra/FindVcalls.java` matches `call [reg + disp]` only and misses the usual `mov reg, [reg + disp]; call reg` form: use the `insns` table of `analysis.sqlite` for virtual calls.

## 10. Corrections to earlier documents

- docs/43 section 3 ("the meaning of the entry's offset field is not solved") and section 4 ("bitmaps [?]", "`textWidth` returns 0") are superseded by sections 4 to 6 here; the DICT has 2,145 slots, 1,787 occupied, not "2,144 entries".
- docs/31 section 8 and docs/43 section 6 listed `textWidth`, `_width` and the `FE_*` bitmaps as missing: done here (`loadMovie` and several movies in one VM are still not).
