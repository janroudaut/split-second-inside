//! The fixed-step part of the slice: collision world of a level, a car on a start slot, per-tick controls.
use crate::archives::{entry, Archives};
use ss_driving::car::{frame_from_forward_up, Car, CarSpec, Controls, Report};
use ss_driving::level::{build, Level, LevelFiles};
use ss_driving::params_text::TextParams;
use ss_level::entities::Entities;
use ss_level::names::LevelFile;
use ss_physics::{v3, FIXED_DT, V3};

#[derive(Clone, Debug)]
pub struct Options {
    pub level: String,
    pub subtrack: char,
    pub car: String,
    /// 1-based grid slot.
    pub slot: usize,
    /// Half-extent of the collision box kept around the slot, in metres; `None` keeps the whole level.
    pub crop: Option<f32>,
}

impl Default for Options {
    fn default() -> Self {
        Options { level: "downtown".into(), subtrack: 'a', car: "musclecar_12".into(), slot: 1, crop: None }
    }
}

/// State of the car after one tick, for the replay file.
#[derive(Clone, Debug)]
pub struct Tick {
    pub origin: V3,
    pub rot: [f32; 4],
    pub report: Report,
}

pub struct Sim {
    pub level: Level,
    pub car: Car,
    pub ticks: u64,
    pub start: (V3, ss_physics::Quat),
}

impl Sim {
    pub fn new(a: &Archives, o: &Options) -> Result<Sim, String> {
        let cfg = entry(a.resident, &format!("vehicles/handling/configs/{}.params", o.car)).ok_or_else(|| format!("no car {}", o.car))?;
        let rdata = entry(a.resident, &format!("vehicles/handling/configs/{}.rdata", o.car));
        let params = TextParams::parse(&String::from_utf8_lossy(&cfg)).ok_or("car params")?;
        let spec = CarSpec::from_params(&params, rdata.as_deref());
        let lv = &o.level;
        let ents = entry(a.main, &LevelFile::Entities(o.subtrack).path(lv)).ok_or("no entities file")?;
        let ents = Entities::parse(&ents).map_err(|e| format!("entities: {e:?}"))?;
        let grid = ents.start_grid();
        let slot = grid.get(o.slot.saturating_sub(1)).ok_or("slot out of range")?;
        let p = slot.position;
        let world = entry(a.main, &LevelFile::Collision.path(lv));
        let track = entry(a.main, &LevelFile::TrackCollision(o.subtrack).path(lv));
        let props = entry(a.main, &LevelFile::RigidBodies(o.subtrack).path(lv));
        let files = LevelFiles { world: world.as_deref(), track: track.iter().map(Vec::as_slice).collect(), props: props.iter().map(Vec::as_slice).collect() };
        let crop = o.crop.map(|r| ([p[0] - r, p[1] - r, p[2] - r], [p[0] + r, p[1] + r, p[2] + r]));
        let mut level = build(&files, crop).map_err(|e| format!("collision: {e:?}"))?;
        let r = slot.rotation;
        let q = frame_from_forward_up(v3(r[0][0], r[0][1], r[0][2]), v3(r[1][0], r[1][1], r[1][2]));
        let origin = v3(p[0], p[1], p[2]);
        let car = Car::spawn(&mut level.world, spec, origin, q);
        Ok(Sim { level, car, ticks: 0, start: (origin, q) })
    }

    pub fn tick(&mut self, c: &Controls) -> Tick {
        self.level.world.step();
        let report = self.car.update(&mut self.level.world, c, &self.level.materials, FIXED_DT);
        self.ticks += 1;
        let q = self.level.world.body(self.car.body).tf.rot;
        Tick { origin: self.car.origin(&self.level.world), rot: [q.x, q.y, q.z, q.w], report }
    }
}
