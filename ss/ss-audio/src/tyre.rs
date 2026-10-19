//! The per-wheel tyre sound state `0x8ceba0` and the per-side aggregation of the message builder `0x4bc300` (docs/42 section 8.7).

/// What the function reads of the wheel object: spin `+0x48`, slip ratio `+0x5c`, rim speed minus ground speed `+0x64`, lateral speed `+0x68`,
/// extra spin `+0x84`, the friction-circle flag `+0x88`, ground contact `+0x89` and the radius factor `[wheel+0x40] + 0xe0`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelIn {
    pub spin: f32,
    pub slip_ratio: f32,
    pub slip_speed: f32,
    pub lateral_speed: f32,
    pub extra_spin: f32,
    pub saturated: bool,
    pub grounded: bool,
    pub radius: f32,
}

/// The stack arguments after the record and the vector: `a3` and `a4` are two vehicle fields whose ratio scales the levels (0.7..1),
/// `a5` a speed, `dt` the slew step in seconds, `quiet` the byte `veh+0x1759` and `a8` the car speed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Args {
    pub a3: f32,
    pub a4: f32,
    pub a5: f32,
    pub dt: f32,
    pub quiet: bool,
    pub a8: f32,
}

/// The wheel record fields `+0x6c ..= +0x90` the function writes (the basis it also builds is not used by the sound).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rec {
    /// `+0x6c`: the friction circle was saturated (the level was set, not slewed)
    pub saturated: bool,
    /// `+0x70`: skid level 0..1, slewed by `dt` per second when not saturated
    pub skid: f32,
    /// `+0x74`: wheel-spin level 0..1
    pub wheelspin: f32,
    pub slip_speed: f32,
    pub lateral_speed: f32,
    pub spin: f32,
    /// `+0x84`: rim speed in mph
    pub mph: f32,
    /// `+0x88`: 1 when the wheel is nearly stopped while the ground moves under it
    pub lockup: f32,
    /// `+0x8c`: `a4 / a3` on the ground, else 0
    pub ratio: f32,
    pub grounded: bool,
}

fn mag(x: f32) -> f32 {
    if 0.0 > x {
        -0.0 - x
    } else {
        x
    }
}

fn max(a: f32, b: f32) -> f32 {
    if a > b {
        a
    } else {
        b
    }
}

fn min(a: f32, b: f32) -> f32 {
    if a > b {
        b
    } else {
        a
    }
}

const MPH_PER_MS: f32 = 2.237_414_6;

impl Rec {
    /// `0x8ceba0`: `self` holds the record of the previous update (its skid level is the slew's start).
    pub fn update(&mut self, w: &WheelIn, a: &Args) {
        let ratio = a.a4 / a.a3;
        let k = min(1.0, max(ratio, 0.7));
        let ss = w.slip_speed;
        if !w.saturated {
            let along = max(mag(ss) - 1.0, 0.0) / 3.0;
            let t = mag(w.lateral_speed) / 2.0 + along;
            let v = (mag(a.a5) / 20.0 + t) * k;
            let target = if v > 1.0 { 1.0 } else { v };
            self.saturated = false;
            let rate = 1.0 * a.dt;
            let d = target - self.skid;
            let lo = max(d, -0.0 - rate);
            self.skid += min(lo, rate);
        } else {
            let t = mag(ss) / 20.0;
            let t = mag(w.lateral_speed) / 80.0 + t;
            let v = (mag(a.a5) / 80.0 + t) * k;
            self.saturated = true;
            self.skid = v;
        }
        self.skid = min(self.skid, 1.0);
        self.ratio = if w.grounded { ratio } else { 0.0 };
        let p = if 0.0 > ss { 0.0 } else { ss };
        let x = mag((w.radius * w.extra_spin + p * 2.0) / 40.0);
        let x = if ss > 0.0 { max(x, w.slip_ratio) } else { x };
        self.wheelspin = if 0.0 > x {
            0.0
        } else if x > 1.0 {
            1.0
        } else {
            x
        };
        self.slip_speed = ss;
        self.lateral_speed = w.lateral_speed;
        self.spin = w.spin;
        self.mph = (w.spin + w.extra_spin) * w.radius * MPH_PER_MS;
        self.lockup = if 0.2 > mag(w.spin) && mag(ss) > 0.2 { 1.0 } else { 0.0 };
        self.grounded = w.grounded;
        if a.quiet && 20.0 > a.a8 {
            self.wheelspin = 0.0;
            self.saturated = false;
            self.skid = 0.0;
        }
    }
}

/// The five values of one side of the car (`Tyre_Left` / `Tyre_Right`), from its two wheels (`0x4bc300` at `0x4bc6c0`): `peel` is the larger skid
/// of the unsaturated wheels (1 as soon as one wheel is saturated), `skid` the larger skid of the saturated ones, `wheelspin` and `lockup` the
/// larger of the two, `grip` the wheels' ratios summed, quartered and capped at 3.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Side {
    pub peel: f32,
    pub skid: f32,
    pub wheelspin: f32,
    pub lockup: f32,
    pub grip: f32,
}

pub fn side(a: &Rec, b: &Rec) -> Side {
    let (mut peel, mut skid) = if a.saturated { (1.0, a.skid) } else { (a.skid, 0.0) };
    if !b.saturated {
        peel = max(peel, b.skid);
    } else {
        peel = 1.0;
        skid = max(skid, b.skid);
    }
    let grip = (a.ratio + b.ratio) * 0.25;
    let grip = if grip > 0.0 { grip } else { 0.0 };
    Side { peel, skid, wheelspin: max(a.wheelspin, b.wheelspin), lockup: max(a.lockup, b.lockup), grip: min(grip, 3.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLDEN: &str = include_str!("../../../specs/data/audio-tyre-golden.tsv");

    fn hx(s: &str) -> f32 {
        f32::from_bits(u32::from_str_radix(s, 16).unwrap())
    }

    fn kv(s: &str) -> Vec<(String, &str)> {
        s.split(',').map(|p| p.split_once('=').unwrap()).map(|(k, v)| (k.to_owned(), v)).collect()
    }

    #[test]
    fn matches_the_executable() {
        let mut n = 0;
        let mut seen = [0usize; 4];
        for l in GOLDEN.lines().filter(|l| l.starts_with("case ")) {
            let p: Vec<&str> = l.split(" | ").collect();
            let mut w = WheelIn::default();
            for (k, v) in kv(p[1].strip_prefix("wheel ").unwrap()) {
                match k.as_str() {
                    "48" => w.spin = hx(v),
                    "5c" => w.slip_ratio = hx(v),
                    "64" => w.slip_speed = hx(v),
                    "68" => w.lateral_speed = hx(v),
                    "84" => w.extra_spin = hx(v),
                    "r" => w.radius = hx(v),
                    "sat" => w.saturated = v == "1",
                    "gr" => w.grounded = v == "1",
                    _ => panic!("{k}"),
                }
            }
            let a: Vec<&str> = p[2].strip_prefix("args ").unwrap().split(',').collect();
            let args = Args { a3: hx(a[0]), a4: hx(a[1]), a5: hx(a[2]), dt: hx(a[3]), quiet: u32::from_str_radix(a[4], 16).unwrap() != 0, a8: hx(a[5]) };
            let mut rec = Rec { skid: hx(p[3].strip_prefix("prev ").unwrap()), ..Rec::default() };
            rec.update(&w, &args);
            for (k, v) in kv(p[4].strip_prefix("out ").unwrap()) {
                let want = u32::from_str_radix(v, 16).unwrap();
                let got = match k.as_str() {
                    "6c" => rec.saturated as u32,
                    "70" => rec.skid.to_bits(),
                    "74" => rec.wheelspin.to_bits(),
                    "78" => rec.slip_speed.to_bits(),
                    "7c" => rec.lateral_speed.to_bits(),
                    "80" => rec.spin.to_bits(),
                    "84" => rec.mph.to_bits(),
                    "88" => rec.lockup.to_bits(),
                    "8c" => rec.ratio.to_bits(),
                    "90" => rec.grounded as u32,
                    _ => panic!("{k}"),
                };
                assert_eq!(got, want, "{l}: field {k}");
            }
            seen[0] += rec.saturated as usize;
            seen[1] += (rec.lockup > 0.0) as usize;
            seen[2] += (rec.wheelspin > 0.0 && rec.wheelspin < 1.0) as usize;
            seen[3] += (rec.skid > 0.0 && rec.skid < 1.0) as usize;
            n += 1;
        }
        assert_eq!(n, 600);
        assert!(seen.iter().all(|&c| c > 20), "coverage {seen:?}");
    }

    #[test]
    fn a_side_takes_the_larger_values_and_saturation_forces_the_peel() {
        let a = Rec { skid: 0.3, wheelspin: 0.2, ratio: 1.0, ..Rec::default() };
        let b = Rec { skid: 0.5, wheelspin: 0.1, lockup: 1.0, ratio: 3.0, ..Rec::default() };
        assert_eq!(side(&a, &b), Side { peel: 0.5, skid: 0.0, wheelspin: 0.2, lockup: 1.0, grip: 1.0 });
        let c = Rec { saturated: true, skid: 0.8, ..Rec::default() };
        let s = side(&a, &c);
        assert_eq!((s.peel, s.skid), (1.0, 0.8));
        assert_eq!(side(&Rec { ratio: 5.0, ..Rec::default() }, &Rec { ratio: 5.0, ..Rec::default() }).grip, 2.5);
    }
}
