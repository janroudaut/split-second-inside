//! Choosing the crash motion: the corner test `0x8c85c0` and the weighted random classifier `0x8c8e50`
//! (docs/review/06b-vehicle-update.md section 13.6).

use crate::crash_ctx::{CornerWorld, CrashCtx, CrashState, Lcg};
use crate::crash_state::{CrashConfig, AI_TABLE, NORMAL, RECORDS, RECORD_SIZE, SELECTION_ROW, STATES};
use crate::interface::RigidBodyView;

const DEG_TO_RAD: f32 = 0.017453292; // 0xba4c8c
const MPH_PER_MPS: f32 = 2.2374146; // 0xbb7cc4
/// `0xbe5db4`, `0xbe7294`
const BIG: f32 = 3.4028200e38;
/// `0xba384c`: a trigger fraction at or above this has no upper bound
const FRACTION_CAP: f32 = 0.99;
/// `0xbf4f84`
const RNG_SCALE: f32 = 0.999;
/// the guard-initialised box padding at `0xd97b80`
const PAD: [f32; 4] = [0.1, 0.1, 0.1, 0.0];

/// `0x45cc30`: the frame whose row 1 is `f` normalised and whose row 0 is the normalised cross product of `f` and `u`.
fn frame_from(f: [f32; 3], u: [f32; 3]) -> [[f32; 3]; 3] {
    let inv = |len: f32| if len == 0.0 { 0.0 } else { 1.0 / len };
    let len = ((f[2] * f[2]) + ((f[1] * f[1]) + (f[0] * f[0]))).sqrt();
    let t0 = inv(len);
    let (t1, t2, t4) = (f[0] * t0, f[1] * t0, f[2] * t0);
    let t3 = (t1 * u[1]) - (u[0] * t2);
    let t5 = (u[0] * t4) - (t1 * u[2]);
    let t6 = (t2 * u[2]) - (t4 * u[1]);
    let t8 = inv((((t3 * t3) + (t5 * t5)) + (t6 * t6)).sqrt());
    let (t9, t10, t11) = (t5 * t8, t3 * t8, t8 * t6);
    [[t11, t9, t10], [t1, t2, t4], [(t4 * t9) - (t2 * t10), (t1 * t10) - (t4 * t11), (t2 * t11) - (t1 * t9)]]
}

/// `0x65f790`: `((m2 z + m1 y) + m0 x) + t` per lane.
fn point(m: &[[f32; 3]; 3], t: [f32; 3], p: [f32; 3]) -> [f32; 3] {
    let (x, y, z) = (p[0], p[1], p[2]);
    [
        (((m[2][0] * z) + (m[1][0] * y)) + (m[0][0] * x)) + t[0],
        (((m[2][1] * z) + (m[1][1] * y)) + (m[0][1] * x)) + t[1],
        (((m[2][2] * z) + (m[1][2] * y)) + (m[0][2] * x)) + t[2],
    ]
}

/// `0x8c85c0(this = state, ctx)`: casts three rays ahead of the chassis (centre, off-centre, diagonal; lengths and the
/// minimum angle to the surface normal come from the `Common/CornerDetection` settings) and answers whether none of them
/// meets a surface squarely. The rays are left in the state record at `+0xc0 + 0x20 * i`.
pub fn corner_test(st: &mut CrashState, cfg: &CrashConfig, ctx: &CrashCtx, body: &impl RigidBodyView, world: &dyn CornerWorld) -> bool {
    let (m, trans) = if cfg.f(0x574) > ctx.f68 {
        (frame_from(ctx.frame[1], ctx.frame[2]), body.origin())
    } else {
        let c = body.rotation_columns();
        ([[c[0][0], c[0][1], c[0][2]], [c[1][0], c[1][1], c[1][2]], [c[2][0], c[2][1], c[2][2]]], body.origin())
    };
    let side = ctx.event.map_or(0.0, |e| e.side_x);
    let sign = if 0.0 > side { -1.0f32 } else { 1.0 };
    let mut lo = [BIG; 4];
    let mut hi = [-BIG; 4];
    let centre = [st.f(0x90), st.f(0x94), st.f(0x98), st.f(0x9c)];
    for i in 0..3 {
        let mut s = centre;
        let mut e;
        match i {
            0 => {
                s[0] = 0.0;
                e = s;
                e[2] += cfg.f(0x578);
            }
            1 => {
                s[0] = -0.0 - (s[0] * sign);
                e = s;
                e[2] = cfg.f(0x57c) + e[2];
            }
            _ => {
                s[0] = -0.0 - (s[0] * sign);
                let len = cfg.f(0x580);
                let zero = len * 0.0;
                let ang = -((cfg.f(0x590) * DEG_TO_RAD) * sign);
                let sin = (ang as f64).sin() as f32;
                let cos = (ang as f64).cos() as f32;
                e = [s[0] + (sin * len), zero + s[1], s[2] + (cos * len), s[3] + zero];
            }
        }
        let sp = point(&m, trans, [s[0], s[1], s[2]]);
        let ep = point(&m, trans, [e[0], e[1], e[2]]);
        let s = [sp[0], sp[1], sp[2], 0.0];
        let e = [ep[0], ep[1], ep[2], 0.0];
        for j in 0..3 {
            st.set_f(0xc0 + 0x20 * i + 4 * j, s[j]);
            st.set_f(0xd0 + 0x20 * i + 4 * j, e[j]);
        }
        st.set_f(0xcc + 0x20 * i, s[3]);
        st.set_f(0xdc + 0x20 * i, e[3]);
        for l in 0..4 {
            lo[l] = if s[l] > lo[l] { lo[l] } else { s[l] };
            lo[l] = if e[l] > lo[l] { lo[l] } else { e[l] };
            hi[l] = if hi[l] > s[l] { hi[l] } else { s[l] };
            hi[l] = if hi[l] > e[l] { hi[l] } else { e[l] };
        }
    }
    let lo = [lo[0] - PAD[0], lo[1] - PAD[1], lo[2] - PAD[2], lo[3] - PAD[3]];
    let hi = [hi[0] + PAD[0], hi[1] + PAD[1], hi[2] + PAD[2], hi[3] + PAD[3]];
    world.set_aabb(lo, hi);
    for j in 0..3 {
        let from = [st.f(0xc0 + 0x20 * j), st.f(0xc4 + 0x20 * j), st.f(0xc8 + 0x20 * j), st.f(0xcc + 0x20 * j)];
        let to = [st.f(0xd0 + 0x20 * j), st.f(0xd4 + 0x20 * j), st.f(0xd8 + 0x20 * j), st.f(0xdc + 0x20 * j)];
        let Some(n) = world.cast(from, to) else { continue };
        let (x, z, y) = (to[0] - from[0], to[2] - from[2], to[1] - from[1]);
        let len2 = ((x * x) + (z * z)) + (y * y);
        let (mut dx, mut dy, mut dz) = (x, y, z);
        if len2 != 0.0 {
            let inv = 1.0 / len2.sqrt();
            dx *= inv;
            dy *= inv;
            dz *= inv;
        }
        let dot = ((n[0] * dx) + (n[2] * dz)) + (n[1] * dy);
        let limit = ((cfg.f(0x584 + 4 * j) * DEG_TO_RAD) as f64).cos() as f32;
        if dot.abs() > limit {
            return false;
        }
    }
    true
}

/// `0x8c8e50(this = state, ctx)`: the state to switch to, `0x1d` when the draw falls past the last weight, 0 (and an error
/// log in the original) when every weight is rejected.
pub fn classify(st: &mut CrashState, cfg: &CrashConfig, ctx: &CrashCtx, body: &impl RigidBodyView, world: &dyn CornerWorld, rng: &mut Lcg) -> u32 {
    let mut hit_kind = 3usize;
    if ctx.kind == 2 {
        let ev = ctx.event.unwrap_or_default();
        let c = body.rotation_columns();
        let d = ((c[2][2] * ev.direction[2]) + (c[2][1] * ev.direction[1])) + (c[2][0] * ev.direction[0]);
        let rad = cfg.f(0x570) * DEG_TO_RAD;
        let corner = corner_test(st, cfg, ctx, body, world);
        st.set_b(0x8c, corner as u8);
        hit_kind = if (rad as f64).cos() as f32 > d.abs() { 0 } else { 1 };
        let x = ev.a[0] - ev.b[0];
        let y = ev.a[1] - ev.b[1];
        let z = ev.a[2] - ev.b[2];
        let dot = ((ev.direction[2] * z) + (ev.direction[1] * y)) + (ev.direction[0] * x);
        st.set_f(0x120, (-0.0 - dot) * MPH_PER_MPS);
    }
    let (x, y, z) = (st.f(0xa0), st.f(0xa4), st.f(0xa8));
    let speed = (((x * x) + (y * y)) + (z * z)).sqrt() * MPH_PER_MPS / ctx.f60;
    let row = ctx.kind as usize + if ctx.human { 0 } else { 6 };
    let table = if row >= 6 { AI_TABLE + (row - 6) * SELECTION_ROW } else { row * SELECTION_ROW };
    let mut w = [0.0f32; STATES];
    let mut sum = 0.0f32;
    let corner = st.b(0x8c) != 0;
    for i in 0..STATES {
        w[i] = cfg.f(table + 4 * i);
        if w[i] == 0.0 {
            continue;
        }
        let rec = RECORDS + RECORD_SIZE * i;
        if cfg.f(rec + 0xa8) > speed || (speed > cfg.f(rec + 0xac) && FRACTION_CAP > cfg.f(rec + 0xac)) {
            w[i] = 0.0;
        }
        if hit_kind != 3 {
            let v = st.f(0x120);
            let window = v > cfg.f(rec + 0xa0) && cfg.f(rec + 0xa4) > v;
            let ok = window && cfg.b(rec + 0xb0 + hit_kind);
            let corner_ok = !corner || cfg.b(rec + 0xb2);
            let corner_roll_ok = !(2 >= (i as u32).wrapping_sub(0x16)) || corner;
            if !(ok && corner_ok && corner_roll_ok) {
                w[i] = 0.0;
            }
        }
        sum += w[i];
    }
    if sum == 0.0 {
        return 0;
    }
    let mut run = 0.0f32;
    for v in w.iter_mut() {
        if *v > 0.0 {
            run = (*v / sum) + run;
            if 0.0 > run {
                run = 0.0;
            } else if run > 1.0 {
                run = 1.0;
            }
            *v = run;
        }
    }
    if let Some(last) = w.iter().rposition(|&v| v > 0.0) {
        w[last] = 1.0;
    }
    let r = rng.next(RNG_SCALE);
    w.iter().position(|&v| v > r).map_or(NORMAL, |i| i as u32)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::contact::ContactEvent;
    use crate::golden::{parse, Row};
    use crate::interface::SimpleBody;
    use std::collections::HashMap;

    pub(crate) fn cfg_from(m: &HashMap<String, u32>) -> CrashConfig {
        let mut c = CrashConfig::default();
        for (k, v) in m {
            if let Some(h) = k.strip_prefix("own.") {
                c.set_u32(usize::from_str_radix(h, 16).unwrap(), *v);
            } else if let Some(h) = k.strip_prefix("ownb.") {
                c.set_b(usize::from_str_radix(h, 16).unwrap(), *v != 0);
            }
        }
        c
    }

    pub(crate) fn body_from(m: &HashMap<String, u32>) -> SimpleBody {
        let f = Row::fv::<16>(m, "fframe");
        let mut b = SimpleBody::default();
        b.columns = [[f[0], f[1], f[2], f[3]], [f[4], f[5], f[6], f[7]], [f[8], f[9], f[10], f[11]]];
        b.origin = [f[12], f[13], f[14]];
        b
    }

    pub(crate) fn ctx_from(m: &HashMap<String, u32>) -> CrashCtx {
        let c = Row::fv::<6>(m, "fctxf");
        let f3 = |k: &str| Row::fv::<3>(m, k);
        CrashCtx {
            frame: [[0.0; 3], [c[0], c[1], c[2]], [c[3], c[4], c[5]]],
            f60: Row::f(m, "fctx60"),
            f68: Row::f(m, "fctx68"),
            kind: Row::i(m, "ikind"),
            human: Row::i(m, "ihuman") != 0,
            event: Some(ContactEvent { a: f3("fev30"), b: f3("fev40"), direction: f3("fev70"), side_x: Row::f(m, "fev10"), ..Default::default() }),
            ..Default::default()
        }
    }

    pub(crate) struct Scripted {
        pub hits: [(bool, [f32; 3]); 3],
        pub rays: std::cell::RefCell<Vec<([f32; 4], [f32; 4])>>,
        pub aabb: std::cell::Cell<([f32; 4], [f32; 4])>,
    }

    impl Scripted {
        pub fn from(m: &HashMap<String, u32>) -> Self {
            let h = |k: usize| (Row::i(m, &format!("rhit{k}")) != 0, Row::fv::<3>(m, &format!("rn{k}")));
            Scripted { hits: [h(0), h(1), h(2)], rays: Default::default(), aabb: std::cell::Cell::new(([0.0; 4], [0.0; 4])) }
        }

        pub fn check(&self, st: &CrashState, w: &HashMap<String, u32>, ctx: &str) {
            let aabb = Row::fv::<8>(w, "aabb");
            let rays = self.rays.borrow();
            let a = self.aabb.get();
            if rays.is_empty() && aabb == [0.0; 8] {
                assert_eq!(a, ([0.0; 4], [0.0; 4]), "{ctx} aabb");
            } else {
                let got: Vec<u32> = a.0.iter().chain(a.1.iter()).map(|x| x.to_bits()).collect();
                assert_eq!(got, aabb.iter().map(|x| x.to_bits()).collect::<Vec<_>>(), "{ctx} aabb");
            }
            assert_eq!(rays.len() as u32, Row::i(w, "nrays"), "{ctx} rays cast");
            for (k, (f, t)) in rays.iter().enumerate() {
                assert_eq!(f.map(f32::to_bits), Row::fv::<4>(w, &format!("rf{k}")).map(f32::to_bits), "{ctx} ray {k} from");
                assert_eq!(t.map(f32::to_bits), Row::fv::<4>(w, &format!("rt{k}")).map(f32::to_bits), "{ctx} ray {k} to");
            }
            for k in 0..24 {
                assert_eq!(st.u32(0xc0 + 4 * k), Row::iv::<24>(w, "stray")[k], "{ctx} ray record word {k}");
            }
        }
    }

    impl CornerWorld for Scripted {
        fn set_aabb(&self, lo: [f32; 4], hi: [f32; 4]) {
            self.aabb.set((lo, hi));
        }
        fn cast(&self, from: [f32; 4], to: [f32; 4]) -> Option<[f32; 3]> {
            let h = self.hits[self.rays.borrow().len()];
            self.rays.borrow_mut().push((from, to));
            h.0.then_some(h.1)
        }
    }

    fn state_from(m: &HashMap<String, u32>) -> CrashState {
        let mut st = CrashState::default();
        let c = Row::fv::<4>(m, "fst90");
        for (k, x) in c.iter().enumerate() {
            st.set_f(0x90 + 4 * k, *x);
        }
        st
    }

    #[test]
    fn rng_replays_the_original() {
        for (i, r) in parse(include_str!("../../../specs/data/vehicle-golden-crashrng.tsv")).iter().enumerate() {
            let mut g = Lcg { state: Row::i(&r.inp, "istate"), mult: Row::i(&r.inp, "imult") };
            let v = g.next(Row::f(&r.inp, "fscale"));
            assert_eq!(v.to_bits(), Row::f(&r.out, "fret").to_bits(), "row {i} value");
            assert_eq!(g.state, Row::i(&r.out, "ostate"), "row {i} state");
        }
    }

    #[test]
    fn corner_rays_replay_the_original() {
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-crashcorner.tsv"));
        let (mut yes, mut no) = (0, 0);
        for (i, r) in rows.iter().enumerate() {
            let (m, w) = (&r.inp, &r.out);
            let cfg = cfg_from(m);
            let ctx = ctx_from(m);
            let body = body_from(m);
            let mut st = state_from(m);
            let world = Scripted::from(m);
            let ok = corner_test(&mut st, &cfg, &ctx, &body, &world);
            assert_eq!(ok as u32, Row::i(w, "ral") & 0xff, "row {i} verdict");
            world.check(&st, w, &format!("row {i}"));
            if ok { yes += 1 } else { no += 1 }
        }
        assert!(yes > 5 && no > 5, "coverage {yes} {no}");
    }

    #[test]
    fn classifier_replays_the_original() {
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-crashclassify.tsv"));
        let mut seen: HashMap<&str, u32> = HashMap::new();
        for (i, r) in rows.iter().enumerate() {
            let (m, w) = (&r.inp, &r.out);
            let cfg = cfg_from(m);
            let ctx = ctx_from(m);
            let body = body_from(m);
            let mut st = state_from(m);
            let a = Row::fv::<3>(m, "fst_a0");
            st.set_vec3(0xa0, a);
            st.set_b(0x8c, Row::i(m, "ist8c") as u8);
            st.set_f(0x120, Row::f(m, "fst120"));
            let mut rng = Lcg { state: Row::i(m, "irng"), mult: Lcg::AT_START.mult };
            let world = Scripted::from(m);
            let got = classify(&mut st, &cfg, &ctx, &body, &world, &mut rng);
            assert_eq!(got, Row::i(w, "iret"), "row {i} state");
            assert_eq!(st.b(0x8c) as u32, Row::i(w, "ost8c"), "row {i} corner flag");
            assert_eq!(st.f(0x120).to_bits(), Row::f(w, "ost120").to_bits(), "row {i} speed");
            assert_eq!(rng.state, Row::i(w, "orng"), "row {i} rng");
            world.check(&st, w, &format!("row {i}"));
            *seen.entry(if got == 0 { "zero" } else if got == NORMAL { "normal" } else { "state" }).or_default() += 1;
            *seen.entry(if ctx.kind == 2 { "collision" } else { "other-kind" }).or_default() += 1;
        }
        println!("{seen:?}");
        assert!(seen.values().all(|&c| c > 3), "coverage {seen:?}");
    }
}
