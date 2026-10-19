//! The car's collision, scrape and landing sounds: the audio-side controller of the original (docs/42 section 7), read from the executable.
//!
//! Per car and tick the game's message `UpdateCar` (builder `0x4bc300`) carries, for the three contact classes, the strongest contact of the
//! tick: class 0 (chassis contact type 2) is *environment*, class 1 (types 1 and 9) *car* and class 2 (types 3 to 8 and 10) *object*; the table is
//! `0x8c0a08` and the ranking `0x8c0670` keeps three records per class, strongest first. A record's strength is the closing speed along the contact
//! normal (`0x8bbbb0`, in m/s) and its scrape value the tangential speed, both times [`SPEED_TO_UNIT`] (`0xc35268`); the message scales the strengths by the
//! tweak variables `Scale Env/Car/Object Collision`. The controller (`0x840160`) then starts the FMOD events below with the parameter `size`.
//! Read from the code: **[obs]** the names, thresholds, intervals, scales and the parameter; **[inf]** the units of the strengths (m/s).
//! The tweak defaults are the values the initialisers `0xb6dd..` and `0xb861..` store; nothing else in the executable writes them.
use crate::event::Curve;

/// `0xc35268`: the factor between a contact speed in m/s and the unit the thresholds are in.
pub const SPEED_TO_UNIT: f32 = 0.018_645_121;

/// The `Audio/Car/...` tweak variables with the defaults of the executable.
#[derive(Clone, Debug, PartialEq)]
pub struct Tweaks {
    pub scale_env: f32,
    pub scale_car: f32,
    pub scale_object: f32,
    pub collision_threshold: f32,
    pub env_max_frequency: f32,
    pub object_max_frequency: f32,
    pub car_max_frequency: f32,
    pub aggression_decay: f32,
    pub scrape_scale: f32,
    pub scrape_threshold: f32,
    pub scrape_decay: f32,
    pub landing_scale_time: f32,
    pub landing_scale_height: f32,
}

impl Default for Tweaks {
    fn default() -> Self {
        Tweaks {
            scale_env: 3.0,
            scale_car: 3.5,
            scale_object: 0.4,
            collision_threshold: 0.1,
            env_max_frequency: 0.5,
            object_max_frequency: 0.2,
            car_max_frequency: 0.13,
            aggression_decay: 0.95,
            scrape_scale: 1.0,
            scrape_threshold: 0.31,
            scrape_decay: 0.75,
            landing_scale_time: 2.0,
            landing_scale_height: 10.0,
        }
    }
}

/// Events of the normal camera and of the crash camera (`0xd41a28..0xd41a3c`: car, object, environment).
pub const ENV_EVENTS: [&str; 2] = ["Collision/Generic/Generic", "Collision/GenericCrashCam/Generic"];
pub const OBJECT_EVENTS: [&str; 2] = ["Collision/Generic/ObjectHit", "Collision/GenericCrashCam/ObjectHit"];
pub const CAR_EVENTS: [&str; 2] = ["Collision/Generic/CarHit", "Collision/GenericCrashCam/CarHit"];
pub const SCRAPE_EVENT: &str = "Scrapes/Looping/Sparks";
pub const LANDING_EVENT: &str = "Surface/Landing/LandImpact";
pub const LANDING_LFE_EVENT: &str = "Generic_LFE/LFE/PLAYER_LAND";

/// Attributes 8 and 9 set when a collision event starts (`0xba60e8`, `0xbc4590`) and when the LFE landing event starts (`0xbc17a8`, `0xbc4590`).
pub const COLLISION_RADII: (f32, f32) = (20.0, 50.0);
pub const LANDING_LFE_RADII: (f32, f32) = (5.0, 50.0);

/// A contact of the tick: closing speed along the normal and tangential speed, both in m/s, and where it happens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub closing: f32,
    pub slip: f32,
    pub pos: [f32; 3],
}

/// What the controller reads of the car each tick.
#[derive(Clone, Debug, PartialEq)]
pub struct CarFrame {
    pub crash_cam: bool,
    pub env: Option<Contact>,
    pub car: Option<Contact>,
    pub object: Option<Contact>,
    /// No wheel on the ground (`info+0x3c == 0`, the landing logic).
    pub airborne: bool,
    pub pos: [f32; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub enum CarEvent {
    /// A one-shot event with its `size` parameter and, when the start sets event attributes 8 and 9, its inner and outer radius (the game's own 3D law).
    OneShot { path: &'static str, size: f32, pos: [f32; 3], radii: Option<(f32, f32)> },
    ScrapeStart { pos: [f32; 3] },
    /// The `Scrape` parameter of the running scrape event.
    ScrapeSet { value: f32, pos: [f32; 3] },
    ScrapeStop,
}

#[derive(Clone, Debug)]
pub struct CarAudio {
    pub tweaks: Tweaks,
    t_car: f32,
    t_object: f32,
    t_env: f32,
    /// `this+0x1b0`: set at the end of every tick, cleared by an environment event (which therefore plays at most once per tick).
    env_armed: bool,
    /// Decaying sum of the car-car strengths, `this+0x1b4`.
    pub aggression: f32,
    scrape_acc: f32,
    scrape_time: f32,
    scrape_on: bool,
    airborne: bool,
    landing_pending: bool,
    air_time: f32,
    peak_height: f32,
}

impl Default for CarAudio {
    fn default() -> Self {
        CarAudio::new(Tweaks::default())
    }
}

impl CarAudio {
    pub fn new(tweaks: Tweaks) -> Self {
        CarAudio { tweaks, t_car: 0.0, t_object: 0.0, t_env: 0.0, env_armed: true, aggression: 0.0, scrape_acc: 0.0, scrape_time: 0.0, scrape_on: false, airborne: false, landing_pending: false, air_time: 0.0, peak_height: 0.0 }
    }

    pub fn scrape_running(&self) -> bool {
        self.scrape_on
    }

    /// `0x83fe40`: the strength of a section is `closing * SPEED_TO_UNIT * scale`; above the threshold and past the minimum interval it starts `path`.
    fn collide(&mut self, timer: f32, c: Option<Contact>, scale: f32, interval: f32, path: &'static str, out: &mut Vec<CarEvent>) -> (f32, bool) {
        let strength = c.map_or(0.0, |c| c.closing * SPEED_TO_UNIT * scale);
        let Some(c) = c else { return (strength, false) };
        if timer <= interval {
            return (0.0, false);
        }
        if strength <= self.tweaks.collision_threshold {
            return (strength, false);
        }
        out.push(CarEvent::OneShot { path, size: strength, pos: c.pos, radii: Some(COLLISION_RADII) });
        (strength, true)
    }

    /// One tick of `dt` seconds: `0x840040` (collisions), `0x83f2d0` (landing), `0x83f600` (scrape) and the landing bookkeeping at the end of `0x840160`.
    pub fn update(&mut self, f: &CarFrame, dt: f32) -> Vec<CarEvent> {
        let mut out = Vec::new();
        let cam = f.crash_cam as usize;
        self.t_env += dt;
        self.t_object += dt;
        self.t_car += dt;
        let (t_env, t_obj, t_car) = (self.t_env, self.t_object, self.t_car);
        let tw = self.tweaks.clone();
        if self.env_armed {
            let (_, played) = self.collide(t_env, f.env, tw.scale_env, tw.env_max_frequency, ENV_EVENTS[cam], &mut out);
            if played {
                self.t_env = 0.0;
                self.env_armed = false;
            }
        }
        let (_, played) = self.collide(t_obj, f.object, tw.scale_object, tw.object_max_frequency, OBJECT_EVENTS[cam], &mut out);
        if played {
            self.t_object = 0.0;
        }
        let (s, played) = self.collide(t_car, f.car, tw.scale_car, tw.car_max_frequency, CAR_EVENTS[cam], &mut out);
        if played {
            self.t_car = 0.0;
        }
        self.aggression = (self.aggression + s) * tw.aggression_decay;
        self.airborne = f.airborne;
        self.landing(f, &mut out);
        self.scrape(f, dt, &mut out);
        self.track_air(f, dt);
        out
    }

    fn landing(&mut self, f: &CarFrame, out: &mut Vec<CarEvent>) {
        if self.airborne {
            self.landing_pending = true;
        } else if self.landing_pending {
            let fall = (self.peak_height - f.pos[1]).max(0.0);
            let size = (self.air_time / self.tweaks.landing_scale_time + fall / self.tweaks.landing_scale_height).max(0.0);
            self.landing_pending = false;
            if size > 0.1 {
                out.push(CarEvent::OneShot { path: LANDING_EVENT, size, pos: f.pos, radii: None });
                if size > 0.75 {
                    out.push(CarEvent::OneShot { path: LANDING_LFE_EVENT, size, pos: f.pos, radii: Some(LANDING_LFE_RADII) });
                }
            }
        }
    }

    fn scrape(&mut self, f: &CarFrame, dt: f32, out: &mut Vec<CarEvent>) {
        let tw = &self.tweaks;
        let amount = f.env.map_or(0.0, |c| c.slip * SPEED_TO_UNIT);
        let pos = f.env.map_or(f.pos, |c| c.pos);
        self.scrape_acc += amount;
        self.scrape_time += dt;
        let x = ((self.scrape_acc - tw.scrape_threshold) * tw.scrape_scale).clamp(0.0, 1.0);
        if !f.crash_cam && x > 0.1 {
            if !self.scrape_on {
                self.scrape_on = true;
                out.push(CarEvent::ScrapeStart { pos });
            }
            self.scrape_time = 0.0;
            out.push(CarEvent::ScrapeSet { value: x, pos });
        } else if self.scrape_on && (f.crash_cam || x < 0.05) && self.scrape_time > 0.5 {
            self.scrape_on = false;
            out.push(CarEvent::ScrapeStop);
        }
        self.env_armed = true;
        self.scrape_acc *= tw.scrape_decay;
    }

    fn track_air(&mut self, f: &CarFrame, dt: f32) {
        if f.airborne {
            self.air_time += dt;
            self.peak_height = self.peak_height.max(f.pos[1]);
        } else {
            self.air_time = 0.0;
            self.peak_height = f.pos[1];
        }
    }
}

/// The steady value of the `Scrape` parameter for a constant tangential speed (m/s): the accumulator settles at `a / (1 - decay)`.
pub fn steady_scrape(slip: f32, tw: &Tweaks) -> f32 {
    let acc = slip * SPEED_TO_UNIT / (1.0 - tw.scrape_decay);
    Curve(vec![(0.0, 0.0), (1.0, 1.0)]).eval(((acc - tw.scrape_threshold) * tw.scrape_scale).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(env: Option<Contact>) -> CarFrame {
        CarFrame { crash_cam: false, env, car: None, object: None, airborne: false, pos: [0.0; 3] }
    }

    fn hit(closing: f32, slip: f32) -> Option<Contact> {
        Some(Contact { closing, slip, pos: [1.0, 0.0, 2.0] })
    }

    #[test]
    fn environment_hits_need_1_79_m_per_s_and_half_a_second_between() {
        let mut c = CarAudio::default();
        assert!(c.update(&frame(None), 0.6).is_empty());
        assert!(c.update(&frame(hit(1.7, 0.0)), 0.016).is_empty(), "below 0.1 / (0.018645 * 3) = 1.79 m/s");
        let ev = c.update(&frame(hit(5.0, 0.0)), 0.016);
        assert_eq!(ev, [CarEvent::OneShot { path: "Collision/Generic/Generic", size: 5.0 * SPEED_TO_UNIT * 3.0, pos: [1.0, 0.0, 2.0], radii: Some((20.0, 50.0)) }]);
        assert!(c.update(&frame(hit(9.0, 0.0)), 0.016).is_empty(), "inside the 0.5 s interval");
        let ev = c.update(&frame(hit(9.0, 0.0)), 0.5);
        assert!(matches!(ev[..], [CarEvent::OneShot { path: "Collision/Generic/Generic", .. }]));
    }

    #[test]
    fn crash_camera_and_car_classes_use_their_own_events_and_intervals() {
        let mut c = CarAudio::default();
        let mut f = frame(None);
        f.crash_cam = true;
        f.car = hit(4.0, 0.0);
        f.object = hit(30.0, 0.0);
        let ev = c.update(&f, 0.25);
        let paths: Vec<_> = ev.iter().map(|e| if let CarEvent::OneShot { path, .. } = e { *path } else { "" }).collect();
        assert_eq!(paths, ["Collision/GenericCrashCam/ObjectHit", "Collision/GenericCrashCam/CarHit"], "object needs 13.4 m/s and 0.2 s; car 1.53 m/s and 0.13 s");
        assert!(c.aggression > 0.0 && c.aggression < 0.3);
        assert!(c.update(&f, 0.1).is_empty());
    }

    #[test]
    fn scrape_starts_above_0_1_follows_the_sum_and_stops_after_half_a_second() {
        let tw = Tweaks::default();
        assert!(steady_scrape(3.0, &tw) == 0.0 && steady_scrape(10.0, &tw) > 0.3 && steady_scrape(40.0, &tw) == 1.0);
        let mut c = CarAudio::default();
        let mut started = 0;
        let mut last = 0.0;
        for _ in 0..120 {
            for e in c.update(&frame(hit(0.0, 14.0)), 1.0 / 60.0) {
                match e {
                    CarEvent::ScrapeStart { .. } => started += 1,
                    CarEvent::ScrapeSet { value, .. } => last = value,
                    _ => {}
                }
            }
        }
        assert_eq!(started, 1);
        assert!((last - steady_scrape(14.0, &tw)).abs() < 0.02, "{last}");
        let mut stopped = None;
        for i in 0..90 {
            if c.update(&frame(None), 1.0 / 60.0).contains(&CarEvent::ScrapeStop) {
                stopped = Some(i);
                break;
            }
        }
        let i = stopped.expect("stops");
        assert!((25..45).contains(&i), "after the accumulator decayed under 0.05 and 0.5 s without an update: tick {i}");
        assert!(!c.scrape_running());
    }

    #[test]
    fn landing_size_sums_air_time_and_fall_height() {
        let mut c = CarAudio::default();
        let air = |y: f32| CarFrame { airborne: true, pos: [0.0, y, 0.0], ..frame(None) };
        for k in 0..60 {
            c.update(&air(10.0 - k as f32 * 0.01), 1.0 / 60.0);
        }
        let ev = c.update(&CarFrame { pos: [0.0, 4.0, 0.0], ..frame(None) }, 1.0 / 60.0);
        let CarEvent::OneShot { path, size, .. } = ev[0] else { panic!("{ev:?}") };
        assert_eq!(path, LANDING_EVENT);
        assert!((size - (1.0 / 2.0 + 6.0 / 10.0)).abs() < 0.02, "{size}");
        assert_eq!(ev.len(), 2, "above 0.75 the LFE event joins");
        assert!(c.update(&frame(None), 1.0 / 60.0).is_empty());
    }
}
