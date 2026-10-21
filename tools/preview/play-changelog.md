<!-- Newest first. One entry per published build that changes what a tester sees. The automatic list of commits is appended by build_hub.py. -->

### 2026-10-22
- **Pixel probe** for the black-screen bug: every 90 frames the worker reads nine rows of the frame it just drew, and **Copy debug** now has a `picture:` line (share of lit pixels). `picture: BLACK` means the GPU drew a black frame; a high percentage with a black window means the picture is drawn but not shown by the browser.

### 2026-10-21
- **HUD cost**: the race HUD (added with the browser HUD of the modes work) is drawn by the CPU at the size of the picture, which took about 120 ms a frame in a large window. It is now drawn at 720p at most and stretched to the window; a **HUD** option on the start page (or `?hud=1080`, `hud=99999`, `hud=0`) picks 1080p, full size or off.
- **Copy debug** and **+ screenshot** buttons, always visible at the bottom left (also on the start page and on a black screen): the report now carries the GPU adapter and the options; the screenshot asks which tab to share. Paste the result in a bug report.
- **Faster start (experimental)** option on the start page (or `?fast=1`): shaders and pipelines are created without awaiting each one, so the browser can compile them in parallel; GPU errors are then logged in the boot log instead of stopping the load. Compare the load time with and without it (the `profile:` line and the total).
- Loading profile: the boot log (and Copy report) now carries a `profile:` line with the time spent translating shaders, creating shader modules and creating pipelines, to see where the start-up time goes.
- New favicon: the icon is split in two halves by a zigzag, colour by section.
- Start page: build date and a link to this changelog and the limitations.
- Docs: interactive layout maps for offset tables, a sticky position bar, an AI race replay (note 44), an index of visualizations, a roadmap with challenges.

### 2026-10-20 (night)
- **AI opponents** are on by default (7 cars, selectable: none, 3, 7) on the start page; powerplays fired by the AI drivers are not wired yet (roadmap).
- Blow-ups: the list of powerplays is computed by a helper worker (no more freeze at start); the game keeps running while the models of a powerplay load; **Load** then **Trigger**.
- Loading screen: finer progress (texture index, material library, light rig before the sector models).
- Docs: section anchors work (same-page links did not scroll), topic pictos on sections, roadmap page.

### 2026-10-20 (evening)
- **Blow-ups on demand**: a panel lists the powerplays of the level (needs `<level>powerplays.ark`, found automatically in the `data` folder); **Load** reads the models while the game keeps running, **Trigger** (key **B**) starts it.
- **Pause** (Esc: the tab stops using CPU and GPU, sound suspended) and **Exit** buttons; the level selector stays visible during the game.
- Loading screen: per-step durations, GPU adapter and limits, memory, archive sizes, scrollable and selectable boot log, progress of the level models.
- Debug overlay: fps (F3 for details: fps curve, load time per stage), **Copy report** for test feedback.
- Start page: level list, drop zone, explanation of what to point to; works with the `data` folder (Edge and Chrome refuse the game folder under Program Files) or the four archives.
- Fixes: black screen in Chrome (the swap chain is now opaque); level auto-detection; start with four files and no powerplay archive.

### 2026-10-19
- First hosted build: the first lap of a level over your own game files, WebGPU only.
