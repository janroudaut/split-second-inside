//! Piecewise-linear lookup table `0x579220`; used by every curve setting of the vehicle configuration.
//!
//! ```text
//! offset  field
//! +0x00   array object (vtable 0xba7c28, capacity)
//! +0x08   n          sample count (int)
//! +0x0c   samples    pointer to n floats
//! +0x10   x_max      file row `<name>_<axis>Max`
//! +0x14   step       x_max / (n - 1)          (0x5791f0)
//! +0x18   inv_step   1.0 / step               (0x5791f0)
//! +0x1c   scale      file row `<name>_<axis>Scale`
//! ```

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curve {
    samples: Vec<f32>,
    x_max: f32,
    step: f32,
    inv_step: f32,
    scale: f32,
}

impl Curve {
    pub fn new(samples: Vec<f32>, x_max: f32, scale: f32) -> Self {
        let step = x_max / (samples.len() as i32 - 1) as f32;
        Self { samples, x_max, step, inv_step: 1.0 / step, scale }
    }

    pub fn samples(&self) -> &[f32] {
        &self.samples
    }

    /// `0x579220`. The original indexes out of range for a NaN argument; here NaN selects the first interval.
    pub fn eval(&self, x: f32) -> f32 {
        let Some(&first) = self.samples.first() else { return 0.0 };
        let last = self.samples.len() - 1;
        if x <= 0.0 {
            return first * self.scale;
        }
        if x >= self.x_max {
            return self.samples[last] * self.scale;
        }
        let i = (x * self.inv_step) as usize;
        if i >= last {
            return self.samples[last] * self.scale;
        }
        let (a0, a1) = (self.samples[i], self.samples[i + 1]);
        let dx = x - i as f32 * self.step;
        (a0 + (a1 - a0) * dx * self.inv_step) * self.scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Brake `BrakingVsSpeed` of Musclecar_12: 5 samples, x_max 140, scale 150 (docs/review/06b section 4).
    fn brake() -> Curve {
        Curve::new(vec![1.0, 0.9473684, 0.8947369, 0.8421053, 0.7894738], 140.0, 150.0)
    }

    #[test]
    fn clamps_below_and_above() {
        // x <= 0 -> samples[0] * scale = 150; x >= x_max -> samples[4] * scale = 0.7894738 * 150
        assert_eq!(brake().eval(-5.0), 150.0);
        assert_eq!(brake().eval(0.0), 150.0);
        assert!((brake().eval(140.0) - 118.42107).abs() < 1e-4);
        assert!((brake().eval(500.0) - 118.42107).abs() < 1e-4);
    }

    #[test]
    fn interpolates() {
        // step = 140/4 = 35; x = 52.5 -> i = 1, dx = 17.5
        // (0.9473684 + (0.8947369 - 0.9473684) * 17.5 * (1/35)) * 150 = 0.92105265 * 150 = 138.1579
        assert!((brake().eval(52.5) - 138.1579).abs() < 1e-3);
        // x = 17.5 -> i = 0, dx = 17.5: (1 + (-0.0526316) * 0.5) * 150 = 0.9736842 * 150 = 146.05263
        assert!((brake().eval(17.5) - 146.05263).abs() < 1e-3);
    }

    #[test]
    fn empty_curve_is_zero() {
        assert_eq!(Curve::default().eval(1.0), 0.0);
    }
}
