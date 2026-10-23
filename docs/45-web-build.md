# 45 — The first lap in the browser: 1.75 GB of local data, no upload, 11 fps then 117 fps

**The question.** Can the first lap of downtown run in a browser tab, over the user's own game folder, with nothing uploaded and nothing held in memory whole? The plan was written in [11](11-wasm-architecture.md): `wgpu` on WebGPU, ranged reads on local files, no threads. This note is the test of that plan against the real archives (1.75 GB for downtown), and it answers three narrower questions: **what does the browser forbid (synchronous reads on the main thread, a 2 ms cost per read), where does the time go (the CPU recording 71,210 draws, not the pixels), and what is left to a user whose GPU has no compressed-texture support**.

**[ctx]** The game shipped in 2010; WebGL 1.0 was only finalised in March 2011, and WebGPU shipped in Chrome 113 in 2023. **[obs]** The build below depends on the second of those: it needs WebGPU in a worker with an `OffscreenCanvas` (section 2), and its WebGL2 path does not work (section 7). **[inf]** There is no original browser build to compare with; the reference is the native port of [39](39-first-lap.md).

Code in `ss/ss-web/src/lap.rs` (worker side and page side of the first lap), `ss/ss-assets/src/bcdecode.rs` (CPU decoders of BC1, BC2, BC3, BC5), a hook in `ss/ss-scene/src/texture.rs` (`upload` falls back to the decoders) and `ss/ss-render/src/lib.rs` (`from_adapter_without`). Harness: `tools/web-test/` (`lap.html`, `lap-worker.js`, `lap-cdp.mjs`, `fakepad.js`, `build-lap.sh`). Check: `specs/checks/check_web_lap.py`; the browser results are the committed [`specs/data/web-lap-measurements.tsv`](../specs/data/web-lap-measurements.tsv). Provenance: written by Claude under human direction. Marks: **[obs]** measured (by the check, a test or a browser run recorded in the TSV), **[inf]** chosen or deduced, **[?]** open, **[ctx]** general historical knowledge, never measured here (**[ctx?]** when uncertain). The browser is Chrome 155 on the Windows laptop of docs/32 (Intel Iris Xe, WebGPU, about 170 Hz panel), driven from WSL through the DevTools protocol; sections 1 to 10 did not run in headless Chromium, which was assumed not to run `requestAnimationFrame`; the runs of section 11 are headless nonetheless and the loop did run (section 11.5).

## 1. Result: the lap runs; it is bound by the CPU recording draws, not by pixels

**[obs]** The game folder is picked in the page, `ss-sandbox` runs in a worker over the real archives (1.75 GB for downtown, none of it read whole), and the first lap of downtown is drawn by wgpu on WebGPU into an `OffscreenCanvas`: 1,348 models, 71,210 draws, 184 pipelines, 0 build errors, 618 of 618 textures on the GPU, the car drives from the keyboard, a gamepad (Gamepad API through `ss_pad::pump`) or the touch overlay. The picture is the lit image of docs/40 (sky, cascaded shadows, car, wheels), on the BC texture path and on the CPU-decoded path. **[obs]** It loads in about 28 to 36 s and runs at **11 to 15 frames per second** on the integrated GPU: the cost is on the CPU (about 80 ms per frame to record 71,000 draws through the browser's WebGPU calls), not in the pixels. **[?]** Native Windows on the discrete GPU is the reference for speed, not this build. These 71,210 draws were six stacked copies of every sector; after the sector rule the same lap is 12,221 draws at 116.8 fps (section 6.1).

```mermaid
flowchart LR
  subgraph Page["page (main thread)"]
    P["picker: showDirectoryPicker,<br/>webkitdirectory, four files"]
    K["keyboard, Gamepad API (ss_pad::pump),<br/>touch overlay"]
  end
  subgraph W["worker (module worker, same wasm)"]
    A["BlobArk x4<br/>FileReaderSync over Blob.slice"]
    S["ss-sandbox Session + Visual"]
    L["DisplayLoop on the worker's<br/>requestAnimationFrame"]
    R["wgpu WebGPU surface on the OffscreenCanvas"]
  end
  P -->|"4 File objects, canvas.transferControlToOffscreen()"| A
  K -->|"one Float32Array of pad state per frame"| L
  A --> S --> L --> R
```

## 2. Why a worker: the archive trait is synchronous and the main thread may not block **[inf]**

`ArkSource::read` and `head` are synchronous and `Sim::new`, `Textures::new` and `Visual::new` call them in the middle of synchronous code. In a browser the only ranged read of a `File` is `Blob.slice(a, b)`, whose result is a promise on the main thread; the main thread may not block. The four archives of downtown are 1.75 GB (`resident.ark` 795 MB, `downtown.ark` 128 MB, `.static.ark` 170 MB, `.stream.ark` 574 MB), too large to read first. A dedicated worker has `FileReaderSync`, which reads a `Blob.slice` synchronously: the sandbox stays a pure library over `ArkSource` and the web layer only implements the trait (`BlobArk`). The worker also owns the GPU: `canvas.transferControlToOffscreen()` hands the canvas over, wgpu takes `SurfaceTarget::OffscreenCanvas`, and `requestAnimationFrame` exists in a dedicated worker with an offscreen canvas.

What stays on the page: the Gamepad API (`navigator.getGamepads()` does not exist in workers), the keyboard, the touch overlay (DOM). The page keeps one `EventInput` (the keyboard is virtual pad 1000 as in `ss-native`, `lap_key`), pumps `gilrs` into it (`lap_pads_open`, `lap_pads_poll`) and posts the folded state of every pad each frame as a `Float32Array` (7 floats per pad); the worker turns it into the `InputState` of `ss_sandbox::input::controls`. The same wasm module runs in both threads (two instances; the page instance only does input). The older `start`, `start_loop` entry points and `loop.html` are unchanged.

| Export | Where | Role |
|---|---|---|
| `lap_start(canvas, files, level, bc, rate, backend)` | worker | opens the four archives, creates the surface and the device, `Session::new`, `Visual::new`, starts the frame loop, returns a JSON summary |
| `lap_input(pads)`, `lap_resize(w, h)`, `lap_stats()` | worker | pad snapshot, resize, per-frame statistics |
| `lap_key(code, down)`, `lap_pads_open()`, `lap_pads_poll()` | page | keyboard, Gamepad API, snapshot (touch overlay: `touch_start`) |

A panic in the worker goes to the console and to the page (`set_hook`, message `panic`); errors of `lap_start` are posted as `error`. `toDataURL` cannot read a transferred canvas, so screenshots come from `Page.captureScreenshot`.

## 3. Reading the archives lazily: a browser read costs about 2 ms whatever its size **[obs]**

`BlobArk` reads the 12-byte header, the table (`ssark::parse_table`), then the stored range of each entry (`stored_range`, `head_stored_len` for heads); LZSS and decoding run in wasm. Nothing reads a file whole. The first version issued each read as asked and loaded downtown in **68 to 70 s, of which 50 s were `FileReaderSync`**: 25,559 reads for 996 MB, 17,189 of them the 1 KB heads that `Textures::new` takes of every entry of `resident.ark` (in hash order, so at random offsets). A micro-benchmark in the worker (random reads in `downtown.stream.ark`) shows why:

| Read | ms per read | Throughput |
|---|---|---|
| 4 KB | 1.92 | 2 MB/s |
| 64 KB | 2.21 | 28 MB/s |
| 1 MB | 4.04 | 247 MB/s |
| 8 MB | 15.96 | 501 MB/s |
| 4 MB, sequential | 7.74 | 517 MB/s |
| 32 MB, sequential | 32.86 | 874 MB/s |

A read costs about 2 ms whatever its size, and asynchronous `Blob.arrayBuffer()` calls in parallel do not help (2.4 ms per read alone, 1.4 ms with 128 in flight). So the fix is fewer, larger reads, without keeping a file:

- **Blocks.** A read below 256 KB is served from aligned 256 KB blocks in a cache of 64 blocks (16 MB) per archive. A replay of the read pattern of the load (25,551 reads, recorded natively with a tracing `ArkSource`) priced at 2 ms plus 1.75 ms per MB gave 17.6 s for the three level archives as asked and 9.3 s with this cache; the measured read time went from 50 s to 14 to 17 s once the `resident.ark` pass below was added.
- **One sequential pass for `resident.ark`.** Because the 17,189 heads are the same 1 KB prefixes, `BlobArk::scan_prefixes` reads the file once in 8 MB chunks in offset order and keeps the first 1 KB of each entry (17 MB); `head` answers from it, anything longer falls back to a block read. This reads the 795 MB of the archive once (about 1 to 3 s, counted in `tables_ms`) instead of 34 s of tiny reads. It is a streamed pass, not a whole-file read: one chunk is held at a time.

Result **[obs]**: 5,660 reads, 2.6 GB moved (the 795 MB scan, block amplification of 2.5 times on the others), 14 to 17 s in `FileReaderSync`, the whole level in 28 to 36 s. The remainder is object creation on the browser side (buffers, textures, 184 pipelines). Native on the discrete GPU loads the level in 16 s (docs/39). Memory **[obs]**: the wasm heap is 218 MB before the block cache and 287 MB after (it never shrinks; it holds the decoded level, the physics world and the caches), the Chrome processes together hold about 4 GB (integrated GPU: textures live in system memory; the figure includes the GPU process, the page and the blob store).

## 4. Textures: BC on the GPU, a CPU decoder otherwise, same 618 of 618 **[obs]**

`ss_scene::texture::upload` creates a BC texture when the device has `TEXTURE_COMPRESSION_BC`. Without it, it used to return `None` and the material kept the white placeholder. It now decodes every layer and every mip to `Rgba8Unorm` with `ss_assets::bcdecode` (BC1 with the three-colour punch-through case, BC2 explicit alpha, BC3 alpha ramps, BC5 for completeness) and uploads that, cropped to the logical mip extents. The base level still has to be a multiple of 4 and volumes are still refused, as with BC, so the two paths upload the same set. Chrome on the Windows laptop offers BC; `?bc=0` makes `lap_start` request the device without it (`Renderer::from_adapter_without`), which is the situation of most phones and of WebGL2-class devices.

| Check | Result |
|---|---|
| Unit tests of `bcdecode` (known blocks: BC1 four-colour and three-colour, BC2 alpha, BC3 ramp and crop, BC5) | 4 pass |
| Native frame of downtown on a BC device against the same frame on a device without BC (`ss-sandbox/tests/bc_fallback.rs`) | 618 of 618 textures uploaded on both, mean absolute difference 0.011 of 255, no pixel off by more than 24, 0 build errors |
| Browser, `bc=1` and `bc=0` | 618 requested, 618 uploaded on both, 0 build errors, pictures indistinguishable by eye (section 6) |

DXT1, DXT4/5 and A8R8G8B8 occur in the level containers (`ss_assets::texture`); DXT2/3 (BC2) is decoded but not known to occur; BC5 (`ATI2`) is rejected by `Dds::parse`, so no texture of the game uses it **[?]**: the decoder exists because the fallback was specified for the three D3D9 block formats and the cost is 15 lines.

## 5. Loop and input: three paths, each exercised **[obs]**

The `DisplayLoop` of docs/32 runs on the worker's `requestAnimationFrame` (the `Loop` of `ss-web` is generic over its host; the worker measures the refresh rate itself, 170 to 175 Hz here). Ticks are 1/60 s whatever the frame rate; the default setting is `original` (30 fps target, as `ss-native`), `?rate=match|uncapped|<Hz>` select the others. The browser only offers FIFO presentation, so `match` is the measured cadence. Input paths, each exercised in a recorded run: **keyboard** (arrows or WASD, Space, R, T; CDP key events hold the throttle; peak 64.7 mph), **Gamepad API** (`fakepad.js` replaces `navigator.getGamepads` with a standard-mapping pad holding the right trigger; gilrs polls it, `ss_pad::pump` translates, after the countdown the car reaches 59.6 mph), **touch overlay** (`?touch=1` forces the overlay; a CDP touch on the GAS rectangle after the countdown gives 59.6 mph, and the overlay is in the screenshot. The pad in use is put first in the snapshot, because the sandbox drives from the first pad and the keyboard (1000) would otherwise sort before the touch pad (65536)). Not exercised: a physical pad on this page (docs/18 section 8.4b did it on the probe page) and a touch screen.

Picking the folder: the page offers `showDirectoryPicker()` (File System Access API; a handle walk to the four files, four `getFile` calls whatever the size of the folder), `<input webkitdirectory>` and a multi-file input for the four archives. **[obs]** `webkitdirectory` was driven through CDP with the game folder (215 files listed with their relative paths, the four archives found, loading started); the multi-file input is what the recorded runs use. **[obs]** The handle walk was tested against a mock directory handle with the same API shape (it asks for the four paths and nothing else). **[?]** The native directory dialog cannot be driven over CDP: whether Chrome accepts a folder under `Program Files (x86)` in `showDirectoryPicker` (it blocks some system folders) is untested; `webkitdirectory` has no such block and is the documented fallback. An OPFS handle was tried as a real `FileSystemDirectoryHandle` and the call `navigator.storage.getDirectory()` itself threw `InvalidStateError` in this profile (cause not found).

## 6. Measurements before the sector rule (P15): 11 to 15 fps in every configuration **[obs]**

Chrome 155, Windows, Intel Iris Xe, 1280 x 720 canvas, window in the foreground (an occluded window throttles `requestAnimationFrame`), 20 s of driving after the load, throttle held (a head-on run into the first barrier is the normal outcome; `peak_mph` is the maximum). The columns of the TSV are listed in the harness; `fps` is the mean over the last 600 frames from the `requestAnimationFrame` timestamps, `cpu_mean_ms` the time spent inside `DisplayLoop::frame` (simulation and recording the draws), `chrome_ws_mb` the working set of all Chrome processes of the test profile.

| label | bc | load_wall_s | tables_ms | visual_ms | read_ms | fps | gap_p95_ms | cpu_mean_ms | wasm_mb | chrome_ws_mb | peak_mph | console_errors |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| bc-match | true | 31.6 | 1050 | 29564 | 13942 | 11.5 | 120.3 | 82.21 | 288 | 4040 | 64.7 | 0 |
| bc-original | true | 34.7 | 3680 | 29795 | 17379 | 11.9 | 105.7 | 78.77 | 288 | 4184 | 64.7 | 0 |
| bc-uncapped | true | 35.7 | 4077 | 29980 | 18005 | 12.8 | 109.8 | 73.72 | 286 | 4292 | 64.3 | 0 |
| cpu-match | false | 32.6 | 1877 | 29575 | 14809 | 12 | 112 | 78.58 | 292 | 4700 | 64.5 | 0 |
| bc-small | true | 33.1 | 2713 | 29354 | 16550 | 12.7 | 104.3 | 73.9 | 287 | 4231 | 64.6 | 0 |
| bc-pad | true | 27.6 | 933 | 25444 | 12501 | 14.1 | 104.4 | 66.94 | 288 | 4267 | 59.6 | 0 |
| bc-touch | true | 30.6 | 1919 | 27792 | 14953 | 15.3 | 97 | 61.76 | 288 | 4279 | 59.6 | 0 |

- **Load**: 28 to 36 s from the file selection to the first frame, split in tables (the `resident.ark` pass included) 1 to 4 s, GPU 0.2 s, simulation 0.35 s, visual 30 s (14 to 17 s of it in `FileReaderSync`).
- **Frame rate**: 11 to 15 fps in every configuration, from 1280 x 720 down to 640 x 360 and with or without BC. The CPU time per frame (80 ms) accounts for all of it, so the frame is bound by recording about 25,000 to 70,000 draw calls through wasm-bindgen and the browser's command encoder, not by the GPU. `original`, `match` and `uncapped` differ only in how many callbacks are skipped; none can reach its target here. **[inf]** Render bundles or a coarser draw grouping would be the lever; both are in `ss-scene`, outside this task.
- **First frame**: 0.5 to 0.65 s (pipeline compilation in the browser), then steady.
- **Console**: no error, no warning of ours; Chrome logs one warning that `powerPreference` is ignored on Windows (docs/32: the web build cannot choose the NVIDIA GPU).
- **Pictures**: `scratchpad` PNGs from `Page.captureScreenshot` show the start grid with the "SPLIT/SECOND" markings, the red start line, the towers and the car with its wheels; the BC and the CPU runs are the same scene. Not committed (game data).

### 6.1 After P15 (sector rule and constant arena, docs/37 section 8): 116.8 fps, display-bound **[obs]**

The frame rate of the table above was CPU-bound recording of 71,210 entries that were six stacked copies of every sector. The same worker, the same Chrome 155 on the Intel Iris Xe (hardware WebGPU, 172.9 Hz display, vsync locked), downtown, `rate=match`, 20 s of throttle (`specs/data/p15-frame-measurements.tsv`, ids `w1` to `w6`):

| Canvas | fps | CPU mean per frame | Models / draws | Load | Archive bytes read |
|---|---:|---:|---|---:|---:|
| default | 116.8 (11.5 before) | 6.34 ms (82.2 before) | 226 / 12,221 (1,348 / 71,210) | 23.6 s (31.6) | 2,005 MB (2,643) |
| 1280x720 | 127.8 | 5.63 ms | same | - | - |
| 1920x1080 | 102.4 | 7.55 ms | same | - | - |

The browser target (30 fps on the Iris Xe) is reached with a factor of 3.4 to 4.3; the rate is now limited by the display (the loop plans 2.9 renders per tick). Only one console error remains, a 404 for the favicon. The wasm heap is unchanged (286 MB). No browser-specific change was needed: `Visual` is shared with the native build, which also loads one rig, draws the sector levels and writes the camera constants of 1,293 materials through two arenas. Render bundles were not needed and were not tried.

## 7. Limits and what is not done: WebGL2 does not work as it stands

- **WebGL2**: not feasible as it stands. `?backend=gl` makes `lap_start` ask wgpu for the GL backend only: it initialises on the OffscreenCanvas (ANGLE over Direct3D 11, "WebGL 2.0 (OpenGL ES 3.0 Chromium)", integrated GPU), the level loads for 32 s, and the first error is `create_render_pipeline` of the 'depth copy' pass: *WGSL `textureLoad` from depth textures is not supported in GLSL*. wgpu panics on the first validation error, so later blockers were not enumerated **[?]**; likely ones are the 16-sampler and uniform-buffer limits of WebGL2 against the IRDS-derived shaders and the float render targets of the post chain. Fixing the depth read means changing `ss-render` / `ss-scene` shaders, outside this task. The earlier note of section 8.5b of docs/18 (`gl support not compiled in`) was the default instance with no WebGPU adapter; the feature is compiled in.
- **Speed**: see section 6; the page is a faithful render of the slice at a low frame rate on integrated graphics. Nobody measured a discrete GPU in the browser (the web build cannot choose it, docs/32).
- **Size**: superseded by section 10: the canvas follows the window and `devicePixelRatio`; `size=WxH` pins it.
- **Audio**: done in task P19, see [docs/42](42-audio.md) section 5.5 (a `ScriptProcessorNode` on the page fed by a broadcast of the worker's per-tick feed); the grain engine, the state engine and the event bank of `resident.ark` run in the page since task E3 (section 11.2). The settings screen and the level choice are section 10.
- **Levels other than downtown**: the harness takes `?level=` and the pickers look for the four files of that level; only downtown was run.

## 8. Verification

`check_web_lap.py`: the archive reader is ranged and bounded, the exports exist, the crates that must not know the browser do not, the `bcdecode` tests and the BC / CPU frame comparison pass, the committed measurements hold the native figures (models, draws, pipelines, uploads), no console error, the docs and annex rows. The browser itself is not run by the check; its results are the TSV, regenerated with `tools/web-test/lap-cdp.mjs`. Not measured: a physical pad or a touch screen on the page, the native folder dialog, a discrete GPU, Firefox or Safari (WebGPU in a worker with an `OffscreenCanvas` is a Chrome-first combination), memory on a phone (the 4 GB wasm limit is far from the 287 MB used).

## 9. Mistakes of this task

Recorded here for the supervisor to merge into `docs/mistakes.md`; the final report carries the same list.

1. **`lap.html` without `</script>`.** The module never started; the page looked dead and the server log showed no request for the `.js`. Fix: closing tag; the harness now sets `document.title` and `window.lap.state` so a dead page is distinguishable.
2. **Rust `Debug` of an `Option` inside JSON.** `first_error` printed as `None`, `JSON.parse` failed on the page and the state stayed `loading` while the worker ran. Fix: a string field.
3. **`pkill -f lap-cdp` killed my own shell, twice** (the pattern matched the command line of the shell that ran it). Fix: stop the task by its id.
4. **A 10-minute foreground wait with `| head` showed nothing.** Fix: run the harness in the background and read the page state through a second CDP call.
5. **Reads priced as `pread`.** The first loader issued 25,559 `FileReaderSync` reads and took 50 s of a 68 s load; the assumption that a ranged read is cheap was wrong in the browser (2 ms per call). Found by instrumenting the read time before changing anything; fixed with blocks and one sequential pass (section 3).
6. **A server started from a backgrounded subshell** instead of the tool's background mode. Fix: restarted properly; stopped at the end.
7. **The final speed as a driving check.** The car ends against the first barrier (0.5 mph), so the harness records the peak instead.
8. **Chrome's own warning counted as a console error** in the TSV. Fix: only errors and exceptions count.
9. **A fake pad that never changed.** gilrs-core only emits events for changes after it has seen a pad, so a constant right trigger produced nothing; the pad now starts neutral and the harness flips it after the countdown. A second slip: the injected script was added after the page had loaded, so the first pad run drove nothing (4.4 mph) until the harness reloaded the page.
10. **Touch pad hidden behind the keyboard pad.** The sandbox drives from the first pad, the touch pad id (65536) sorts after the keyboard (1000); the page now sends the pad in use first.
11. **OPFS handle test abandoned** (`getDirectory()` throws `InvalidStateError` in the profile, cause not found); replaced by a mock handle, and the limit written in section 5.

## 10. Polish: canvas size, touch options, localStorage, menu and level choice (task P19)

Code: `ss/ss-web/src/{menu.rs,settings.rs,touch.rs,lap.rs}`, `ss/ss-engine/src/touch.rs` (`LayoutOptions`), `ss/ss-sandbox/src/menu.rs` (`MenuLayer::with_tracks`), page `tools/web-test/lap.html`, harness `tools/web-test/polish-cdp.mjs`, results `specs/data/web-polish-measurements.tsv`, check `specs/checks/check_web_polish.py`. Chrome 155 on the Windows laptop of section 6 (Iris Xe, hardware WebGPU, 1.25 display scale), driven over the DevTools protocol; menu runs used `resident.ark` plus the three archives of `docks` and of `downtown`.

### 10.1 Canvas size **[obs]**

The canvas is a flex child that fills the window under the controls bar. The page measures its CSS box times `devicePixelRatio` (rounded, capped at 4096 a side) on a `ResizeObserver`, on the window `resize` event and on a change of the resolution media query, always two animation frames later (the ratio is not always readable at the moment the event fires). A canvas that was transferred to the worker cannot be resized from the page, so the page posts `{type: "resize", w, h}`; the worker calls `lap_resize` (game phase: renderer and `Visual`; menu phase: renderer). The page re-posts its current size when the worker reports `menu` or `started`, because a resize that arrives while the level is loading finds no loop to apply it. `size=WxH` pins the size and stops the observers (the harness and the recorded measurements of section 6 use it). `lap_stats` reports the size the worker applied (`canvas`), which is what the table compares with the window.

| Step | Window (CSS) | devicePixelRatio | Canvas applied by the worker | Expected (CSS box x ratio) |
|---|---|---|---|---|
| `size=640x360` | 1087 x 607 | 1.25 | 640 x 360 | 640 x 360 |
| initial fit, menu | 1087 x 607 | 1.25 | 1359 x 501 | 1359 x 501 |
| window set to 820 x 560 | 807 x 467 | 1.25 | 1009 x 284 | 1009 x 284 |
| `Emulation.setDeviceMetricsOverride` 900 x 600, ratio 2 | 900 x 600 | 2 | 1800 x 720 | 1800 x 720 |
| race (docks then downtown), after the resize | 807 x 467 | 1.25 | 1009 x 284 | 1009 x 284 |

The expected size comes from the page's own `getBoundingClientRect` and ratio, read by the harness independently of the observer path; the check allows a difference of one pixel (the browser snaps layout to device pixels). The menu canvas (1280 x 720) is stretched to the window without aspect correction, as in `ss-native` (docs/47 section 8).

### 10.2 localStorage and the settings screen **[obs]**

`ss_web::settings::LocalStorage` implements `ss_settings::Storage` over `window.localStorage` (key `split-second-port.ini`); a blocked or absent store is `Err` / `None`. A worker has no `localStorage`, so it gets the stored text from the page at start (`settings_load`) and its `PostStorage` posts every save back as a `settings` message, which the page writes (`settings_save`) before calling `touch_reload_settings`. Driven in Chrome: Options, Down x 7, Right (row "Touch left-handed"), Escape; the stored text then carried `left_handed = true` and the touch overlay was already mirrored. The screen is the one of docs/47; in a page its resolution and fullscreen rows do nothing (the canvas follows the window) and it lists no pad (the Gamepad API pads are not routed to the learn mode) **[inf]**. The display rate of the settings applies at the next page load (`rate=` in the URL overrides it).

### 10.3 Menu and level choice **[obs]**

`lap.html?menu=1` is the `--menu` equivalent; without it the page keeps the direct path of sections 2 to 6 (the harness is unchanged). The worker gets every archive the page found (`lap_menu_start`), opens `resident.ark` (one streamed prefix pass) and builds `ss_sandbox::menu::MenuLayer` over it on the offscreen canvas: the same CPU-drawn front-end as native, drawn by the overlay pass. The menu offers only the levels whose `<level>.ark`, `.static.ark` and `.stream.ark` are all present (`MenuLayer::with_tracks`): two with the files above (`["downtown", "docks"]`), five with a folder picker (the page asks the File System Access handle, or filters the `webkitdirectory` list, for the archives of the five levels of `TRACKS`). With the multi-file input and no `menu=1` the level is derived from the `<level>.static.ark` name. Menu up in 1.6 to 4.8 s of worker time (`menu_ms`, four runs). Keys go from the page to the worker (`lap_menu_key`: arrows or WASD, Enter, Space, Escape; the page does not feed the keyboard pad in the menu, which would read twice through the pad snapshot); the first pad of the snapshot (touch overlay or gamepad) moves with its stick or d-pad, A accepts, B goes back. Walk driven through the protocol: title, Enter, main menu, Options, Escape, quick play, mode, track list showing `DOWNTOWN`, `DOCKS` and nothing else, car list, race: the level loaded from the menu (docks 20.6 s of `Visual::new`, 296 models, 11,735 draws, 611/611 textures; downtown 30.2 s, 226 models, 12,213 draws, 602/602 textures, both 0 build errors) and replaced the menu on the same canvas; no console error in the whole run.

```mermaid
flowchart LR
  P["page: pickers, keys, touch,<br/>localStorage, ResizeObserver"] -->|"menu_start: canvas, files, settings text"| W
  subgraph W["worker"]
    M["MenuLayer on the offscreen canvas<br/>(PostStorage)"] -->|"selection"| L["launch: BlobArk x3 + Session + Visual<br/>same renderer"]
  end
  W -->|"settings text"| P
  P -->|"key, input, resize"| W
```

### 10.4 Touch options **[obs]/[inf]**

The overlay reads the stored settings at creation and after each save: `mode` (`off` never shows it, `on` always, `auto` on a coarse pointer without a gamepad), `scale` and `left_handed` through `ss_engine::LayoutOptions` (the layout unit is multiplied by `scale`; left-handed mirrors every region and the stick about the safe area), `opacity` (the drawn alphas are scaled by `opacity / 0.6`, so the default draws as before), `haptics` (`navigator.vibrate(12)` on a button press, behind a `'vibrate' in navigator` check). Unit tests in `ss-engine` (`scaled_layout_grows_every_control`, `left_handed_layout_mirrors_and_is_an_involution`, including a touch at the mirrored button). Browser: `left_handed` as in 10.2. **[?]** `scale` and `opacity` were not observed in a browser, `haptics` not on a phone.

### 10.5 Not verified

Firefox and Safari; a physical touch screen and pad on the menu; a pad in the web settings screen; browser fullscreen from the settings row; the menu with five levels (only two were picked); `scale` and `opacity` in a browser; live application of the rate setting.

### 10.6 Mistakes of this task

1. **Resize posted while the level loads was lost.** The page sent `resize` as soon as the observer fired; the worker was inside the async start, so no loop existed and the message was a no-op: the canvas stayed at its first size. Found by comparing the worker-reported size with the window. Fix: the page re-posts its size on `menu` / `started`.
2. **Observer `devicePixelContentBoxSize` read before the new ratio applied.** After a ratio change the canvas kept the old ratio's size. Fix: measure two frames after the observer, resize or resolution-query event, from the CSS box and the live ratio.
3. **Wrapping status text resized the canvas in a loop.** A flex layout whose `<pre>` or label wrapped differently each second changed the canvas box each second. Fix: fixed heights for the two text blocks, the size shown as the canvas title.
4. **Keyboard read twice in the menu.** The page fed both the menu and the keyboard virtual pad, whose arrows came back through the pad snapshot as menu keys (a Right press toggled a row twice). Fix: no `lap_key` while the menu is up.
5. **A second WebGPU tab found no adapter** while the first rendered; the override run is done first and its tab closed.
6. **`touch_state` printed the first pad**, which is the keyboard pad; the left-handed test read all zeros at the right spot. Fix: the last pad (the touch pad has the highest id).
7. **`pkill -f` with a pattern that matched its own shell** (again, see section 9 item 3): the command killed the shell that ran it; the long harness was stopped through its tab closing instead.
8. **Harness output looked frozen** for minutes (stdout of the background run is block-buffered into the log); the page state read through a second protocol call showed the run was progressing.

## 11. Parity with the native build, run in a browser (task E3): profile, audio, 3D front-end

Code: `ss/ss-web/src/{audio.rs,lap.rs,menu.rs}`, `ss/ss-sandbox/src/{frontend3d.rs,menu.rs}`, `ss/ss-audio/src/game.rs` (`player_rpm`, `start_loops`), pages `lap.html`, `audio.js`, `lap-worker.js`. Harness (all in `tools/web-test/`): `chrome-test.sh` (starts and stops the test Chrome), `serve.py` (static server and `POST /dump`), `cdp.mjs` (shared protocol helpers), `e3-profile.mjs`, `e3-audio.mjs`, `e3-menu.mjs`, `e3-explore.mjs`, `audio_analyze.py`, and `lap-cdp.mjs` for the frame statistics. Results: `specs/data/web-e3-measurements.tsv`, `specs/data/web-e3-lap-measurements.tsv`; check `specs/checks/check_web_e3.py`. All runs: Chrome 155 on the Windows laptop, **headless** (`--headless=new`, profile in the scratchpad, DevTools bound to 127.0.0.1, `--mute-audio`, killed by its Windows pid afterwards); WebGPU is available there and picks the Intel Iris Xe (`SystemInfo.getInfo` lists the Iris Xe, the RTX 3070 Ti and the basic render driver; the web build cannot choose among them, section 7).

### 11.1 Profile in localStorage **[obs]**

`lap.html?menu=1&laps=1&ai=3&drive=1` in a fresh profile: the menu offers downtown, a season race (event 2 of the first episode) was started with keys and run to the end by the AI pilot driving the player's car; the worker's result hook stored the result and the stored text survived a reload (details and the blocked-storage run: [docs/49](49-career-and-saves.md) section 5b). The menu start already wrote the default profile (3,362 bytes), the race added one line. `?laps=1` shortens the season race to one lap; the season data say nothing about laps and the sandbox default stays for every other path.

### 11.2 Audio **[obs]**

The page plays the Tonic grain engine driven by the Tonic state machine, the collision, landing, scrape, tyre and swoosh events and the menu sounds from the event bank, all read from `resident.ark` through the file the user picked: [docs/42](42-audio.md) section 5.5b has the message scheme, the counters (0 deadline misses, 0.89 ms mix time per 42.7 ms block), the events started and the engine note against the native table. The page records its own output (a capture in the callback, posted to the local server) because nothing may be played on the machine; the audio is therefore measured, not heard.

### 11.3 The 3D front-end (B5) **[obs]**

It runs: with `menu=1` the worker attaches `ss_sandbox::frontend3d::Backdrop` to the menu layer (`fe3d=0` turns it off), loads the layer of each screen the first time it is shown, and draws it behind the CPU menu with the same overlay pass as native. Three layers were loaded in one run:

| Layer | Models | Draws | Time in the browser | Of it, `resident.ark` |
|---|---:|---:|---:|---|
| `FE_title_screen` (first, includes the light rig and the shared banks) | 221 | 222 | 33.3 s | 34 reads, 120.9 MB, 0.28 s |
| `FE_main_menu` | 182 | 217 | 34.9 s | 3 reads, 0.8 MB, 0.01 s |
| `FE_episode_select` | 162 | 165 | 28.5 s | 2 reads, 8.8 MB, 0.03 s |

The time is not reading: the archive reads take under 0.3 s. It is the wasm side (model decoding, texture decoding and the browser's buffer, texture and pipeline creation), at 0.15 to 0.19 s per model, against 0.11 s per model for the level (226 models in 24.3 s, section 6.1). Chrome's working set was 6.3 GB for the menu with the three layers (all processes, GPU process included), against 3.0 to 4.7 GB for a race; the wasm heap was not read in the menu. The menu keeps drawing without the backdrop while a layer loads (the layer is taken out of the menu for the load, `MenuLayer::take_backdrop`, and a layer already loaded only moves the cards, polled once in the frame); a screen shown for the first time therefore waits about half a minute on a plain background. What blocks a better result, in order: (1) the load runs on the worker's single thread and is CPU-bound in wasm; (2) `Instant::now` panics on wasm32 (replaced by a clock that reads zero there); (3) the card pictures are Bink videos under `data/movies`, which are not among the files the page receives: the cards show the shader's placeholder (`MULTIPLAYER` on every card) instead of the selected card's video, a limit of the picker, not of wgpu; (4) Storage `Blob` reads were never the limit here.

### 11.4 Rolling start and AI in the test page **[obs]**

Query options of `lap.html`, for both the direct and the menu launch (`ss_web::lap::tune`): `flying=1` (Z1, the 5.0 s scripted rolling start of docs/41 section 10: no 3-2-1, no countdown beeps in the audio run), `ai=N` (N opponents, R4b), `drive=1` (the AI pilot also drives the player's car), `laps=N`, `intro=1`, `car=<id>`. With `flying=1&ai=7` the level loads in 26.1 s and runs at 61.7 fps (section 11.5); `ai=3` raced a full lap with the AI cars finishing behind the player (section 11.1). The options do not change the default path: without them `Options` is the old one.

### 11.5 Performance **[obs]**

Downtown, 1280 x 720 canvas, `rate=match`, 20 s of throttle after the load, headless Chrome on the Iris Xe (the window is not visible; `requestAnimationFrame` still ran at about 240 Hz as measured by the loop):

| Run | Load | Draws | fps | CPU per frame | gap p95 | wasm heap | Chrome working set |
|---|---:|---:|---:|---:|---:|---:|---:|
| plain | 27.6 s | 12,221 | 75.3 | 12.1 ms | 16.8 ms | 323 MB | 3.1 GB |
| `flying=1&ai=7` | 26.1 s | 12,221 | 61.7 | 15.1 ms | 20.9 ms | 323 MB | 3.0 GB |

Both exceed the original's 30 fps target by 2 times or more. The table of section 6.1 had 127.8 fps and 5.6 ms of CPU per frame at the same size; the difference is not explained: other sessions were building on the machine during these runs (`nice cargo` jobs of other agents), and the headless mode was not compared with a foreground window **[?]**. Eight AI cars add about 3 ms of CPU per frame. The mixer of the audio callback costs 0.9 ms per block on the main thread, 2 % of the block time.

### 11.6 Not verified and mistakes

Not verified: Firefox and Safari; an audible check; the front-end videos (no movie files in the browser); the other three levels of the menu; a physical pad; audio in a visible window (the autoplay policy was satisfied by a click through the protocol, state `Running`).

Mistakes of this task:

1. **A visible Chrome window was opened first** (the first guardrail reading allowed windows); the coordinator then restored the headless-only rule. Fix: the Chrome was killed by pid, `chrome-test.sh` now starts `--headless=new`, and all measurements above come from headless runs.
2. **A server started with `&` instead of the tool's background mode** (the same slip as section 9 item 6). Fix: killed by pid and restarted with `run_in_background`; stopped through its task at the end.
3. **`e3-explore` first ran into a menu row that cannot start** (the event list opens on the airport row, whose archives are not picked, and Enter does nothing); the first profile run waited 420 s for a race that never began. Found from the screenshots. Fix: the key script goes Down to the second event.
4. **A Chrome that had exited was taken for a hung page.** A run that outlived the tool's foreground timeout was moved to the background and the browser was gone afterwards (cause not established); found with a `/json/version` probe. Fix: scripts run with explicit timeouts, the browser probed before each run.
5. **Autocorrelation fundamentals of the race capture were first read as the rpm evidence** and came out uncorrelated (-0.24 to 0.42): shift one-shots and the thumper dominate a window. Fix: the steady probe of the bank (`audio_probe`) carries the frequency claim, the race capture the trigger claim.

## 12. A hosted build for first tests **[obs]**

`tools/preview/stage_play.sh` copies an alpha release build of `ss-web` (`tools/web-test/build-lap.sh`, an 8.1 MB `.wasm`) and `lap.html` to `play/` on the private preview, with a `BUILD.txt` giving the date and the commit. The page is the one measured above and has the same needs: a browser with WebGPU, and the user's own game folder, read locally. **[obs]** Edge and Chrome refuse to open a folder that contains system-type files, which is the case of the game folder (it holds `SplitSecond.exe`): the page accepts the `data` folder instead, finds the four archives by name wherever they are below it, and logs the browser, the WebGPU state and each refusal in the log box. **[?]** It was staged and served, not yet run end to end in Chrome on that host.

## 13. The first look in a real window, native and browser (task V35)

**The question.** Until now the interactive loops had been drawn only offscreen or in headless runs. **What does the port look like in a real window, per mode, and in a browser, and what is broken?** Evidence: `specs/data/v35-window-run.tsv`, `specs/checks/check_v35_window_run.py`, captures in `out/v35/` (untracked: `native/`, `web/`, contact sheets `mont_*.png`).

**Method [obs].** `ss-native` cross-built for Windows (`tools/win-run.sh` flow, no audio feature, so silent), launched with `--menu` from a C: folder (a UNC path made the Windows security prompt block the launch), settings and profile in a scratch folder (`SS_CONFIG`), the original save only read as a copy (`SS_IMPORT_SAVE`), scancode key events sent to the window only while it was the foreground window, the client area grabbed after each step. For the locked modes the scratch profile was edited so that every event is open (extras and championship events stay locked: they follow `RivalsWrecked` and credits). RTX 3070 Ti Laptop (Dx12 backend, hybrid with an Iris Xe), 1280 x 720. The browser run is Chrome on the Iris Xe through `tools/web-test/cdp.mjs`, `lap.html?menu=1`, Downtown only, page canvas 1634 x 933.

### 13.1 What each mode looks like **[obs]**

| Event (season) | Native window | Browser |
|---|---|---|
| Plain race, Airport A | the countdown, the power arc, `LAP 1/3`; the position read `1ST/1` (no opponents, see 13.3) | `8TH/8` and `LAP 1/3` with seven AI cars (after the fix) |
| Elimination, Downtown C | countdown 60 to 28 s at the top centre, `1ST/8` then `7TH/8`; a large white digit animates over the position block at a position change | same scene and HUD, countdown 55 to 23, `6TH/8` to `8TH/8` |
| Time Trial, Docks C | race time `0:20.06` and `TARGET 01:10.00` beside `1ST/8`, no lap | not run |
| Survival, `NEM_STORM A` | countdown 23 s to 1 s, score `0` then `185` next to `8TH/8`; the results screen lists eight rows (`RACER 2` 100,800 points, the player last with 185) with `CONTINUE`, `RESTART`, `STATISTICS` | not run |
| Air Strike, Airport A (`HELICOPTERSURVIVAL`) | the helicopter hovers over the start and follows the car, score `0`; the results screen came within 60 s (35,240 points first, the player 0) | not run |
| Air Revenge, Docks C | the helicopter ahead, race time and `TARGET 02:10.00`; after a drive off the pier the car sits at sea level (13.3) | not run |

Crash and respot (Survival, `cr0`..`cr7`): driven into the side of the canal the car tumbles on its side, the picture goes dark under the bridge with a horizontal bloom streak for about 3 s, the car is back on the road facing along it; no panic. **[inf]** the dark phase is the respot fade; its look was not compared with the original. Keyboard input answered in every screen (arrows, Enter, Escape, throttle, steering); a latency was not measured **[?]**.

### 13.2 Frame rate **[obs]**

`specs/data/v35-window-run.tsv`. The window run is far under the 30 fps target: the race with three AI cars gives **14.0 fps** (update 7.6 ms, render 63.6 ms per frame, mean of a 30 s window), the idle vehicle screen 19 fps (render 46 ms), an Elimination with eight cars 8 fps while the screenshots were taken. The Vulkan backend (13.8 fps) and `--display-rate uncapped` (14.6 fps, Mailbox, no pacing) do not move it, so the presentation is not the limit. With the HUD pass skipped (a local test build) the render drops from 63.6 to **39.2 ms** (16.7 fps): the overlay costs about 25 ms per frame, because below 30 fps every frame passes the 1/30 s test of `HudLayer::frame` and rasterises a full canvas (14.4 ms at 1280 x 720 in docs/43 section 9, plus the upload). `SS_PROFILE=90` puts `Visual::render` at 27 to 39 ms with the GPU waited for after each stage (shadow 4 to 7, gbuffer 9 to 10, post 6 ms); the NVIDIA GPU sat at 345 MHz, P5, with 27 % 3D-engine use and the process used 0.5 core, so neither processor was saturated **[?]** (the cause is not isolated). The browser reaches 20.1 fps (season race) and 22.4 fps (Elimination) with `cpu_mean_ms` 48.8 and 43.7 at 1634 x 933, against 116.8 fps measured in section 6.1 on 12,221 draws; the table of that section was taken before the HUD, the career path and the crash machine existed. One gap of 0.43 to 0.56 s appears in every 30 s window natively (also on the idle menu) and `gap_max` is 533 ms in the page: the cause is not isolated **[?]**. The session log line now carries the update and render cost (`telemetry::Cost`).

### 13.3 Fixed and found **[obs]**

- **Fixed, native crash at the vehicle screen.** The front-end kept every 3D layer it had loaded; each takes about 2 GB of GPU memory (433 MB, then 2.5 GB, 3.0 GB, 7.3 GB of 8 GB measured over the first layers), so the fourth or fifth layer ended with wgpu `Out of Memory` (`Buffer with 'int consts' label is invalid` on Dx12, a panic in `create_buffer_init`). `Backdrop` now drops the cache before each load. Cost: going back reloads the previous layer (1 to 2.5 s with the backdrop black meanwhile).
- **Fixed, plain season race had no opponents** (`1ST/1`): `mode::options` returned the base options for `QuickRace`/`ChampRace`; it now sets `Players/Max players - 1` opponents on the default difficulty file (test `a_plain_season_race_has_seven_opponents`). A quick-play start from the menu still has none **[?]**.
- **Found, not fixed:** (1) white untextured shards drawn over every front-end screen and a garbled green and white noise in the Bink panel of the season and results screens; (2) the label `TEXT_VERSION` printed at the foot of every front-end screen (a missing string); (3) title screen and lists are black for the first seconds of a layer load and the window stalls (worst gaps 2.4 to 13.5 s while a layer or a level loads: 9 to 15 s for a level); (4) the car drives off the Docks pier and sits at sea level instead of falling or being respotted (`ar3`..`ar5`); (5) the large digit that animates over the position block in Elimination; (6) in Time Trial the position block `1ST/8` is shown, to compare with the original **[?]**; (7) the web title screen shows only the prompt for the first 25 s (the title layer loads 25 s in the browser); (8) the quick-play start has no AI. Original-side comparisons were not made (the original was not launched in this task).

## 14. The 14 fps regression: a presentation stall and a full-canvas HUD (task P36)

**The question.** Section 13 measured 14 fps in a race against about 30 in the L25 run (docs/42 section 11). **Where did the time go, and was it a code regression?** Evidence: `specs/data/p36-perf.tsv`, `specs/checks/check_p36_perf.py`. Same machine, same scripted run (`--level downtown --ai 3`, scratch profile, no audio feature), per-frame timers around `DisplayLoop::frame`, the update, `get_current_texture`, the scene, the HUD and the present.

**No code regression to bisect [obs].** The L25 executable of 2026-10-20 (`ss-native-l25.exe`, built then, run now) gives 16.0 fps with the same intervals as today's build (30 to 517 ms) against 12.5 fps for HEAD; L25's "29 fps" was the 30 Hz pacing of a run on which the stall below did not occur. So the loss is not in a commit between L25 and V35: the same stall appears with the old binary, and the HUD (added after L25's race runs) explains only the 12.5 against 16.0.

**Where the 80 ms of a frame went [obs].** Between the stalls a frame costs 38 to 41 ms: update 5 to 10 ms, scene recording 8.5 ms, HUD 24 ms, everything else under 1 ms. Every 0.72 to 0.78 s one `get_current_texture` blocks for 0.43 to 0.48 s (the "gap" of section 13.2), which adds about 25 ms to the mean frame. The GPU is not behind: with a `device.poll(wait)` after each frame's submit, the wait is 3 to 6 ms and the acquire stall stays. That also explains the idle GPU (27 % use, P5 at 400 MHz) and the 0.5 core used: the process was sleeping in the swap chain. It is a property of the hybrid path: on the NVIDIA adapter (Dx12 and Vulkan) the stall recurs, on the integrated Intel adapter (Dx12) none in 200 frames; `--display-rate uncapped`, a latency of 1 (8.9 fps) or 3 (14.4 fps) do not remove it.

**Fix 1, no wait on the frame-latency waitable object [obs].** wgpu's Dx12 backend waits on the swap chain's frame-latency waitable object before each acquire (`Dx12UseFrameLatencyWaitableObject::Wait`, the default); `ss-native` now creates its instance with `None` (`WGPU_DX12_USE_FRAME_LATENCY_WAITABLE_OBJECT` still overrides). The present queue stays bounded by DXGI (Fifo). Race with three AI cars: 12.5 to 23.1 fps, the longest interval after the load 62 ms instead of 531 ms, 60.0 ticks/s instead of 40 (the simulation no longer drops ticks). Input latency was not measured **[?]**.

**Fix 2, the HUD keeps its dirty rows [obs].** Below 30 fps every frame rasterised the HUD: `Canvas::new` (37 MB, three layers), the movies, `to_overlay` (a push per byte over 921,600 pixels, 12.7 ms, the largest part) and two 3.7 MB uploads. `Canvas` now records the rows `put` wrote (`dirty`), `Canvas::clear` resets only those, `HudLayer::draw` keeps its canvas between frames and `to_overlay` converts the dirty rows into zeroed buffers (untouched pixels are zero, so the bytes are the same: `overlay_of_dirty_rows_matches_the_full_conversion_and_clear_resets`, `hud_loops`, `check_c34_hud_loops` unchanged). The pass costs 8.4 ms instead of 24.4 ms on this machine; what remains is the rasterisation of the movies (about 8 ms) and the full-size upload (a dirty-rectangle upload and a cached texture for an unchanged state are the next step **[?]**). The web build shares this code; its rate was not re-measured **[?]**.

**Result [obs].** Race with three AI cars, one 900-frame run: **29.1 fps** (intervals 31 to 69 ms, 60.0 ticks/s; the 30 s log line: 28.3 fps, update 5.4 ms, render 21.1 ms), against 12.5 fps before and 14.0 in section 13.2; the scene itself (8.9 ms of recording) is no longer the limit at the 30 Hz plan. The idle title screen runs at 30.0 fps. One 0.48 s gap remains at the first frame after a level load.

**TEXT_VERSION [obs, inf].** The label is the `version_txt` field of `ui/commonui/prompt_bar.gfx`. The exe sets `main.version_txt.text` in `0x4d9c20` (a `SetVariable` call, string at `0xbba8e0`) from the pointer in the global `0xcf5004`, which is written only by the SecuROM section (`0x118ec86`, value `0xd71a58`, an address outside the file's sections): the string is not in the file, and the original's text is **[?]**. The port left the movie's own default (the key `TEXT_VERSION`); `PromptBar::new` now sets the field to an empty string. Seen in a window (menu, episode list): the foot of the screen is clean.

**Not done.** White untextured shards (the `ss_water` pass key has no render-state setter, docs/47 section on glass shards: the water shader's refraction source is bound to the white placeholder; seen again on the title and the episode list); the 2 to 15 s layer and level loads still block the window (the loaders run on the render thread over `Rc` state, a worker needs a restructure, not a patch); the web rate; an offline GPU timing (wgpu timestamp queries are not used anywhere).

## 15. Glass shards, layer loads and the browser HUD (task Q36)

**The question.** Section 13.3 left three items: the white shards on every front-end screen, the 2 to 15 s window freezes during loads, and the browser rate (20 fps against 116.8). Evidence: window shots `scratchpad/Q36/win/` (client area, 1280 x 720, RTX 3070 Ti Dx12, no audio feature, scratch profile and a copy of the save), offscreen `scratchpad/Q36/before/` and `after/`.

**White shards: the pass is a scene-copy refraction [obs].** The shards' material (`ss_ui_glass_2`, pass key `ss_water`) reads four pixel samplers: `tNormalMap` (s12), `tEnvMap` (s13), `tMask` (s14) from the material, and `ss_water_runtime_tRenderTexture` (s10) from the engine; its engine constants are `ss_water_runtime_fInvVP` (c100) and `ss_ui_glass_GlassUVScale` (c102). Their only writer is `0x455700` (strings `0xbab0d4`, `0xbab10c`, `0xbab144`), called from the per-frame render `0x455e30` after lighting and the forward set-up, behind `[0xd0e57c]` (1 in the file): it resolves the `forward_alpha` colour target into the target `water_scene_copy` (`0x511900`), opens a sampler-state block (`0x506780` defaults, then address U and V = 3, filters 2, mip 0: clamp and linear), binds the copy as `ss_water_runtime_tRenderTexture` (and the depth as `ss_water_depth_tDepthTexture`, which this shader does not read), writes `fInvVP` = (1 / width, 1 / height, `[0xd0e56c]` = 1.0, 0) of the `forward_alpha` target and `GlassUVScale` = (0, 0, z, w) from the view record (`0x794260`: view + 0x18 + 0x28 x index, fields +0xc and +0x10), then clears the bindings. The pixel shader (disassembled with `tools/shaders/d3d9dis.py`) turns `vPos` into pixel coordinates (with z = w = 1 the product `(vPos x 0.5 + 0.5) x zw x 2 - 1` is `vPos`), takes `uv = vPos x fInvVP.xy - normal.xy x RefractionScale`, samples the copy there, mixes it with the environment map by a Fresnel term, adds smoke, edge and specular, and writes alpha 1: it composes the final colour itself. **[obs]** the pass key has no state setter (docs/35), so the draws run with the state cache's defaults; **[inf]** that is no blend, depth test and write on, counter-clockwise cull (`Pass::Water`, written colour rgb). Not recovered statically **[?]**: where in the frame the `ss_water` draws are issued relative to `alpha` (the port draws them first in the forward phase, from a copy of the lit colour taken just before) and the exact values of `GlassUVScale.zw` (1, 1 assumed for one full-size view).

Port: `Pass::Water` (key `ss_water`, forward phase), `Scene::has_water`, `FORWARD_PASSES` = Water, Alpha, Corona; `Layer3d` owns `water_copy` (half-float, the size the layer was loaded at; `copy_texture_to_texture` of the colour target before the forward phase when a model has water draws) and binds it as the named view `ss_water_runtime_tRenderTexture`; `SS_FE_WATER=alpha|decal_add|opaque|none` keeps the old stand-ins. Seen: the shards are translucent glass with the specular tint (`ss_ui_glass_2_specularColor` is cyan) over the black backdrop and the floor, on the title, main menu and episode list, in the window (`scratchpad/Q36/win/q36_title.png`, `a_ep.png`, against `h_ep.png`, `h_main.png`: white polygons). After a window resize the copy keeps its load size (the copied area is the smaller of the two; the refraction is then offset **[?]**). Test: `the_water_pass_has_no_setter_so_it_keeps_the_baseline_blend`; the front-end checks (`check_frontend_3d`, `check_v29_frontend_look`, `check_x30_frontend_floor`, `check_r27_frontend_framing`) pass.

**Loads: the window answers during a layer load [obs].** The loaders run on the render thread over `Rc` state, so a worker needs a restructure; the model loop of `Layer3d::load` is now a `LayerLoad` that `Backdrop::prepare_with` advances for 0.1 s per frame (one pass of the loop per call; the loop runs to the end in `Layer3d::load` and on wasm32, where the clock reads 0). Between slices the window pumps events and draws the 2D screen over a dark frame (the new screen's title and list are visible at once instead of the previous picture frozen). Walk title, main menu, episode list in the window (same script, HEAD against this build): worst frame gap of the 30 s window **4,911 ms against 436 to 443 ms**, 11.7 against 15.5 to 17.4 fps over the window; layer load times 2.5 / 1.8 / 1.3 s (HEAD 3.6 / 1.6 / 1.1). The 0.44 s that remains is one frame at the start (before the first slice). A loading icon was tried: the prompt bar movie has `FadeInLoadingIcon` (called at `0x4db6a0`) and no fade-out the port could call, so the icon stayed after the load; dropped **[?]**. **Not done:** level loads (9 to 15 s, `load_game` in `ss-native`) still block the window.

**Level load from the menu (S36) [obs].** `load_game` is an async function polled by the window for 50 ms per frame (`Host::advance_load`); `Visual::new` yields per sector model and between stages, and `ss_scene::pipeline` yields inside shader-module and pipeline creation after 10 ms of work (`progress::set_yield` feeds both; the browser worker gets the same yields). Airport, window, same script, HEAD against this build: worst frame gap **17,287 ms against 1,520 ms** (session log `stall:` lines), load time 15 to 18 s either way. What remains is `Library::build` of the powerplay layer (synchronous, about 1.4 s) and the first game frame (0.6 to 0.7 s). The window shows a black frame while loading (the menu is not drawn behind it) **[?]**.

**Bink panels [inf].** The season and results panels used the bank's own texture (the garbled noise) because a `bink` swap on a model that is not a card got no picture. `card_feed` now gives those swaps frame `n` of `screens/all/FE_Placeholder.bik`, the data's neutral picture, instead of the bank texture; what the exe shows there (the file is chosen by the screen class, no string names it) was not recovered **[?]**, and the panel itself was not looked at in the window.

**Browser rate [obs].** Chrome 155 on the Iris Xe, `lap.html?bc=1&rate=match`, Downtown, 12,245 draws, 20 s, muted: **28.4 fps, CPU 33.9 ms per frame** after P36's dirty rows (V35: 20.1 fps, 48.8 ms). The same page with `hud=0`: 88.6 fps, 9.9 ms; with `hud=360`: 65.1 fps, 14.4 ms. So the scene is about 10 ms and the HUD about 24 ms in wasm (the movies are rasterised on the CPU), and the section 6.1 figure (6.3 ms) was taken without HUD, AI cars and career code. The HUD rasterises when 1/30 s has passed; at 34 ms per frame that is every frame, so the rate stayed at the raster's own. `HudLayer::frames_between` (1 by default, native unchanged) is 3 in the page: **53.7 fps, CPU 17.7 ms, gap p50 16.2 ms** (HUD refreshed at most every third frame; the HUD is still drawn, `scratchpad/Q36/web1/q36-fb3_20s.png`). The raster itself (24 ms in wasm against 8 ms natively) was not profiled further **[?]**; a smaller canvas (`hud=N`) or a dirty-rectangle upload are the next steps.

## 16. The whole season loop in the browser (task H43)

**The question.** After G42 the native loop ran pre-race screen, race, strip, results and Continue, while the worker showed the pre-race screen and then stayed in the race (docs/49 section 5e.5). **Can the page play one event after another without a reload, with the same sequence, the career updated and stored, a retry, a pause and the page language kept?** Evidence: `tools/web-test/h43-flow.mjs`, `specs/data/web-h43-flow.tsv`, frames in `out/h43/` (untracked), `specs/checks/check_h43_web_flow.py`.

**Wiring [obs].** `LapHost` keeps the `Pending` menu layer through the race; when `Sim::outcome` answers it calls `MenuLayer::finish_race` once (`done_at`), keeps driving for `RESULTS_DELAY_TICKS` = 240 ticks (the native constant), then the frame callback takes `LAP`, stops asking for frames and `menu::resume` builds a `MenuHost` from the same layer, resident archive, files, rate, tune and audio link, starts the menu loop and posts the `menu` message the page already understands (keys go back to the menu). The strip, its `TransInFinished` gate, `TransitionOut`, the results and Continue's destination (`Career::after_continue`) are the menu's, so web and native run the same code; the profile goes to `localStorage` through the `PostStorage` of the layer, as before. The ss-web hunks are `lap.rs` (hook, return, device recycling) and `menu.rs` (`Pending` fields, `resume`); the sandbox only gained `MenuLayer::rebind`.

**Found: the second level drew a black canvas [obs].** The first full run walked event 2, finished first, saw the strip, results and the event list, then started a second race: the sim ran (CPU 32 ms per frame, 2 races recorded in the profile) but the canvas stayed black, `picture` (the pixel probe of `Renderer`) stayed at -1 and every later frame, menu included, was black. No GPU error and no device loss was reported. Cause **[inf]**: wgpu 30's WebGPU backend does not call `destroy()` when a texture or buffer is dropped (`WebTexture::drop` is empty, read in the crate source), so the first level's 2 to 3 GB of GPU memory is released only when the worker's garbage collector happens to run; the second level loaded over it. One earlier run was black from its first race on, after several 3D backdrop layers (about 2 GB each) had been loaded: the same cause fits it **[inf]**. Fix: `Renderer::recycled` destroys the device and rebuilds the renderer on the same surface; the worker does it before each race and again when the menu comes back (`MenuLayer::rebind` rebuilds the overlay, the backdrop is attached anew, and a backdrop load that outlives its menu is dropped). After it the probe reads 930 to 991 permille in every race. A device loss is written to the page log (the loss this code causes is not).

**Run [obs].** Chrome 155 headless (`--headless=new`, scratch profile, `127.0.0.1`), Iris Xe WebGPU, canvas 762 x 463, `lap.html?menu=1&rate=match&laps=1&ai=7&drive=1&fast=1`, Downtown only, profile cleared first. Keys: title, main menu, season, episode, event 2 (QuickRace Downtown A), vehicle, pre-race Continue; race 1 (the AI drives the player: first of 8 in 128.4 s, 50 credits, board `DOWNTOWN_A_QUICKRACE`); the strip (an Enter 0.6 s after it appears is refused, `CONTINUE` shows after about 8 s); Continue to the results (`1ST PLAYER 02:08:41`); Continue to the event list, now with `P1` on the event; the same event again (race 2, third of 8, 2:21:76: the vehicle list opened on another car); `RETRY EVENT` on the results goes straight into race 3 (no pre-race screen); Escape pauses (0 frames in 2 s, the overlay over the frozen race), Escape resumes (111 frames in 3 s). Looked at: all of these frames, in English and with `lang=2` (`CENTRE VILLE`, `FINIS AU MOINS 3E POUR PLUS DE CRÉDITS`, `RÉSULTATS ÉVÉNEMENT`, `RÉESSAYER ÉVÉNEMENT`, HUD `2E /8` and `TR 1/1`). Frame rate in the race at this size, HUD on: 25.2, 26.4 and 21.8 fps (CPU 37, 36 and 43 ms per frame) in English, 22.9, 27.2 and 20.2 in French, the figures of section 15 (28 fps at 1634 x 933 with the HUD raster the bound). Race 1 takes 136 s of wall time, and the level loads 45 to 52 s after the pre-race Continue (`visual_ms`). The profile after two runs holds the event once with its best position (`event = 0 -1 128.41667 0`). Console errors: none (the page's 404 for the favicon excepted).

**Not done, not verified.** (1) Between two races the canvas is black for the 45 to 52 s of the load, with no overlay: the page's progress overlay is for the first load only **[?]**. (2) The Continue destinations other than the event list (episode list, leave) and the quick-play path were not walked in the browser; the menu code is the native one, tested by `g42_race_flow`. (3) Audio: the run is muted; whether the engine tone stops when the race ends was not heard **[?]**. (4) An Elimination event (0, 2) also finished in an earlier run of this build (182 s, 40 credits) but its frames were black (before the device fix). (5) Only Downtown was picked; a level change between races needs its archives in the picked files, which the menu already filters.


| Question | Answer | Mark |
|---|---|---|
| Can the first lap of downtown run in a browser tab over the user's own files? | yes: 1,348 models, 71,210 draws, 184 pipelines, 618 of 618 textures, 0 build errors; nothing uploaded | **[obs]** |
| What did the browser forbid? | synchronous ranged reads on the main thread; so the sandbox runs in a worker with `FileReaderSync` over `Blob.slice` | **[inf]** |
| What does a read cost? | about 2 ms whatever its size; blocks plus one sequential pass for `resident.ark` took the load from 68 to 70 s down to 28 to 36 s | **[obs]** |
| Why 11 to 15 fps at first? | CPU time recording 71,000 draws (about 80 ms per frame), not the GPU | **[obs]** |
| And after the sector rule (P15)? | 116.8 fps on 12,221 draws, 6.34 ms of CPU per frame, limited by the display | **[obs]** |
| Does it work without BC support? | yes: the CPU decoder uploads the same 618 of 618, mean absolute difference 0.011 of 255 | **[obs]** |
| Does the WebGL2 backend work? | no: `textureLoad` from depth textures is not supported in GLSL | **[obs]** |

**What is not known yet.** Speed on a discrete GPU in the browser (the web build cannot choose it); Firefox and Safari; a physical pad and a touch screen on the page; whether `showDirectoryPicker` accepts a folder under `Program Files (x86)`; the later blockers of the WebGL2 path, which stops at the first validation error; why the headless runs of section 11.5 differ from the foreground ones of section 6.1.
