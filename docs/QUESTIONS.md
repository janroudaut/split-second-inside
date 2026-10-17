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
- ~~What are the pass keys (`0xf7748979`…) and the `0x…` keys/ids: which name was hashed?~~ Answered, `docs/17` § 5.6: CRC-32 of the lower-case pass name (`opaque`, `alphatest`, ...), 18 of 19 from exe literals. Open: IRDS and material keys (no known string hashes to them).
- Why are the draw offsets ×4 and the `u64` word-swapped (inheritance from a console: a word order, not a byte order, see `docs/review/15-platforms.md` §4)? Still inferred.
- ~~What is variant B of r0108 (header, 24 bytes per element)?~~ Answered, `docs/17` § 5.5: prefix of 24-byte records and 36-byte groups for three extra vertex streams (position + normal, bone indices, weights). Open: the reader in the exe, the extra unit of 673 groups.
- ~~What do the 5,751 `.bin` without r0108 contain? Are they the pixels of the SXET textures?~~ Answered, `docs/17` § 6.6: streamed DDS textures, the full-size images of the odd entries of the level SXET containers (the container embeds the small placeholder only).
- ~~Role of the always-empty `SRDS`: is the bytecode only in the `.cxf` files?~~ Answered, `docs/17` § 4.1: yes; the 1,280 `.cxf` store all 5,330 block names.
- ~~Why do 1,255 small half-float meshes fall outside the box of their node?~~ Answered, `docs/17` § 5.4: float16 rounding at large coordinates (1,247); 8 meshes of one model remain open.

## Questions from agent T9 (gamepads, resolutions) — block nothing
- `gilrs` 0.11 compiles for wasm32 but not for native Linux here (`libudev-sys` needs the system package `libudev-dev`, which cannot be installed under the project rules). May `libudev-dev` be installed, or should the adapter be written behind a feature that is off by default? Details: `docs/18-rust-skeleton.md` section 8.4.
- The Windows build of the workspace (and so of `gilrs` through its native backend) is untested: no Windows target is installed.
- Unknown pads have no default binding in the original (table 1 is empty). Should the port bind every non-Xbox pad with the Xbox 360 table by default (a modern behaviour, off by default per the fidelity rule)?
