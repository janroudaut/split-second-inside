use std::fmt;

pub const SIM_HZ: f64 = 60.0;
pub const BASE_RATES: [f64; 6] = [30.0, 60.0, 120.0, 144.0, 165.0, 240.0];
pub const MAX_HZ: f64 = 1000.0;
/// Relative slack when comparing a rate with the monitor rate (59.94 vs 60, 143.98 vs 144).
const TOL: f64 = 0.005;
/// Final busy-wait before a frame deadline; coarse OS sleeps (15.6 ms timers on Windows) overshoot by about this much.
pub const SPIN_S: f64 = 0.002;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresentMode {
    Fifo,
    FifoRelaxed,
    Mailbox,
    Immediate,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RateSetting {
    Original30,
    Fixed(f64),
    MatchMonitor,
    Uncapped,
}

impl RateSetting {
    /// `original`, `match`, `uncapped`, or a rate in Hz (`144`, `143.9`, `60hz`).
    pub fn parse(s: &str) -> Result<Self, String> {
        let t = s.trim().to_ascii_lowercase();
        match t.as_str() {
            "original" => return Ok(Self::Original30),
            "match" | "monitor" | "native" => return Ok(Self::MatchMonitor),
            "uncapped" | "unlimited" | "off" => return Ok(Self::Uncapped),
            _ => {}
        }
        match t.trim_end_matches("hz").trim().parse::<f64>() {
            Ok(v) if v.is_finite() && v > 0.0 => Ok(Self::Fixed(v)),
            _ => Err(format!("invalid display rate {s:?} (original, match, uncapped or a positive number of Hz)")),
        }
    }
}

/// What the card and the screen expose. On the web, `monitor_mhz` is the measured rAF cadence and `modes` is `[Fifo]`.
#[derive(Clone, Debug, Default)]
pub struct Caps {
    pub monitor_mhz: Option<u32>,
    pub variable_refresh: bool,
    pub modes: Vec<PresentMode>,
}

impl Caps {
    fn monitor_hz(&self) -> Option<f64> {
        self.monitor_mhz.filter(|&m| m > 0).map(|m| f64::from(m) / 1000.0)
    }

    fn has(&self, m: PresentMode) -> bool {
        m == PresentMode::Fifo || self.modes.contains(&m)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pacing {
    /// `Present` blocks on the vertical blank and is the only limiter.
    VsyncLocked,
    /// Sleep to the deadline minus `spin_s`, then spin; `Present` is vsynced on top.
    Timer { period_s: f64, spin_s: f64 },
    Unpaced,
}

/// Vertical blanks between two presented frames, for a target below the monitor rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cadence {
    Smooth,
    Uneven { min_vblanks: u32, max_vblanks: u32 },
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reason {
    ExceedsMonitor { monitor_hz: f64 },
    AboveMax,
    MonitorUnknown,
    UncappedNeedsMailboxOrImmediate,
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ExceedsMonitor { monitor_hz } => write!(f, "requested rate exceeds the monitor rate, capped to {monitor_hz:.2} Hz"),
            Self::AboveMax => write!(f, "requested rate above {MAX_HZ} Hz, capped"),
            Self::MonitorUnknown => f.write_str("monitor rate unknown, request kept; vsync will limit it"),
            Self::UncappedNeedsMailboxOrImmediate => f.write_str("surface offers neither Mailbox nor Immediate, locked to vsync"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// `None` when unbounded or unknown (vsync-locked on an unknown monitor).
    pub target_hz: Option<f64>,
    pub present: PresentMode,
    pub pacing: Pacing,
    pub cadence: Cadence,
    /// Renders per 1/60 s simulation tick, for diagnostics.
    pub renders_per_tick: Option<f64>,
    pub reason: Option<Reason>,
}

impl Plan {
    pub fn describe(&self) -> String {
        let t = self.target_hz.map_or("unbounded".to_string(), |h| format!("{h:.2} Hz"));
        let mut s = format!("display: target {t}, present {:?}, pacing {:?}, cadence {:?}", self.present, self.pacing, self.cadence);
        if let Some(r) = self.renders_per_tick {
            s += &format!(", {r:.3} renders/tick");
        }
        if let Some(r) = &self.reason {
            s += &format!("; {r}");
        }
        s
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= b * TOL
}

fn locked(target: Option<f64>, reason: Option<Reason>) -> Plan {
    Plan { target_hz: target, present: PresentMode::Fifo, pacing: Pacing::VsyncLocked, cadence: Cadence::Smooth, renders_per_tick: target.map(|t| t / SIM_HZ), reason }
}

pub fn plan(setting: RateSetting, caps: &Caps) -> Plan {
    let m = caps.monitor_hz();
    let (mut t, mut reason) = match setting {
        RateSetting::Uncapped => {
            return match [PresentMode::Mailbox, PresentMode::Immediate].into_iter().find(|&p| caps.has(p)) {
                Some(present) => Plan { target_hz: None, present, pacing: Pacing::Unpaced, cadence: Cadence::Smooth, renders_per_tick: None, reason: None },
                None => locked(m, Some(Reason::UncappedNeedsMailboxOrImmediate)),
            };
        }
        RateSetting::MatchMonitor => return locked(m, m.is_none().then_some(Reason::MonitorUnknown)),
        RateSetting::Original30 => (30.0, None),
        RateSetting::Fixed(h) if h > MAX_HZ => (MAX_HZ, Some(Reason::AboveMax)),
        RateSetting::Fixed(h) => (h.max(1.0), None),
    };
    match m {
        Some(m) if t > m * (1.0 + TOL) => {
            t = m;
            reason = Some(Reason::ExceedsMonitor { monitor_hz: m });
        }
        None if t > 30.0 => reason = reason.or(Some(Reason::MonitorUnknown)),
        _ => {}
    }
    let cadence = match m {
        _ if caps.variable_refresh => Cadence::Smooth,
        None => Cadence::Unknown,
        Some(m) => {
            let r = m / t;
            if near(r, r.round()) { Cadence::Smooth } else { Cadence::Uneven { min_vblanks: r.floor() as u32, max_vblanks: r.ceil() as u32 } }
        }
    };
    if m.is_some_and(|m| near(t, m)) {
        return locked(m, reason);
    }
    Plan { target_hz: Some(t), present: PresentMode::Fifo, pacing: Pacing::Timer { period_s: 1.0 / t, spin_s: SPIN_S }, cadence, renders_per_tick: Some(t / SIM_HZ), reason }
}

/// Rates for a settings menu: the standard ones the monitor can show, plus its native rate.
pub fn offered_rates(caps: &Caps) -> Vec<f64> {
    let m = caps.monitor_hz();
    let mut v: Vec<f64> = BASE_RATES.into_iter().filter(|&r| m.is_none_or(|m| r <= m * (1.0 + TOL))).collect();
    if let Some(m) = m {
        v.retain(|&r| !near(r, m));
        v.push(m);
    }
    v.sort_by(f64::total_cmp);
    v
}

/// Nominal panel rates; a measurement within 1 % of one snaps to it (rAF timestamps are quantised to 0.1 ms, which reads 240 Hz as 238 Hz).
const NOMINAL_HZ: [f64; 24] = [24.0, 25.0, 30.0, 48.0, 50.0, 59.94, 60.0, 72.0, 75.0, 85.0, 90.0, 100.0, 119.88, 120.0, 144.0, 165.0, 180.0, 200.0, 240.0, 280.0, 300.0, 360.0, 480.0, 540.0];

/// Refresh rate in mHz from successive `requestAnimationFrame` timestamps (ms): mean of the frame times within 50 % of the median
/// (dropped frames ignored), snapped to a nominal rate within 1 %.
pub fn refresh_mhz_from_timestamps(ts_ms: &[f64]) -> Option<u32> {
    let d: Vec<f64> = ts_ms.windows(2).map(|w| w[1] - w[0]).filter(|&x| x > 0.0).collect();
    if d.len() < 5 {
        return None;
    }
    let mut sorted = d.clone();
    sorted.sort_by(f64::total_cmp);
    let median = sorted[sorted.len() / 2];
    let kept: Vec<f64> = d.into_iter().filter(|&x| (0.5 * median..=1.5 * median).contains(&x)).collect();
    let hz = 1e3 * kept.len() as f64 / kept.iter().sum::<f64>();
    let snapped = NOMINAL_HZ.iter().copied().filter(|&n| (hz - n).abs() <= 0.01 * n).min_by(|a, b| (hz - a).abs().total_cmp(&(hz - b).abs()));
    Some((snapped.unwrap_or(hz) * 1000.0).round() as u32)
}

/// Deadline computation for `Pacing::Timer`; times in seconds from any monotonic origin. No catch-up after a late frame.
pub struct Pacer {
    period_s: f64,
    at: Option<f64>,
}

impl Pacer {
    pub fn new(period_s: f64) -> Self {
        Self { period_s, at: None }
    }

    /// Call right after presenting a frame; returns when the next frame should start.
    pub fn next_deadline(&mut self, now: f64) -> f64 {
        let d = self.at.map_or(now + self.period_s, |p| (p + self.period_s).max(now));
        self.at = Some(d);
        d
    }
}
