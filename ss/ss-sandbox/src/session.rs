//! Simulation, follow camera and the interpolated car pose of the slice, driven by the `DisplayLoop`.
use crate::archives::Archives;
use crate::chase::{chase_params, subject, Chase};
use crate::sim::{Buttons, Options, Sim, Tick};
use crate::visual::CarPlacement;
use ss_driving::car::Controls;
use ss_game::interp::{Quat, StatePair, Transform};

pub struct Session {
    pub sim: Sim,
    pub chase: Chase,
    pub pose: StatePair<Transform>,
    pub last: Option<Tick>,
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
        let sim = Sim::new(a, o)?;
        let (p, q) = sim.start;
        let start = Transform { pos: [p.x, p.y, p.z], rot: Quat([q.x, q.y, q.z, q.w]) };
        let chase = Chase::new(chase_params(a, &o.car)?, &subject(&sim.car, &sim.level.world));
        Ok(Session { sim, chase, pose: StatePair::new(start), last: None })
    }

    pub fn tick(&mut self, c: &Controls) -> &Tick {
        self.tick_with(c, Buttons::default())
    }

    /// A respawn or the first frame of a replay is a cut: the pose and the camera jump instead of sliding there.
    pub fn tick_with(&mut self, c: &Controls, b: Buttons) -> &Tick {
        let t = self.sim.tick_with(c, b);
        let tf = transform(&t);
        let subject = subject(&self.sim.car, &self.sim.level.world);
        if t.teleported {
            self.chase.cut(&subject);
            self.pose.teleport(tf);
        } else {
            self.chase.tick(ss_game::clock::STEP, &subject);
            self.pose.push(tf);
        }
        self.last.insert(t)
    }

    /// Camera and car matrix for the render at `alpha` between the last two ticks (decision C9).
    pub fn frame(&self, alpha: f32) -> (ss_camera::Camera, CarPlacement) {
        let t = self.pose.sample(alpha);
        let h = self.sim.car.spec.half;
        let car = CarPlacement { model: model_matrix(t.pos, t.rot.0), half: [h.x, h.y, h.z], center: [0.0, ss_driving::car::CHASSIS_CLEARANCE + h.y, 0.0], wheels: self.last.as_ref().map(|l| crate::visual::wheel_poses(&self.sim.car, &l.report)) };
        (self.chase.at(alpha), car)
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
