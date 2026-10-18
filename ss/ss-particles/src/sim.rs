//! Emitters and particles on the fixed 1/60 s step (docs/48 section 4). The step reads no clock and no global state: the same calls give the same sprites at any display rate.
use crate::class::{Blend, Env, Params, Sprite};
use crate::rng::Rng;

pub const STEP: f32 = 1.0 / 60.0;
/// Rate of the `Drag` setting, per second **[?]** (the data holds -0.5..0.5; the exe's integration was not read).
const DRAG_HZ: f32 = 10.0;

/// The modulation sources of the vehicle classes, each in `[0, 1]` after the caller's normalisation **[?]** (`MOD_SRC`: wheel speed, wheel spin, wheel slide, engine rpm, boost time).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Inputs {
    pub wheel_speed: f32,
    pub wheel_spin: f32,
    pub wheel_slide: f32,
    pub engine_rpm: f32,
    pub boost_time: f32,
}

impl Inputs {
    fn get(&self, src: usize) -> f32 {
        match src {
            1 => self.wheel_speed,
            2 => self.wheel_spin,
            3 => self.wheel_slide,
            4 => self.engine_rpm,
            5 => self.boost_time,
            _ => 0.0,
        }
    }
}

/// Where an emitter is: origin, the surface normal (the `Face Normal` axis the spread is taken around), the velocity of what carries it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub vel: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EmitterId(pub u32);

#[derive(Clone, Debug)]
struct Emitter {
    id: u32,
    class: usize,
    place: Placement,
    inputs: Inputs,
    active: bool,
    time: f32,
    acc: f32,
    rng: Rng,
}

#[derive(Clone, Debug)]
struct Particle {
    class: usize,
    pos: [f32; 3],
    vel: [f32; 3],
    age: f32,
    life: f32,
    size: [f32; 2],
    rot0: f32,
    rot_sign: f32,
    /// Multipliers of the envelope destinations (`LFO_DEST` 21..38) captured at emission.
    env_mod: [f32; 18],
    drag_scale: f32,
}

/// What the renderer draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawSprite {
    pub class: usize,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub size: [f32; 2],
    pub rot: f32,
    pub color: [f32; 3],
    pub alpha: f32,
    pub emissive: f32,
    pub age_frac: f32,
    pub blend: Blend,
    pub sprite: Sprite,
    pub soft: f32,
}

pub struct System {
    pub classes: Vec<Params>,
    emitters: Vec<Emitter>,
    pool: Vec<Particle>,
    pub max_particles: usize,
    next_id: u32,
    pub ticks: u64,
    /// Emissions refused because the pool was full.
    pub dropped: u64,
}

fn norm(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l < 1e-9 { [0.0, 1.0, 0.0] } else { [v[0] / l, v[1] / l, v[2] / l] }
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Two unit vectors perpendicular to `n` and to each other.
pub fn basis(n: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let a = if n[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let r = norm(cross(a, n));
    (r, cross(n, r))
}

fn wave(ty: usize, x: f32, rng: &mut Rng) -> f32 {
    let f = x - x.floor();
    match ty {
        0 => (f * std::f32::consts::TAU).sin(),
        1 => f * 2.0 - 1.0,
        2 => 1.0 - 4.0 * (f - 0.5).abs(),
        3 => if f < 0.5 { 1.0 } else { -1.0 },
        _ => rng.unit() * 2.0 - 1.0,
    }
}

impl System {
    pub fn new(classes: Vec<Params>, max_particles: usize) -> System {
        System { classes, emitters: vec![], pool: Vec::with_capacity(max_particles), max_particles, next_id: 1, ticks: 0, dropped: 0 }
    }

    pub fn class_index(&self, name: &str) -> Option<usize> {
        self.classes.iter().position(|c| c.name.eq_ignore_ascii_case(name))
    }

    pub fn len(&self) -> usize {
        self.pool.len()
    }
    pub fn is_empty(&self) -> bool {
        self.pool.is_empty()
    }
    pub fn emitters(&self) -> usize {
        self.emitters.len()
    }

    pub fn spawn_emitter(&mut self, class: usize, seed: u32, place: Placement) -> EmitterId {
        let id = self.next_id;
        self.next_id += 1;
        self.emitters.push(Emitter { id, class, place, inputs: Inputs::default(), active: true, time: 0.0, acc: 0.0, rng: Rng::new(seed ^ id.wrapping_mul(2654435761)) });
        EmitterId(id)
    }

    pub fn set(&mut self, id: EmitterId, place: Placement, inputs: Inputs) {
        if let Some(e) = self.emitters.iter_mut().find(|e| e.id == id.0) {
            e.place = place;
            e.inputs = inputs;
        }
    }

    /// Stops emitting; the particles already out live their life. The emitter is dropped.
    pub fn stop(&mut self, id: EmitterId) {
        self.emitters.retain(|e| e.id != id.0);
    }

    /// One-shot emission of `count` particles (impact sparks), with the class's own spread around `place.normal`.
    pub fn burst(&mut self, class: usize, seed: u32, place: Placement, inputs: Inputs, count: usize) {
        let mut e = Emitter { id: 0, class, place, inputs, active: true, time: 0.0, acc: 0.0, rng: Rng::new(seed) };
        for _ in 0..count {
            self.emit(&mut e);
        }
    }

    fn factors(p: &Params, inputs: &Inputs) -> [f32; 39] {
        let mut f = [1.0f32; 39];
        for m in &p.modulation {
            if m.dst < 39 {
                f[m.dst] *= m.env.eval(inputs.get(m.src));
            }
        }
        f
    }

    fn emit(&mut self, e: &mut Emitter) {
        if self.pool.len() >= self.max_particles {
            self.dropped += 1;
            return;
        }
        let p = &self.classes[e.class];
        let f = Self::factors(p, &e.inputs);
        let mut lfo = [1.0f32; 39];
        for l in p.lfo.iter().filter(|l| l.dest != 0 && l.dest < 39) {
            lfo[l.dest] *= 1.0 + l.amplitude * l.amount * wave(l.ty, l.rate * e.time + l.phase, &mut e.rng);
        }
        let k = |d: usize| f[d] * lfo[d];
        let r = &mut e.rng;
        let n = norm(e.place.normal);
        let (right, fwd) = basis(n);
        let off = match p.volume_type {
            1 => [r.range(-0.5, 0.5) * p.volume[0], r.range(-0.5, 0.5) * p.volume[1], r.range(-0.5, 0.5) * p.volume[2]],
            2 => {
                let d = norm([r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0)]);
                let s = r.unit().cbrt();
                [d[0] * p.volume[0] * s, d[1] * p.volume[1] * s, d[2] * p.volume[2] * s]
            }
            _ => [0.0; 3],
        };
        let pos = [0, 1, 2].map(|i| e.place.pos[i] + right[i] * off[0] + n[i] * off[1] + fwd[i] * off[2]);
        let spread = [p.spread[0] * k(7), p.spread[1] * k(7)];
        let th = r.unit().sqrt();
        let ph = r.unit() * std::f32::consts::TAU;
        let (tx, ty) = (ph.cos() * th * spread[0], ph.sin() * th * spread[1]);
        let t = (tx * tx + ty * ty).sqrt();
        let dir = if t < 1e-6 {
            n
        } else {
            let (st, ct) = t.sin_cos();
            let (ux, uy) = (tx / t, ty / t);
            norm([0, 1, 2].map(|i| n[i] * ct + (right[i] * ux + fwd[i] * uy) * st))
        };
        let speed = p.v_base * k(4) + p.v_rand * k(5) * r.unit();
        let vfe = p.v_from_emitter * k(6);
        let vel = [0, 1, 2].map(|i| dir[i] * speed + e.place.vel[i] * vfe);
        let life = (p.life * k(1) * (1.0 + p.life_rand * (r.unit() * 2.0 - 1.0))).max(1e-3);
        let sx = r.range(p.size_x[0], p.size_x[1]) * k(14);
        let sy = r.range(p.size_y[0], p.size_y[1]) * k(15);
        let rot0 = r.range(p.rot_range[0], p.rot_range[1]) * k(16);
        let rot_sign = match p.rot_dir {
            1 => 1.0,
            2 => -1.0,
            _ => if r.unit() < 0.5 { 1.0 } else { -1.0 },
        };
        let mut env_mod = [1.0f32; 18];
        for (i, m) in env_mod.iter_mut().enumerate() {
            *m = f[21 + i];
        }
        let drag_scale = k(19);
        self.pool.push(Particle { class: e.class, pos, vel, age: 0.0, life, size: [sx, sy], rot0, rot_sign, env_mod, drag_scale });
    }

    /// One fixed step: emit, then integrate and retire.
    pub fn step(&mut self) {
        self.ticks += 1;
        for mut e in std::mem::take(&mut self.emitters) {
            let p = &self.classes[e.class];
            let f = Self::factors(p, &e.inputs);
            let mut rate = p.rate * f[2];
            for l in p.lfo.iter().filter(|l| l.dest == 2) {
                rate *= 1.0 + l.amplitude * l.amount * wave(l.ty, l.rate * e.time + l.phase, &mut e.rng);
            }
            e.acc += rate.max(0.0) * STEP;
            while e.acc >= 1.0 && e.active {
                e.acc -= 1.0;
                self.emit(&mut e);
            }
            e.time += STEP;
            self.emitters.push(e);
        }
        let classes = &self.classes;
        self.pool.retain_mut(|q| {
            let p = &classes[q.class];
            q.age += STEP;
            for i in 0..3 {
                q.vel[i] += p.accel[i] * STEP;
            }
            let d = (p.drag * q.drag_scale * DRAG_HZ * STEP).exp();
            for i in 0..3 {
                q.vel[i] *= 1.0 + (d - 1.0) * p.drag_dir[i];
                q.pos[i] += (q.vel[i] + p.fixed_vel[i]) * STEP;
            }
            q.age < q.life
        });
    }

    /// Live particles as sprites, far to near from `eye`.
    pub fn sprites(&self, eye: [f32; 3]) -> Vec<DrawSprite> {
        let mut out: Vec<(f32, DrawSprite)> = self
            .pool
            .iter()
            .map(|q| {
                let p = &self.classes[q.class];
                let t = (q.age / q.life).clamp(0.0, 1.0);
                let scaled = |e: &Env, m: &[f32]| Env { start: e.start * m[0], hold: e.hold * m[1], end: e.end * m[2], ..*e };
                let em = &q.env_mod;
                let sxe = scaled(&p.size_env[0], &em[0..3]).eval(t);
                let sye = scaled(&p.size_env[1], &em[3..6]).eval(t);
                let rot = scaled(&p.rot_env, &em[6..9]).eval(t);
                let alpha = scaled(&p.alpha_env, &em[9..12]).eval(t);
                let emissive = scaled(&p.emissivity_env, &em[12..15]).eval(t);
                let color = [0, 1, 2].map(|i| p.color_env[i].eval(t));
                let d = [q.pos[0] - eye[0], q.pos[1] - eye[1], q.pos[2] - eye[2]];
                let dist2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
                let dist = dist2.sqrt();
                let fade = if p.fade_out > 0.0 && dist > p.fade_in { ((p.fade_out - dist) / (p.fade_out - p.fade_in).max(1e-3)).clamp(0.0, 1.0) } else { 1.0 };
                let beyond = p.far_clip > 0.0 && dist > p.far_clip;
                (
                    dist2,
                    DrawSprite {
                        class: q.class,
                        pos: q.pos,
                        vel: [q.vel[0] + p.fixed_vel[0], q.vel[1] + p.fixed_vel[1], q.vel[2] + p.fixed_vel[2]],
                        size: [q.size[0] * sxe, q.size[1] * sye],
                        rot: q.rot0 + q.rot_sign * rot * t,
                        color,
                        alpha: if beyond { 0.0 } else { alpha * fade },
                        emissive,
                        age_frac: t,
                        blend: p.blend,
                        sprite: p.sprite,
                        soft: if p.soft { p.soft_scale } else { 0.0 },
                    },
                )
            })
            .collect();
        out.sort_by(|a, b| b.0.total_cmp(&a.0));
        out.into_iter().map(|x| x.1).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{build_record, Layout};

    fn smoke() -> Params {
        let r = build_record(
            Layout::Vehicle,
            "SMOKE",
            &[
                ("LifeSpan", 0.5), ("Rate", 120.0), ("InitialVelocityBase", 2.0), ("Spread_x", 0.5), ("Spread_y", 0.5), ("SizeRangeX_x", 1.0), ("SizeRangeX_y", 1.0), ("SizeRangeY_x", 1.0), ("SizeRangeY_y", 1.0),
                ("SizeEnvelopeX_HoldVal", 1.0), ("SizeEnvelopeX_EndVal", 2.0), ("SizeEnvelopeX_Decay", 1.0), ("SizeEnvelopeY_HoldVal", 1.0), ("SizeEnvelopeY_EndVal", 2.0), ("SizeEnvelopeY_Decay", 1.0),
                ("AlphaEnvelope_HoldVal", 1.0), ("AlphaEnvelope_EndVal", 0.0), ("AlphaEnvelope_Decay", 1.0), ("Modulation_1_Src", 3.0), ("Modulation_1_Dst", 2.0), ("Modulation_1_Envelope_HoldVal", 1.0),
                ("Modulation_1_Envelope_EndVal", 1.0), ("Modulation_1_Envelope_Attack", 0.1), ("Modulation_1_Envelope_Hold", 0.1), ("Modulation_1_Envelope_Decay", 0.5), ("DragDirection_x", 1.0), ("DragDirection_y", 1.0),
                ("DragDirection_z", 1.0),
            ],
        );
        Params::from_record(Layout::Vehicle, &r)
    }

    fn place() -> Placement {
        Placement { pos: [1.0, 0.0, 2.0], normal: [0.0, 1.0, 0.0], vel: [0.0; 3] }
    }

    #[test]
    fn emission_follows_rate_and_modulation() {
        let mut s = System::new(vec![smoke()], 1000);
        let e = s.spawn_emitter(0, 7, place());
        s.set(e, place(), Inputs::default());
        for _ in 0..60 {
            s.step();
        }
        assert_eq!(s.len(), 0, "slide 0 gives a zero rate factor");
        s.set(e, place(), Inputs { wheel_slide: 1.0, ..Default::default() });
        for _ in 0..30 {
            s.step();
        }
        let n = s.len();
        assert!((55..=62).contains(&n), "120/s over 0.5 s is about 60 alive, got {n}");
        for _ in 0..60 {
            s.step();
        }
        assert!(s.len() <= 61);
    }

    #[test]
    fn envelopes_grow_and_fade() {
        let mut s = System::new(vec![smoke()], 100);
        s.burst(0, 3, place(), Inputs::default(), 1);
        let a = s.sprites([0.0; 3])[0];
        assert!((a.alpha - 1.0).abs() < 1e-5 && (a.size[0] - 1.0).abs() < 1e-5);
        for _ in 0..15 {
            s.step();
        }
        let b = s.sprites([0.0; 3])[0];
        assert!(b.alpha < 0.55 && b.alpha > 0.4, "{}", b.alpha);
        assert!(b.size[0] > 1.4 && b.size[0] < 1.6);
        for _ in 0..20 {
            s.step();
        }
        assert!(s.is_empty());
    }

    #[test]
    fn same_calls_same_sprites() {
        let run = || {
            let mut s = System::new(vec![smoke()], 1000);
            let e = s.spawn_emitter(0, 99, place());
            for i in 0..90 {
                s.set(e, Placement { pos: [i as f32 * 0.1, 0.0, 0.0], ..place() }, Inputs { wheel_slide: 1.0, ..Default::default() });
                s.step();
            }
            s.sprites([0.0, 1.0, 0.0])
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn env_phases() {
        let e = Env { start: 0.0, hold: 1.0, end: 0.5, attack: 0.2, hold_t: 0.4, decay: 1.0 };
        assert_eq!(e.eval(0.0), 0.0);
        assert!((e.eval(0.1) - 0.5).abs() < 1e-6 && e.eval(0.3) == 1.0 && (e.eval(0.7) - 0.75).abs() < 1e-6 && e.eval(1.0) == 0.5);
    }
}
