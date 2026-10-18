//! `0x8c3b30`: the car-to-car proximity pass that feeds each car's draft component (`Draft::feed`, `0x8d1510`).
//! Replayed bit for bit by `specs/data/vehicle-golden-proximity.tsv`.

const MPH_PER_MPS: f32 = 2.2374146; // 0xbb7cc4
const MIN_DISTANCE: f32 = 1.0e-6; // 0xbc3d08

/// What the pass reads of a car: `veh+0x175c` position, `veh+0x179c` forward axis, `veh+0x17fc` speed (m/s).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarView {
    pub position: [f32; 3],
    pub forward: [f32; 3],
    pub speed: f32,
}

/// One offer: `cars[to]`'s draft receives `feed(delta, cos, speed_to_mph, speed_from_mph, from)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Offer {
    pub to: usize,
    pub from: usize,
    pub delta: [f32; 3],
    pub cos: f32,
    pub speed_to_mph: f32,
    pub speed_from_mph: f32,
}

/// Every ordered pair `(to, from)` of occupied slots, `to` ascending and `from` descending, whose offset is at least a micrometre long and
/// whose forward axis (`from`'s) does not point away from `to`.
pub fn pass(cars: &[Option<CarView>; 32]) -> Vec<Offer> {
    let mut out = Vec::new();
    for to in 0..32 {
        let Some(a) = &cars[to] else { continue };
        for from in (0..32).rev() {
            let Some(b) = &cars[from] else { continue };
            if from == to {
                continue;
            }
            let (dz, dy, dx) = (b.position[2] - a.position[2], b.position[1] - a.position[1], b.position[0] - a.position[0]);
            let dist = (((dz * dz) + (dy * dy)) + (dx * dx)).sqrt();
            if MIN_DISTANCE > dist {
                continue;
            }
            let inv = 1.0 / dist;
            let (nz, ny, nx) = (dz * inv, dy * inv, inv * dx);
            let cos = ((b.forward[2] * nz) + (b.forward[1] * ny)) + (b.forward[0] * nx);
            if 0.0 > cos {
                continue;
            }
            out.push(Offer { to, from, delta: [dx, dy, dz], cos, speed_to_mph: a.speed * MPH_PER_MPS, speed_from_mph: b.speed * MPH_PER_MPS });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::parse;

    #[test]
    fn replays_the_executable() {
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-proximity.tsv"));
        assert!(rows.len() >= 100);
        for (n, row) in rows.iter().enumerate() {
            let (i, o) = (&row.inp, &row.out);
            let mut cars: [Option<CarView>; 32] = [None; 32];
            for k in 0..32 {
                if i.contains_key(&format!("islot{k}")) {
                    let v3 = |key: &str| [f32::from_bits(i[&format!("{key}{k}.0")]), f32::from_bits(i[&format!("{key}{k}.1")]), f32::from_bits(i[&format!("{key}{k}.2")])];
                    cars[k] = Some(CarView { position: v3("fpos"), forward: v3("ffwd"), speed: f32::from_bits(i[&format!("fspd{k}")]) });
                }
            }
            let offers = pass(&cars);
            assert_eq!(offers.len() as u32, o["ocalls"], "row {n}");
            for (j, f) in offers.iter().enumerate() {
                assert_eq!(f.to as u32, o[&format!("oto{j}")], "row {n} call {j}");
                assert_eq!(f.from as u32, o[&format!("oid{j}")], "row {n} call {j}");
                for c in 0..3 {
                    assert_eq!(f.delta[c].to_bits(), o[&format!("odelta{j}.{c}")], "row {n} call {j} delta");
                }
                assert_eq!(f.cos.to_bits(), o[&format!("ocos{j}")], "row {n} call {j} cos");
                assert_eq!(f.speed_to_mph.to_bits(), o[&format!("ospa{j}")]);
                assert_eq!(f.speed_from_mph.to_bits(), o[&format!("ospb{j}")]);
            }
        }
    }
}
