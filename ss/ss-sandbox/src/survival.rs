//! A Survival (`Nemesis`) event on the sim (docs/51 sections 6.14 and 6.16): the rules of `ss_modes::run::Survival` fed with what the car does. The trucks are points on the
//! circuit (`ss_modes::convoy`). A wreck is the vehicle's crash machine leaving state `0x1d`; the rider state, the camera that holds the car and the respot are
//! `ss_modes::wreck`, and the car is put back behind the truck the pass rule expects next.
use ss_driving::car::Car;
use ss_driving::chassis_feed::Materials;
use ss_driving::crash_params::CrashText;
use ss_modes::run::{Frame, Survival};
use ss_modes::survival::place_of;
use ss_modes::wreck::{self, ForcedConfig, ForcedIn, Wreck, WreckTimes};
use ss_modes::Setup;
use ss_physics::World;
use ss_vehicle::crash_ctx::Lcg;
use std::sync::Arc;

/// Metres behind the truck that the respot puts the car (`0x43a6a0`, the constant `0xba7e94`).
pub const BEHIND_M: f32 = 80.0;

/// What the car did on one racing tick.
#[derive(Clone, Copy, Debug)]
pub struct Feed {
    pub circuit: f32,
    pub distance: f32,
    pub mph: f32,
    /// The crash machine of the car is out of normal driving (`veh+0x67c != 0x1d`).
    pub crash: bool,
    /// Height of the car (`input 0 + 8`).
    pub y: f32,
    pub dt: f32,
}

pub struct Run {
    pub run: Option<Survival>,
    setup: Setup,
    template: Setup,
    /// The seven generated scores of the track overlay (`mode::options`); entry 0 is the human's slot.
    pub scores: [f32; 8],
    wreck: Wreck,
    crash: Option<Arc<ss_vehicle::crash_state::CrashConfig>>,
    /// The generator of the crash machine (`0xd48974`), present once the car runs it.
    pub rng: Option<Lcg>,
    /// Where the respot in progress puts the car: metres along the main route and the speed, fixed when it started.
    target: Option<(f32, f32)>,
    /// The rider is in PERFORM_RESPOT on this tick: the sim puts the car at [`Run::target`].
    pub respot_now: bool,
}

impl Run {
    /// `crash`: the text of `vehicles/crashstate/generic.params`; without it the car does not run the crash machine and no wreck is seen.
    pub fn new(setup: Setup, template: Setup, scores: [f32; 8], crash: Option<&str>) -> Run {
        let wreck = Wreck::new(WreckTimes::from_setup(&setup), ForcedConfig { wrong_way_s: 6.0, manual: false, wrong_way_disabled: false, debug_3a: false });
        let crash = crash.and_then(CrashText::parse).map(|t| Arc::new(t.config().0));
        Run { run: None, setup, template, scores, wreck, crash, rng: None, target: None, respot_now: false }
    }

    /// Starts the crash machine of `car` once (idempotent); false when the run has no crash file.
    pub fn attach(&mut self, car: &mut Car, world: &mut World, materials: &Materials) -> bool {
        let Some(cfg) = self.crash.clone() else { return false };
        if self.rng.is_none() {
            car.enable_crash(cfg);
            car.enable_contacts(world, materials);
            self.rng = Some(Lcg::AT_START);
        }
        true
    }

    /// The respot in progress: metres along the main route (where the car stands after it) and the speed in metres per second.
    pub fn target(&self) -> Option<(f32, f32)> {
        self.target
    }

    /// The truck the pass rule expects next is the one the respot goes behind (`0x43a6a0`, single player: `(passes + 1) mod trucks`).
    fn respot_target(&self) -> Option<(f32, f32)> {
        let run = self.run.as_ref()?;
        let n = run.convoy.trucks.len() as i32;
        let next = run.convoy.trucks.get((run.convoy.last + 1).rem_euclid(n.max(1)) as usize)?;
        Some(((next.s - BEHIND_M).rem_euclid(run.convoy.circuit), self.wreck.times.rolling_speed()))
    }

    /// One racing tick; `circuit` and `distance` place the convoy on the first call.
    pub fn update(&mut self, f: &Feed) {
        self.respot_now = false;
        if self.run.is_none() {
            let starts: Vec<f32> = (0..8).filter_map(|k| self.setup.num("Nemesis/Demolition", &format!("{k} Initial distance from racing line"))).collect();
            self.run = Survival::new(&self.setup, &self.template, f.circuit, f.distance, &starts);
        }
        if self.run.is_none() || self.over() {
            return;
        }
        let (rank, out_of_lives) = (self.place() as u32, self.run.as_ref().is_some_and(|r| r.lives.out_of_lives));
        let out = self.wreck.update(&wreck::Frame { dt: f.dt, crash: f.crash, racing: true, rank, forced: ForcedIn { y: f.y, ..ForcedIn::default() }, lives_gate: true, lives_out: out_of_lives });
        if out.started {
            self.target = self.respot_target();
        }
        self.respot_now = out.perform;
        let run = self.run.as_mut().expect("built above");
        run.update(&Frame { dt: f.dt, distance: f.distance, speed_mph: f.mph, state: out.state, respot_busy: self.wreck.wrong_way, racing: true });
    }

    pub fn state(&self) -> u32 {
        self.wreck.rider.state
    }

    /// The camera mode id the respot reads (`ss_modes::wreck::camera`).
    pub fn camera_mode(&self) -> u32 {
        self.wreck.camera.mode
    }

    /// 0-based place of the human among the generated scores right now.
    pub fn place(&self) -> usize {
        self.run.as_ref().map_or(7, |r| place_of(r.score, &self.scores))
    }

    pub fn over(&self) -> bool {
        self.run.as_ref().is_some_and(Survival::over)
    }
}
