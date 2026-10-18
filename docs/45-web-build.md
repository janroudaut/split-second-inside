# 45 — The first lap in the browser (task P14)

Code in `ss/ss-web/src/lap.rs` (worker side and page side of the first lap), `ss/ss-assets/src/bcdecode.rs` (CPU decoders of BC1, BC2, BC3, BC5), a hook in `ss/ss-scene/src/texture.rs` (`upload` falls back to the decoders) and `ss/ss-render/src/lib.rs` (`from_adapter_without`). Harness: `tools/web-test/` (`lap.html`, `lap-worker.js`, `lap-cdp.mjs`, `fakepad.js`, `build-lap.sh`). Check: `specs/checks/check_web_lap.py`; the browser results are the committed [`specs/data/web-lap-measurements.tsv`](../specs/data/web-lap-measurements.tsv). Marks: **[obs]** measured (by the check, a test or a browser run recorded in the TSV), **[inf]** chosen or deduced, **[?]** open. The browser is Chrome 155 on the Windows laptop of docs/32 (Intel Iris Xe, WebGPU, about 170 Hz panel), driven from WSL through the DevTools protocol; nothing here ran in headless Chromium, which does not run `requestAnimationFrame`.

## 1. Result in one paragraph

**[obs]** The game folder is picked in the page, `ss-sandbox` runs in a worker over the real archives (1.75 GB for downtown, none of it read whole), and the first lap of downtown is drawn by wgpu on WebGPU into an `OffscreenCanvas`: 1,348 models, 71,210 draws, 184 pipelines, 0 build errors, 618 of 618 textures on the GPU, the car drives from the keyboard, a gamepad (Gamepad API through `ss_pad::pump`) or the touch overlay. The picture is the lit image of docs/40 (sky, cascaded shadows, car, wheels), on the BC texture path and on the CPU-decoded path. **[obs]** It loads in about 28 to 36 s and runs at **11 to 15 frames per second** on the integrated GPU: the cost is on the CPU (about 80 ms per frame to record 71,000 draws through the browser's WebGPU calls), not in the pixels. **[?]** Native Windows on the discrete GPU is the reference for speed, not this build.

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

## 2. Why a worker **[inf]**

`ArkSource::read` and `head` are synchronous and `Sim::new`, `Textures::new` and `Visual::new` call them in the middle of synchronous code. In a browser the only ranged read of a `File` is `Blob.slice(a, b)`, whose result is a promise on the main thread; the main thread may not block. The four archives of downtown are 1.75 GB (`resident.ark` 795 MB, `downtown.ark` 128 MB, `.static.ark` 170 MB, `.stream.ark` 574 MB), too large to read first. A dedicated worker has `FileReaderSync`, which reads a `Blob.slice` synchronously: the sandbox stays a pure library over `ArkSource` and the web layer only implements the trait (`BlobArk`). The worker also owns the GPU: `canvas.transferControlToOffscreen()` hands the canvas over, wgpu takes `SurfaceTarget::OffscreenCanvas`, and `requestAnimationFrame` exists in a dedicated worker with an offscreen canvas.

What stays on the page: the Gamepad API (`navigator.getGamepads()` does not exist in workers), the keyboard, the touch overlay (DOM). The page keeps one `EventInput` (the keyboard is virtual pad 1000 as in `ss-native`, `lap_key`), pumps `gilrs` into it (`lap_pads_open`, `lap_pads_poll`) and posts the folded state of every pad each frame as a `Float32Array` (7 floats per pad); the worker turns it into the `InputState` of `ss_sandbox::input::controls`. The same wasm module runs in both threads (two instances; the page instance only does input). The older `start`, `start_loop` entry points and `loop.html` are unchanged.

| Export | Where | Role |
|---|---|---|
| `lap_start(canvas, files, level, bc, rate, backend)` | worker | opens the four archives, creates the surface and the device, `Session::new`, `Visual::new`, starts the frame loop, returns a JSON summary |
| `lap_input(pads)`, `lap_resize(w, h)`, `lap_stats()` | worker | pad snapshot, resize, per-frame statistics |
| `lap_key(code, down)`, `lap_pads_open()`, `lap_pads_poll()` | page | keyboard, Gamepad API, snapshot (touch overlay: `touch_start`) |

A panic in the worker goes to the console and to the page (`set_hook`, message `panic`); errors of `lap_start` are posted as `error`. `toDataURL` cannot read a transferred canvas, so screenshots come from `Page.captureScreenshot`.

## 3. Reading the archives lazily **[obs]**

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

## 4. Textures: BC on the GPU, a CPU decoder otherwise **[obs]**

`ss_scene::texture::upload` creates a BC texture when the device has `TEXTURE_COMPRESSION_BC`. Without it, it used to return `None` and the material kept the white placeholder. It now decodes every layer and every mip to `Rgba8Unorm` with `ss_assets::bcdecode` (BC1 with the three-colour punch-through case, BC2 explicit alpha, BC3 alpha ramps, BC5 for completeness) and uploads that, cropped to the logical mip extents. The base level still has to be a multiple of 4 and volumes are still refused, as with BC, so the two paths upload the same set. Chrome on the Windows laptop offers BC; `?bc=0` makes `lap_start` request the device without it (`Renderer::from_adapter_without`), which is the situation of most phones and of WebGL2-class devices.

| Check | Result |
|---|---|
| Unit tests of `bcdecode` (known blocks: BC1 four-colour and three-colour, BC2 alpha, BC3 ramp and crop, BC5) | 4 pass |
| Native frame of downtown on a BC device against the same frame on a device without BC (`ss-sandbox/tests/bc_fallback.rs`) | 618 of 618 textures uploaded on both, mean absolute difference 0.011 of 255, no pixel off by more than 24, 0 build errors |
| Browser, `bc=1` and `bc=0` | 618 requested, 618 uploaded on both, 0 build errors, pictures indistinguishable by eye (section 6) |

DXT1, DXT4/5 and A8R8G8B8 occur in the level containers (`ss_assets::texture`); DXT2/3 (BC2) is decoded but not known to occur; BC5 (`ATI2`) is rejected by `Dds::parse`, so no texture of the game uses it **[?]**: the decoder exists because the fallback was specified for the three D3D9 block formats and the cost is 15 lines.

## 5. Loop and input **[obs]**

The `DisplayLoop` of docs/32 runs on the worker's `requestAnimationFrame` (the `Loop` of `ss-web` is generic over its host; the worker measures the refresh rate itself, 170 to 175 Hz here). Ticks are 1/60 s whatever the frame rate; the default setting is `original` (30 fps target, as `ss-native`), `?rate=match|uncapped|<Hz>` select the others. The browser only offers FIFO presentation, so `match` is the measured cadence. Input paths, each exercised in a recorded run: **keyboard** (arrows or WASD, Space, R, T; CDP key events hold the throttle; peak 64.7 mph), **Gamepad API** (`fakepad.js` replaces `navigator.getGamepads` with a standard-mapping pad holding the right trigger; gilrs polls it, `ss_pad::pump` translates, after the countdown the car reaches 59.6 mph), **touch overlay** (`?touch=1` forces the overlay; a CDP touch on the GAS rectangle after the countdown gives 59.6 mph, and the overlay is in the screenshot. The pad in use is put first in the snapshot, because the sandbox drives from the first pad and the keyboard (1000) would otherwise sort before the touch pad (65536)). Not exercised: a physical pad on this page (docs/18 section 8.4b did it on the probe page) and a touch screen.

Picking the folder: the page offers `showDirectoryPicker()` (File System Access API; a handle walk to the four files, four `getFile` calls whatever the size of the folder), `<input webkitdirectory>` and a multi-file input for the four archives. **[obs]** `webkitdirectory` was driven through CDP with the game folder (215 files listed with their relative paths, the four archives found, loading started); the multi-file input is what the recorded runs use. **[obs]** The handle walk was tested against a mock directory handle with the same API shape (it asks for the four paths and nothing else). **[?]** The native directory dialog cannot be driven over CDP: whether Chrome accepts a folder under `Program Files (x86)` in `showDirectoryPicker` (it blocks some system folders) is untested; `webkitdirectory` has no such block and is the documented fallback. An OPFS handle was tried as a real `FileSystemDirectoryHandle` and the call `navigator.storage.getDirectory()` itself threw `InvalidStateError` in this profile (cause not found).

## 6. Measurements **[obs]**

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

### 6.1 After P15 (sector rule and constant arena, docs/37 section 8) **[obs]**

The frame rate of the table above was CPU-bound recording of 71,210 entries that were six stacked copies of every sector. The same worker, the same Chrome 155 on the Intel Iris Xe (hardware WebGPU, 172.9 Hz display, vsync locked), downtown, `rate=match`, 20 s of throttle (`specs/data/p15-frame-measurements.tsv`, ids `w1` to `w6`):

| Canvas | fps | CPU mean per frame | Models / draws | Load | Archive bytes read |
|---|---:|---:|---|---:|---:|
| default | 116.8 (11.5 before) | 6.34 ms (82.2 before) | 226 / 12,221 (1,348 / 71,210) | 23.6 s (31.6) | 2,005 MB (2,643) |
| 1280x720 | 127.8 | 5.63 ms | same | - | - |
| 1920x1080 | 102.4 | 7.55 ms | same | - | - |

The browser target (30 fps on the Iris Xe) is reached with a factor of 3.4 to 4.3; the rate is now limited by the display (the loop plans 2.9 renders per tick). Only one console error remains, a 404 for the favicon. The wasm heap is unchanged (286 MB). No browser-specific change was needed: `Visual` is shared with the native build, which also loads one rig, draws the sector levels and writes the camera constants of 1,293 materials through two arenas. Render bundles were not needed and were not tried.

## 7. Limits and what is not done

- **WebGL2**: not feasible as it stands. `?backend=gl` makes `lap_start` ask wgpu for the GL backend only: it initialises on the OffscreenCanvas (ANGLE over Direct3D 11, "WebGL 2.0 (OpenGL ES 3.0 Chromium)", integrated GPU), the level loads for 32 s, and the first error is `create_render_pipeline` of the 'depth copy' pass: *WGSL `textureLoad` from depth textures is not supported in GLSL*. wgpu panics on the first validation error, so later blockers were not enumerated **[?]**; likely ones are the 16-sampler and uniform-buffer limits of WebGL2 against the IRDS-derived shaders and the float render targets of the post chain. Fixing the depth read means changing `ss-render` / `ss-scene` shaders, outside this task. The earlier note of section 8.5b of docs/18 (`gl support not compiled in`) was the default instance with no WebGPU adapter; the feature is compiled in.
- **Speed**: see section 6; the page is a faithful render of the slice at a low frame rate on integrated graphics. Nobody measured a discrete GPU in the browser (the web build cannot choose it, docs/32).
- **Size**: the canvas size is fixed by the query (`size=WxH`, default 1280 x 720); `lap_resize` exists and is not wired to the window.
- **Audio, settings screen, level choice other than a text field**: not part of this task.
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
