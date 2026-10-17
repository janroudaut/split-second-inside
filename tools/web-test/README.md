# Browser test of `ss-web`

Build, bind and serve (all local, nothing installed globally):

```
cd ss && CARGO_TARGET_DIR=../scratchpad/web/target cargo build -p ss-web --target wasm32-unknown-unknown --release
.tools/bin/wasm-bindgen --target web --out-dir ../scratchpad/web/pkg ../scratchpad/web/target/wasm32-unknown-unknown/release/ss_web.wasm
cp ../tools/web-test/index.html ../scratchpad/web/ && cd ../scratchpad/web && python3 -m http.server 8765 --bind 127.0.0.1
```

`chromium-gpu.sh` wraps `/usr/bin/chromium` with flags that expose a software WebGPU adapter (SwiftShader) in headless mode; the page logs each step into `<pre id=log>` and sets `document.title` to `DONE` or `FAIL`. Results: `docs/18-rust-skeleton.md`, browser test section.
