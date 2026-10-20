//! A Survival (`Nemesis`) event on the sim (docs/51 section 9): the rules of `ss_modes::run::Survival` fed with what the car does. The trucks are points on the
//! circuit (`ss_modes::convoy`), the rider state comes from a wreck detector, and a wrecked car is put back at the last checkpoint.
use ss_modes::run::{Frame, Survival};
use ss_modes::survival::{place_of, rider};
use ss_modes::Setup;

/// Ticks of the speed window the impact test looks back over (2 s).
const WINDOW: usize = 120;
/// A wreck is a loss of at least this many mph within the window that leaves under [`KEEP`] of the peak while the driver is not braking **[inf]**: the crash machine
/// is not wired in the sim, so a car stopped by something stands in for the crash flag the exe's `cVehicleState` takes from the vehicle (`[ebp+0xc]` of `0x431f70`).
const DROP_MPH: f32 = 35.0;
const KEEP: f32 = 0.6;
/// Seconds upside down that count as a wreck **[inf]**.
const FLIPPED_S: f32 = 1.5;
/// Rider state timeline after a wreck: state 2 for 0.5 s (docs/51 section 6.5), then the respot (state 3) until the car is back on the track **[inf]**.
const CRASHED_S: f32 = 0.5;
const RESPOT_S: f32 = 1.5;

pub struct Run {
    pub run: Option<Survival>,
    setup: Setup,
    template: Setup,
    /// The seven generated scores of the track overlay (`mode::options`); entry 0 is the human's slot.
    pub scores: [f32; 8],
    speeds: [f32; WINDOW],
    next: usize,
    flipped: f32,
    state: u32,
    state_time: f32,
    /// A wreck was recognised on the last [`Run::update`]: the sim respawns the car when the respot state begins.
    pub respot_now: bool,
}

impl Run {
    pub fn new(setup: Setup, template: Setup, scores: [f32; 8]) -> Run {
        Run { run: None, setup, template, scores, speeds: [0.0; WINDOW], next: 0, flipped: 0.0, state: rider::ON_TRACK, state_time: 0.0, respot_now: false }
    }

    /// The car was moved by something other than driving.
    pub fn teleported(&mut self) {
        self.speeds = [0.0; WINDOW];
        self.flipped = 0.0;
    }

    fn wrecked(&mut self, mph: f32, up_y: f32, braking: bool, dt: f32) -> bool {
        let peak = self.speeds.iter().copied().fold(0.0, f32::max);
        self.speeds[self.next] = mph;
        self.next = (self.next + 1) % WINDOW;
        self.flipped = if up_y < 0.1 { self.flipped + dt } else { 0.0 };
        (!braking && peak - mph >= DROP_MPH && mph < peak * KEEP) || self.flipped >= FLIPPED_S
    }

    /// One racing tick; `circuit` and `distance` place the convoy on the first call.
    pub fn update(&mut self, circuit: f32, distance: f32, mph: f32, up_y: f32, braking: bool, dt: f32) {
        self.respot_now = false;
        if self.run.is_none() {
            let starts: Vec<f32> = (0..8).filter_map(|k| self.setup.num("Nemesis/Demolition", &format!("{k} Initial distance from racing line"))).collect();
            self.run = Survival::new(&self.setup, &self.template, circuit, distance, &starts);
        }
        if self.run.is_none() || self.over() {
            return;
        }
        self.state_time += dt;
        match self.state {
            rider::ON_TRACK => {
                if self.wrecked(mph, up_y, braking, dt) {
                    self.state = rider::CRASHED_RACING;
                    self.state_time = 0.0;
                }
            }
            rider::CRASHED_RACING if self.state_time >= CRASHED_S => {
                self.state = rider::PERFORM_RESPOT;
                self.state_time = 0.0;
                self.respot_now = true;
            }
            rider::PERFORM_RESPOT if self.state_time >= RESPOT_S => {
                self.state = rider::ON_TRACK;
                self.teleported();
            }
            _ => {}
        }
        let run = self.run.as_mut().expect("built above");
        run.update(&Frame { dt, distance, speed_mph: mph, state: self.state, respot_busy: false, racing: true });
    }

    pub fn state(&self) -> u32 {
        self.state
    }

    /// 0-based place of the human among the generated scores right now.
    pub fn place(&self) -> usize {
        self.run.as_ref().map_or(7, |r| place_of(r.score, &self.scores))
    }

    pub fn over(&self) -> bool {
        self.run.as_ref().is_some_and(Survival::over)
    }
}
