//! The wreck and respot chain of the game logic (docs/51 section 6.16): the rider state machine of `cVehicleState` (`0x431f70`), the respot triggers of
//! `cRespot` (`0x43a420`, `0x4399a0`) and the wreck time of the race rules (`0x791250`). Each function is the executable's, replayed against the
//! original bytes in `ss/ss-modes/tests/wreck.rs` (`tools/modes/golden_e34.py`, `specs/data/modes-golden-*.tsv`).
use crate::setup::Setup;

/// Metres per second in one mile per hour as the executable stores it (`0xba7b7c`).
pub const MPH: f32 = f32::from_bits(0x3ee4_d5e7);

/// Ids of the player camera modes (`cCameraMode` constructors, argument of `0xab64c0`). The first dword of the 0x590-byte per-player block
/// (`[world+0x30]`) holds the id of the current mode (`0xa9a274`); `0x4d2730` turns it into the flags the respot reads.
pub mod camera {
    pub const PLAYER: u32 = 0;
    pub const CRASH: u32 = 1;
    pub const NEW_CRASH: u32 = 2;
    pub const SPLIT_SCREEN_CRASH: u32 = 3;
    pub const TAKE_DOWN: u32 = 5;
    pub const GAME_EVENT_SEQUENCE: u32 = 6;
    pub const POST_RACE: u32 = 7;
    pub const RUBBER_NECK: u32 = 8;
    pub const PAUSED: u32 = 9;
    pub const ONLINE_INTRO: u32 = 0xa;
    pub const WAIT_FOR_RESPOT: u32 = 0xb;

    /// The vehicle input bytes `+0x3e`, `+0x40`, `+0x3f`, `+0x48` (`0x4d2813..0x4d284d`).
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Flags {
        pub take_down_or_rubber_neck: bool,
        pub new_crash: bool,
        pub wait_for_respot: bool,
        pub take_down_ready: bool,
    }

    impl Flags {
        pub fn of(mode: u32, take_down_flag: bool) -> Flags {
            Flags { take_down_or_rubber_neck: matches!(mode, RUBBER_NECK | TAKE_DOWN), new_crash: mode == NEW_CRASH, wait_for_respot: mode == WAIT_FOR_RESPOT, take_down_ready: mode == TAKE_DOWN && take_down_flag }
        }
    }
}

/// `RaceSetup/WreckSequence/*` of the mode file (registrar `0xb79080`, readers `0x791250`, `0x791370`).
#[derive(Clone, Debug, PartialEq)]
pub struct WreckTimes {
    pub human: f32,
    pub ai: f32,
    pub scale: [f32; 8],
    /// `Post-crash rolling start speed`, mph.
    pub rolling_mph: f32,
}

impl WreckTimes {
    pub fn from_setup(s: &Setup) -> WreckTimes {
        let g = "WreckSequence";
        WreckTimes {
            human: s.num(g, "Wreck time in seconds").unwrap_or(0.0),
            ai: s.num(g, "Wreck time for AI in seconds").unwrap_or(0.0),
            scale: std::array::from_fn(|k| s.num(g, &format!("Wreck time scale for Position {}", k + 1)).unwrap_or(0.0)),
            rolling_mph: s.num(g, "Post-crash rolling start speed").unwrap_or(0.0),
        }
    }

    /// `0x791250(rank, ai)`: the base time times the scale of the 0-based position; a position past the eighth keeps the base.
    pub fn time(&self, rank: u32, ai: bool) -> f32 {
        let base = if ai { self.ai } else { self.human };
        self.scale.get(rank as usize).map_or(base, |s| *s * base)
    }

    /// Speed of a human respot, metres per second (`0x439400` human branch; a link's `Respot Speed Overwrite` above 1 mph replaces it there).
    pub fn rolling_speed(&self) -> f32 {
        self.rolling_mph * MPH
    }
}

/// `0x4399a0`: the time in the rider state passed the wreck time of the position and the crash camera is not showing.
pub fn timed_out(times: &WreckTimes, ai: bool, rank: u32, time_in_state: f32, cam: camera::Flags) -> bool {
    time_in_state > times.time(rank, ai) && !cam.new_crash
}

/// `0x43a420`, the respot trigger of a human: the wreck time ran out, or the WaitForRespot camera is up, or the takedown camera is up with its flag.
pub fn human_due(times: &WreckTimes, rank: u32, time_in_state: f32, cam: camera::Flags) -> bool {
    timed_out(times, false, rank, time_in_state, cam) || cam.wait_for_respot || cam.take_down_ready
}

pub mod rider {
    pub use crate::survival::rider::*;
}

/// What the rider update reads of the world (`0x431f70`).
#[derive(Clone, Copy, Debug, Default)]
pub struct RiderIn {
    /// `[[world+4]+0x20]` first dword: 6 or 7 while a race runs.
    pub racing_word: u32,
    /// `[[world+4]+0x10]`: the race phase; 2 lets the machine run, 6 and 7 are the racing and finished phases.
    pub phase: u32,
    /// `[input 0 + 0x7d]`: the vehicle's crash machine is not in state `0x1d` (`0x4d2a14`).
    pub crash: bool,
    /// `cRespot` output `+0xc`: a respot started this frame.
    pub started: bool,
    pub crash_pos: [f32; 3],
    /// Output `+5` of the component of global `0xd03978`.
    pub out_of_lives: bool,
    /// `cLives` outputs `+4` and `+6`.
    pub lives_gate: bool,
    pub lives_out: bool,
    /// Bytes `+0xc`, `+0xd`, `+0xe` and `+0x18` of the input of slot `0xd02d78`: human, remote, hide request, camera object.
    pub human: bool,
    pub remote: bool,
    pub hide: bool,
    pub camera_object: bool,
    /// Result of `0x4467f0`.
    pub net_mode: u32,
    /// Byte `+0x51` of the game state.
    pub flag51: bool,
    /// Result of the handle test `0x42f4e0` that gates the events posted on a change.
    pub events_ok: bool,
}

/// Side effects of one update, counted as the golden counts them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Effects {
    pub logs: u32,
    pub camera_calls: u32,
    pub events: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rider {
    /// Component `+0x34`.
    pub state: u32,
    /// Component `+0x3c`: seconds in the state.
    pub time: f32,
    /// Output `+0x18..0x20`: where the crash began.
    pub crash_pos: [f32; 3],
    /// Output `+0x14`: the car is being put back.
    pub performing: bool,
}

impl Default for Rider {
    fn default() -> Self {
        Rider { state: rider::ON_TRACK, time: 0.0, crash_pos: [0.0; 3], performing: false }
    }
}

const STATE_2_TO_3: f32 = 0.5;

impl Rider {
    /// `0x431d90`.
    fn set(&mut self, to: u32, i: &RiderIn, fx: &mut Effects) {
        if self.state != to {
            fx.logs += 1;
            self.time = 0.0;
            self.state = to;
            if i.camera_object {
                fx.camera_calls += 1;
            }
        }
    }

    fn post(i: &RiderIn, fx: &mut Effects) {
        if i.events_ok {
            fx.events += 1;
        }
    }

    /// `0x432470` for a local player: the time in state grows by `dt`, then `0x431f70` runs.
    pub fn step(&mut self, dt: f32, i: &RiderIn) -> Effects {
        self.time += dt;
        self.update(i)
    }

    /// `0x431f70`.
    pub fn update(&mut self, i: &RiderIn) -> Effects {
        let mut fx = Effects::default();
        let racing = matches!(i.racing_word, 6 | 7);
        if racing && matches!(i.phase, 0 | 1 | 3 | 4) {
            self.performing = false;
            return fx;
        }
        if racing && self.state != rider::HIDING && !i.remote && !i.human && i.hide {
            self.set(rider::HIDING, i, &mut fx);
            Self::post(i, &mut fx);
        }
        if i.phase == 7 && i.net_mode == 1 && (!racing || i.flag51) {
            self.set(rider::HIDING, i, &mut fx);
        }
        let respot_state = if i.phase == 6 { rider::CRASHED_RACING } else { rider::PERFORM_RESPOT };
        match self.state {
            rider::ON_TRACK => {
                if i.started {
                    self.set(respot_state, i, &mut fx);
                }
                if i.crash {
                    self.crash_pos = i.crash_pos;
                    self.set(rider::CRASHING, i, &mut fx);
                    Self::post(i, &mut fx);
                }
            }
            rider::CRASHING if i.started => {
                if i.out_of_lives || (i.lives_gate && i.lives_out) {
                    self.set(rider::NO_UPDATE, i, &mut fx);
                    Self::post(i, &mut fx);
                } else {
                    self.set(respot_state, i, &mut fx);
                }
            }
            rider::CRASHED_RACING if self.time > STATE_2_TO_3 => {
                self.set(rider::PERFORM_RESPOT, i, &mut fx);
                Self::post(i, &mut fx);
            }
            rider::PERFORM_RESPOT => {
                self.set(rider::ON_TRACK, i, &mut fx);
                Self::post(i, &mut fx);
            }
            _ => {}
        }
        self.performing = self.state == rider::PERFORM_RESPOT;
        fx
    }
}

/// Tweaks read by `0x439d80` (`Wrong Way Time Before Respot` `0xd06700`, `Manual Respot` `0xd066dd`, `Disable Wrong Way Respot` `0xd6afc8`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ForcedConfig {
    pub wrong_way_s: f32,
    pub manual: bool,
    pub wrong_way_disabled: bool,
    /// Debug byte `0xd6b020`: the input byte `+0x3a` (`0x8beae0`) forces a respot.
    pub debug_3a: bool,
}

/// What `0x439d80` reads of the world.
#[derive(Clone, Copy, Debug, Default)]
pub struct ForcedIn {
    /// Vehicle input bytes `+0x39` (bit of the respot request mask), `+0x18`, `+0x3b`, `+0x3c`.
    pub request: bool,
    pub vehicle_18: bool,
    pub vehicle_3a: bool,
    pub vehicle_3b: bool,
    pub vehicle_3c: bool,
    /// `cTrackLogic` output `+5` (the off-track time above `Off Track Limit`, not read by the port) and `+0xc` (the seconds driven against the link, `wrongway::WrongWay`).
    pub wrong_way_5: bool,
    pub wrong_way_s: f32,
    /// Input 0 `+8`: height of the car.
    pub y: f32,
    pub rider_state: u32,
    pub rider_performing: bool,
    pub racing_word: u32,
    /// Byte `+0xd` of the input of slot `0xd02d78`, byte `+0x12`: the manual respot button.
    pub remote: bool,
    pub manual_button: bool,
    pub race_over: bool,
    /// Progress component `+0x53c`.
    pub progress_53c: f32,
}

/// Height under which the car counts as fallen out of the world (`0xba7e88`).
pub const FALL_Y: f32 = -200.0;

/// `0x439d80`: whether a respot is due at once, and the wrong-way flag it stores at `cRespot` output `+0xe` (the byte `cLives` reads as the respot being busy).
pub fn forced(c: &ForcedConfig, i: &ForcedIn) -> (bool, bool) {
    let wrong_way = i.wrong_way_s > c.wrong_way_s && !c.wrong_way_disabled;
    let mut b = i.request || i.wrong_way_5 || FALL_Y > i.y || wrong_way;
    b |= c.manual && i.manual_button;
    b |= !rider::wrecked(i.rider_state) && i.vehicle_18;
    b |= c.debug_3a && i.vehicle_3a;
    b |= i.vehicle_3b || i.vehicle_3c;
    b |= matches!(i.racing_word, 6 | 7) && i.rider_performing && i.remote;
    (if i.race_over { i.progress_53c >= 0.0 || b } else { b }, wrong_way)
}

/// What `cNewCrashCameraMode::NextMode` (`0xab2ec0`) reads of the mode (`+0x18` the shot list is over, `+0x2c` first frame, `+0x10` seconds) and of the camera input.
#[derive(Clone, Copy, Debug, Default)]
pub struct NewCrashIn {
    pub done: bool,
    pub first: bool,
    pub seconds: f32,
    /// Camera input bytes `+0x100`, `+0x102`, `+0x1a0` and whether the `outro_p` / `intro_p` tags are in the set at `+0x60`.
    pub ctx_100: bool,
    pub ctx_102: bool,
    pub ctx_1a0: bool,
    pub outro_tag: bool,
    pub intro_tag: bool,
}

/// The longest the crash camera runs: `NextMode` hands over to WaitForRespot above this many seconds (`0xba3850`), and the shot chooser `0xab35d0` starts no shot in the last 0.75 s of them.
pub const CRASH_CAMERA_MAX_S: f32 = 3.0;

/// `0xab2ec0`: WaitForRespot once the shots are over after the first frame, or after 3 s on the first-frame flag; the cutscene id 6 for the start and finish tags; else the mode itself.
pub fn new_crash_next(i: &NewCrashIn) -> u32 {
    if (i.done && !i.first) || (i.first && i.seconds > CRASH_CAMERA_MAX_S) {
        return camera::WAIT_FOR_RESPOT;
    }
    if i.ctx_100 && i.ctx_102 && (i.outro_tag || (i.intro_tag && i.ctx_1a0)) {
        camera::GAME_EVENT_SEQUENCE
    } else {
        camera::NEW_CRASH
    }
}

/// The player camera as far as the respot sees it (the mode id of the 0x590-byte block): the crash flag of the camera input (`0x4c0750`: the vehicle's crash machine is out of
/// state `0x1d`) starts the NewCrash mode (`0xab3c40` through `0xab6540`); it runs its shots, whose list this stand-in replaces by their longest total **[inf]**, then hands
/// over to WaitForRespot, which stays until the car is back **[inf]**.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub mode: u32,
    seconds: f32,
    first: bool,
}

impl Default for Camera {
    fn default() -> Self {
        Camera { mode: camera::PLAYER, seconds: 0.0, first: false }
    }
}

impl Camera {
    pub fn update(&mut self, dt: f32, crash: bool) {
        let next = match self.mode {
            camera::NEW_CRASH => {
                self.seconds += dt;
                if self.seconds > dt {
                    self.first = false;
                }
                let done = self.seconds >= CRASH_CAMERA_MAX_S;
                new_crash_next(&NewCrashIn { done, first: self.first, seconds: self.seconds, ..NewCrashIn::default() })
            }
            camera::WAIT_FOR_RESPOT if !crash => camera::PLAYER,
            camera::WAIT_FOR_RESPOT => camera::WAIT_FOR_RESPOT,
            _ if crash => camera::NEW_CRASH,
            _ => camera::PLAYER,
        };
        if next != self.mode {
            self.mode = next;
            self.seconds = 0.0;
            self.first = next == camera::NEW_CRASH;
        }
    }
}

/// One tick of the wreck chain for the human: camera, rider state, `cRespot`.
pub struct Wreck {
    pub times: WreckTimes,
    pub cfg: ForcedConfig,
    pub rider: Rider,
    pub camera: Camera,
    /// `cRespot` output `+0xc` of the last update: the rider reads it on the next one.
    started: bool,
    /// Output `+0xe`: the respot is a wrong-way one (`cLives` does not take a life for it).
    pub wrong_way: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    pub dt: f32,
    pub crash: bool,
    /// The race word of the game state is 6 and the phase 6 (racing).
    pub racing: bool,
    pub rank: u32,
    pub forced: ForcedIn,
    pub lives_gate: bool,
    pub lives_out: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Out {
    /// `cRespot` started a respot on this update (its output `+0xc`): the placement is read now.
    pub started: bool,
    /// The rider is in PERFORM_RESPOT: the car is put back this tick.
    pub perform: bool,
    pub state: u32,
    pub previous_state: u32,
}

impl Wreck {
    pub fn new(times: WreckTimes, cfg: ForcedConfig) -> Wreck {
        Wreck { times, cfg, rider: Rider::default(), camera: Camera::default(), started: false, wrong_way: false }
    }

    /// The link search found no place: `0x43b7c0` returns before it sets the output `+0xc`, so no respot starts on this update.
    pub fn cancel_start(&mut self) {
        self.started = false;
    }

    /// `cRespot` output `+0xc` of the last update.
    pub fn started(&self) -> bool {
        self.started
    }

    pub fn update(&mut self, f: &Frame) -> Out {
        self.camera.update(f.dt, f.crash);
        let previous_state = self.rider.state;
        let word = if f.racing { 6 } else { 0 };
        let input = RiderIn {
            racing_word: word,
            phase: if f.racing { 6 } else { 2 },
            crash: f.crash,
            started: self.started,
            crash_pos: [0.0; 3],
            lives_gate: f.lives_gate,
            lives_out: f.lives_out,
            human: true,
            ..RiderIn::default()
        };
        self.rider.step(f.dt, &input);
        let mut forced_in = f.forced;
        forced_in.rider_state = self.rider.state;
        forced_in.rider_performing = self.rider.performing;
        forced_in.racing_word = word;
        let (forced, wrong_way) = forced(&self.cfg, &forced_in);
        self.wrong_way = wrong_way;
        let cam = camera::Flags::of(self.camera.mode, false);
        self.started = if self.rider.state == rider::NO_UPDATE {
            false
        } else {
            (self.rider.state == rider::CRASHING || forced) && (forced || human_due(&self.times, f.rank, self.rider.time, cam))
        };
        Out { started: self.started, perform: self.rider.performing, state: self.rider.state, previous_state }
    }
}

/// `0x439400`, the human branch: a link's `Respot Speed Overwrite` above 1 mph is the speed (second result true); else the post-crash rolling start speed less
/// `(lead + 0.5) * 0xd06758` mph when the vehicle input flag `+0x41` is set, not below zero. Metres per second.
pub fn human_speed(times: &WreckTimes, link_override_mph: f32, lead: Option<(f32, f32)>) -> (f32, bool) {
    if link_override_mph > 1.0 {
        return (link_override_mph * MPH, true);
    }
    let v = times.rolling_mph * MPH;
    let Some((seconds, scale)) = lead else { return (v, false) };
    let v = v - (seconds + 0.5) * scale * MPH;
    (if 0.0 > v { 0.0 } else { v }, false)
}

/// `Logic/Respot/Delay` and `NearPlayerDelay` of `RaceSetupStatic` (`0xd066de`, `0xd066df`, `0xd066e0`, `0xd066e4`, `0xd066f8`).
#[derive(Clone, Debug, PartialEq)]
pub struct AiGateConfig {
    pub pop_out: bool,
    pub pop_in: bool,
    /// `Maximum Respot Delay Time for Non Human Players` (5 s in the file) and `Additional Seconds Allowed to Wait for Visibility Delays` (2 s).
    pub max_delay_s: f32,
    pub extra_s: f32,
    /// `Maximum Delay Duration` of the near-player delay (3 s).
    pub near_max_s: f32,
    /// `Minimum Time to Player` (`0xd066f0`, 0.75 s) and `Near Player Arc Half Angle` (`0xd066f4`, 30), which `0x439800` takes to the cosine as radians **[obs]**.
    pub near_min_s: f32,
    pub near_arc: f32,
    /// `Logic/Respot/TrackCurvature`: the look-ahead distances and weights of the curvature, and the curve from it to the speed an AI car is respotted at (`0xd6b070`).
    pub curv_dist: [f32; 3],
    pub curv_weight: [f32; 3],
    pub curve: Vec<f32>,
    pub curve_max: f32,
    pub curve_scale: f32,
}

impl AiGateConfig {
    /// `RaceSetupStatic` (`gamelogic/racesetupstatic.params`): `Logic/Respot/Delay` and `Logic/Respot/NearPlayerDelay`.
    pub fn from_static(s: &Setup) -> AiGateConfig {
        let (d, n, c) = ("RaceSetupStatic/Logic/Respot/Delay", "RaceSetupStatic/Logic/Respot/NearPlayerDelay", "RaceSetupStatic/Logic/Respot/TrackCurvature");
        AiGateConfig {
            pop_in: s.flag(d, "AI Pop In Prevention System Enabled"),
            pop_out: s.flag(d, "AI Pop Out Prevention System Enabled"),
            extra_s: s.num(d, "Additional Seconds Allowed to Wait for Visibility Delays").unwrap_or(0.0),
            max_delay_s: s.num(d, "Maximum Respot Delay Time for Non Human Players (Used for VehicleVisibility delays)").unwrap_or(0.0),
            near_max_s: s.num(n, "Maximum Delay Duration").unwrap_or(0.0),
            near_min_s: s.num(n, "Minimum Time to Player").unwrap_or(0.0),
            near_arc: s.num(n, "Near Player Arc Half Angle").unwrap_or(0.0),
            curv_dist: std::array::from_fn(|k| s.num(c, &format!("Point {k}: Distance")).unwrap_or([10.0, 50.0, 100.0][k])),
            curv_weight: std::array::from_fn(|k| s.num(c, &format!("Point {k}: Weight")).unwrap_or([0.5, 0.3, 0.2][k])),
            curve: s.list(c, "CurvatureVsSpeed"),
            curve_max: s.num(c, "CurvatureVsSpeed_SpeedMax").unwrap_or(1.0),
            curve_scale: s.num(c, "CurvatureVsSpeed_OrdinateScale").unwrap_or(1.0),
        }
    }
}

/// Another racer as the gate sees it: its rider state, whether its respot started this frame, and the seconds since its last respot (`cRespot` output `+8`).
#[derive(Clone, Copy, Debug)]
pub struct Other {
    pub state: u32,
    pub started: bool,
    pub since_respot_s: f32,
}

/// `Time before player arrives at AI cut off point` (`0xd03da8`): the executable's value, no file sets the key.
pub const ARRIVAL_CUTOFF_S: f32 = 2.0;

/// A human racer as the `VehicleVisibility` component (`0x431050`) copies it each frame: position (`+4`), velocity (`+0x14`) and the vector at `+0x34` of the vehicle output
/// (the car's forward axis **[inf]**).
#[derive(Clone, Copy, Debug)]
pub struct Viewer {
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub dir: [f32; 3],
}

/// What `0x430e50` and `0x431120` make of a point and the humans (replayed on the interpreter, `tools/modes/golden_a38.py`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrival {
    /// `0x430e50`: the smallest `distance / (2 x speed)` over the humans faster than 1 m/s, plus 1 for one that has the point behind it; 10 with none.
    pub view: f32,
    /// Component output `+0xc` and `+0x10`: a human with the point ahead of it, and the smallest `distance / speed` of those (10 with none).
    pub approaching: bool,
    pub seconds: f32,
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let n = ((v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]).sqrt();
    if n == 0.0 {
        [0.0; 3]
    } else {
        [v[0] / n, v[1] / n, v[2] / n]
    }
}

/// `0x430e50` and `0x431120` for the point `p`. A human at 1 m/s or less counts for neither: an idle human never holds an AI car back.
pub fn arrival(viewers: &[Viewer], p: [f32; 3]) -> Arrival {
    let mut a = Arrival { view: 10.0, approaching: false, seconds: 10.0 };
    for v in viewers {
        let speed2 = (v.vel[0] * v.vel[0] + v.vel[1] * v.vel[1]) + v.vel[2] * v.vel[2];
        if speed2 <= 1.0 {
            continue;
        }
        let speed = speed2.sqrt();
        let d = [p[0] - v.pos[0], p[1] - v.pos[1], p[2] - v.pos[2]];
        let len = ((d[0] * d[0] + d[1] * d[1]) + d[2] * d[2]).sqrt();
        let (dn, wn) = (unit(d), unit(v.dir));
        let ahead = dn[0] * wn[0] + dn[1] * wn[1] + dn[2] * wn[2] >= 0.0;
        let t = len / (ARRIVAL_CUTOFF_S * speed) + if ahead { 0.0 } else { 1.0 };
        a.view = a.view.min(t);
        if ahead && a.seconds > len / speed {
            a.seconds = len / speed;
            a.approaching = true;
        }
    }
    a
}

/// Another racer as `0x439800` sees it: position, velocity and rider state (states 1 to 3, a wreck being put back, do not count: `0x431a20`).
#[derive(Clone, Copy, Debug)]
pub struct Mover {
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub state: u32,
}

/// `0x439800`: a respot at `p`, heading `h` (unit) at `speed` m/s, is near a racer in the arc of `cos(arc)` ahead of or behind it that it reaches (or that reaches it) within
/// `min_s` seconds. `own` is skipped; every other racer counts, AI cars too.
pub fn near_player(movers: &[Mover], own: usize, p: [f32; 3], h: [f32; 3], speed: f32, min_s: f32, arc: f32) -> bool {
    let cos = f64::from(arc).cos() as f32;
    movers.iter().enumerate().any(|(k, m)| {
        if k == own || (1..=3).contains(&m.state) {
            return false;
        }
        let closing = speed - ((m.vel[0] * m.vel[0] + m.vel[1] * m.vel[1]) + m.vel[2] * m.vel[2]).sqrt();
        let d = [m.pos[0] - p[0], m.pos[1] - p[1], m.pos[2] - p[2]];
        let len = ((d[0] * d[0] + d[1] * d[1]) + d[2] * d[2]).sqrt();
        let dn = unit(d);
        let dot = h[0] * dn[0] + h[1] * dn[1] + h[2] * dn[2];
        if dot.abs() < cos {
            return false;
        }
        let t = len / closing * if dot < 0.0 { -1.0 } else { 1.0 };
        min_s > t && t >= 0.0
    })
}

/// Seconds that another racer's respot keeps this one waiting (`0xc6fe50`).
pub const RESPOT_SPACING_S: f32 = 0.25;

#[derive(Clone, Debug)]
pub struct AiGateIn<'a> {
    pub take_down_or_rubber_neck: bool,
    pub others: &'a [Other],
    pub ai: bool,
    pub timed_out: bool,
    /// `0x439680`: a victim of wreckage still being waited for.
    pub victim: bool,
    /// Output of the component of global `0xd03dfc` for this car: `+0xc` flag and `+0x10` seconds ([`Arrival`]: a human is heading for the car, and in how long).
    pub in_view: bool,
    pub in_view_s: f32,
    /// `0x430e50` of the respot point ([`Arrival::view`]): under 1 a human reaches the point within two seconds.
    pub view: f32,
    pub has_link: bool,
    /// `0x439800`: the point is near a human (`Minimum Time to Player`, `Near Player Arc Half Angle`).
    pub near_player: bool,
}

/// The accumulators of `0x43a450` (`cRespot +0x70`, `+0x74`, `+0x80`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiGate {
    pub pop_out_s: f32,
    pub pop_in_s: f32,
    pub near_player_s: f32,
}

impl AiGate {
    /// `0x43a450`: whether the car without a human is respotted now.
    pub fn update(&mut self, c: &AiGateConfig, i: &AiGateIn, dt: f32) -> bool {
        if i.take_down_or_rubber_neck {
            return false;
        }
        if i.others.iter().any(|o| (o.state != rider::CRASHING || o.started) && RESPOT_SPACING_S > o.since_respot_s) {
            return false;
        }
        if !i.timed_out || i.victim {
            return false;
        }
        if c.pop_out && i.ai && i.in_view && c.extra_s > i.in_view_s && c.extra_s * 2.0 + c.max_delay_s > i.in_view_s {
            self.pop_out_s += dt;
            return false;
        }
        if c.pop_in && i.ai && i.view < 1.0 {
            self.pop_in_s += dt;
            return false;
        }
        if !i.has_link {
            return false;
        }
        if c.near_max_s > self.near_player_s && i.near_player {
            self.near_player_s += dt;
            return false;
        }
        true
    }
}
