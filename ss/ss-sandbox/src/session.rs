//! Simulation, follow camera and the interpolated car pose of the slice, driven by the `DisplayLoop`.
use crate::archives::Archives;
use crate::chase::{bonnet_params, bumper_params, chase_params, chassis, subject, Chase, PhysCamera};
use crate::intro::Intro;
use crate::sim::{Buttons, Options, Sim, Tick};
use crate::visual::CarPlacement;
use ss_driving::car::Controls;
use ss_game::interp::{Quat, StatePair, Transform};

pub struct Session {
    pub sim: Sim,
    pub chase: Chase,
    pub pose: StatePair<Transform>,
    pub last: Option<Tick>,
    /// The start cinematic while it plays; the chase camera is cut in when it ends.
    pub intro: Option<Intro>,
    camera_latch: bool,
    /// Particle effects of the car (docs/48); on with `SS_FX`.
    pub fx: Option<crate::fx::Fx>,
}

fn transform(t: &Tick) -> Transform {
    Transform { pos: [t.origin.x, t.origin.y, t.origin.z], rot: Quat(t.rot) }
}

/// Row-major matrix for row vectors that places a model by `pos` and the quaternion `q = (x, y, z, w)`.
pub fn model_matrix(pos: [f32; 3], q: [f32; 4]) -> [f32; 16] {
    let [x, y, z, w] = q;
    let r = [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ];
    // image of the local axis i is column i of the rotation matrix; row i of the D3D matrix
    [r[0][0], r[1][0], r[2][0], 0.0, r[0][1], r[1][1], r[2][1], 0.0, r[0][2], r[1][2], r[2][2], 0.0, pos[0], pos[1], pos[2], 1.0]
}

impl Session {
    pub fn new(a: &Archives, o: &Options) -> Result<Session, String> {
        let mut sim = Sim::new(a, o)?;
        let intro = if o.intro { Intro::new(a) } else { None };
        if let (Some(i), Some(r)) = (&intro, sim.race.as_mut()) {
            r.pre = i.ticks;
        }
        let (p, q) = sim.start;
        let start = Transform { pos: [p.x, p.y, p.z], rot: Quat([q.x, q.y, q.z, q.w]) };
        let first = subject(&sim.car, &sim.level.world);
        let mut chase = Chase::new(chase_params(a, &o.car)?, &first).with_alternates(bumper_params(a, &o.car).ok(), bonnet_params(a, &o.car).ok());
        chase.set_kind(o.camera, &first);
        let fx = if crate::fx::Fx::from_env() { crate::fx::Fx::new(a, o, &mut sim) } else { None };
        Ok(Session { sim, chase, pose: StatePair::new(start), last: None, intro, camera_latch: false, fx })
    }

    pub fn tick(&mut self, c: &Controls) -> &Tick {
        self.tick_with(c, Buttons::default())
    }

    /// A respawn or the first frame of a replay is a cut: the pose and the camera jump instead of sliding there.
    pub fn tick_with(&mut self, c: &Controls, b: Buttons) -> &Tick {
        let t = self.sim.tick_with(c, b);
        if let Some(f) = &mut self.fx {
            f.tick(&self.sim, &t);
        }
        let tf = transform(&t);
        let subject = subject(&self.sim.car, &self.sim.level.world);
        if t.teleported {
            self.chase.cut(&subject);
            self.pose.teleport(tf);
        } else {
            let mut cw = PhysCamera { world: &self.sim.level.world, own: self.sim.car.body };
            let body = chassis(&self.sim.car, &self.sim.level.world);
            self.chase.tick_in_world(ss_game::clock::STEP, &subject, body, &mut cw);
            self.pose.push(tf);
        }
        if let Some(i) = &mut self.intro {
            let subs = Intro::subjects(&self.sim.car, &self.sim.level.world);
            if !i.tick(ss_game::clock::STEP, &subs, &self.chase.camera) {
                self.intro = None;
                self.chase.cut(&subject);
            }
        }
        self.last.insert(t)
    }

    /// The camera-change button, as a level: the rising edge cycles chase and bumper (`ss_camera::camera_set::cycle`, director update
    /// 0xa99d70 with the latch `+0x635`); the bonnet camera is reached with `Chase::set_kind`.
    pub fn camera_button(&mut self, down: bool) {
        if down && !self.camera_latch {
            let next = ss_camera::camera_set::cycle(self.chase.kind);
            let subject = subject(&self.sim.car, &self.sim.level.world);
            self.chase.set_kind(next, &subject);
        }
        self.camera_latch = down;
    }

    /// Fraction of the frame height covered by each letterbox bar (the start cinematic), 0 otherwise.
    pub fn letterbox(&self) -> f32 {
        if self.intro.as_ref().is_some_and(Intro::letterbox) { crate::intro::LETTERBOX } else { 0.0 }
    }

    /// Target weights of the post-process states the slice can tell: the start grid until the race starts, the finished race after it
    /// (`0x4a8550` sets them from the game state; the other conditions need systems the slice does not have).
    pub fn post_weights(&self) -> crate::post::PostWeights {
        use crate::race::Phase;
        let phase = self.sim.race.as_ref().map(|r| r.phase);
        crate::post::PostWeights(vec![("Start Grid", f32::from(phase == Some(Phase::Countdown))), ("Race Finished", f32::from(phase == Some(Phase::Finished)))])
    }

    /// Camera and car matrix for the render at `alpha` between the last two ticks (decision C9).
    pub fn frame(&self, alpha: f32) -> (ss_camera::Camera, CarPlacement) {
        let t = self.pose.sample(alpha);
        let h = self.sim.car.spec.half;
        let mut car = CarPlacement { model: model_matrix(t.pos, t.rot.0), half: [h.x, h.y, h.z], center: [0.0, ss_driving::car::CHASSIS_CLEARANCE + h.y, 0.0], wheels: self.last.as_ref().map(|l| crate::visual::wheel_poses(&self.sim.car, &l.report)), particles: Vec::new(), clock: (self.sim.ticks as f64 + f64::from(alpha)) * f64::from(ss_game::clock::STEP), post: self.post_weights(), trucks: self.sim.truck_poses(), barrels: self.sim.barrel_poses(), drones: self.sim.drone_poses() };
        let cam = self.intro.as_ref().map_or_else(|| self.chase.at(alpha), |i| i.at(alpha));
        if let Some(f) = &self.fx {
            car.particles = f.sprites(cam.pos);
        }
        (cam, car)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_and_quarter_turn_about_y() {
        let m = model_matrix([1.0, 2.0, 3.0], [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(&m[12..], [1.0, 2.0, 3.0, 1.0]);
        let h = std::f32::consts::FRAC_1_SQRT_2;
        let m = model_matrix([0.0; 3], [0.0, h, 0.0, h]);
        // local +z maps to world +x (rotation about +y by 90 degrees)
        assert!((m[8] - 1.0).abs() < 1e-6 && m[10].abs() < 1e-6, "{m:?}");
    }
}
