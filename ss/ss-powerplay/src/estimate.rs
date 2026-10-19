//! Target estimator of the powerplay decision (`0x448fe0`, docs/46 section 5.5): where a car will be on its route while a danger zone is active,
//! and whether that path crosses the zone.
//!
//! Every function is the transcription of one executable function, operation by operation in `f32` (x87 steps rounded to binary32 as the
//! process runs with a 24-bit precision control); the values are compared bit for bit with the interpreter on real tracks
//! (`tools/ai/golden_estimate.py`, `ss-sandbox/tests/estimate.rs`). The addresses are in the comments.
#![allow(clippy::manual_clamp, clippy::needless_range_loop)]
use ss_ai::lane::Lane;

type V3 = [f32; 3];

/// `0xd10c3c`: the acceleration (m/s^2) of the speed profile in [`advance`].
pub const ACCEL: f32 = 10.0;
/// `0xd0dd4c` and `0xd0dd54`: the tweaks `min speed for max curve angle` (70) and `max speed for min curve angle` (120). `0x448fe0` passes the
/// pair twice as the four limits of [`advance`], whose angle test (`angle >= limit`) therefore never holds for an angle in radians.
pub const TWEAKS: [f32; 2] = [70.0, 120.0];

fn fabs(p: f32) -> f32 {
    if 0.0 > p { -0.0 - p } else { p }
}

fn inv_len(len: f32) -> f32 {
    if len == 0.0 { 0.0 } else { 1.0 / len }
}

/// `0x430d70`: scale to unit length in place, the zero vector stays zero.
pub fn normalize(v: V3) -> V3 {
    let len = ((v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]).sqrt();
    let s = inv_len(len);
    [v[0] * s, s * v[1], s * v[2]]
}

/// `0x577440(a, b, c)`: parameter `t` and point `a + (b - a) t` of the line through `a` and `b` closest to `c`.
pub fn closest(a: V3, b: V3, c: V3) -> (f32, V3) {
    let (ey, ez) = (a[1] - c[1], a[2] - c[2]);
    let ex = a[0] - c[0];
    let (dy, dz, dx) = (b[1] - a[1], b[2] - a[2], b[0] - a[0]);
    let len2 = (dx * dx + dz * dz) + dy * dy;
    let k = -1.0 / len2;
    let dot = (dx * ex + dz * ez) + dy * ey;
    let t = k * dot;
    (t, [a[0] + dx * t, a[1] + dy * t, dz * t + a[2]])
}

fn dist2_zyx(a: V3, c: V3) -> f32 {
    let (dz, dy, dx) = (a[2] - c[2], a[1] - c[1], a[0] - c[0]);
    (dz * dz + dy * dy) + dx * dx
}

/// `0x4485f0`: the segment `s .. s + dir` against the sphere (`c`, `r`). `Some((enter, leave))` are the fractions of `dir` where the path meets the
/// sphere (`enter` negative, the start being inside), `None` a miss; a degenerate `dir` answers `Some((9e30, 9e30))`.
pub fn sweep_sphere(s: V3, dir: V3, c: V3, r: f32) -> Option<(f32, f32)> {
    let e = [s[0] + dir[0], s[1] + dir[1], dir[2] + s[2]];
    let (t, pc) = closest(s, e, c);
    let d = dist2_zyx(pc, c);
    if d > r * r {
        return None;
    }
    if 0.0 > t && !(r * r > dist2_zyx(s, c)) {
        return None;
    }
    if t > 1.0 {
        let de = {
            let (y, z, x) = (e[1] - c[1], e[2] - c[2], e[0] - c[0]);
            (z * z + y * y) + x * x
        };
        if !(r * r > de) {
            return None;
        }
    }
    let h = (r * r - d).sqrt();
    let len = ((dir[0] * dir[0] + dir[1] * dir[1]) + dir[2] * dir[2]).sqrt();
    if !(1e-6 <= len) {
        return Some((FAR, FAR));
    }
    let inv = 1.0 / len;
    let k = inv * h;
    let v1 = [pc[0] - dir[0] * k - s[0], pc[1] - dir[1] * k - s[1], pc[2] - dir[2] * k - s[2]];
    let l1 = ((v1[2] * v1[2] + v1[1] * v1[1]) + v1[0] * v1[0]).sqrt();
    let mut enter = l1 * inv;
    let v2 = [dir[0] * k + pc[0] - s[0], dir[1] * k + pc[1] - s[1], dir[2] * k + pc[2] - s[2]];
    let l2 = ((v2[2] * v2[2] + v2[1] * v2[1]) + v2[0] * v2[0]).sqrt();
    let leave = inv * l2;
    if r * r > dist2_zyx(s, c) {
        enter *= -1.0;
    }
    Some((enter, leave))
}

/// An oriented box as `0x432920` builds it: centre, three axes (unit rows) and half extents.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obb {
    pub centre: V3,
    pub rows: [V3; 3],
    pub ext: V3,
}

const EPS: f32 = 9.999999974752427e-07;
const FAR: f32 = 8.999999984311469e+30;

fn proj_yz_x(row: V3, d: V3) -> f32 {
    (row[1] * d[1] + row[2] * d[2]) + row[0] * d[0]
}

/// `0x448a10`: the segment `p .. p + dir` against the box. `Some((enter, leave))` when it crosses the box (`enter` is -1 when `p` is inside, `leave` the
/// fraction of `dir` where it leaves), `None` otherwise. `leave` is `None` when no face qualifies (the exe leaves the output as it was).
pub fn sweep_box(p: V3, dir: V3, b: &Obb) -> Option<(f32, Option<f32>)> {
    let rel = [p[0] - b.centre[0], p[1] - b.centre[1], p[2] - b.centre[2]];
    let inside = (0..3).all(|k| !(fabs(proj_yz_x(b.rows[k], rel)) > b.ext[k]));
    let mut enter = 0.0f32;
    let mut leave = None;
    if inside {
        enter = -1.0;
    } else {
        let mut found = false;
        for i in 0..3 {
            if found {
                break;
            }
            let row = b.rows[i];
            let dotn = (dir[2] * row[2] + dir[0] * row[0]) + dir[1] * row[1];
            let n = if dotn > 0.0 { [-0.0 - row[0], -0.0 - row[1], -0.0 - row[2]] } else { row };
            let off = -0.0 - b.ext[i];
            let s0 = (n[0] * rel[0] + n[2] * rel[2]) + n[1] * rel[1];
            let a = s0 + off;
            let s1 = (n[0] * (dir[0] + rel[0]) + n[2] * (dir[2] + rel[2])) + n[1] * (dir[1] + rel[1]);
            let bb = s1 + off;
            let t;
            if a == 0.0 {
                t = 0.0;
            } else if bb == 0.0 {
                t = 1.0;
            } else {
                let sa = if 0.0 > a { -1.0f32 } else { 1.0 };
                let sb = if 0.0 > bb { -1.0f32 } else { 1.0 };
                if sa == sb {
                    continue;
                }
                t = a / (a - bb);
                if t < 0.0 || t.is_nan() {
                    continue;
                }
            }
            let h = [dir[0] * t + rel[0], dir[1] * t + rel[1], dir[2] * t + rel[2]];
            let mut ok = true;
            for j in (0..3).filter(|&j| j != i) {
                let pr = (b.rows[j][0] * h[0] + b.rows[j][2] * h[2]) + b.rows[j][1] * h[1];
                if fabs(pr) > b.ext[j] + EPS {
                    ok = false;
                    break;
                }
            }
            if !ok {
                continue;
            }
            if t > 1.0 {
                return None;
            }
            found = true;
            enter = t;
        }
        if !found {
            return None;
        }
    }
    for i in 0..3 {
        let row = b.rows[i];
        let dotn = (dir[0] * row[0] + dir[1] * row[1]) + dir[2] * row[2];
        let n = if dotn > 0.0 { row } else { [-0.0 - row[0], -0.0 - row[1], -0.0 - row[2]] };
        let denom = (dir[1] * n[1] + dir[2] * n[2]) + dir[0] * n[0];
        if EPS > fabs(denom) {
            continue;
        }
        let s = (n[0] * rel[0] + n[2] * rel[2]) + n[1] * rel[1];
        let t = (b.ext[i] - s) / denom;
        if t < EPS || t.is_nan() {
            continue;
        }
        let h = [dir[0] * t + rel[0], dir[1] * t + rel[1], dir[2] * t + rel[2]];
        let mut ok = true;
        for j in (0..3).filter(|&j| j != i) {
            let pr = (b.rows[j][2] * h[2] + b.rows[j][0] * h[0]) + b.rows[j][1] * h[1];
            if fabs(pr) > b.ext[j] + EPS {
                ok = false;
                break;
            }
        }
        if ok {
            leave = Some(t);
        }
    }
    Some((enter, leave))
}

/// `0x49be40`: the point reached after `time` seconds on the route from `pos`, which lies on `link` at the lateral fraction `lat` of the track, starting
/// at speed `v` and accelerating (`ACCEL`) to `vt`; the next link is the first whose section is open. Returns the point and the link it is on.
/// `c` are the four limits of the curve speed cap (angle `c[0]`..`c[1]` to speed `c[2]`..`c[3]`).
pub fn advance(lane: &Lane, pos: V3, link0: usize, lat: f32, time: f32, v: f32, vt: f32, c: [f32; 4]) -> (V3, usize) {
    let mut p = pos;
    let (mut link, mut time, mut v) = (link0, time, v);
    if !(time > 0.0) {
        return (pos, link0);
    }
    loop {
        let l = &lane.links[link];
        let node = &lane.nodes[l.end];
        let (hi, lo) = (node.edge(0.5), node.edge(-0.5));
        let q = [lo[0] + (hi[0] - lo[0]) * lat, lo[1] + (hi[1] - lo[1]) * lat, lo[2] + (hi[2] - lo[2]) * lat];
        let d = [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
        let dist = ((d[0] * d[0] + d[2] * d[2]) + d[1] * d[1]).sqrt();
        let (t_seg, d_total);
        if vt > v {
            let inv = 1.0 / ACCEL;
            let t_acc = (vt - v) * inv;
            let (head, tail) = if t_acc > time { (((ACCEL * time) * time) * 0.5, time * v) } else { (((ACCEL * t_acc) * t_acc) * 0.5 + t_acc * v, (time - t_acc) * vt) };
            d_total = head + tail;
            let d_acc = ((ACCEL * t_acc) * t_acc) * 0.5 + t_acc * v;
            if !(d_acc >= dist) {
                t_seg = (dist - d_acc) / vt + t_acc;
                v = vt;
            } else {
                let v_end = ((dist * ACCEL) * 2.0 + v * v).sqrt();
                let mut tx = (v_end - v) * inv;
                if 0.0 > tx {
                    tx = ((-0.0 - v) - v_end) * inv;
                    if 0.0 > tx {
                        tx = 0.1;
                    }
                }
                v = ACCEL * tx + v;
                t_seg = tx;
            }
        } else {
            t_seg = dist / vt;
            d_total = time * v;
        }
        if !(time > t_seg) {
            let w = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
            let len = ((w[1] * w[1] + w[2] * w[2]) + w[0] * w[0]).sqrt();
            let s = inv_len(len);
            return ([s * w[0] * d_total + p[0], s * w[1] * d_total + p[1], s * w[2] * d_total + p[2]], link);
        }
        time -= t_seg;
        let nexts = &l.next;
        let chosen = match nexts.len() {
            0 => None,
            1 => Some(nexts[0]),
            n => {
                let mut pick = nexts[n - 1];
                for &x in nexts {
                    let w = f32::from_bits(lane.sections[lane.links[x].section].extra[0]);
                    if !(0.001 >= w) {
                        pick = x;
                        break;
                    }
                }
                Some(pick)
            }
        };
        let Some(next) = chosen else {
            let end = lane.nodes[l.end].pos;
            return (end, link);
        };
        let dir_of = |li: usize| {
            let k = &lane.links[li];
            let (a, b) = (lane.nodes[k.start].pos, lane.nodes[k.end].pos);
            let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let len = ((d[0] * d[0] + d[2] * d[2]) + d[1] * d[1]).sqrt();
            (d, inv_len(len))
        };
        let (d1, i1) = dir_of(link);
        let (d2, i2) = dir_of(next);
        let n1 = [i1 * d1[0], d1[1] * i1, d1[2] * i1];
        let dot = ((i2 * d2[0]) * n1[0] + (d2[2] * i2) * n1[2]) + (d2[1] * i2) * n1[1];
        let dot = if -1.0 > dot { -1.0 } else if dot > 1.0 { 1.0 } else { dot };
        let angle64 = (dot as f64).acos();
        if angle64 >= c[0] as f64 {
            let angle = angle64 as f32;
            let mut x = (angle - c[0]) / (c[1] - c[0]);
            if 0.0 > x {
                x = 0.0;
            } else if x > 1.0 {
                x = 1.0;
            }
            let lim = (c[2] - c[3]) * x + c[3];
            if v > lim {
                v = lim;
            }
        }
        let n = &lane.nodes[lane.links[next].start];
        let (hi, lo) = (n.edge(0.5), n.edge(-0.5));
        p = [(hi[0] - lo[0]) * lat + lo[0], (hi[1] - lo[1]) * lat + lo[1], (hi[2] - lo[2]) * lat + lo[2]];
        link = next;
        if !(time > 0.0) {
            return (pos, link0);
        }
    }
}

/// A danger zone of a candidate (the 0x60-byte record at candidate + 0x74 + 0x60 k).
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub start: f32,
    pub end: f32,
    pub centre: V3,
    pub rot: [V3; 3],
    /// Half extents as stored (the estimator takes their absolute values).
    pub ext: V3,
    /// Byte `+0x58`: a box (otherwise a sphere of radius `radius + margin`).
    pub is_box: bool,
    pub radius: f32,
}

/// A car as `0x448fe0` reads it: its position, the link it is on, its speed, the second speed of the profile and the margin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Car {
    pub pos: V3,
    pub link: usize,
    pub speed: f32,
    pub target_speed: f32,
    pub margin: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub index: usize,
    /// The first output (1.0 above one half, otherwise the weight).
    pub out: f32,
    /// The weight of the best zone: the time window times the leave fraction.
    pub weight: f32,
}

/// `0x448fe0`: the zone of greatest weight whose swept path the car meets, or `None` (the exe answers -1 and writes nothing).
pub fn estimate(lane: &Lane, car: &Car, zones: &[Zone]) -> Option<Hit> {
    if zones.is_empty() {
        return None;
    }
    let tc = {
        let t = lane.lateral(car.link, car.pos);
        let a = if t > 0.0 { t } else { 0.0 };
        if 1.0 > a { a } else { 1.0 }
    };
    let mut best: Option<usize> = None;
    let mut best_w = -1.0f32;
    let c = [TWEAKS[0], TWEAKS[1], TWEAKS[0], TWEAKS[1]];
    for (i, z) in zones.iter().enumerate() {
        let t0 = if zones.len() > 1 { z.start - 0.5 } else { z.start };
        let d2 = {
            let (dy, dx) = (z.centre[1] - car.pos[1], z.centre[0] - car.pos[0]);
            let dz = z.centre[2] - car.pos[2];
            (dz * dz + dy * dy) + dx * dx
        };
        if !(1_000_000.0 >= d2) {
            continue;
        }
        let (mut p0, l0) = advance(lane, car.pos, car.link, tc, t0, car.speed, car.target_speed, c);
        let span = z.end - t0;
        let (mut p1, _) = advance(lane, p0, l0, tc, span, car.speed, car.target_speed, c);
        p0[1] += 0.5;
        p1[1] += 0.5;
        let w;
        if z.is_box {
            let mut e = [fabs(z.ext[0]), fabs(z.ext[1]), fabs(z.ext[2])];
            if car.margin != 0.0 {
                let n = normalize(e);
                e = [n[0] * car.margin + e[0], n[1] * car.margin + e[1], n[2] * car.margin + e[2]];
            }
            let b = Obb { centre: z.centre, rows: z.rot, ext: e };
            let dir = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
            match sweep_box(p0, dir, &b) {
                Some((_, leave)) => w = span * leave.unwrap_or(0.0),
                None => continue,
            }
        } else {
            let dir = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
            match sweep_sphere(p0, dir, z.centre, z.radius + car.margin) {
                Some((_, leave)) => w = span * leave,
                None => continue,
            }
        }
        if w > best_w {
            best = Some(i);
            best_w = w;
        }
    }
    let index = best?;
    Some(Hit { index, out: if best_w > 0.5 { 1.0 } else { best_w }, weight: best_w })
}
