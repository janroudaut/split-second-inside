# Play: the Rust port, as test builds

Two ways to run the port: in the browser, or as a native build. **Both read your own copy of the game** (the original 2010 PC version): no game data is hosted here, and nothing you load leaves your machine.

## In the browser (WebAssembly, alpha)

<a class="btn-link" href="../play/">Open the browser build</a>

Nothing to install, and the build that is updated most often.

1. Use **Chrome or Edge 113 or later** (WebGPU is required). Firefox 141 or later works but takes longer to prepare the graphics.
2. Choose the **`data` folder** of the game (button, or "or folder"), or the four archives of one level ("or the four files").
3. Wait for the loading overlay to finish (about 20 seconds on a fast Chrome or Edge), then drive: arrows or WASD, Space, R to rewind, T to respawn.

**Caveats.**
- **Edge and Chrome refuse to open the game folder** when it is under `Program Files` or contains `.exe` files ("system files"): pick the `data` folder, or copy `data` to another place first.
- Loading reads about 2 GB from your disk; nothing is uploaded.
- It is **slower and less polished than the native builds** (the CPU records the draws; see [45](45-web-build.md) for the numbers) and the output can look **brighter** than the native builds in Chrome (under investigation).
- Safari is not supported.

## Native builds

| Platform | Download | Notes |
|---|---|---|
| Windows x86-64 | <a href="../native/ss-native-win64.zip" target="_self">ss-native-win64.zip</a> (8 MB) | Vulkan or DirectX 12; sound; XInput and DirectInput pads. The recommended native build. |
| Linux amd64 | <a href="../native/ss-native-linux-amd64.tgz" target="_self">ss-native-linux-amd64.tgz</a> (6 MB) | Vulkan or OpenGL ES; X11 or Wayland; sound through ALSA (**not heard on a real machine yet**). glibc 2.31 or newer; needs `libasound` and `libudev`. |
| Linux arm64 (Raspberry Pi 4 and 5, 64-bit OS) | <a href="../native/ss-native-linux-arm64.tgz" target="_self">ss-native-linux-arm64.tgz</a> (5 MB) | Same as Linux amd64; **untested on a real Pi**, expect it to be slow. |
| macOS | not available | Needs a Mac to build; planned (see the [roadmap](roadmap.md)). |

**Run it.** Copy the executable into the game folder, **next to the `data` folder** (Windows example: `C:\Program Files (x86)\Disney Interactive Studios\Split Second\`), or pass `--game-dir "<path>"`; the game files are only read. Start it for the front-end menu, or with `--level downtown` (others: `docks`, `airport_test_03`, `powerplant`, `graveyard`). On Linux, `chmod +x ss-native` first. Keys: arrows or WASD, Space, R to rewind, T to respawn.

**What they are.** The same Rust port with the simulation, the cameras, the HUD, the AI drivers and the audio described in the notes ([39](39-first-lap.md), [42](42-audio.md), [44](44-ai-drivers.md), [46](46-powerplays.md)).

**Caveats.**
- **Test builds, not a game release**: the notes list what is not reproduced yet, and the picture is an approximation of the original's lighting ([40](40-lighting.md)).
- The Windows executable is **not code-signed**: SmartScreen or an antivirus may warn about it.
- Each run writes a **local test log** (`ss-logs/` next to the executable, or in the temporary folder if that is not writable). The log is never sent anywhere; attach it by hand to a test report, after reading it (an error message can contain a file path). Opt out with `--no-log` or `SS_LOG=0`.

## Sending a report

Say which build and browser, your GPU, what you did, and attach the log: the `ss-logs\*.log` file of the native build, or the **Copy report** button of the overlay in the corner of the browser page (it also shows the frame rate; **F3** switches between compact, detailed and hidden). The report holds the browser, the GPU adapter, the load times, the frame statistics and the last log lines, and no file path.

More to play with: the [index of visualizations and playgrounds](viz.md) lists every interactive block and where the text explains it.

## Known limitations of this version

- **Alpha, first-lap slice**: driving, camera, HUD, sound and AI cars of one level at a time; no front-end flow, no career in the browser build.
- **Start-up is long** (30 s to 2 min, about 2 GB read from disk) and Firefox is the slowest; a blow-up that has not been loaded yet freezes the game for a few seconds while its models are read (use **Load** first).
- **Picture**: the lighting is the exe's chain reconstructed, not validated against the original everywhere (strong bloom and noisy road textures in some scenes, colours that differ between levels); see [40](40-lighting.md).
- **Powerplays**: started by hand, not by the race logic; the debris of a previous one stays until you change level; the physics of the scripted destruction is not validated against the original ([46](46-powerplays.md)).
- **Input**: driving latency has been reported on slow GPUs; the frame rate depends on the GPU and the browser (reports welcome).
- **Black picture in Edge (open bug)**: on some Edge 155 machines (Intel graphics) the game runs and the sound plays but the canvas stays black, in every build tested. **Copy debug** has a `picture:` line (share of lit pixels); please paste it with a report.
- **Browsers**: Chrome and Edge 113+ recommended, Firefox 141+ works, Safari does not; Edge and Chrome refuse the game folder when it contains system files.

## Changelog of the browser (WebAssembly) build

The entries below describe the browser build; the native builds are rebuilt from the same sources and carry the same fixes unless an entry says otherwise.

@@CHANGELOG@@
