//! Clamped spring-damper used by the body roll (`0xb20600` init, `0xb20650` step, `0xb20570` reset).

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spring {
    pub inv_mass: f32,
    pub strength: f32,
    pub damping: f32,
    pub max_pos: f32,
    pub max_vel: f32,
    pub target: f32,
    pub acc: f32,
    pub pos: f32,
    pub vel: f32,
}

impl Spring {
    /// `0xb20600(mass, strength, damping, max_pos, max_vel)`; the state fields are left alone.
    pub fn configure(&mut self, mass: f32, strength: f32, damping: f32, max_pos: f32, max_vel: f32) {
        self.inv_mass = 1.0 / mass;
        self.strength = strength;
        self.damping = damping;
        self.max_pos = max_pos;
        self.max_vel = max_vel;
    }

    /// `0xb20570`
    pub fn reset(&mut self) {
        self.target = 0.0;
        self.acc = 0.0;
        self.pos = 0.0;
        self.vel = 0.0;
    }

    /// `0xb20650(dt)`. The accumulator is cleared at the end of every step.
    pub fn step(&mut self, dt: f32) {
        let a = self.acc - (self.pos - self.target) * self.strength;
        self.acc = a;
        let mut v = a * self.inv_mass * dt - self.damping * self.vel + self.vel;
        let (lo, hi) = (-0.0 - self.max_vel, self.max_vel);
        if lo > v {
            v = lo;
        } else if v > hi {
            v = hi;
        }
        self.vel = v;
        let mut p = v * dt + self.pos;
        let (lo, hi) = (-0.0 - self.max_pos, self.max_pos);
        if lo > p {
            p = lo;
        } else if p > hi {
            p = hi;
        }
        self.pos = p;
        self.acc = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spring() -> Spring {
        let mut s = Spring::default();
        s.configure(1.0, 10.0, 0.5, 1.0, 5.0);
        s.target = 2.0;
        s
    }

    #[test]
    fn two_steps_by_hand() {
        // step 1: a = 0 - (0 - 2) * 10 = 20; v = 20 * 0.1 - 0 + 0 = 2; p = 0.2
        // step 2: a = 0 - (0.2 - 2) * 10 = 18; v = 1.8 - 0.5 * 2 + 2 = 2.8; p = 0.48
        let mut s = spring();
        s.step(0.1);
        assert!((s.vel - 2.0).abs() < 1e-6 && (s.pos - 0.2).abs() < 1e-6);
        s.step(0.1);
        assert!((s.vel - 2.8).abs() < 1e-5 && (s.pos - 0.48).abs() < 1e-5);
    }

    #[test]
    fn velocity_and_position_are_clamped() {
        // strength 1000: a = 2000, v = 200 -> clamp 5, p = 0.5; then p = 1.0 clamp after 1 s
        let mut s = spring();
        s.strength = 1000.0;
        s.step(0.1);
        assert_eq!((s.vel, s.pos), (5.0, 0.5));
        s.step(1.0);
        assert_eq!(s.pos, 1.0);
    }
}
