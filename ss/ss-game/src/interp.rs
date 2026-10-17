//! Render-side interpolation between the last two simulation states (decision C9). Reads states, never modifies a simulation.

pub trait Interpolate: Sized {
    /// `alpha` in `[0, 1]`: 0 gives `self`, 1 gives `next`.
    fn lerp(&self, next: &Self, alpha: f32) -> Self;
}

impl Interpolate for f32 {
    fn lerp(&self, next: &f32, alpha: f32) -> f32 {
        self + (next - self) * alpha
    }
}

impl<const N: usize> Interpolate for [f32; N] {
    fn lerp(&self, next: &Self, alpha: f32) -> Self {
        std::array::from_fn(|i| self[i].lerp(&next[i], alpha))
    }
}

/// Unit quaternion `[x, y, z, w]`; shortest arc, normalised lerp when the angle is tiny.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat(pub [f32; 4]);

impl Quat {
    pub const IDENTITY: Quat = Quat([0.0, 0.0, 0.0, 1.0]);

    fn normalized(q: [f32; 4]) -> Quat {
        let n = q.iter().map(|c| c * c).sum::<f32>().sqrt();
        if n == 0.0 { Quat::IDENTITY } else { Quat(q.map(|c| c / n)) }
    }
}

impl Interpolate for Quat {
    fn lerp(&self, next: &Quat, alpha: f32) -> Quat {
        let mut d: f32 = self.0.iter().zip(&next.0).map(|(a, b)| a * b).sum();
        let sign = if d < 0.0 { -1.0 } else { 1.0 };
        d *= sign;
        let theta = d.clamp(-1.0, 1.0).acos();
        let st = theta.sin();
        let (k0, k1) = if st < 1e-5 {
            (1.0 - alpha, alpha)
        } else {
            (((1.0 - alpha) * theta).sin() / st, (alpha * theta).sin() / st)
        };
        Quat::normalized(std::array::from_fn(|i| self.0[i] * k0 + next.0[i] * sign * k1))
    }
}

/// Position and orientation of one object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub pos: [f32; 3],
    pub rot: Quat,
}

impl Interpolate for Transform {
    fn lerp(&self, next: &Transform, alpha: f32) -> Transform {
        Transform { pos: self.pos.lerp(&next.pos, alpha), rot: self.rot.lerp(&next.rot, alpha) }
    }
}

/// Which clock drives an effect. Wall-clock effects are evaluated at render time with real time and are not interpolated [?]:
/// the original's wall-clock-driven effects are not enumerated yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timebase {
    Simulation,
    WallClock,
}

/// The last two simulation states of one render-visible value.
#[derive(Clone, Debug)]
pub struct StatePair<T> {
    prev: T,
    curr: T,
    since_push: u32,
}

impl<T: Interpolate + Clone> StatePair<T> {
    pub fn new(initial: T) -> Self {
        Self { prev: initial.clone(), curr: initial, since_push: 0 }
    }

    /// A new state produced by one simulation tick.
    pub fn push(&mut self, s: T) {
        self.prev = std::mem::replace(&mut self.curr, s);
        self.since_push = 0;
    }

    /// The object jumped (respawn, camera cut, rewind boundary): no interpolation towards `s`.
    pub fn teleport(&mut self, s: T) {
        self.prev = s.clone();
        self.curr = s;
        self.since_push = 0;
    }

    /// A tick that produced no new state (half-speed playback restores each frame twice).
    pub fn hold(&mut self) {
        self.since_push += 1;
    }

    pub fn latest(&self) -> &T {
        &self.curr
    }

    /// State to draw; `alpha` is the accumulator fraction of the current tick.
    pub fn sample(&self, alpha: f32) -> T {
        self.sample_span(1, alpha)
    }

    /// As `sample` for states that arrive every `span` ticks: the fraction advances over the `span` ticks between pushes.
    pub fn sample_span(&self, span: u32, alpha: f32) -> T {
        let t = ((self.since_push as f32 + alpha) / span.max(1) as f32).clamp(0.0, 1.0);
        self.prev.lerp(&self.curr, t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalar_and_vector() {
        assert_eq!(0.0f32.lerp(&10.0, 0.25), 2.5);
        assert_eq!([0.0, 2.0].lerp(&[4.0, 4.0], 0.5), [2.0, 3.0]);
    }

    #[test]
    fn quat_endpoints_midpoint_and_shortest_arc() {
        let (s, c) = (std::f32::consts::FRAC_PI_4.sin(), std::f32::consts::FRAC_PI_4.cos());
        let quarter = Quat([0.0, 0.0, s, c]);
        assert_eq!(Quat::IDENTITY.lerp(&quarter, 0.0), Quat::IDENTITY);
        let half = Quat::IDENTITY.lerp(&quarter, 0.5);
        let (s8, c8) = (std::f32::consts::FRAC_PI_8.sin(), std::f32::consts::FRAC_PI_8.cos());
        assert!(half.0.iter().zip([0.0, 0.0, s8, c8]).all(|(a, b)| (a - b).abs() < 1e-6));
        let neg = Quat([0.0, 0.0, -s, -c]);
        let via_neg = Quat::IDENTITY.lerp(&neg, 0.5);
        assert!(via_neg.0.iter().zip(half.0).all(|(a, b)| (a - b).abs() < 1e-6));
        assert_eq!(Quat::IDENTITY.lerp(&Quat::IDENTITY, 0.3), Quat::IDENTITY);
    }

    #[test]
    fn pair_teleport_and_span() {
        let mut p = StatePair::new(0.0f32);
        p.push(10.0);
        assert_eq!(p.sample(0.5), 5.0);
        p.teleport(100.0);
        assert_eq!(p.sample(0.5), 100.0);
        p.push(110.0);
        assert_eq!(p.sample(0.5), 105.0);
        p.hold();
        assert_eq!(p.sample_span(2, 0.0), 105.0);
        assert_eq!(p.sample_span(2, 1.0), 110.0);
    }
}
