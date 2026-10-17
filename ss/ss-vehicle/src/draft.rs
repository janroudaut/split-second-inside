//! `0x8d1380`: the four-state draft (slipstream) machine of the component at `veh+0x5d8` (constructor `0x8d14a0`). Its vector
//! (`+0x18..+0x20`) is fed by the proximity pass `0x8d1510` from the other cars; alone on the track it stays in state 0.

/// Sentinel of the three words `+0x28..+0x30` (`0xd48c08..0xd48c10`): "no car".
pub const NONE: f32 = 99999.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Draft {
    /// `+0x00`
    pub state: u32,
    /// `+0x04`, `+0x08`, `+0x0c` (cleared by every update)
    pub time_a: f32,
    pub time_b: f32,
    pub out: f32,
    /// `+0x14`
    pub other: i32,
    /// `+0x18..+0x20`
    pub vector: [f32; 3],
    /// `+0x28..+0x30`
    pub sentinel: [f32; 3],
}

impl Default for Draft {
    /// Constructor `0x8d14a0`.
    fn default() -> Self {
        Self { state: 0, time_a: 0.0, time_b: 0.0, out: 0.0, other: -1, vector: [0.0; 3], sentinel: [NONE; 3] }
    }
}

impl Draft {
    pub fn update(&mut self, dt: f32) {
        self.out = 0.0;
        match self.state {
            0 => {
                let v = self.vector;
                if (v[0] * v[0] + v[1] * v[1]) + v[2] * v[2] > 0.0 {
                    self.state = 1;
                }
                self.time_a = 0.0;
                self.time_b += dt;
            }
            1 => {
                self.time_a += dt;
                self.state = 2;
                self.time_b = 0.0;
            }
            2 => {
                if self.sentinel == [NONE; 3] {
                    self.state = 3;
                }
                self.time_a += dt;
                self.time_b = 0.0;
            }
            3 => {
                self.state = 0;
                self.vector = [0.0; 3];
                self.other = -1;
                self.time_a = 0.0;
                self.time_b = 0.0;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::{parse, Row};

    #[test]
    fn matches_the_original_bytes_on_the_golden_vectors() {
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-draft.tsv"));
        assert!(rows.len() >= 80);
        let mut seen = [0u32; 5];
        for (n, r) in rows.iter().enumerate() {
            let (m, w) = (&r.inp, &r.out);
            let mut d = Draft {
                state: Row::i(m, "istate"),
                time_a: Row::f(m, "f4"),
                time_b: Row::f(m, "f8"),
                out: Row::f(m, "fc"),
                other: Row::i(m, "i14") as i32,
                vector: [Row::f(m, "v18"), Row::f(m, "v1c"), Row::f(m, "v20")],
                sentinel: [Row::f(m, "s28"), Row::f(m, "s2c"), Row::f(m, "s30")],
            };
            seen[d.state as usize] += 1;
            d.update(Row::f(m, "fdt"));
            assert_eq!(d.state, Row::i(w, "ostate"), "case {n} state");
            let f = Row::fv::<6>(w, "of");
            assert_eq!([d.time_a, d.time_b, d.out], [f[0], f[1], f[2]], "case {n} timers");
            assert_eq!(d.vector, [f[3], f[4], f[5]], "case {n} vector");
            assert_eq!(d.other as u32, Row::i(w, "o14"), "case {n} other");
        }
        assert!(seen.iter().all(|&c| c > 5), "coverage {seen:?}");
    }
}
