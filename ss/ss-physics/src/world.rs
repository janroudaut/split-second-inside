//! The rigid-body world (`hkpWorld` as configured by `cPhysicsManager`, docs/12 section 4): one deterministic fixed step,
//! single thread. Order inside `step`: forces, broadphase, narrow phase and manifolds, listeners, solver, continuous
//! collision, integration, border, deactivation, phantoms.
use std::collections::{BTreeMap, BTreeSet};

use crate::body::{Body, BodyDesc, BodyId, MotionType};
use crate::broadphase::Broadphase;
use crate::config::*;
use crate::constraint::{Constraint, ConstraintKind};
use crate::contact::*;
use crate::filter::{layer, CollisionFilter};
use crate::math::{v3, Aabb, Quat, V3};
use crate::motion_step::{step as motion_step, Motion, StepInfo, DEFAULT_MAX_SPEED_INDEX};
use crate::narrow::{collide, ContactPoint};
use crate::solver::{solve, Row};
use crate::tables::COLLISION_TYPE;
use crate::toi::ToiEvent;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ConstraintId(pub u32);

struct ManifoldRows {
    key: (u32, u32),
    points: Vec<usize>,
    normals: Vec<Row>,
    fr: [Row; 3],
    mu: f32,
    spread: f32,
    fric_row: usize,
    first_normal: usize,
}

pub struct World {
    pub cfg: WorldConfig,
    pub filter: CollisionFilter,
    pub(crate) bodies: Vec<Body>,
    pub(crate) alive: Vec<bool>,
    pub(crate) bp: Broadphase,
    pub(crate) pairs: BTreeSet<(u32, u32)>,
    pub(crate) manifolds: BTreeMap<(u32, u32), Manifold>,
    constraints: Vec<Option<Constraint>>,
    listener: Option<Box<dyn ContactListener>>,
    pub(crate) phantoms: crate::query::Phantoms,
    pub(crate) toi_events: Vec<ToiEvent>,
    pub dt: f32,
    steps: u64,
    pub(crate) exe_state: BTreeMap<(u32, u32), crate::exe_solve::ExeState>,
}

impl World {
    /// The world as `cPhysicsManager` builds it: shipped gravity, solver, tolerance and filter.
    pub fn shipped() -> World {
        World::new(WorldConfig::default(), CollisionFilter::shipped())
    }

    pub fn new(cfg: WorldConfig, filter: CollisionFilter) -> World {
        World {
            cfg,
            filter,
            bodies: Vec::new(),
            alive: Vec::new(),
            bp: Broadphase::new(),
            pairs: BTreeSet::new(),
            manifolds: BTreeMap::new(),
            constraints: Vec::new(),
            listener: None,
            phantoms: Default::default(),
            toi_events: Vec::new(),
            dt: FIXED_DT,
            steps: 0,
            exe_state: BTreeMap::new(),
        }
    }

    pub fn set_listener(&mut self, l: Option<Box<dyn ContactListener>>) {
        self.listener = l;
    }

    pub fn steps(&self) -> u64 {
        self.steps
    }

    pub fn add_body(&mut self, d: BodyDesc) -> BodyId {
        let id = self.bodies.len() as u32;
        let b = Body::new(d);
        self.bp.add(id, b.aabb().expanded(self.cfg.tolerance));
        self.bodies.push(b);
        self.alive.push(true);
        self.sync_pairs();
        BodyId(id)
    }

    pub fn remove_body(&mut self, id: BodyId) {
        if !self.alive[id.0 as usize] {
            return;
        }
        self.alive[id.0 as usize] = false;
        self.bp.remove(id.0);
        self.sync_pairs();
        for c in self.constraints.iter_mut() {
            if c.is_some_and(|c| c.a == id.0 as usize || c.b == id.0 as usize) {
                *c = None;
            }
        }
    }

    pub fn is_alive(&self, id: BodyId) -> bool {
        self.alive.get(id.0 as usize).copied().unwrap_or(false)
    }

    pub fn body(&self, id: BodyId) -> &Body {
        &self.bodies[id.0 as usize]
    }

    pub fn body_mut(&mut self, id: BodyId) -> &mut Body {
        &mut self.bodies[id.0 as usize]
    }

    pub fn body_ids(&self) -> impl Iterator<Item = BodyId> + '_ {
        (0..self.bodies.len() as u32).filter(|&i| self.alive[i as usize]).map(BodyId)
    }

    pub fn add_constraint(&mut self, a: BodyId, b: BodyId, kind: ConstraintKind) -> ConstraintId {
        self.constraints.push(Some(Constraint { a: a.0 as usize, b: b.0 as usize, kind }));
        self.activate(a);
        self.activate(b);
        ConstraintId(self.constraints.len() as u32 - 1)
    }

    pub fn remove_constraint(&mut self, c: ConstraintId) {
        self.constraints[c.0 as usize] = None;
    }

    pub fn set_filter_info(&mut self, id: BodyId, info: u32) {
        self.bodies[id.0 as usize].filter_info = info;
        self.sync_pairs();
        self.activate(id);
    }

    /// Teleports a body (keyframed driving, respawn). Wakes it; contacts re-form on the next step.
    pub fn set_transform(&mut self, id: BodyId, tf: crate::math::Tf) {
        self.activate(id);
        self.bodies[id.0 as usize].tf = tf;
    }

    pub fn set_velocity(&mut self, id: BodyId, lin: V3, ang: V3) {
        self.activate(id);
        let b = &mut self.bodies[id.0 as usize];
        b.lin_vel = lin;
        b.ang_vel = ang;
    }

    pub fn apply_impulse(&mut self, id: BodyId, impulse: V3, point: V3) {
        self.activate(id);
        let b = &mut self.bodies[id.0 as usize];
        b.lin_vel += impulse * b.inv_mass;
        let t = (point - b.tf.pos).cross(impulse);
        b.ang_vel += b.inv_inertia_mul(t);
    }

    /// Force applied for the next step only.
    pub fn apply_force(&mut self, id: BodyId, force: V3) {
        self.activate(id);
        self.bodies[id.0 as usize].force += force;
    }

    /// `cUndoArtificialGravityAction`: every step an upward force `(G - nominal) * m` so the body feels `nominal` gravity. [obs]
    pub fn set_undo_gravity(&mut self, id: BodyId, nominal: Option<f32>) {
        self.bodies[id.0 as usize].undo_gravity = nominal;
    }

    /// Wakes `id` and the sleeping bodies reachable through contacts and constraints.
    pub fn activate(&mut self, id: BodyId) {
        let mut stack = vec![id.0];
        while let Some(i) = stack.pop() {
            let b = &mut self.bodies[i as usize];
            if b.active || !b.is_dynamic() {
                continue;
            }
            b.active = true;
            b.still_time = 0.0;
            for (&(x, y), m) in &self.manifolds {
                if (x == i || y == i) && m.points.iter().any(|p| !p.rejected) {
                    stack.push(if x == i { y } else { x });
                }
            }
            for c in self.constraints.iter().flatten() {
                if c.a as u32 == i {
                    stack.push(c.b as u32);
                } else if c.b as u32 == i {
                    stack.push(c.a as u32);
                }
            }
        }
    }

    pub fn toi_events(&self) -> &[ToiEvent] {
        &self.toi_events
    }

    pub fn manifold(&self, a: BodyId, b: BodyId) -> Option<&Manifold> {
        let k = if a.0 < b.0 { (a.0, b.0) } else { (b.0, a.0) };
        self.manifolds.get(&k)
    }

    fn pair_wanted(&self, a: u32, b: u32) -> bool {
        let (x, y) = (&self.bodies[a as usize], &self.bodies[b as usize]);
        (x.is_dynamic() || y.is_dynamic()) && self.filter.is_collision_enabled(x.filter_info, y.filter_info)
    }

    /// Reconciles `pairs` with the broadphase and the filter; drops manifolds of vanished pairs.
    fn sync_pairs(&mut self) {
        let (added, removed) = self.bp.take_changes();
        for p in removed {
            self.pairs.remove(&p);
        }
        for p in added {
            if self.alive[p.0 as usize] && self.alive[p.1 as usize] && self.pair_wanted(p.0, p.1) {
                self.pairs.insert(p);
            }
        }
        let all: Vec<(u32, u32)> = self.bp.pairs().iter().copied().collect();
        for p in all {
            let want = self.pair_wanted(p.0, p.1);
            if want {
                self.pairs.insert(p);
            } else {
                self.pairs.remove(&p);
            }
        }
        let gone: Vec<(u32, u32)> = self.manifolds.keys().filter(|k| !self.pairs.contains(k)).copied().collect();
        for k in gone {
            if let Some(m) = self.manifolds.remove(&k) {
                for p in m.live() {
                    self.fire_removed(k, p);
                }
            }
        }
    }

    fn event(&self, k: (u32, u32), p: &Point, ta: &crate::math::Tf, tb: &crate::math::Tf) -> ContactEvent {
        let (a, b) = (&self.bodies[k.0 as usize], &self.bodies[k.1 as usize]);
        let (pos, n, d) = Manifold::eval(p, ta, tb);
        let (la, lb) = (layer(a.filter_info), layer(b.filter_info));
        ContactEvent {
            body_a: BodyId(k.0),
            body_b: BodyId(k.1),
            user_a: a.user_data,
            user_b: b.user_data,
            layer_a: la,
            layer_b: lb,
            collision_type: COLLISION_TYPE[la as usize][lb as usize],
            position: pos,
            normal: n,
            dist: d,
            key_a: p.key_a,
            key_b: p.key_b,
            friction: p.friction,
            restitution: p.restitution,
            reject: false,
            mass: [a.mass(), b.mass()],
            motion: [a.motion, b.motion],
            inv_mass_scale: [1.0, 1.0],
            impulse: p.lam_n,
        }
    }

    fn fire_removed(&mut self, k: (u32, u32), p: &Point) {
        if self.listener.is_none() {
            return;
        }
        let (ta, tb) = (self.bodies[k.0 as usize].tf, self.bodies[k.1 as usize].tf);
        let e = self.event(k, p, &ta, &tb);
        if let Some(l) = self.listener.as_mut() {
            l.contact_removed(&e);
        }
    }

    pub(crate) fn resting_velocity(&self) -> f32 {
        self.cfg.contact_resting_velocity.unwrap_or(2.0 * self.cfg.gravity.len() * self.dt)
    }

    pub fn step(&mut self) {
        let dt = self.dt;
        self.toi_events.clear();
        if self.cfg.exe_solver {
            self.update_broadphase();
            self.sync_pairs();
            self.narrow_phase();
            let done = self.exe_contacts(dt);
            self.apply_forces(dt, &done);
            self.integrate(dt, &done);
            self.border();
            self.deactivate(dt);
            self.update_phantoms();
            self.steps += 1;
            return;
        }
        self.apply_forces(dt, &[]);
        self.update_broadphase();
        self.sync_pairs();
        self.narrow_phase();
        let (mut rows, groups) = self.build_rows(dt);
        solve(&mut self.bodies, &mut rows, self.cfg.iterations, self.cfg.damping);
        self.store_impulses(&rows, &groups);
        self.integrate(dt, &[]);
        self.border();
        self.deactivate(dt);
        self.update_phantoms();
        self.steps += 1;
    }

    fn apply_forces(&mut self, dt: f32, skip: &[bool]) {
        let g = self.cfg.gravity;
        let exe = self.cfg.exe_island || self.cfg.exe_solver;
        for (i, b) in self.bodies.iter_mut().enumerate() {
            if !(b.is_dynamic() && b.active) || skip.get(i).copied().unwrap_or(false) {
                continue;
            }
            let mut f = b.force;
            if let Some(nominal) = b.undo_gravity {
                f.y += (-g.y - nominal) * b.mass();
            }
            if exe {
                b.lin_vel += (f * b.inv_mass) * dt;
                b.ang_vel += b.inv_inertia_mul(b.torque) * dt;
                b.lin_vel = b.lin_vel * crate::island::damping_factor(b.linear_damping, dt);
                b.ang_vel = b.ang_vel * crate::island::damping_factor(b.angular_damping, dt);
                b.lin_vel += g * dt;
            } else {
                b.lin_vel += (g + f * b.inv_mass) * dt;
                b.ang_vel += b.inv_inertia_mul(b.torque) * dt;
                b.lin_vel = b.lin_vel * (1.0 - b.linear_damping * dt).max(0.0);
                b.ang_vel = b.ang_vel * (1.0 - b.angular_damping * dt).max(0.0);
            }
            b.force = V3::ZERO;
            b.torque = V3::ZERO;
        }
    }

    fn update_broadphase(&mut self) {
        for i in 0..self.bodies.len() {
            let b = &self.bodies[i];
            if !self.alive[i] || b.motion == MotionType::Fixed || !b.active && b.is_dynamic() {
                continue;
            }
            let nb = b.aabb().expanded(self.cfg.tolerance);
            if self.bp.aabb(i as u32) != Some(nb) {
                self.bp.update(i as u32, nb);
            }
        }
    }

    fn narrow_phase(&mut self) {
        let tol = self.cfg.tolerance;
        let keys: Vec<(u32, u32)> = self.pairs.iter().copied().collect();
        let mut wake: Vec<BodyId> = Vec::new();
        for k in keys {
            let (a, b) = (&self.bodies[k.0 as usize], &self.bodies[k.1 as usize]);
            let live = |x: &Body| x.is_dynamic() && x.active || x.motion == MotionType::Keyframed;
            if !(live(a) || live(b)) {
                continue;
            }
            let (ta, tb) = (a.tf, b.tf);
            let mut pts: Vec<ContactPoint> = Vec::new();
            collide(&a.shape, &ta, &b.shape, &tb, tol, &mut pts);
            pts.retain(|p| self.filter.is_collision_enabled_keyed(a.filter_info, &a.shape, p.key_a, b.filter_info, &b.shape, p.key_b));
            let (fr, re) = (mix_friction(a.friction, b.friction), mix_restitution(a.restitution, b.restitution));
            if pts.is_empty() && !self.manifolds.contains_key(&k) {
                continue;
            }
            let m = self.manifolds.entry(k).or_default();
            let removed = m.update(&pts, &ta, &tb, fr, re);
            let (a_sleeps, b_sleeps) = (a.is_dynamic() && !a.active, b.is_dynamic() && !b.active);
            if (a_sleeps || b_sleeps) && m.points.iter().any(|p| p.dist < tol) {
                wake.push(BodyId(if a_sleeps { k.0 } else { k.1 }));
            }
            for p in &removed {
                self.fire_removed(k, p);
            }
            self.fire_added(k, &ta, &tb);
            if self.manifolds.get(&k).is_some_and(|m| m.points.is_empty()) {
                self.manifolds.remove(&k);
            }
        }
        for w in wake {
            self.activate(w);
        }
    }

    fn fire_added(&mut self, k: (u32, u32), ta: &crate::math::Tf, tb: &crate::math::Tf) {
        let n = self.manifolds.get(&k).map_or(0, |m| m.points.len());
        for i in 0..n {
            let p = self.manifolds[&k].points[i].clone();
            if !p.fresh {
                continue;
            }
            let mut e = self.event(k, &p, ta, tb);
            if let Some(l) = self.listener.as_mut() {
                l.contact_added(&mut e);
            }
            let q = &mut self.manifolds.get_mut(&k).unwrap().points[i];
            q.fresh = false;
            q.friction = e.friction;
            q.restitution = e.restitution;
            q.rejected = e.reject;
            if e.inv_mass_scale != [1.0, 1.0] {
                self.manifolds.get_mut(&k).unwrap().inv_mass_scale = Some(e.inv_mass_scale);
            }
        }
    }

    /// Rows: joints, then each manifold's three friction rows (two tangents and a twist, applied at the manifold centre,
    /// bound by `mu` times the manifold's summed normal impulse), then every point's normal row, grouped by manifold.
    fn build_rows(&self, dt: f32) -> (Vec<Row>, Vec<ManifoldRows>) {
        let mut rows: Vec<Row> = Vec::new();
        for c in self.constraints.iter().flatten() {
            let awake = |i: usize| self.bodies[i].active || !self.bodies[i].is_dynamic();
            if awake(c.a) && awake(c.b) {
                c.build_rows(&self.bodies, dt, self.cfg.tau, &mut rows);
            }
        }
        let rest = self.resting_velocity();
        let mut groups: Vec<ManifoldRows> = Vec::new();
        for (&k, m) in &self.manifolds {
            let (a, b) = (&self.bodies[k.0 as usize], &self.bodies[k.1 as usize]);
            let live = |x: &Body| x.is_dynamic() && x.active || x.motion == MotionType::Keyframed;
            if !(live(a) || live(b)) || (a.is_dynamic() && !a.active) || (b.is_dynamic() && !b.active) {
                continue;
            }
            let (ia, ib) = (k.0 as usize, k.1 as usize);
            let (mut idx, mut normals, mut pos_sum, mut n_sum, mut mu) = (Vec::new(), Vec::new(), V3::ZERO, V3::ZERO, 0.0f32);
            let mut points: Vec<V3> = Vec::new();
            for (pi, p) in m.points.iter().enumerate() {
                if p.rejected {
                    continue;
                }
                let (pos, n, dist) = Manifold::eval(p, &a.tf, &b.tf);
                let (ra, rb) = (pos - a.tf.pos, pos - b.tf.pos);
                let mut row = Row::new(ia, ib, -n, -ra.cross(n), n, rb.cross(n), 0.0, 0.0, f32::INFINITY);
                let vn = (b.velocity_at(pos) - a.velocity_at(pos)).dot(n);
                let mut target = if dist > 0.0 { -dist / dt } else { (self.cfg.tau * -dist / dt).min(self.cfg.penetration_recovery_max_speed) };
                row.soft = ((1.0 - self.cfg.tau) / self.cfg.tau).min(0.5);
                if p.restitution > 0.0 && vn < -rest && dist <= -vn * dt {
                    target = target.max(-p.restitution * vn);
                    row.soft = 0.0;
                }
                row.target = target;
                row.acc = p.lam_n;
                idx.push(pi);
                normals.push(row);
                pos_sum += pos;
                n_sum += n;
                mu = mu.max(p.friction);
                points.push(pos);
            }
            if normals.is_empty() {
                continue;
            }
            let c = pos_sum / normals.len() as f32;
            let n = n_sum.normalized();
            let t1 = n.any_perp();
            let t2 = n.cross(t1);
            let (ra, rb) = (c - a.tf.pos, c - b.tf.pos);
            let tangents = [t1, t2].map(|t| Row::new(ia, ib, -t, -ra.cross(t), t, rb.cross(t), 0.0, 0.0, 0.0));
            let spread = points.iter().map(|p| (*p - c).len()).sum::<f32>() / points.len() as f32;
            let twist = Row::new(ia, ib, V3::ZERO, -n, V3::ZERO, n, 0.0, 0.0, 0.0);
            let mut fr = [tangents[0], tangents[1], twist];
            for (q, r) in fr.iter_mut().enumerate() {
                r.acc = m.lam_t[q];
            }
            if let Some(sc) = m.inv_mass_scale {
                for r in normals.iter_mut().chain(fr.iter_mut()) {
                    r.scale = sc;
                }
            }
            groups.push(ManifoldRows { key: k, points: idx, normals, fr, mu, spread, fric_row: 0, first_normal: 0 });
        }
        let base = rows.len();
        let mut first = base + 3 * groups.len();
        for (g, grp) in groups.iter_mut().enumerate() {
            grp.fric_row = base + 3 * g;
            grp.first_normal = first;
            first += grp.normals.len();
            for (q, r) in grp.fr.iter_mut().enumerate() {
                let scale = if q == 2 { grp.mu * grp.spread } else { grp.mu };
                r.parent = Some((grp.first_normal, grp.normals.len(), scale));
            }
            rows.extend(grp.fr);
        }
        for grp in &groups {
            rows.extend(grp.normals.iter().copied());
        }
        (rows, groups)
    }

    fn store_impulses(&mut self, rows: &[Row], groups: &[ManifoldRows]) {
        for g in groups {
            let m = self.manifolds.get_mut(&g.key).unwrap();
            m.lam_t = [rows[g.fric_row].acc, rows[g.fric_row + 1].acc, rows[g.fric_row + 2].acc];
            for (j, &pi) in g.points.iter().enumerate() {
                m.points[pi].lam_n = rows[g.first_normal + j].acc;
            }
        }
        if self.listener.is_some() {
            for g in groups {
                let k = g.key;
                let (ta, tb) = (self.bodies[k.0 as usize].tf, self.bodies[k.1 as usize].tf);
                for &pi in &g.points {
                    let p = self.manifolds[&k].points[pi].clone();
                    if p.lam_n > 0.0 {
                        let e = self.event(k, &p, &ta, &tb);
                        if let Some(l) = self.listener.as_mut() {
                            l.contact_confirmed(&e);
                        }
                    }
                }
            }
        }
    }

    fn integrate(&mut self, dt: f32, skip: &[bool]) {
        let snap: Vec<crate::math::Tf> = self.bodies.iter().map(|b| b.tf).collect();
        for i in 0..self.bodies.len() {
            if !self.alive[i] || skip.get(i).copied().unwrap_or(false) {
                continue;
            }
            let moving = {
                let b = &self.bodies[i];
                (b.is_dynamic() && b.active) || b.motion == MotionType::Keyframed
            };
            if !moving {
                continue;
            }
            let rest = if self.cfg.continuous && self.bodies[i].continuous && self.bodies[i].is_dynamic() { self.continuous_move(i, dt, &snap) } else { dt };
            let b = &mut self.bodies[i];
            let start = b.tf.pos;
            if self.cfg.exe_island || self.cfg.exe_solver {
                let st = crate::island::BodyState {
                    pos: [start.x, start.y, start.z],
                    quat: [b.tf.rot.x, b.tf.rot.y, b.tf.rot.z, b.tf.rot.w],
                    lin: [b.lin_vel.x, b.lin_vel.y, b.lin_vel.z],
                    ang: [b.ang_vel.x, b.ang_vel.y, b.ang_vel.z],
                };
                let n = crate::island::step_body(&st, dt, b.motion == MotionType::Keyframed);
                b.lin_vel = v3(n.lin[0], n.lin[1], n.lin[2]);
                b.ang_vel = v3(n.ang[0], n.ang[1], n.ang[2]);
                b.tf.pos = if rest == dt { v3(n.pos[0], n.pos[1], n.pos[2]) } else { start + b.lin_vel * rest };
                b.tf.rot = Quat { x: n.quat[0], y: n.quat[1], z: n.quat[2], w: n.quat[3] };
                continue;
            }
            let mut m = Motion {
                rotation: [[0.0; 4]; 3],
                origin: [0.0; 4],
                prev_pos: [0.0; 4],
                pos: [start.x, start.y, start.z, 0.0],
                prev_quat: [0.0; 4],
                quat: [b.tf.rot.x, b.tf.rot.y, b.tf.rot.z, b.tf.rot.w],
                com: [0.0; 4],
                swept: [0.0; 4],
                max_linear: DEFAULT_MAX_SPEED_INDEX,
                max_angular: DEFAULT_MAX_SPEED_INDEX,
                lin: [b.lin_vel.x, b.lin_vel.y, b.lin_vel.z, 0.0],
                ang: [b.ang_vel.x, b.ang_vel.y, b.ang_vel.z, 0.0],
            };
            motion_step(&mut m, &StepInfo { t0: 0.0, t1: dt, dt, inv_dt: 1.0 / dt });
            b.lin_vel = v3(m.lin[0], m.lin[1], m.lin[2]);
            b.ang_vel = v3(m.ang[0], m.ang[1], m.ang[2]);
            b.tf.pos = if rest == dt { v3(m.pos[0], m.pos[1], m.pos[2]) } else { start + b.lin_vel * rest };
            b.tf.rot = Quat { x: m.quat[0], y: m.quat[1], z: m.quat[2], w: m.quat[3] };
        }
    }

    fn border(&mut self) {
        let h = self.cfg.half_extent;
        let mut out = Vec::new();
        for i in 0..self.bodies.len() {
            let b = &self.bodies[i];
            if !self.alive[i] || b.motion == MotionType::Fixed {
                continue;
            }
            let c = b.tf.pos;
            if c.x.abs() > h || c.y.abs() > h || c.z.abs() > h {
                out.push(i);
            }
        }
        for i in out {
            match self.cfg.border {
                BorderBehaviour::Ignore => {}
                BorderBehaviour::Remove => self.remove_body(BodyId(i as u32)),
                BorderBehaviour::Fix => {
                    let b = &mut self.bodies[i];
                    b.motion = MotionType::Fixed;
                    b.inv_mass = 0.0;
                    b.inv_inertia_local = V3::ZERO;
                    b.lin_vel = V3::ZERO;
                    b.ang_vel = V3::ZERO;
                }
            }
        }
    }

    fn deactivate(&mut self, dt: f32) {
        let Some((high, _low)) = self.cfg.deactivation_periods else { return };
        if !self.cfg.deactivation_enabled {
            return;
        }
        let n = self.bodies.len();
        for b in self.bodies.iter_mut() {
            if b.is_dynamic() && b.active {
                let m = b.lin_vel.len() + b.ang_vel.len() * b.radius;
                b.still_time = if m < self.cfg.deactivation_distance { b.still_time + dt } else { 0.0 };
            }
        }
        let mut parent: Vec<usize> = (0..n).collect();
        fn find(p: &mut Vec<usize>, x: usize) -> usize {
            let mut r = x;
            while p[r] != r {
                r = p[r];
            }
            let mut c = x;
            while p[c] != r {
                let nx = p[c];
                p[c] = r;
                c = nx;
            }
            r
        }
        let link = |a: usize, b: usize, parent: &mut Vec<usize>| {
            let (x, y) = (find(parent, a), find(parent, b));
            if x != y {
                parent[y.max(x)] = x.min(y);
            }
        };
        let stirs = |x: &Body| x.lin_vel.len2() > 0.0 || x.ang_vel.len2() > 0.0;
        let mut kept_awake = vec![false; n];
        for (&k, m) in &self.manifolds {
            if m.live().next().is_none() {
                continue;
            }
            let (a, b) = (&self.bodies[k.0 as usize], &self.bodies[k.1 as usize]);
            if a.is_dynamic() && b.is_dynamic() {
                link(k.0 as usize, k.1 as usize, &mut parent);
            } else if a.motion == MotionType::Keyframed && stirs(a) {
                kept_awake[k.1 as usize] = true;
            } else if b.motion == MotionType::Keyframed && stirs(b) {
                kept_awake[k.0 as usize] = true;
            }
        }
        for c in self.constraints.iter().flatten() {
            if self.bodies[c.a].is_dynamic() && self.bodies[c.b].is_dynamic() {
                link(c.a, c.b, &mut parent);
            }
        }
        let mut island_ok: BTreeMap<usize, bool> = BTreeMap::new();
        for i in 0..n {
            let b = &self.bodies[i];
            if !self.alive[i] || !b.is_dynamic() || !b.active {
                continue;
            }
            let r = find(&mut parent, i);
            let ok = b.still_time >= high && !kept_awake[i];
            let e = island_ok.entry(r).or_insert(true);
            *e &= ok;
        }
        for i in 0..n {
            let b = &self.bodies[i];
            if !self.alive[i] || !b.is_dynamic() || !b.active {
                continue;
            }
            let r = find(&mut parent, i);
            if island_ok[&r] {
                let b = &mut self.bodies[i];
                b.active = false;
                b.lin_vel = V3::ZERO;
                b.ang_vel = V3::ZERO;
            }
        }
    }

    pub fn aabb_of(&self, id: BodyId) -> Aabb {
        self.bodies[id.0 as usize].aabb()
    }
}
