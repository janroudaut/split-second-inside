//! What the simulation tells the sound each tick. Plain data (no engine types), so the producer can live in another thread
//! or another wasm instance: [`Feed::pack`] / [`Feed::unpack`] turn it into a `Float32Array` for `postMessage`.
use crate::spatial::Listener;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImpactKind {
    /// Car against scenery (contact class 0 of the original).
    Hit,
    /// Wheels back on the ground after a jump.
    Landing,
    /// Car against another car (contact class 1).
    CarHit,
    /// Car against an object (contact class 2).
    ObjectHit,
}

impl ImpactKind {
    fn code(self) -> f32 {
        match self {
            ImpactKind::Hit => 0.0,
            ImpactKind::Landing => 1.0,
            ImpactKind::CarHit => 2.0,
            ImpactKind::ObjectHit => 3.0,
        }
    }

    fn from_code(c: f32) -> Self {
        match c as u8 {
            1 => ImpactKind::Landing,
            2 => ImpactKind::CarHit,
            3 => ImpactKind::ObjectHit,
            _ => ImpactKind::Hit,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impact {
    pub kind: ImpactKind,
    /// Closing speed along the contact normal in m/s (the car's speed change in the slice, where contacts are not routed to the callback).
    pub strength: f32,
    /// Tangential speed at the contact in m/s: the scrape value of the original.
    pub slip: f32,
    /// -1 left .. +1 right of the car.
    pub pan: f32,
}

/// A one-shot of a powerplay audio entry: the entry's `sound_name` (hashed with [`name_id`]) and where it plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cue {
    pub name_id: u32,
    pub pos: [f32; 3],
    pub inner: f32,
    pub outer: f32,
}

/// One side of the car as the tyre sound reads it (`Surface/<surface>/Tyre_Left|Right`, docs/42 section 8.7): the event surface id (0 none, 1 tarmac,
/// 2 gravel, 3 sand, 4 water) and the event parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tyre {
    pub surface: u8,
    pub peel: f32,
    pub skid: f32,
    pub wheelspin: f32,
    pub lockup: f32,
    pub speed: f32,
    /// The side's share of the grip sum that feeds the state engine, 0..3.
    pub grip: f32,
}

impl Default for Tyre {
    fn default() -> Self {
        Tyre { surface: 0, peel: 0.0, skid: 0.0, wheelspin: 0.0, lockup: 0.0, speed: 0.0, grip: 0.5 }
    }
}

/// An AI car as the crash sounds read it (`0x83f030`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AiFx {
    pub rolling: bool,
    pub takedown: bool,
    pub pos: [f32; 3],
    /// Sum of the absolute velocity components in m/s.
    pub speed_sum: f32,
    /// Speed in mph (`veh+0x17fc` x 2.2374146 in the original), the input of the engine's volume.
    pub speed_mph: f32,
}

/// A one-shot of an FMOD event of the resident projects, by the id of its path (`name_id`): the event's single parameter is set to `param`
/// (the speed of a swoosh, the `param00` of a menu event). `outer <= 0` plays it without position (menu, HUD).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EventCue {
    pub path_id: u32,
    pub param: f32,
    pub volume: f32,
    pub pos: [f32; 3],
    pub inner: f32,
    pub outer: f32,
}

/// FNV-1a of the lower-cased name.
pub fn name_id(name: &str) -> u32 {
    name.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b.to_ascii_lowercase() as u32).wrapping_mul(0x0100_0193))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Feed {
    pub dt: f32,
    pub rpm: f32,
    pub load: f32,
    pub speed_mph: f32,
    /// Tyre slip 0..1 (0 in the air).
    pub skid: f32,
    pub wheels_down: u8,
    pub listener: Listener,
    /// Unit vector the listener faces (the camera's forward axis); zero when unknown, which switches the focus attenuation off.
    pub listener_forward: [f32; 3],
    /// 3, 2, 1 while the countdown runs.
    pub countdown: Option<u8>,
    pub racing: bool,
    pub finished: bool,
    /// 1-based current lap and the race length.
    pub lap: u8,
    pub laps: u8,
    /// Fraction of the current lap, 0..1.
    pub lap_progress: f32,
    pub place: u8,
    /// The car's position (the listener is the camera).
    pub car_pos: [f32; 3],
    /// Driver inputs read by the state engine (`Input` of docs/42 section 8): gas, brake, steering -1..1, reversing, chase/bumper/third camera.
    pub gas: f32,
    pub brake: f32,
    pub steer: f32,
    pub reverse: bool,
    pub camera: u8,
    /// Slowest and fastest wheel surface speed in mph, capped below at 200 and above at 0 (the two values the car's message carries as `Input::f14` / `f18`).
    pub wheel_min: f32,
    pub wheel_max: f32,
    pub tyres: [Tyre; 2],
    pub impacts: Vec<Impact>,
    pub cues: Vec<Cue>,
    pub events: Vec<EventCue>,
    pub ai_cars: Vec<AiFx>,
}

impl Default for Feed {
    fn default() -> Self {
        Feed {
            dt: 1.0 / 60.0,
            rpm: 0.0,
            load: 0.0,
            speed_mph: 0.0,
            skid: 0.0,
            wheels_down: 4,
            listener: Listener { pos: [0.0; 3], right: [1.0, 0.0, 0.0], vel: [0.0; 3] },
            listener_forward: [0.0; 3],
            countdown: None,
            racing: false,
            finished: false,
            lap: 1,
            laps: 3,
            lap_progress: 0.0,
            place: 1,
            car_pos: [0.0; 3],
            gas: 0.0,
            brake: 0.0,
            steer: 0.0,
            reverse: false,
            camera: 0,
            wheel_min: 200.0,
            wheel_max: 0.0,
            tyres: [Tyre::default(); 2],
            impacts: Vec::new(),
            cues: Vec::new(),
            events: Vec::new(),
            ai_cars: Vec::new(),
        }
    }
}

const HEAD: usize = 45;

impl Feed {
    /// Fixed head of [`HEAD`] floats, then 4 per impact and 8 per cue (the id as two 16-bit halves: NaN payloads do not survive a typed array).
    pub fn pack(&self) -> Vec<f32> {
        let mut v = vec![
            self.dt,
            self.rpm,
            self.load,
            self.speed_mph,
            self.skid,
            self.wheels_down as f32,
            self.listener.pos[0],
            self.listener.pos[1],
            self.listener.pos[2],
            self.listener.right[0],
            self.listener.right[1],
            self.listener.right[2],
            self.listener.vel[0],
            self.listener.vel[1],
            self.listener.vel[2],
            self.countdown.map_or(-1.0, f32::from),
            self.racing as u8 as f32 + 2.0 * self.finished as u8 as f32,
            self.lap as f32,
            self.laps as f32,
            self.lap_progress,
            self.place as f32,
            self.car_pos[0],
            self.car_pos[1],
            self.car_pos[2],
            self.gas,
            self.brake,
            self.steer,
            self.reverse as u8 as f32 + 2.0 * self.camera as f32,
            self.wheel_min,
            self.wheel_max,
            self.tyres[0].surface as f32,
            self.tyres[0].peel,
            self.tyres[0].skid,
            self.tyres[0].wheelspin,
            self.tyres[0].lockup,
            self.tyres[0].speed,
            self.tyres[0].grip,
            self.tyres[1].surface as f32,
            self.tyres[1].peel,
            self.tyres[1].skid,
            self.tyres[1].wheelspin,
            self.tyres[1].lockup,
            self.tyres[1].speed,
            self.tyres[1].grip,
            self.impacts.len() as f32,
        ];
        for i in &self.impacts {
            v.extend([i.kind.code(), i.strength, i.slip, i.pan]);
        }
        v.push(self.cues.len() as f32);
        for c in &self.cues {
            v.extend([(c.name_id >> 16) as f32, (c.name_id & 0xffff) as f32, c.pos[0], c.pos[1], c.pos[2], c.inner, c.outer, 0.0]);
        }
        v.push(self.events.len() as f32);
        for e in &self.events {
            v.extend([(e.path_id >> 16) as f32, (e.path_id & 0xffff) as f32, e.param, e.volume, e.pos[0], e.pos[1], e.pos[2], e.inner, e.outer]);
        }
        v.push(self.ai_cars.len() as f32);
        for c in &self.ai_cars {
            v.extend([c.rolling as u8 as f32 + 2.0 * c.takedown as u8 as f32, c.pos[0], c.pos[1], c.pos[2], c.speed_sum, c.speed_mph]);
        }
        v.extend(self.listener_forward);
        v
    }

    pub fn unpack(v: &[f32]) -> Option<Feed> {
        let h = v.get(..HEAD)?;
        let n_imp = h[HEAD - 1] as usize;
        let imp = v.get(HEAD..HEAD + 4 * n_imp)?;
        let n_cue = *v.get(HEAD + 4 * n_imp)? as usize;
        let cues = v.get(HEAD + 4 * n_imp + 1..HEAD + 4 * n_imp + 1 + 8 * n_cue)?;
        let at = HEAD + 4 * n_imp + 1 + 8 * n_cue;
        let n_ev = *v.get(at)? as usize;
        let events = v.get(at + 1..at + 1 + 9 * n_ev)?;
        let at = at + 1 + 9 * n_ev;
        let n_ai = *v.get(at)? as usize;
        let ai = v.get(at + 1..at + 1 + 6 * n_ai)?;
        let fwd = v.get(at + 1 + 6 * n_ai..at + 4 + 6 * n_ai).map_or([0.0; 3], |f| [f[0], f[1], f[2]]);
        let flags = h[16] as u8;
        Some(Feed {
            dt: h[0],
            rpm: h[1],
            load: h[2],
            speed_mph: h[3],
            skid: h[4],
            wheels_down: h[5] as u8,
            listener: Listener { pos: [h[6], h[7], h[8]], right: [h[9], h[10], h[11]], vel: [h[12], h[13], h[14]] },
            listener_forward: fwd,
            countdown: (h[15] >= 0.0).then_some(h[15] as u8),
            racing: flags & 1 != 0,
            finished: flags & 2 != 0,
            lap: h[17] as u8,
            laps: h[18] as u8,
            lap_progress: h[19],
            place: h[20] as u8,
            car_pos: [h[21], h[22], h[23]],
            gas: h[24],
            brake: h[25],
            steer: h[26],
            reverse: h[27] as u8 & 1 != 0,
            camera: (h[27] as u8) >> 1,
            wheel_min: h[28],
            wheel_max: h[29],
            tyres: [
                Tyre { surface: h[30] as u8, peel: h[31], skid: h[32], wheelspin: h[33], lockup: h[34], speed: h[35], grip: h[36] },
                Tyre { surface: h[37] as u8, peel: h[38], skid: h[39], wheelspin: h[40], lockup: h[41], speed: h[42], grip: h[43] },
            ],
            impacts: imp.chunks(4).map(|c| Impact { kind: ImpactKind::from_code(c[0]), strength: c[1], slip: c[2], pan: c[3] }).collect(),
            cues: cues.chunks(8).map(|c| Cue { name_id: ((c[0] as u32) << 16) | c[1] as u32, pos: [c[2], c[3], c[4]], inner: c[5], outer: c[6] }).collect(),
            ai_cars: ai.chunks(6).map(|c| AiFx { rolling: c[0] as u8 & 1 != 0, takedown: c[0] as u8 & 2 != 0, pos: [c[1], c[2], c[3]], speed_sum: c[4], speed_mph: c[5] }).collect(),
            events: events.chunks(9).map(|c| EventCue { path_id: ((c[0] as u32) << 16) | c[1] as u32, param: c[2], volume: c[3], pos: [c[4], c[5], c[6]], inner: c[7], outer: c[8] }).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_round_trips() {
        let f = Feed {
            rpm: 4321.0,
            listener_forward: [0.0, 0.5, 0.25],
            countdown: Some(2),
            racing: true,
            finished: true,
            car_pos: [4.0, 5.0, 6.0],
            gas: 0.5,
            brake: 0.25,
            steer: -0.5,
            reverse: true,
            camera: 1,
            wheel_min: 12.5,
            wheel_max: 80.0,
            tyres: [Tyre { surface: 2, peel: 0.5, skid: 0.25, wheelspin: 0.125, lockup: 1.0, speed: 60.0, grip: 1.5 }, Tyre::default()],
            impacts: vec![Impact { kind: ImpactKind::CarHit, strength: 6.5, slip: 2.5, pan: -0.25 }],
            cues: vec![Cue { name_id: name_id("GenericPowerPlays/EXPLOSIONS/FIRE_EXPL"), pos: [1.0, 2.0, 3.0], inner: 10.0, outer: 90.0 }],
            ai_cars: vec![AiFx { rolling: true, takedown: false, pos: [1.0, 2.0, 3.0], speed_sum: 20.5, speed_mph: 33.0 }],
            events: vec![EventCue { path_id: name_id("Swooshes/Swooshes/OVERHEAD_LIGHT"), param: 0.5, volume: 0.75, pos: [7.0, 8.0, 9.0], inner: 10.0, outer: 12.0 }],
            ..Feed::default()
        };
        assert_eq!(Feed::unpack(&f.pack()).unwrap(), f);
        assert!(Feed::unpack(&f.pack()[..46]).is_none());
    }

    #[test]
    fn name_ids_ignore_case() {
        assert_eq!(name_id("A/b"), name_id("a/B"));
    }
}
