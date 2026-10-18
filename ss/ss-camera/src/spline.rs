//! Camera splines (`camerasplines.xml`): control points with a transform each, evaluated by arc length.
//!
//! ```text
//! <Spline ID="904147234" Length="107.60235">           ID: unsigned 32-bit (the camera data store it signed)
//!   <Transform> Row0..Row3 </Transform>                world transform of the spline (applied to every sample)
//!   <Control_Point ID=".." SegmentLength="58.03">      length of the segment to the next point (the last one is unused)
//!     <Transform> Row0 Row1 Row2 = rotation rows, Row3 = position </Transform>
//! ```
//!
//! **[obs]** 0xa54f20 (evaluate at a distance) and 0xa53440 (the four control points of a segment, ends repeated):
//! uniform Catmull-Rom position through `p[i-1], p[i], p[i+1], p[i+2]`, walked in steps of 0.01 (`0xbc07ac`) adding chords until
//! the distance is reached, the last step interpolated; `SegmentLength` of the data equals that chord sum on 1,367 of 1,375 segments
//! (the other eight are near-degenerate). **[inf]** orientation: squad of the four control rotations (0xa531d0, 0xa52fd0, 0xa52e60).

use crate::math::{Quat, V3};

#[derive(Debug, Clone, PartialEq)]
pub struct ControlPoint {
    pub pos: V3,
    pub rows: [V3; 3],
    pub segment: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spline {
    pub id: u32,
    pub length: f32,
    pub points: Vec<ControlPoint>,
    /// World transform of the spline (rotation rows, translation): applied to every control point; 190 of the 973 splines of the game
    /// have a translation.
    pub transform: ([V3; 3], V3),
}

/// Position and rotation rows of a sample.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub pos: V3,
    pub rows: [V3; 3],
}

const STEP: f32 = 0.01;

fn catmull_rom(p: &[V3; 4], t: f32) -> V3 {
    let (t2, t3) = (t * t, t * t * t);
    let c = [t2 - 0.5 * t3 - 0.5 * t, 1.5 * t3 - 2.5 * t2 + 1.0, 2.0 * t2 - 1.5 * t3 + 0.5 * t, 0.5 * t3 - 0.5 * t2];
    let mut o = [0.0; 3];
    for a in 0..3 {
        o[a] = c[0] * p[0][a] + c[1] * p[1][a] + c[2] * p[2][a] + c[3] * p[3][a];
    }
    o
}

fn dist(a: V3, b: V3) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

impl Spline {
    pub fn length(&self) -> f32 {
        self.length
    }

    fn indices(&self, i: usize) -> [usize; 4] {
        let n = self.points.len();
        if i == 0 {
            [0, 0, 1, if n > 2 { 2 } else { 1 }]
        } else if i == n - 2 {
            [i - 1, i, i + 1, i + 1]
        } else {
            [i - 1, i, i + 1, i + 2]
        }
    }

    fn world_pos(&self, p: V3) -> V3 {
        let (m, t) = &self.transform;
        let w = [
            p[0] * m[0][0] + p[1] * m[1][0] + p[2] * m[2][0],
            p[0] * m[0][1] + p[1] * m[1][1] + p[2] * m[2][1],
            p[0] * m[0][2] + p[1] * m[1][2] + p[2] * m[2][2],
        ];
        [w[0] + t[0], w[1] + t[1], w[2] + t[2]]
    }

    fn controls(&self, i: usize) -> [V3; 4] {
        self.indices(i).map(|k| self.world_pos(self.points[k].pos))
    }

    fn rotations(&self, i: usize) -> [Quat; 4] {
        let m = &self.transform.0;
        self.indices(i).map(|k| {
            let rows = self.points[k].rows.map(|r| {
                [
                    r[0] * m[0][0] + r[1] * m[1][0] + r[2] * m[2][0],
                    r[0] * m[0][1] + r[1] * m[1][1] + r[2] * m[2][1],
                    r[0] * m[0][2] + r[1] * m[1][2] + r[2] * m[2][2],
                ]
            });
            Quat::from_basis(&rows)
        })
    }

    /// Segment and local parameter at `distance` (absolute), following 0xa54f20: segments are skipped while their cumulative length is
    /// below the distance, then 0.01-steps of the Catmull-Rom curve add chords and the last step is interpolated. `None` past the end.
    fn locate(&self, distance: f32) -> Option<(usize, f32)> {
        let n = self.points.len();
        let mut acc = 0.0f32;
        let seg = (0..n - 1).find(|&k| {
            let next = self.points[k].segment + acc;
            if next >= distance {
                return true;
            }
            acc = next;
            false
        })?;
        let p = self.controls(seg);
        let mut t = 0.0f32;
        if distance <= acc {
            return Some((seg, t));
        }
        let mut prev = [0.0f32; 3];
        let mut first = true;
        loop {
            let cur = catmull_rom(&p, t);
            let chord = if first { 0.0 } else { dist(cur, prev) };
            first = false;
            acc += chord;
            prev = cur;
            t += STEP;
            if acc >= distance || t > 2.0 {
                if acc != distance && chord > 0.0 {
                    let r = (acc - distance) / chord;
                    t -= r * STEP;
                }
                return Some((seg, t));
            }
        }
    }

    /// Transform at `fraction` of the length (0xa53760, the evaluator of the rail behavior). The segment comes from the cumulative
    /// `SegmentLength`s; inside it the fraction is turned into a curve parameter through a table of 29 chords (`t = k / 29`,
    /// `0xc52a14`), whose own total length (not `SegmentLength`) scales the target.
    pub fn sample_fraction(&self, fraction: f32) -> Sample {
        let n = self.points.len();
        if n < 2 {
            return self.sample(0.0);
        }
        let target = self.length * fraction;
        let mut acc = 0.0f32;
        let mut seg = n - 2;
        let mut before = 0.0f32;
        for k in 0..n - 1 {
            let next = acc + self.points[k].segment;
            if next > target || (next - target).abs() < 1e-4 {
                seg = k;
                before = acc;
                break;
            }
            acc = next;
            before = acc;
        }
        let u = ((target - before) / self.points[seg].segment).min(1.0);
        let p = self.controls(seg);
        const STEPS: usize = 29;
        let table: Vec<V3> = (0..=STEPS).map(|k| catmull_rom(&p, k as f32 * (1.0 / 29.0f32))).collect();
        let total: f32 = (1..=STEPS).map(|k| dist(table[k], table[k - 1])).sum();
        let want = total * u;
        let (mut prev, mut idx, mut frac) = (0.0f32, STEPS - 1, 1.0f32);
        for k in 0..STEPS {
            let chord = dist(table[k + 1], table[k]);
            let next = prev + chord;
            if next > want || (want - next).abs() < 1e-4 {
                idx = k;
                frac = ((want - prev) / chord).min(1.0);
                break;
            }
            prev = next;
        }
        let t = (idx as f32 + frac) * (1.0 / 29.0f32);
        let q = self.rotations(seg);
        Sample { pos: catmull_rom(&p, t), rows: squad(q, t).to_basis() }
    }

    /// Transform at `distance` along the path (the last control point past the end).
    pub fn sample(&self, distance: f32) -> Sample {
        let n = self.points.len();
        if n < 2 {
            let p = self.points.first();
            return Sample { pos: p.map_or([0.0; 3], |p| p.pos), rows: p.map_or(IDENTITY, |p| p.rows) };
        }
        let Some((seg, t)) = self.locate(distance) else {
            let l = &self.points[n - 1];
            return Sample { pos: l.pos, rows: l.rows };
        };
        let p = self.controls(seg);
        let q = self.rotations(seg);
        Sample { pos: catmull_rom(&p, t), rows: squad(q, t).to_basis() }
    }
}

pub const IDENTITY: [V3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

fn qmul(a: Quat, b: Quat) -> Quat {
    Quat {
        w: a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z,
        x: a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
        y: a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
        z: a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
    }
}

fn conj(a: Quat) -> Quat {
    Quat { x: -a.x, y: -a.y, z: -a.z, w: a.w }
}

fn qlog(a: Quat) -> V3 {
    let v = (a.x * a.x + a.y * a.y + a.z * a.z).sqrt();
    if v < 1e-9 {
        return [0.0; 3];
    }
    let k = v.atan2(a.w) / v;
    [a.x * k, a.y * k, a.z * k]
}

fn qexp(v: V3) -> Quat {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l < 1e-9 {
        return Quat::IDENTITY;
    }
    let k = l.sin() / l;
    Quat { x: v[0] * k, y: v[1] * k, z: v[2] * k, w: l.cos() }
}

fn ctrl(a: Quat, b: Quat, c: Quat) -> Quat {
    let bi = conj(b);
    let l1 = qlog(qmul(bi, c));
    let l0 = qlog(qmul(bi, a));
    let e = qexp([-(l1[0] + l0[0]) * 0.25, -(l1[1] + l0[1]) * 0.25, -(l1[2] + l0[2]) * 0.25]);
    qmul(b, e)
}

fn squad(q: [Quat; 4], t: f32) -> Quat {
    let mut q = q;
    for k in 0..3 {
        if q[k].dot(q[k + 1]) < 0.0 {
            q[k + 1] = Quat { x: -q[k + 1].x, y: -q[k + 1].y, z: -q[k + 1].z, w: -q[k + 1].w };
        }
    }
    let s1 = ctrl(q[0], q[1], q[2]);
    let s2 = ctrl(q[1], q[2], q[3]);
    let a = q[1].slerp(q[2], t);
    let b = s1.slerp(s2, t);
    a.slerp(b, 2.0 * t * (1.0 - t)).normalized()
}

/// Splines of a `camerasplines.xml` text.
pub fn parse(text: &str) -> Vec<Spline> {
    fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
        let k = format!("{name}=\"");
        let i = tag.find(&k)? + k.len();
        tag[i..].split('"').next()
    }
    fn rows(block: &str) -> Option<([V3; 3], V3)> {
        let mut r = [[0.0f32; 3]; 4];
        for (i, line) in block.split("<Row").skip(1).take(4).enumerate() {
            let idx = line.chars().next()?.to_digit(10)? as usize;
            let get = |k: &str| attr(line, k).and_then(|v| v.parse::<f32>().ok());
            r[idx.min(3)] = [get("X")?, get("Y")?, get("Z")?];
            let _ = i;
        }
        Some(([r[0], r[1], r[2]], r[3]))
    }
    let mut out = Vec::new();
    for sp in text.split("<Spline ").skip(1) {
        let head = sp.split('>').next().unwrap_or("");
        let (Some(id), Some(length)) = (attr(head, "ID").and_then(|v| v.parse::<i64>().ok()), attr(head, "Length").and_then(|v| v.parse::<f32>().ok())) else { continue };
        let body = sp.split("</Spline>").next().unwrap_or("");
        let own = body.split("<Control_Point ").next().unwrap_or("");
        let transform = rows(own).unwrap_or((IDENTITY, [0.0; 3]));
        let mut points = Vec::new();
        for cp in body.split("<Control_Point ").skip(1) {
            let head = cp.split('>').next().unwrap_or("");
            let segment = attr(head, "SegmentLength").and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
            if let Some((rows, pos)) = rows(cp) {
                points.push(ControlPoint { pos, rows, segment });
            }
        }
        out.push(Spline { id: id as u32, length, points, transform });
    }
    out
}
