//! Local session log for test feedback: one text file per run, never sent anywhere. On by default; off with `--no-log` or `SS_LOG=0`.
use std::{
    fs::{self, File},
    io::Write,
    path::PathBuf,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Instant, SystemTime, UNIX_EPOCH},
};

const KEEP: usize = 20;
const WINDOW_S: f64 = 30.0;
static OFF: AtomicBool = AtomicBool::new(false);
static LOG: OnceLock<Mutex<(File, Instant)>> = OnceLock::new();
static WIN: Mutex<(f64, f64, u32, f64)> = Mutex::new((0.0, 0.0, 0, 0.0));

pub fn disable() {
    OFF.store(true, Ordering::Relaxed);
}

fn dir() -> PathBuf {
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("ss-logs")));
    beside.filter(|d| fs::create_dir_all(d).is_ok()).unwrap_or_else(|| std::env::temp_dir().join("ss-logs"))
}

/// Opens the log and writes the environment header; returns the path, or `None` when logging is off or the file cannot be created.
pub fn init() -> Option<PathBuf> {
    if OFF.load(Ordering::Relaxed) || std::env::var("SS_LOG").is_ok_and(|v| v == "0") {
        return None;
    }
    let d = dir();
    fs::create_dir_all(&d).ok()?;
    let mut old: Vec<_> = fs::read_dir(&d).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "log")).collect();
    old.sort();
    for p in old.iter().take(old.len().saturating_sub(KEEP - 1)) {
        let _ = fs::remove_file(p);
    }
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let path = d.join(format!("ss-native-{secs}.log"));
    let file = File::create(&path).ok()?;
    LOG.set(Mutex::new((file, Instant::now()))).ok()?;
    line(&format!(
        "ss-native {} build {} | {} {} | {} logical cpus | unix time {secs}",
        env!("CARGO_PKG_VERSION"),
        option_env!("SS_BUILD_ID").unwrap_or("unknown"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::thread::available_parallelism().map_or(0, |n| n.get())
    ));
    let mut skip = false;
    let args: Vec<String> = std::env::args()
        .skip(1)
        .map(|a| {
            let hide = std::mem::take(&mut skip);
            skip = a == "--game-dir";
            if hide || a.starts_with("--game-dir=") { "<game folder>".into() } else { a }
        })
        .collect();
    line(&format!("args: {}", args.join(" ")));
    for (k, v) in std::env::vars().filter(|(k, _)| k.starts_with("SS_") && k != "SS_GAME_DIR") {
        line(&format!("env {k}={v}"));
    }
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        line(&format!("PANIC {info}\n{}", std::backtrace::Backtrace::force_capture()));
        prev(info);
    }));
    Some(path)
}

pub fn line(s: &str) {
    if let Some(m) = LOG.get() {
        if let Ok(mut g) = m.lock() {
            let t = g.1.elapsed().as_secs_f64();
            let _ = writeln!(g.0, "[{t:8.2}] {s}");
            let _ = g.0.flush();
        }
    }
}

static COST: Mutex<[f64; 2]> = Mutex::new([0.0; 2]);

/// Adds its lifetime to the update (`false`) or render (`true`) total of the current 30 s window.
pub struct Cost(Instant, bool);

impl Cost {
    pub fn new(render: bool) -> Self {
        Cost(Instant::now(), render)
    }
}

impl Drop for Cost {
    fn drop(&mut self) {
        if let Ok(mut c) = COST.lock() {
            c[usize::from(self.1)] += self.0.elapsed().as_secs_f64();
        }
    }
}

/// Called once per presented frame with the time in seconds: one line per 30 s window with the rate, the worst frame gap and the mean time inside update and render.
pub fn frame(now: f64) {
    if LOG.get().is_none() {
        return;
    }
    let Ok(mut w) = WIN.lock() else { return };
    if w.2 == 0 {
        *w = (now, now, 1, 0.0);
        return;
    }
    let gap = now - w.1;
    w.3 = w.3.max(gap);
    w.1 = now;
    w.2 += 1;
    if now - w.0 >= WINDOW_S {
        let c = COST.lock().map(|mut c| std::mem::take(&mut *c)).unwrap_or_default();
        let n = f64::from(w.2);
        let line_ = format!("frames: {} in {:.0} s = {:.1} fps, worst gap {:.1} ms, update {:.1} ms, render {:.1} ms per frame", w.2, now - w.0, n / (now - w.0), w.3 * 1e3, c[0] / n * 1e3, c[1] / n * 1e3);
        *w = (now, now, 1, 0.0);
        drop(w);
        line(&line_);
        return;
    }
    drop(w);
    if gap > 0.5 {
        line(&format!("stall: {:.0} ms between two frames", gap * 1e3));
    }
}
