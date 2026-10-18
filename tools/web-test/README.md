# Browser test of `ss-web`

Build, bind and serve (all local, nothing installed globally):

```
cd ss && CARGO_TARGET_DIR=../scratchpad/web/target cargo build -p ss-web --target wasm32-unknown-unknown --release
.tools/bin/wasm-bindgen --target web --out-dir ../scratchpad/web/pkg ../scratchpad/web/target/wasm32-unknown-unknown/release/ss_web.wasm
cp ../tools/web-test/index.html ../scratchpad/web/ && cd ../scratchpad/web && python3 -m http.server 8765 --bind 127.0.0.1
```

`chromium-gpu.sh` wraps `/usr/bin/chromium` with flags that expose a software WebGPU adapter (SwiftShader) in headless mode; the page logs each step into `<pre id=log>` and sets `document.title` to `DONE` or `FAIL`. Results: `docs/18-rust-skeleton.md`, browser test section.

`touch.html` is the virtual-controller page (docs/18 section 8.7): same build and binding steps, then open `touch.html` instead of `index.html` (it needs no GPU: `chromium --headless=new --virtual-time-budget=8000 --dump-dom http://127.0.0.1:8765/touch.html`). It sends synthetic `PointerEvent`s to the overlay and prints PASS / FAIL lines; the title becomes `DONE` or `FAIL`.

## Gamepad probe (`padweb`)

`padweb/` is a throw-away crate (own workspace) that pumps `gilrs` (wasm backend = browser Gamepad API) through `ss_pad::translate` into an `EventInput` and prints the events and the folded state. Build: `cd tools/web-test/padweb && CARGO_TARGET_DIR=../../../scratchpad/padweb/target cargo build --target wasm32-unknown-unknown --release`, then `wasm-bindgen --target web --out-dir pkg ...` as above, serve the folder and open `index.html` in a browser that sees the pad (press a button first). Windows Chrome can be driven from WSL with `chrome.exe --remote-debugging-port=9333 --user-data-dir=<profile inside the project>`; the REA `capture_browser_scenario` connect mode then reads the page. Result of the first run: `docs/18-rust-skeleton.md`, section 8.4b.

## First lap in the browser (`lap.html`, docs/45)

`build-lap.sh [out-dir]` builds `ss-web` (release, wasm32), binds it with `ss/.tools/bin/wasm-bindgen` and stages `index/loop/touch/lap.html` and `lap-worker.js` in `scratchpad/web`. Serve the folder on `127.0.0.1` only (`python3 -m http.server 8765 --bind 127.0.0.1 -d scratchpad/web`) and open `http://127.0.0.1:8765/lap.html` in a Chrome with WebGPU (headless Chromium does not run `requestAnimationFrame`). Pick the game folder with the button (File System Access API), the folder input (`webkitdirectory`) or the four archives of a level in the multi-file input. Query: `level`, `bc=0` (device without BC compression: CPU decoders), `rate=original|match|uncapped|<Hz>`, `size=WxH`.

`lap-cdp.mjs` drives it from WSL through the DevTools protocol of the Windows Chrome (`chrome.exe --remote-debugging-port=9333 --remote-allow-origins='*' --user-data-dir=<profile inside the project>`): it fills the file input with the four archives, waits for the level, holds the throttle, samples the frame statistics, takes `Page.captureScreenshot` PNGs (a transferred canvas cannot be read back from the page), and appends one row to a TSV (`specs/data/web-lap-measurements.tsv`).
