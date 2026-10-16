# Questions for the user (the supervisor never blocks on them)


## Questions from agent C (T8) — block nothing, to be decided whenever convenient
- Is a **synchronous `Storage` via Worker** needed in addition to the current `async` one (archive reading in the browser)?
- Who tests `ss-web` **in a browser**, and can the `wasm-bindgen` CLI be installed there (global installation, so it
  is not done without approval)? Without it, `ss_web.wasm` (87 MB in debug) is unusable.
- Which **color chain** is to be reproduced (the skeleton writes in linear, with no sRGB conversion)?
- In ultra-wide, **constant vertical or horizontal FOV**?
- Should the `ss-render` → `ssark` link mentioned in `docs/11` be kept (it has disappeared from the skeleton)?
- Exact thresholds and mapping of the controllers in the original exe: to be read in the input code (`PlayerInput`).

## Questions from agent B (T6) — technical, block nothing
- What are the pass keys (`0xf7748979`…) and the `0x…` keys/ids: which name was hashed (the `h*31+c` of a pass name matches no string in the exports)?
- Why are the draw offsets ×4 and the `u64` word-swapped (inheritance from a console, big-endian format)?
- What is variant B of r0108 (header, 24 bytes per element)?
- What do the 5,751 `.bin` without r0108 contain? Are they the pixels of the SXET textures?
- Role of the always-empty `SRDS`: is the bytecode only in the `.cxf` files?
- Why do 1,255 small half-float meshes fall outside the box of their node?
