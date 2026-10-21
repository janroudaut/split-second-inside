# Roadmap: where the port is going

The port starts from the **faithful reproduction** of the 2010 game ([the brief](01-first-contact.md)): the original behaviour comes first, and modern options stay **off by default** until the original is matched. This page lists what comes after, with a status for each direction. **Status:** ✓ foundation in place · ◐ partly done · ○ not started.

| | Direction | In one line |
|---|---|---|
| ✓ | [Modern graphics stack](#modern-graphics-stack) | `wgpu` runs the renderer on Vulkan, DX12, Metal and WebGPU; fidelity and modern options remain |
| ◐ | [Universal gamepad support](#universal-gamepad-support) | keyboard, XInput, DirectInput, browser pads and touch work; remapping, vibration and a pad database do not |
| ○ | [Multiplayer, internet and local](#multiplayer-internet-and-local) | the original's online layer is gone; a new one is needed, on top of a deterministic simulation |
| ○ | [Split screen (super local)](#split-screen-super-local) | not started; the original had the flags, the port's renderer has one viewport |
| ◐ | [Level editor](#level-editor) | everything is read and shown; nothing is written back yet |
| ◐ | [New game modes](#new-game-modes) | the original modes' rules and the AI exist; modes as data do not |
| ○ | [Global scoreboard](#global-scoreboard) | local career and saves are decoded; no server, no identity |
| ○ | [More ideas](#more-ideas) | replays, photo mode, accessibility, native Linux and macOS, mods, regression suite |
| ◐ | [Making it interesting](#making-it-interesting) | highlights, trivia, papers, interactive blocks and a playable build exist; guided trails and visual explainers come next |
| ◐ | [Polishing and publishing](#polishing-and-publishing) | the private preview is the staging site; the phases before anything goes public are listed here |

## Modern graphics stack

**Status ✓ foundation, fidelity ongoing.** The renderer is `wgpu`: one code base for Vulkan, DirectX 12, Metal and WebGPU ([18](18-rust-skeleton.md), [29](29-renderer-core.md), [45](45-web-build.md)), and the original's Direct3D 9 shaders are translated to WGSL ([24](24-shader-pipeline.md)). The first lap of five levels draws on a recent GPU in a browser and natively.

- **Done:** deferred scene, shadows, the exe's own post chain (exposure, bloom, tone) ([37](37-scene-renderer.md), [40](40-lighting.md), [48](48-effects.md)); display-rate planning for 30 Hz game over a 240 Hz panel ([32](32-display-and-adapter.md)).
- **Next:** picture fidelity first (colour cube, texture sampling, reflections), then resolution-independent targets, high resolutions and ultra-wide, then optional modern effects (off by default).
- **Challenges:** modernising and staying faithful pull in opposite directions, and without the original to compare against only the captured references ([38](38-reference-captures.md)) can arbitrate. Ultra-wide and high-DPI break assumptions baked into the data (the cameras blend a 16:9 and a 4:3 field of view, [27](27-camera-crate.md)). Start-up cost: translating and compiling the shaders and building the scene took about a minute on a recent GPU in a browser (measured in the browser build, section "Play"), so ahead-of-time translation and pipeline caching matter. WebGPU is not available everywhere yet.

## Platforms and audio

**Status ◐ Windows, Linux amd64 and arm64 builds out; Linux sound wired but not yet heard on real hardware; no macOS.** The native builds are cross-compiled on Linux (Rust with `cargo-zigbuild`, glibc 2.31). The sound goes through one small module on `cpal` (WASAPI on Windows, ALSA on Linux and the Raspberry Pi, CoreAudio on macOS), behind the audio backend trait that the browser build also implements, so the game code does not know the platform. The rule is a **faithful port that is also portable**: no `unsafe` in the project's own code, the wasm build stays first-class, and as few dependencies as possible. The alternatives weighed: SDL (one C library for audio, gamepads and windows, at the price of a native dependency to build and ship) and a no-library fallback that pipes the samples to `aplay` or `pw-cat` (zero dependencies, more latency). macOS needs a Mac (or a Mac runner) to link against Apple's frameworks and to sign and notarise the app. Challenges: hearing it on real hardware (ALSA buffer sizes, PipeWire and Pulse), a pad mapping that matches the original's, and testing on a real Pi.

## Universal gamepad support

**Status ◐ works, not configurable.** Keyboard, XInput and DirectInput pads through `gilrs`, the browser Gamepad API and a touch overlay all drive the car ([39](39-first-lap.md), [45](45-web-build.md)); the original's control variation setting is read ([47](47-frontend-settings.md)).

- **Next:** a remapping screen, a controller database for unusual pads (SDL-style mappings), vibration (the original used XInput vibration only, [01](01-first-contact.md)), hot-plug polish, per-player pads for local play.
- **Challenges:** the same pad reports different button layouts and trigger axes through XInput, DirectInput and the browser, and a mapping database has to be maintained and licensed; haptics APIs differ by platform; input latency has been reported on slow GPUs and has to be measured end to end before it is tuned.

## Multiplayer, internet and local

**Status ○ not started.** The original's online layer (Quazal) is gone with its servers ([review chapter 11](review/11-network.md)), so this is a new network layer, not a revival.

- **Assets in hand:** a fixed-step deterministic simulation ([26](26-game-loop-and-rewind-crates.md)) and a rewind ring, which suit lockstep or rollback netcode **[inf]**.
- **Next:** a design note (lockstep versus rollback, what is simulated on which side, cheating), a LAN mode first, then internet play with matchmaking.
- **Challenges:** determinism across machines and architectures (floating point in native x86, ARM and WebAssembly, and the in-house physics layer's order of operations); hiding latency in a 30 Hz fixed step; the rewind and powerplay systems must stay consistent across peers; NAT traversal and relays; cheating; AI cars and powerplays as shared events.

## Split screen (super local)

**Status ○ not started.** The original's cameras carry split-screen flags ([27b](27b-bonnet-bumper-cameras.md)); the port's renderer has one viewport and one HUD ([40](40-lighting.md) lists split screen as not done).

- **Next:** several viewports with per-player camera and HUD, several pads on one machine, a performance budget for two to four views.
- **Challenges:** every view repeats the scene, the shadows and the post chain, and the exposure adaptation is per view; the HUD (Flash movies, [43](43-hud.md)) and the camera events (shakes, impacts) are single-player by construction; audio needs a listener per player.

## Level editor

**Status ◐ read side done.** Archives, models, materials, level layout, powerplay data and names are parsed ([02](02-ark-format.md), [17](17-irds-r0108-formats.md), [23](23-assets-crate.md), [34](34-level-crate.md), [46](46-powerplays.md)); the [data viewer](50-data-viewer.md) shows them.

- **Next:** writers for every format (the compressor side of LZSS first), a placement tool for objects and powerplay triggers, a loader for a modified level, then sharing of levels as packs.
- **Challenges:** an editor needs a **bridge to 3D authoring**, and there are two routes. *(a) A bridge to a DCC tool* (an add-on for Blender or similar): import and export of geometry as glTF or OBJ, with a writer for the model format and its vertex layouts ([17](17-irds-r0108-formats.md), including the skinned variant), material keys and shader parameters, then the collision shapes and the animation clips, which are Havok 5.5 packfiles to write without the Havok tools ([16](16-havok-packfiles.md)). *(b) An online graphical editor* (in the browser, on the port's own renderer): models, collision volumes, powerplay timelines and staging (cameras, triggers, AI lanes) visible and editable together, with live validation. Either way the same hard parts remain: the level is split into sectors with a visibility rule ([34](34-level-crate.md)), geometry can sit in a separate stream archive, names are path hashes that must be unique, a repack must stay readable by the original's loader if mods should run there, and scripted destruction is spline animation data that has no common authoring tool. Checks like the ones used to decode the formats ([20](20-specs-and-checks.md)) would double as the editor's validator.

## New game modes

**Status ◐ original rules partly in place.** The season's 72 events are mapped by mode, the Elimination rules are read from the executable and implemented in their own crate (`ss-modes`) and applied to the race loop, with a Time Trial place source ([51](51-game-modes.md)); a race with AI drivers, countdown and powerplays exists in the sandbox ([41](41-race-state.md), [44](44-ai-drivers.md), [46](46-powerplays.md)). Survival rules run headless only; Air Strike and Air Revenge are decoded but not implemented.

- **Next:** mode definitions as data rather than code, then modes the original never had (time attack variants, custom rules, powerplay-only arenas).
- **Challenges:** rules currently sit in code; a data format must express scoring, elimination and powerplay costs without becoming a scripting language; the HUD and menus need assets per mode; AI behaviour is tuned per mode in the original.

## Global scoreboard

**Status ○ not started.** The career, profile and save file are decoded and written locally ([49](49-career-and-saves.md)).

- **Next:** a score format that cannot be forged by editing a file, a small server, an identity model with no data collection beyond a name, and a decision about replays as proof.
- **Challenges:** cheating (a deterministic simulation lets the server re-run a replay to verify a score, which is the natural answer), privacy, hosting and moderation cost, and what to do about versions of the port that differ in physics.

## More ideas

- **Replays and ghosts**: the deterministic sim and the rewind ring make exact replays cheap; ghost cars follow.
- **Photo mode and free camera**: the cameras are a stack of behaviours ([27](27-camera-crate.md)); a detached one is a small step and a good way to show off the levels.
- **Accessibility**: colour-blind palettes for the HUD, remappable and one-handed controls, subtitles for the voice-over, a reduced-motion mode for motion blur and shake.
- **Native Linux, macOS and Steam Deck builds**: `wgpu` and `winit` already target them; the work is packaging, pad mappings and testing.
- **Mod and pack support**: custom levels, cars (the vehicle data is plain tuning files, [36](36-driving-crate.md)) and livery packs, loaded beside the original archives.
- **Regression suite against the original**: the reference captures ([38](38-reference-captures.md)) already compare numbers; a picture-level suite would catch lighting regressions automatically.
- **A complete race in the browser build**: AI opponents are available, the powerplays are started by hand; wiring the AI drivers to fire them, as the offline renderer does, is next ([play](play.md)).
- **Publishing**: the documentation (and nothing of the game's data) on a public host; see the [reader's guide](guide.md).

## Making it interesting

**Status ◐ started.** Reverse engineering is half discovery and half *forward interest*: turning what was found into something a stranger wants to follow. The corpus is large (about 440,000 words), so the work is on entry points and momentum, not on length.

- **Done:** three papers with skimmable bullets and technical-level dots, a reader's guide with reading paths, highlights and trivia pages, topic pictos on pages and sections, two interactive blocks (path hash, LZSS), interactive cameras, the 🐰 rabbit-hole map at the end of each note (map, chronological and list views, context cards, a path to climb back), a data viewer with rich tooltips, a playable browser build and a native build.
- **Next:** a single **relation graph** behind the rabbit hole, the topics, the samples and the viewer cross-references (one generated file, loaded per page), hand-written "what to read next" questions on the key pages, more visual explainers (animated SVG and 3D scenes fed with measured data: camera rigs, powerplay timelines, the shader pipeline), a "random good entry" button, short stories behind the numbers (the dead ends, [mistakes](mistakes.md)), and demos that run in the browser without installing anything.
- **Challenges:** every new visual must be built from measured data (tagged like the text), must stay fast on a laptop and on a phone, and must not repeat what the text says: it shows what the text cannot.

## Polishing and publishing

**Status ◐ staging.** The private preview (VPN only) is the staging site. Before the documentation (and nothing of the game's data) goes public, in this order:

1. **Fact pass:** every number that appears twice agrees or says why not (the open discrepancies are flagged in the reviews), every tag is justified by a named check, the checks are green.
2. **Reader pass:** fresh-eye reading of the three papers and the guide by people who did not write them; the skim test (can the first screen of each page be read in ten seconds?); accessibility (contrast, keyboard, 390 px screens, reduced motion).
3. **Rights and tone pass:** no game data in the text or the repository (excerpts of code are labelled as disassembler output), trademarks and names used correctly, licence for the text and for the code, how a takedown request would be handled, wording of provenance ("written by Claude under human direction") and whether the human author is named.
4. **Packaging:** a public static host in front of a CDN (the preview server is shared with other services and stays private), pre-rendered diagrams and one lazy search index for speed, share cards and a stable URL scheme, a changelog.
5. **Release:** a dry run on the staging site, then the announcement, then a feedback and corrections loop (the log of mistakes already is one); the data viewer stays private, the browser build stays "bring your own files".
