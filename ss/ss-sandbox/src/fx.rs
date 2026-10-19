//! Particle effects of the car in the slice (docs/48): tyre smoke from the wheel slip, impact sparks from the contacts of the chassis.
//! Off unless `SS_FX` is set: nothing here touches the physics (the contact tap only reads), so the replay files are unchanged either way.
use crate::archives::Archives;
use crate::session::model_matrix;
use crate::sim::{Options, Sim, Tick};
use ss_assets::ark::ArkSource;
use ss_particles::class::{Blend, Params, Sprite as Kind};
use ss_particles::data;
use ss_particles::sim::{EmitterId, Inputs, Placement, System};
use ss_physics::contact::{ContactEvent, ContactListener};
use ss_physics::BodyId;
use ss_scene::particles::Sprite;
use std::sync::{Arc, Mutex};

/// A new contact of the car body: where, the normal pointing away from the other body, and the car's velocity at the previous tick is applied later.
#[derive(Clone, Copy, Debug)]
struct Hit {
    pos: [f32; 3],
    away: [f32; 3],
}

struct Tap {
    car: BodyId,
    hits: Arc<Mutex<Vec<Hit>>>,
}

impl ContactListener for Tap {
    fn contact_added(&mut self, e: &mut ContactEvent) {
        let car_is_b = e.body_b == self.car;
        if !car_is_b && e.body_a != self.car {
            return;
        }
        let s = if car_is_b { 1.0 } else { -1.0 };
        if let Ok(mut h) = self.hits.lock() {
            h.push(Hit { pos: [e.position.x, e.position.y, e.position.z], away: [e.normal.x * s, e.normal.y * s, e.normal.z * s] });
        }
    }
}

/// Class files (kind 2 and 3, `ss_particles::data`) among the entries of an archive, found by their header: the entries have no name in the table.
/// Colour of the light on lit sprites: the sun ramp end plus a share of the sky ambience of the level's rig (a stand-in, docs/48 section 5).
pub fn light_of(a: &Archives, level: &str, subtrack: char) -> [f32; 3] {
    light_of_requested(a, level, subtrack, None)
}

pub fn light_of_requested(a: &Archives, level: &str, subtrack: char, requested: Option<&str>) -> [f32; 3] {
    crate::rig::Rig::load_requested(a, level, subtrack.to_ascii_uppercase(), requested).map_or([1.0; 3], |r| {
        let (sun, sky) = (r.light.diffuse[5], r.ambience_vehicle[1]);
        [0, 1, 2].map(|i| sun[i] * 0.6 + sky[i] * 0.3)
    })
}

pub fn class_files(a: &dyn ArkSource) -> Vec<Vec<u8>> {
    a.entries()
        .iter()
        .filter(|e| e.stored > 0 && (1000..400_000).contains(&e.size))
        .filter(|e| a.head(e, 0x20).is_some_and(|h| h.len() >= 0x18 && matches!(h[0], 2 | 3) && h[1..4] == [0, 0, 0] && h[0x14..0x18] == [0x10, 0, 0, 0] && h[8..16] == [0; 8]))
        .filter_map(|e| a.read(e))
        .filter(|d| data::parse(d).is_some())
        .collect()
}

const WHEEL_CLASSES: [&str; 2] = ["SMOKE_SLIDE", "SMOKE_SPIN"];
const SPEED_NORM_MPH: f32 = 150.0;

pub struct Fx {
    pub sys: System,
    wheel: Vec<[EmitterId; 2]>,
    spark_s: Option<usize>,
    spark_l: Option<usize>,
    hits: Arc<Mutex<Vec<Hit>>>,
    prev_vel: [f32; 3],
    /// Colour of the light on lit sprites: sun ramp end plus a share of the sky.
    light: [f32; 3],
    /// Particles emitted by impacts so far.
    pub sparks: u64,
    /// `SS_FX_DEMO`: rear wheels smoking and a spark burst under the rear bumper every 40 ticks, to look at the pass.
    demo: bool,
}

fn rot_apply(m: &[f32; 16], p: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|c| p[0] * m[c] + p[1] * m[4 + c] + p[2] * m[8 + c] + m[12 + c])
}

impl Fx {
    /// `None` when the resident archive has no vehicle class file.
    pub fn new(a: &Archives, o: &Options, sim: &mut Sim) -> Option<Fx> {
        let classes: Vec<Params> = class_files(a.resident).iter().filter_map(|d| data::parse(d).filter(|f| f.kind == 2).map(|f| Params::all(&f))).next()?;
        let mut sys = System::new(classes, 4000);
        let at = Placement { pos: [0.0; 3], normal: [0.0, 1.0, 0.0], vel: [0.0; 3] };
        let wheel = (0..4u32)
            .map(|k| WHEEL_CLASSES.map(|n| {
                let c = sys.class_index(n).expect("vehicle class present");
                sys.spawn_emitter(c, k, at)
            }))
            .collect();
        let (spark_s, spark_l) = (sys.class_index("CRASH_SPARKS_S"), sys.class_index("CRASH_SPARKS_L"));
        let hits = Arc::new(Mutex::new(Vec::new()));
        sim.level.world.set_listener(Some(Box::new(Tap { car: sim.car.body, hits: hits.clone() })));
        let light = light_of_requested(a, &o.level, o.subtrack, o.light_rig.as_deref());
        Some(Fx { sys, wheel, spark_s, spark_l, hits, prev_vel: [0.0; 3], light, sparks: 0, demo: std::env::var_os("SS_FX_DEMO").is_some() })
    }

    pub fn from_env() -> bool {
        std::env::var_os("SS_FX").is_some()
    }

    /// One fixed tick after the sim's.
    pub fn tick(&mut self, sim: &Sim, t: &Tick) {
        let m = model_matrix([t.origin.x, t.origin.y, t.origin.z], t.rot);
        let poses = crate::visual::wheel_poses(&sim.car, &t.report);
        let body = sim.level.world.body(sim.car.body);
        for k in 0..4 {
            let w = &sim.car.sim.wheels[k];
            let s = &sim.car.spec.settings.suspension;
            let radius = if k < 2 { s.front_axle_wheel_radius } else { s.rear_axle_wheel_radius };
            let hub = rot_apply(&m, poses[k].centre);
            let n = if w.grounded { [w.normal[0], w.normal[1], w.normal[2]] } else { [0.0, 1.0, 0.0] };
            let pos = [hub[0] - n[0] * radius, hub[1] - n[1] * radius, hub[2] - n[2] * radius];
            let v = body.velocity_at(ss_physics::v3(pos[0], pos[1], pos[2]));
            let on = w.grounded;
            let input = Inputs { wheel_speed: (t.report.speed_mph / SPEED_NORM_MPH).clamp(0.0, 1.0), wheel_spin: if on { w.slip_ratio.clamp(0.0, 1.0) } else { 0.0 }, wheel_slide: if on { w.slip_angle.abs().clamp(0.0, 1.0) } else { 0.0 }, ..Default::default() };
            let input = if self.demo && k >= 2 { Inputs { wheel_speed: 0.4, wheel_spin: 0.8, wheel_slide: 0.8, ..input } } else { input };
            for id in self.wheel[k] {
                self.sys.set(id, Placement { pos, normal: n, vel: [v.x, v.y, v.z] }, input);
            }
        }
        let hits = std::mem::take(&mut *self.hits.lock().unwrap());
        let tick = self.sys.ticks as u32;
        for (i, h) in hits.iter().take(2).enumerate() {
            let closing = -(self.prev_vel[0] * h.away[0] + self.prev_vel[1] * h.away[1] + self.prev_vel[2] * h.away[2]);
            let class = if closing > 12.0 { self.spark_l } else if closing > 3.0 { self.spark_s } else { None };
            if let Some(c) = class {
                let n = ((closing * 4.0) as usize).clamp(8, 60);
                let v = body.velocity_at(ss_physics::v3(h.pos[0], h.pos[1], h.pos[2]));
                self.sys.burst(c, tick.wrapping_mul(31).wrapping_add(i as u32), Placement { pos: h.pos, normal: h.away, vel: [v.x, v.y, v.z] }, Inputs::default(), n);
                self.sparks += n as u64;
            }
        }
        if self.demo && tick % 40 == 0 {
            if let Some(c) = self.spark_l {
                let p = rot_apply(&m, [0.0, 0.4, -2.3]);
                self.sys.burst(c, tick, Placement { pos: p, normal: [0.0, 1.0, 0.0], vel: [0.0; 3] }, Inputs::default(), 60);
            }
        }
        self.prev_vel = [body.lin_vel.x, body.lin_vel.y, body.lin_vel.z];
        self.sys.step();
        if self.sys.ticks % 30 == 0 && std::env::var_os("SS_FX_DEBUG").is_some() {
            let w = &sim.car.sim.wheels;
            eprintln!("fx tick {} particles {} mph {:.1} slip_angle {:.3} {:.3} slip_ratio {:.3} {:.3} grounded {}", self.sys.ticks, self.sys.len(), t.report.speed_mph, w[0].slip_angle, w[2].slip_angle, w[2].slip_ratio, w[3].slip_ratio, t.report.wheels_on_ground);
        }
    }

    pub fn sprites(&self, eye: [f32; 3]) -> Vec<Sprite> {
        sprites_of(&self.sys, eye, self.light)
    }
}

/// The particle entries of a powerplay (docs/48 section 7): standard particle entries (`Effect_Type` 0) become emitters of the level's class files; light (1),
/// geometry (3), lens flare (14) and screen (15) entries are only counted.
pub struct PpFx {
    pub sys: System,
    by_name: std::collections::HashMap<String, usize>,
    live: std::collections::HashMap<(usize, String, usize), EmitterId>,
    light: [f32; 3],
    /// Entries started per `Effect_Type`, and how many of the standard ones found their class.
    pub started: std::collections::BTreeMap<i32, usize>,
    pub resolved: usize,
    pub unresolved: Vec<String>,
}

fn class_name_of(effect_name: &str) -> String {
    let base = effect_name.rsplit(['\\', '/']).next().unwrap_or(effect_name);
    base.strip_suffix(".cat").or_else(|| base.strip_suffix(".CAT")).unwrap_or(base).to_ascii_lowercase()
}

impl PpFx {
    pub fn new(a: &Archives, light: [f32; 3]) -> Option<PpFx> {
        let mut classes: Vec<Params> = Vec::new();
        for d in class_files(a.main) {
            if let Some(f) = data::parse(&d).filter(|f| f.kind == 3) {
                classes.extend(Params::all(&f));
            }
        }
        if classes.is_empty() {
            return None;
        }
        let mut by_name = std::collections::HashMap::new();
        for (i, c) in classes.iter().enumerate() {
            by_name.entry(c.name.to_ascii_lowercase()).or_insert(i);
        }
        Some(PpFx { sys: System::new(classes, 6000), by_name, live: Default::default(), light, started: Default::default(), resolved: 0, unresolved: Vec::new() })
    }

    pub fn events(&mut self, events: &[ss_powerplay::runner::Event]) {
        use ss_powerplay::runner::Event;
        for e in events {
            match e {
                Event::Start { instance, timeline, entry, kind: kind @ (0 | 1 | 3 | 14 | 15), name, placement, .. } => {
                    *self.started.entry(*kind).or_default() += 1;
                    if *kind != 0 {
                        continue;
                    }
                    let n = class_name_of(name);
                    let Some(&c) = self.by_name.get(&n) else {
                        if !self.unresolved.contains(&n) {
                            self.unresolved.push(n);
                        }
                        continue;
                    };
                    self.resolved += 1;
                    let id = self.sys.spawn_emitter(c, (*entry as u32).wrapping_mul(7919) ^ self.sys.ticks as u32, Placement { pos: placement.t, normal: placement.rot[1], vel: [0.0; 3] });
                    if let Some(old) = self.live.insert((*instance, timeline.clone(), *entry), id) {
                        self.sys.stop(old);
                    }
                }
                Event::End { instance, timeline, entry, kind: 0 } => {
                    if let Some(id) = self.live.remove(&(*instance, timeline.clone(), *entry)) {
                        self.sys.stop(id);
                    }
                }
                _ => {}
            }
        }
    }

    pub fn step(&mut self) {
        self.sys.step();
    }

    pub fn sprites(&self, eye: [f32; 3]) -> Vec<Sprite> {
        sprites_of(&self.sys, eye, self.light)
    }
}

fn sprites_of(sys: &System, eye: [f32; 3], light: [f32; 3]) -> Vec<Sprite> {
    sys.sprites(eye)
        .into_iter()
        .map(|d| {
            let p = &sys.classes[d.class];
            let lit = matches!(p.light_mode, 1 | 2);
            let k = if lit { light } else { [1.0; 3] };
            let gain = if lit { d.emissive.min(1.0) } else { d.emissive };
            Sprite {
                pos: d.pos,
                rot: d.rot,
                size: d.size,
                soft: d.soft,
                kind: match (d.sprite, p.rot_dir) {
                    (Kind::WorldVelAligned | Kind::WorldVel3dAligned | Kind::ScreenVelAligned, _) => 1,
                    (_, 3) => 2,
                    _ => 0,
                },
                color: [0, 1, 2].map(|i| d.color[i] * k[i] * gain),
                alpha: d.alpha,
                vel: d.vel,
                additive: d.blend == Blend::Additive,
            }
        })
        .collect()
}
