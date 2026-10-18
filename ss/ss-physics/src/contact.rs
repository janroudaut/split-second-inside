//! Contact manager: persistent manifolds per body pair (`hkpSimpleConstraintContactMgr`), material mixing (0x63bd90) and the
//! listener interface the studio's `cCollisionCallbackManager` plugs into (docs/review/05 section 6.1).
use crate::body::BodyId;
use crate::config::RESTITUTION_SCALE;
use crate::math::{Tf, V3};
use crate::narrow::ContactPoint;
use crate::tables::FRICTION_DECODE;

/// Friction of a pair: `sqrt(fA * fB)` stored as an 8-bit index into the exe's table (first entry >= value, 0x665a10) and
/// read back through the table. [obs] mixing and storage, [inf] that the solver reads the table value.
pub fn mix_friction(fa: f32, fb: f32) -> f32 {
    let v = (fa * fb).sqrt();
    let idx = FRICTION_DECODE.partition_point(|&t| t < v).min(255);
    FRICTION_DECODE[idx]
}

/// Restitution of a pair: `sqrt(rA * rB) * 128` rounded to a byte (0x63bd90), read back as `byte / 128`. [obs]
pub fn mix_restitution(ra: f32, rb: f32) -> f32 {
    let q = (ra * rb).sqrt() * RESTITUTION_SCALE;
    let byte = (q.round_ties_even() as i64 & 0xff) as f32;
    byte / RESTITUTION_SCALE
}

#[derive(Clone, Debug)]
pub struct Point {
    pub id: u32,
    pub local_a: V3,
    pub local_b: V3,
    /// Normal (A to B) in A's frame.
    pub normal_a: V3,
    pub dist: f32,
    pub key_a: u32,
    pub key_b: u32,
    pub friction: f32,
    pub restitution: f32,
    pub rejected: bool,
    pub lam_n: f32,
    pub(crate) fresh: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Manifold {
    pub points: Vec<Point>,
    /// Accumulated friction impulses of the last solve: two tangents and the twist about the normal.
    pub lam_t: [f32; 3],
    /// Inverse-mass scales of the pair set by a listener; they live as long as the manifold.
    pub inv_mass_scale: Option<[f32; 2]>,
    pub(crate) next_id: u32,
}

const MERGE_DIST2: f32 = 0.02 * 0.02;

impl Manifold {
    /// World position, normal and current separation of a point.
    pub fn eval(p: &Point, ta: &Tf, tb: &Tf) -> (V3, V3, f32) {
        let (pa, pb) = (ta.apply(p.local_a), tb.apply(p.local_b));
        let n = ta.rot.rotate(p.normal_a);
        (((pa + pb) * 0.5), n, (pb - pa).dot(n))
    }

    /// Replaces the points by the fresh narrow-phase patch; a fresh point near an older one (same sub-shape keys) inherits its
    /// impulse for warm starting and its listener decisions. Returns the older points that disappeared and were live.
    pub fn update(&mut self, fresh: &[ContactPoint], ta: &Tf, tb: &Tf, friction: f32, restitution: f32) -> Vec<Point> {
        let mut matched = vec![false; self.points.len()];
        let mut added: Vec<Point> = Vec::new();
        for c in fresh {
            let pa = c.pos - c.normal * (0.5 * c.dist);
            let pb = c.pos + c.normal * (0.5 * c.dist);
            let la = ta.apply_inv(pa);
            let found = self.points.iter().position(|p| (p.local_a - la).len2() < MERGE_DIST2 && p.key_a == c.key_a && p.key_b == c.key_b);
            let n_a = ta.rot.conj().rotate(c.normal);
            match found {
                Some(i) if !matched[i] => {
                    let p = &mut self.points[i];
                    p.local_a = la;
                    p.local_b = tb.apply_inv(pb);
                    p.normal_a = n_a;
                    p.dist = c.dist;
                    matched[i] = true;
                }
                Some(_) => {}
                None => {
                    added.push(Point {
                        id: 0,
                        local_a: la,
                        local_b: tb.apply_inv(pb),
                        normal_a: n_a,
                        dist: c.dist,
                        key_a: c.key_a,
                        key_b: c.key_b,
                        friction,
                        restitution,
                        rejected: false,
                        lam_n: 0.0,
                        fresh: true,
                    });
                }
            }
        }
        let mut removed = Vec::new();
        let mut keep: Vec<Point> = Vec::new();
        for (i, p) in core::mem::take(&mut self.points).into_iter().enumerate() {
            if matched[i] {
                keep.push(p);
            } else {
                removed.push(p);
            }
        }
        for mut p in added {
            p.id = self.next_id;
            self.next_id += 1;
            keep.push(p);
        }
        while keep.len() > 4 {
            // drop the point that contributes least: the shallowest one nearest another
            let mut worst = (f32::MIN, 0);
            for i in 0..keep.len() {
                let near = (0..keep.len()).filter(|&j| j != i).map(|j| (keep[i].local_a - keep[j].local_a).len2()).fold(f32::MAX, f32::min);
                let score = keep[i].dist - near * 100.0;
                if score > worst.0 {
                    worst = (score, i);
                }
            }
            removed.push(keep.remove(worst.1));
        }
        self.points = keep;
        removed.into_iter().filter(|p| !p.rejected && !p.fresh).collect()
    }

    pub fn live(&self) -> impl Iterator<Item = &Point> {
        self.points.iter().filter(|p| !p.rejected)
    }
}

/// What a listener sees of one contact point.
#[derive(Clone, Debug)]
pub struct ContactEvent {
    pub body_a: BodyId,
    pub body_b: BodyId,
    pub user_a: u32,
    pub user_b: u32,
    pub layer_a: u32,
    pub layer_b: u32,
    /// `COLLISION_TYPE[layer_a][layer_b]` (docs/19 section 2).
    pub collision_type: u8,
    pub position: V3,
    /// A to B.
    pub normal: V3,
    pub dist: f32,
    pub key_a: u32,
    pub key_b: u32,
    /// Writable in `contact_added`: the mixed material the solver will use.
    pub friction: f32,
    pub restitution: f32,
    /// Mass (0 for a body that does not move) and motion type of bodies A and B.
    pub mass: [f32; 2],
    pub motion: [crate::body::MotionType; 2],
    /// Writable in `contact_added`: drop this point (the chassis filter, slot 5).
    pub reject: bool,
    /// Writable in `contact_added`: scales of the inverse mass and inertia of bodies A and B for every row of this pair's manifold
    /// (`setInvMassScalingForContact`, exe `0xb0a950`); `[1, 1]` leaves a previously set scale in place.
    pub inv_mass_scale: [f32; 2],
    /// Normal impulse applied in the last solve (`confirmed` only).
    pub impulse: f32,
}

/// The five roles of `cCollisionCallbackInstance`: filter and response on add, event on confirm, reaction on remove.
pub trait ContactListener: Send {
    fn contact_added(&mut self, _e: &mut ContactEvent) {}
    fn contact_confirmed(&mut self, _e: &ContactEvent) {}
    fn contact_removed(&mut self, _e: &ContactEvent) {}
}
