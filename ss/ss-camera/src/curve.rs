//! Uniform piecewise-linear curve read by the shared curve reader (0x5792b0) and evaluated at 0x579220.
//!
//! Data layout in the parameters: `<Name>` (list), `<Name>_NumValues`, `<Name>_AbscissaMax`, `<Name>_OrdinateScale`.

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Curve {
    pub values: Vec<f32>,
    pub abscissa_max: f32,
    pub ordinate_scale: f32,
}

impl Curve {
    pub fn new(values: Vec<f32>, abscissa_max: f32, ordinate_scale: f32) -> Curve {
        Curve { values, abscissa_max, ordinate_scale }
    }

    pub fn eval(&self, x: f32) -> f32 {
        let n = self.values.len();
        if n == 0 {
            return 0.0;
        }
        let last = self.values[n - 1] * self.ordinate_scale;
        if x <= 0.0 {
            return self.values[0] * self.ordinate_scale;
        }
        if n < 2 || x >= self.abscissa_max {
            return last;
        }
        let step = self.abscissa_max / (n - 1) as f32;
        let inv = 1.0 / step;
        let i = (inv * x) as usize;
        if i >= n - 1 {
            return last;
        }
        let a = self.values[i];
        ((self.values[i + 1] - a) * (x - i as f32 * step) * inv + a) * self.ordinate_scale
    }
}
