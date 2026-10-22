//! First-lap slice (docs/39): `--level <name>` runs the level, the car and the follow camera; `--png N` renders N frames offscreen,
//! `--replay <file>` writes the per-tick car state of the scripted drive without a GPU. The game folder is read-only.
use ss_assets::ark::{decode_head, head_stored_len, ArkSource, Entry};
use ss_display::Pref;
use ss_game::DisplayRate;
use ss_render::wgpu;
use ss_sandbox::offscreen::{self, Config};
use ss_sandbox::replay::{self, Script};
use ss_sandbox::{Archives, Options};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct FileArk {
    file: Mutex<File>,
    entries: Vec<Entry>,
}

impl FileArk {
    pub fn open(path: &Path) -> Result<FileArk, String> {
        let err = |e: std::io::Error| format!("{}: {e}", path.display());
        let mut f = File::open(path).map_err(err)?;
        let mut h = [0u8; 12];
        f.read_exact(&mut h).map_err(err)?;
        let n = u32::from_le_bytes(h[8..12].try_into().unwrap()) as usize;
        let mut tab = vec![0u8; ssark::TABLE_START + n * ssark::ENTRY_SIZE];
        f.seek(SeekFrom::Start(0)).map_err(err)?;
        f.read_exact(&mut tab).map_err(err)?;
        let entries = ssark::parse_table(&tab).ok_or_else(|| format!("{}: bad table", path.display()))?;
        Ok(FileArk { file: Mutex::new(f), entries })
    }

    fn stored(&self, e: &Entry, max: usize) -> Option<Vec<u8>> {
        let r = ssark::stored_range(e);
        let mut v = vec![0u8; (r.end - r.start).min(max)];
        let mut f = self.file.lock().ok()?;
        f.seek(SeekFrom::Start(r.start as u64)).ok()?;
        f.read_exact(&mut v).ok()?;
        Some(v)
    }
}

impl ArkSource for FileArk {
    fn entries(&self) -> &[Entry] {
        &self.entries
    }

    fn read(&self, e: &Entry) -> Option<Vec<u8>> {
        ssark::decode(e, &self.stored(e, usize::MAX)?)
    }

    fn head(&self, e: &Entry, n: usize) -> Option<Vec<u8>> {
        decode_head(e, &self.stored(e, head_stored_len(n))?, n)
    }
}

pub struct Files {
    resident: FileArk,
    main: FileArk,
    statics: FileArk,
    stream: FileArk,
    /// The `powerplays|` mount: every `*powerplays.ark` of the data folder.
    powerplays: Vec<FileArk>,
}

impl Files {
    pub fn open(game_dir: &Path, level: &str) -> Result<Files, String> {
        let data = game_dir.join("data");
        let lv = data.join("environments/levels");
        let sectors = lv.join(level).join("sectors");
        Ok(Files {
            resident: FileArk::open(&data.join("resident.ark"))?,
            main: FileArk::open(&lv.join(format!("{level}.ark")))?,
            statics: FileArk::open(&sectors.join(format!("{level}.static.ark")))?,
            stream: FileArk::open(&sectors.join(format!("{level}.stream.ark")))?,
            powerplays: {
                let mut v: Vec<PathBuf> = std::fs::read_dir(&data).map_err(|e| format!("{}: {e}", data.display()))?.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().ends_with("powerplays.ark"))).collect();
                v.sort();
                v.iter().map(|p| FileArk::open(p)).collect::<Result<_, _>>()?
            },
        })
    }

    pub fn powerplay_archives(&self) -> Vec<&dyn ArkSource> {
        self.powerplays.iter().map(|a| a as &dyn ArkSource).collect()
    }

    pub fn archives(&self) -> Archives<'_> {
        Archives { resident: &self.resident, main: &self.main, statics: &self.statics, stream: &self.stream }
    }
}

#[derive(Default, Clone)]
pub struct Args {
    pub game_dir: Option<PathBuf>,
    pub level: Option<String>,
    pub subtrack: Option<char>,
    pub car: Option<String>,
    pub slot: Option<usize>,
    /// Offscreen frames.
    pub png: Option<u32>,
    pub out: Option<PathBuf>,
    pub size: Option<(u32, u32)>,
    pub every: Option<u32>,
    pub view: Option<u32>,
    pub replay: Option<PathBuf>,
    pub ticks: Option<u64>,
    /// `--script "t:steer,throttle,brake;..."`: controls from second `t` on (default: the first-lap script).
    pub script: Option<String>,
    /// `--camtrace <file>`: per-tick car and camera (position, forward, up, vertical FoV) of the scripted drive, no GPU.
    pub camtrace: Option<PathBuf>,
    pub pad_debug: bool,
    /// Offscreen: race state on and the HUD drawn.
    pub hud: bool,
    /// Race state on and the level's start cinematic before the countdown (docs/27 section 9).
    pub intro: bool,
    /// `--flying-start`: the original's 5.0 s scripted rolling start instead of the locked 3-2-1 countdown (docs/41 section 10); implies race.
    pub flying_start: bool,
    /// `--camera chase|bumper|bonnet`: the player's camera at the start.
    pub camera: Option<String>,
    /// Offscreen: run the first powerplay whose name contains this (docs/46), looked at from `pp_cam`, started at tick `pp_at`.
    pub powerplay: Option<String>,
    pub pp_at: Option<u64>,
    pub pp_cam: Option<(f32, f32, f32)>,
    /// `--ai <n>`: n AI cars on the other grid slots, the player's car driven by the same pilot (an AI-only race, docs/44 section 5); `--pp-race`: the
    /// powerplay layer is fired by those drivers (docs/46 section 5.12); `--from <frame>`: first offscreen frame that is kept.
    pub ai: Option<usize>,
    pub laps: Option<u32>,
    pub pp_race: bool,
    pub from: Option<u32>,
    /// Front-end menus before the race (docs/47): title, main menu, quick play, settings.
    pub menu: bool,
    /// `--audio-test <seconds>`: scripted feed through the real output device, counters printed (docs/42 section 5.4).
    pub audio_test: Option<f32>,
    pub audio_limiter: bool,
    /// `--music-track <n>`: the `InGame_Track_nn` music event set (1 by default; the original's choice per level is not decoded).
    pub music_track: Option<u32>,
    /// `--fe-layer <name>`: offscreen picture of a front-end screen's 3D layer (docs/47 section 2.6), from `--fe-camera`, video frame `--fe-frame`.
    pub fe_layer: Option<String>,
    pub fe_camera: Option<String>,
    pub fe_frame: Option<u32>,
    /// `--menu-shots <dir> [--menu-keys enter,down,...]`: the live menu path (3D backdrop included) drawn offscreen, one `menu_<n>.png` after each key.
    pub menu_shots: Option<PathBuf>,
    pub menu_keys: Option<String>,
    /// `--menu-outcome <place>:<seconds>[:<episode>,<event>]` with `--menu-shots`: after the keys, ends a synthetic 8-car race (the human 1-based `place`,
    /// no simulation) through the real result hook and writes `menu_result.png`; for a later event of an episode the earlier ones are first won.
    pub menu_outcome: Option<String>,
}

impl Args {
    fn script(&self) -> Result<Script, String> {
        self.script.as_deref().map_or_else(|| Ok(Script::first_lap()), Script::parse)
    }

    /// `Ok(false)` when `key` is not a sandbox option.
    pub fn take(&mut self, key: &str, value: &mut dyn FnMut() -> Result<String, String>) -> Result<bool, String> {
        let num = |s: String| s.parse::<u64>().map_err(|_| format!("{key}: not a number: {s}"));
        match key {
            "--game-dir" => self.game_dir = Some(value()?.into()),
            "--level" => self.level = Some(value()?),
            "--subtrack" => self.subtrack = value()?.chars().next(),
            "--car" => self.car = Some(value()?),
            "--slot" => self.slot = Some(num(value()?)? as usize),
            "--png" => self.png = Some(num(value()?)? as u32),
            "--out" => self.out = Some(value()?.into()),
            "--every" => self.every = Some(num(value()?)? as u32),
            "--view" => self.view = Some(num(value()?)? as u32),
            "--replay" => self.replay = Some(value()?.into()),
            "--pad-debug" => self.pad_debug = true,
            "--audio-test" => self.audio_test = Some(value()?.parse::<f32>().map_err(|_| "--audio-test: not a number".to_string())?),
            "--music-track" => self.music_track = Some(num(value()?)? as u32),
            "--hud" => self.hud = true,
            "--audio-limiter" => self.audio_limiter = true,
            "--intro" => self.intro = true,
            "--flying-start" => self.flying_start = true,
            "--camera" => self.camera = Some(value()?),
            "--powerplay" => self.powerplay = Some(value()?),
            "--ai" => self.ai = Some(num(value()?)? as usize),
            "--laps" => self.laps = Some(num(value()?)? as u32),
            "--pp-race" => self.pp_race = true,
            "--from" => self.from = Some(num(value()?)? as u32),
            "--pp-at" => self.pp_at = Some(num(value()?)?),
            "--pp-cam" => {
                let v = value()?;
                let p: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                let [yaw, dist, height] = p[..] else { return Err("--pp-cam yaw,distance,height".into()) };
                self.pp_cam = Some((yaw, dist, height));
            }
            "--menu" => self.menu = true,
            "--menu-shots" => self.menu_shots = Some(value()?.into()),
            "--menu-keys" => self.menu_keys = Some(value()?),
            "--menu-outcome" => self.menu_outcome = Some(value()?),
            "--fe-layer" => self.fe_layer = Some(value()?),
            "--fe-camera" => self.fe_camera = Some(value()?),
            "--fe-frame" => self.fe_frame = Some(num(value()?)? as u32),
            "--ticks" => self.ticks = Some(num(value()?)?),
            "--script" => self.script = Some(value()?),
            "--camtrace" => self.camtrace = Some(value()?.into()),
            "--size" => {
                let v = value()?;
                let (w, h) = v.split_once('x').ok_or("--size WxH")?;
                self.size = Some((w.parse().map_err(|_| "--size WxH")?, h.parse().map_err(|_| "--size WxH")?));
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub fn active(&self) -> bool {
        self.level.is_some() || self.menu
    }

    pub fn game_dir(&self) -> Result<PathBuf, String> {
        let beside = || {
            let exe = std::env::current_exe().ok()?.parent()?.to_path_buf();
            [exe, std::env::current_dir().ok()?].into_iter().find(|d| d.join("data/resident.ark").is_file())
        };
        self.game_dir.clone().or_else(|| std::env::var_os("SS_GAME_DIR").map(PathBuf::from)).or_else(beside).ok_or_else(|| "the game folder is needed: --game-dir <path>, SS_GAME_DIR, or put the executable next to the game's data folder".into())
    }

    pub fn resident(&self) -> Result<FileArk, String> {
        FileArk::open(&self.game_dir()?.join("data/resident.ark"))
    }

    fn camera_kind(&self) -> ss_sandbox::PlayerCameraKind {
        use ss_sandbox::PlayerCameraKind as K;
        match self.camera.as_deref() {
            Some("bumper") => K::Bumper,
            Some("bonnet") => K::Bonnet,
            _ => K::Chase,
        }
    }

    pub fn options(&self) -> Options {
        let d = Options::default();
        Options { level: self.level.clone().unwrap_or(d.level), subtrack: self.subtrack.unwrap_or(d.subtrack), car: self.car.clone().unwrap_or(d.car), slot: self.slot.unwrap_or(d.slot), crop: None, race: self.hud || self.intro || self.flying_start || self.ai.is_some(), ai: self.ai.map(|count| ss_sandbox::ai::AiOptions { count, drive_player: true, ..Default::default() }), laps: self.laps.unwrap_or(d.laps), intro: self.intro, flying_start: self.flying_start, camera: self.camera_kind(), ..d }
    }

    pub fn files(&self) -> Result<Files, String> {
        Files::open(&self.game_dir()?, &self.options().level)
    }
}

/// Runs the headless modes; `None` when the arguments ask for the window.
pub fn headless(args: &Args, pref: &Pref) -> Option<Result<(), String>> {
    if let Some(secs) = args.audio_test {
        #[cfg(feature = "audio")]
        return Some(args.game_dir().and_then(|d| crate::audio::self_test(&d, args.level.as_deref().unwrap_or("downtown"), secs)));
        #[cfg(not(feature = "audio"))]
        return Some(Err(format!("--audio-test {secs}: built without the audio feature on Windows")));
    }
    if let Some(path) = &args.replay {
        return Some(replay_file(args, path));
    }
    if let Some(path) = &args.camtrace {
        return Some(camtrace_file(args, path));
    }
    if let Some(dir) = &args.menu_shots {
        return Some(menu_shots(args, dir, pref));
    }
    if let Some(layer) = &args.fe_layer {
        return Some(frontend_png(args, layer, pref));
    }
    args.png.map(|frames| offscreen_png(args, frames, pref))
}

/// The powerplay systems that stand in the world before their powerplay starts (docs/46 section 9): `None` none, `Some(None)` only the bodies that carry the open racing line over a
/// gap of the level (docs/46 section 6.2), `Some(Some(name))` the powerplays whose name contains it. `SS_REST` sets it (`0` none, `1` the carriers, `all` every powerplay as authored,
/// else a name part); by default the airport's terminal (`rca00`, the one level where the original's standing deck was measured, docs/46 section 6) and the powerplant's carriers
/// (the three road-swap stretches the AI cars fall through without them, docs/44 section 5i).
pub fn rest_filter(level: &str) -> Option<Option<String>> {
    match std::env::var("SS_REST") {
        Ok(v) if !v.is_empty() => (v != "0").then(|| (v != "1").then(|| if v == "all" { String::new() } else { v })),
        _ => default_rest(level),
    }
}

fn default_rest(level: &str) -> Option<Option<String>> {
    match level {
        "airport_test_03" => Some(Some("rca00".to_owned())),
        "powerplant" => Some(None),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::default_rest;

    #[test]
    fn the_levels_with_a_measured_gap_stand_their_road() {
        assert_eq!(default_rest("airport_test_03"), Some(Some("rca00".to_owned())));
        assert_eq!(default_rest("powerplant"), Some(None));
        assert_eq!(default_rest("downtown"), None);
    }
}

/// [`rest_filter`] for a sim without a powerplay layer (replay and camera trace files).
pub fn attach_rest(sim: &mut ss_sandbox::Sim, files: &Files, o: &ss_sandbox::Options) -> Result<(), String> {
    match rest_filter(&o.level) {
        Some(only) => sim.attach_rest(&files.archives(), &files.powerplay_archives(), o, only.as_deref()),
        None => Ok(()),
    }
}

fn replay_file(args: &Args, path: &Path) -> Result<(), String> {
    let files = args.files()?;
    let mut sim = ss_sandbox::Sim::new(&files.archives(), &args.options())?;
    attach_rest(&mut sim, &files, &args.options())?;
    let ticks = args.ticks.unwrap_or(720);
    let tsv = replay::run(&mut sim, &args.script()?, ticks, DisplayRate::Hz60, 60.0);
    std::fs::write(path, tsv).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("{ticks} ticks written to {}", path.display());
    Ok(())
}

fn camtrace_file(args: &Args, path: &Path) -> Result<(), String> {
    let files = args.files()?;
    let mut session = ss_sandbox::session::Session::new(&files.archives(), &args.options())?;
    let script = args.script()?;
    let o = args.options();
    attach_rest(&mut session.sim, &files, &o)?;
    let track = ss_sandbox::race::Track::load(&files.archives(), &o.level, o.subtrack).ok();
    let mut tsv = String::from("tick\tline_car\tline_cam\tmph\tcar_x\tcar_y\tcar_z\tcam_x\tcam_y\tcam_z\tfwd_x\tfwd_y\tfwd_z\tup_x\tup_y\tup_z\tfov_deg\thdg_x\thdg_z\n");
    for tick in 0..args.ticks.unwrap_or(720) {
        let c = script.at(tick);
        let mph = session.tick(&c).report.speed_mph;
        let (cam, car) = session.frame(1.0);
        let (f, u) = (cam.basis[2], cam.basis[1]);
        let side = |p: [f32; 3]| track.as_ref().map_or(f32::NAN, |t| t.line_side(p).0);
        tsv.push_str(&format!("{tick}\t{:.3}\t{:.3}\t{mph:.3}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.5}\t{:.5}\t{:.5}\t{:.5}\t{:.5}\t{:.5}\t{:.4}\t{:.5}\t{:.5}\n", side([car.model[12], car.model[13], car.model[14]]), side(cam.pos), car.model[12], car.model[13], car.model[14], cam.pos[0], cam.pos[1], cam.pos[2], f[0], f[1], f[2], u[0], u[1], u[2], cam.fov.to_degrees(), car.model[8], car.model[10]));
    }
    std::fs::write(path, tsv).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("camera trace written to {}", path.display());
    Ok(())
}

fn gpu(pref: &Pref) -> Result<(wgpu::Device, wgpu::Queue), String> {
    let instance = wgpu::Instance::default();
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::PRIMARY));
    let descs: Vec<_> = adapters.iter().map(|a| crate::desc(a, true)).collect();
    for l in ss_display::listing(&descs) {
        println!("{l}");
    }
    let choice = ss_display::select(&descs, pref).map_err(|e| format!("no usable GPU adapter: {e:?}"))?;
    println!("{}", choice.log);
    let adapter = &adapters[choice.index];
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: adapter.limits(),
        required_features: adapter.features() & (wgpu::Features::TEXTURE_COMPRESSION_BC | wgpu::Features::FLOAT32_FILTERABLE),
        ..Default::default()
    }))
    .map_err(|e| format!("GPU device refused: {e}"))
}

/// `--fe-layer <name> [--fe-camera <viewpoint>] [--fe-frame <n>]`: one front-end screen's 3D layer (docs/47 section 2.6) as `fe_<layer>.png` in `--out`.
fn frontend_png(args: &Args, layer: &str, pref: &Pref) -> Result<(), String> {
    let resident = args.resident()?;
    let movies = args.game_dir()?.join("data/movies");
    let (device, queue) = gpu(pref)?;
    let size = args.size.unwrap_or((1280, 720));
    let dir = args.out.clone().unwrap_or_else(|| PathBuf::from("out/frontend"));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let t0 = std::time::Instant::now();
    let shot = pollster::block_on(ss_sandbox::frontend3d::shot(&device, &queue, &resident, &|p| std::fs::read(movies.join(p.replace('\\', "/"))).ok(), layer, args.fe_camera.as_deref(), args.fe_frame.unwrap_or(0), args.car.as_deref(), size))?;
    println!("{}", shot.report);
    let p = dir.join(format!("fe_{}.png", layer.to_ascii_lowercase()));
    std::fs::write(&p, &shot.png).map_err(|e| format!("{}: {e}", p.display()))?;
    println!("{} ({:.1} s)", p.display(), t0.elapsed().as_secs_f32());
    Ok(())
}

/// `--menu-shots`: the menu session as the window path runs it, drawn at `--size` into a texture, a picture after the start and after each key.
fn menu_shots(args: &Args, dir: &Path, pref: &Pref) -> Result<(), String> {
    use ss_frontend::flow::Key;
    let resident = args.resident()?;
    let movies = args.game_dir()?.join("data/movies");
    let (device, queue) = gpu(pref)?;
    let size = args.size.unwrap_or((1280, 720));
    let format = wgpu::TextureFormat::Rgba8Unorm;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let storage: Box<dyn ss_settings::Storage> = Box::new(ss_settings::storage::MemoryStorage::default());
    let lang = ss_frontend::screens::Language::from_lang(std::env::var("SS_LANG").ok().and_then(|v| v.parse().ok()).unwrap_or(1));
    let mut layer = ss_sandbox::menu::MenuLayer::new(&device, format, &resident, lang, Default::default(), Default::default(), storage)?;
    if std::env::var_os("SS_FE_FLAT").is_none() {
        layer.attach_backdrop(&resident, movies, format)?;
    }
    layer.attach_career(&resident, Box::new(ss_settings::storage::MemoryStorage::default()), None)?;
    let out = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("menu"),
        size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = out.create_view(&Default::default());
    let keys = args.menu_keys.clone().unwrap_or_default();
    let steps: Vec<Option<Key>> = std::iter::once(None).chain(menu_key_list(&keys)?.into_iter().map(Some)).collect();
    let t0 = std::time::Instant::now();
    for (n, k) in steps.iter().enumerate() {
        if let Some(k) = k {
            layer.menu.key(*k);
        }
        for f in 0..args.fe_frame.unwrap_or(75) {
            layer.menu.update(1.0 / 30.0);
            pollster::block_on(layer.prepare(&device, &queue, &resident, size));
            layer.draw(&device, &queue, &view, size, 1.0 / 30.0);
            if f == 0 && n == 0 {
                println!("first frame {:.1} s", t0.elapsed().as_secs_f32());
            }
        }
        let rgba = ss_sandbox::png::read_rgba(&device, &queue, &out);
        let p = dir.join(format!("menu_{n:02}.png"));
        std::fs::write(&p, ss_sandbox::png::encode(size.0, size.1, &rgba)).map_err(|e| format!("{}: {e}", p.display()))?;
        println!("{} stage {:?} ({:.1} s)", p.display(), layer.menu.flow.stage, t0.elapsed().as_secs_f32());
    }
    if let Some(spec) = &args.menu_outcome {
        let mut it = spec.split(':');
        let place: usize = it.next().and_then(|v| v.parse().ok()).filter(|p| (1..=8).contains(p)).ok_or("--menu-outcome: place 1..8")?;
        let time: f32 = it.next().and_then(|v| v.parse().ok()).ok_or("--menu-outcome: seconds")?;
        let event = it.next().map(|e| e.split_once(',').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))).ok_or("--menu-outcome: episode,event")).transpose()?;
        let order = |place: usize| {
            let mut o: Vec<usize> = (1..8).collect();
            o.insert(place - 1, 0);
            ss_sandbox::menu::Outcome { order: o, time, score: -1, stats: [0; 7], scores: Vec::new() }
        };
        let played = |event| ss_sandbox::menu::Played { event, track: "downtown", subtrack: 'a', mode: "QuickRace" };
        if let Some((ep, ev)) = event {
            for v in 0..ev {
                layer.finish_race(&resident, &played(Some((ep, v))), &order(1));
            }
        }
        let summary = layer.finish_race(&resident, &played(event), &order(place)).cloned().ok_or("the results screen did not open")?;
        println!("{summary:?}");
        if let Some(r) = layer.menu.results() {
            r.failed.iter().for_each(|f| println!("results movie refused: {f}"));
        }
        let pages = layer.menu.results().map_or(0, |r| r.pages.len());
        for page in 0..pages {
            if page > 0 {
                layer.menu.key(Key::Accept);
            }
            for _ in 0..args.fe_frame.unwrap_or(75) {
                layer.menu.update(1.0 / 30.0);
                pollster::block_on(layer.prepare(&device, &queue, &resident, size));
                layer.draw(&device, &queue, &view, size, 1.0 / 30.0);
            }
            let rgba = ss_sandbox::png::read_rgba(&device, &queue, &out);
            let p = dir.join(if page == 0 { "menu_result.png".to_string() } else { format!("menu_result_{}.png", page + 1) });
            std::fs::write(&p, ss_sandbox::png::encode(size.0, size.1, &rgba)).map_err(|e| format!("{}: {e}", p.display()))?;
            println!("{}", p.display());
        }
    }
    Ok(())
}

fn offscreen_png(args: &Args, frames: u32, pref: &Pref) -> Result<(), String> {
    let files = args.files()?;
    let (device, queue) = gpu(pref)?;
    let cfg = Config { size: args.size.unwrap_or((1280, 720)), frames, every: args.every.unwrap_or(frames.max(1)), view: args.view.unwrap_or(0), hud: args.hud, pp_race: args.pp_race, from: args.from.unwrap_or(0), ..Config::default() };
    let t0 = std::time::Instant::now();
    let a = files.archives();
    let layer = match &args.powerplay {
        Some(name) => {
            let o = args.options();
            let l = pollster::block_on(ss_sandbox::powerplay::Layer::load(&device, &queue, &a, &files.powerplay_archives(), &o.level, o.subtrack, name))?;
            println!("powerplay {} at {:?}: {} models drawable, {} not found", l.pp.lib.defs[l.def].name, l.site, l.draws_len(), l.missing_models.len());
            let (yaw, dist, height) = args.pp_cam.unwrap_or((30.0, 60.0, 20.0));
            let mut l = l;
            if let Some(only) = rest_filter(&o.level) {
                pollster::block_on(l.load_rest(&device, &queue, &a, &files.powerplay_archives(), &o.level, o.subtrack, only.as_deref()));
            }
            Some((l, ss_sandbox::powerplay::View { at_tick: args.pp_at.unwrap_or(30), yaw, dist, height }))
        }
        None => match rest_filter(&args.options().level) {
            Some(only) => {
                let o = args.options();
                let mut l = pollster::block_on(ss_sandbox::powerplay::Layer::load(&device, &queue, &a, &files.powerplay_archives(), &o.level, o.subtrack, ""))?;
                l.passive = true;
                pollster::block_on(l.load_rest(&device, &queue, &a, &files.powerplay_archives(), &o.level, o.subtrack, only.as_deref()));
                Some((l, ss_sandbox::powerplay::View { at_tick: u64::MAX, yaw: 0.0, dist: 0.0, height: 0.0 }))
            }
            None => None,
        },
    };
    let out = pollster::block_on(offscreen::run_with(&device, &queue, &a, &args.options(), &args.script()?, &cfg, layer))?;
    let s = &out.stats;
    println!("loaded {} models, {} draws, {} pipelines, {} build errors, {} meshes skipped; {:.1} s in all", s.models, s.draws, s.pipelines, s.build_errors, s.meshes_skipped, t0.elapsed().as_secs_f32());
    let dir = args.out.clone().unwrap_or_else(|| PathBuf::from("out/first-lap"));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for shot in &out.shots {
        let p = dir.join(format!("frame_{:04}.png", shot.frame));
        std::fs::write(&p, &shot.png).map_err(|e| format!("{}: {e}", p.display()))?;
        println!("{}: tick {}, {:.1} % lit, mean change {:.2}", p.display(), shot.tick, shot.lit * 100.0, shot.change);
    }
    Ok(())
}

/// `up,down,left,right,enter,esc` as menu keys.
pub fn menu_key_list(keys: &str) -> Result<std::collections::VecDeque<ss_frontend::flow::Key>, String> {
    use ss_frontend::flow::Key;
    keys.split(',')
        .filter(|k| !k.is_empty())
        .map(|k| match k {
            "up" => Ok(Key::Up),
            "down" => Ok(Key::Down),
            "left" => Ok(Key::Left),
            "right" => Ok(Key::Right),
            "enter" => Ok(Key::Accept),
            "esc" => Ok(Key::Back),
            other => Err(format!("--menu-keys: unknown key {other}")),
        })
        .collect()
}
