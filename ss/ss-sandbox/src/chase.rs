//! Chase camera of the slice: the game's `cChaseCamera` (`ss_camera::chase`) with the parameters of the car's `ChaseCamFile`
//! (`vehicles/cameras/chasecameras/<name>.params`), fed with the state of the simulated car (docs/27 section 8, docs/39 section 6).
use crate::archives::{entry, Archives};
use ss_camera::bonnet::BonnetCamera;
use ss_camera::bonnet_params::BonnetParams;
use ss_camera::bumper::BumperCamera;
use ss_camera::bumper_params::BumperParams;
use ss_camera::camera_set::PlayerCameraKind;
use ss_camera::chase::{ChaseCamera, Subject};
use ss_camera::chase_events::Inputs;
use ss_camera::chase_world::{CameraWorld, CastHit, Chassis};
use ss_camera::chase_params::ChaseParams;
use ss_camera::Camera;
use ss_driving::car::Car;
use ss_physics::filter::info;
use ss_physics::{v3, BodyId, World};

pub const NEAR: f32 = 0.2;
pub const FAR: f32 = 1000.0;
const RAD2DEG: f32 = 57.295776;

pub struct Chase {
    camera_model: ChaseCamera,
    bumper: Option<BumperCamera>,
    bonnet: Option<BonnetCamera>,
    pub kind: PlayerCameraKind,
    pub camera: Camera,
    pub previous: Camera,
}

/// The `ChaseCamFile` of `car` in `vehicles/vehicledatabase.xml`, read from `resident.ark`.
pub fn chase_params(a: &Archives, car: &str) -> Result<ChaseParams, String> {
    let db = entry(a.resident, "vehicles/vehicledatabase.xml").ok_or("no vehicle database")?;
    let db = String::from_utf8_lossy(&db);
    let tag = format!("id=\"{}\"", car.to_ascii_lowercase());
    let row = db.lines().find(|l| l.to_ascii_lowercase().contains(&tag)).ok_or_else(|| format!("{car} is not in the vehicle database"))?;
    let name = row.split("ChaseCamFile=\"").nth(1).and_then(|r| r.split('"').next()).ok_or("no ChaseCamFile")?;
    let file = entry(a.resident, &format!("vehicles/cameras/chasecameras/{}.params", name.to_ascii_lowercase()))
        .ok_or_else(|| format!("no chase camera file {name}"))?;
    ChaseParams::from_text(&String::from_utf8_lossy(&file))
}

fn camera_file(a: &Archives, car: &str, attribute: &str, dir: &str) -> Result<String, String> {
    let db = entry(a.resident, "vehicles/vehicledatabase.xml").ok_or("no vehicle database")?;
    let db = String::from_utf8_lossy(&db);
    let tag = format!("id=\"{}\"", car.to_ascii_lowercase());
    let row = db.lines().find(|l| l.to_ascii_lowercase().contains(&tag)).ok_or_else(|| format!("{car} is not in the vehicle database"))?;
    let name = row.split(&format!("{attribute}=\"")).nth(1).and_then(|r| r.split('"').next()).ok_or_else(|| format!("no {attribute}"))?;
    let file = entry(a.resident, &format!("vehicles/cameras/{dir}/{}.params", name.to_ascii_lowercase())).ok_or_else(|| format!("no camera file {name}"))?;
    Ok(String::from_utf8_lossy(&file).into_owned())
}

/// The `BumperCamFile` of `car` (`vehicles/cameras/bumpercameras/<name>.params`).
pub fn bumper_params(a: &Archives, car: &str) -> Result<BumperParams, String> {
    BumperParams::from_text(&camera_file(a, car, "BumperCamFile", "bumpercameras")?)
}

/// The `BonnetCamFile` of `car` (`vehicles/cameras/bonnetcameras/<name>.params`).
pub fn bonnet_params(a: &Archives, car: &str) -> Result<BonnetParams, String> {
    BonnetParams::from_text(&camera_file(a, car, "BonnetCamFile", "bonnetcameras")?)
}

/// What `cVehicleSubject` (0xa81c60) reads of the vehicle: the body pose (the centre of mass), the kinematic snapshot, the drift timer
/// and the air timer. `f_f8` and `f_fc` (race table values at `+0xe38` / `+0xe58`) and the nemesis fields are left at their defaults **[?]**.
pub fn subject(car: &Car, world: &World) -> Subject {
    let body = world.body(car.body);
    let q = body.tf.rot;
    let row = |v: ss_physics::V3| {
        let r = q.rotate(v);
        [r.x, r.y, r.z]
    };
    let snap = &car.sim.snap;
    let air = car.sim.ground.air_time_major;
    let timer = car.sim.drift.timer;
    Subject {
        pos: [body.tf.pos.x, body.tf.pos.y, body.tf.pos.z],
        rot: [row(v3(1.0, 0.0, 0.0)), row(v3(0.0, 1.0, 0.0)), row(v3(0.0, 0.0, 1.0))],
        vel: snap.linear,
        ang_vel: snap.angular,
        frame: snap.frame,
        local_vel: snap.local_velocity,
        angle: snap.angle,
        angle_deg: snap.angle * RAD2DEG,
        air_time: if air > 0.2 { air } else { 0.0 },
        drifting: timer > 0.0,
        drift_time: timer.max(0.0),
        ..Subject::default()
    }
}

/// The camera's box sweep (0xa87b90 via the Havok query 0x6305f0, layer 0x16 **[inf]**) as a ray through the box centre against the
/// physics world, skipping the player's own body: the box half extents are not used (docs/27c section 5).
pub struct PhysCamera<'a> {
    pub world: &'a World,
    pub own: BodyId,
}

impl CameraWorld for PhysCamera<'_> {
    fn cast_box(&mut self, from: [f32; 3], to: [f32; 3], _half: [f32; 3], _orientation: &[[f32; 3]; 3]) -> Option<CastHit> {
        let h = self.world.cast_ray(v3(from[0], from[1], from[2]), v3(to[0], to[1], to[2]), info(0x16, 0), Some(self.own))?;
        Some(CastHit { fraction: h.fraction, normal: [h.normal.x, h.normal.y, h.normal.z] })
    }
}

/// The car body box in the body frame (`Chassis` of the race table, +0xe5c..+0xf3c): the compound child of `Car::spawn`.
pub fn chassis(car: &Car, world: &World) -> Chassis {
    let body = world.body(car.body);
    let q = body.tf.rot;
    let row = |v: ss_physics::V3| {
        let r = q.rotate(v);
        [r.x, r.y, r.z]
    };
    let c = v3(0.0, ss_driving::car::CHASSIS_CLEARANCE + car.spec.half.y, 0.0) - car.spec.com;
    let (lo, hi) = (c - car.spec.half, c + car.spec.half);
    Chassis {
        pos: [body.tf.pos.x, body.tf.pos.y, body.tf.pos.z],
        rot: [row(v3(1.0, 0.0, 0.0)), row(v3(0.0, 1.0, 0.0)), row(v3(0.0, 0.0, 1.0))],
        local_min: [lo.x, lo.y, lo.z],
        local_max: [hi.x, hi.y, hi.z],
    }
}

impl Chase {
    /// One tick with the camera collision against `world` and the car body box; the contact, nemesis and split-screen inputs are idle.
    pub fn tick_in_world(&mut self, dt: f32, subject: &Subject, chassis: Chassis, world: &mut dyn CameraWorld) {
        if self.kind != PlayerCameraKind::Chase {
            return self.tick(dt, subject);
        }
        self.previous = self.camera.clone();
        let inputs = Inputs { chassis, ..Inputs::default() };
        self.camera_model.update_in_world(dt, subject, &inputs, world, &mut self.camera);
    }

    pub fn new(params: ChaseParams, subject: &Subject) -> Chase {
        let mut camera_model = ChaseCamera::new(params);
        let mut camera = Camera { near: NEAR, far: FAR, clip_set: true, ..Camera::default() };
        camera_model.reset(subject, &mut camera);
        Chase { camera_model, bumper: None, bonnet: None, kind: PlayerCameraKind::Chase, previous: camera.clone(), camera }
    }

    /// The bumper and bonnet cameras of the car (`None`: the file is missing, the camera is not in the list).
    pub fn with_alternates(mut self, bumper: Option<BumperParams>, bonnet: Option<BonnetParams>) -> Chase {
        self.bumper = bumper.map(BumperCamera::new);
        self.bonnet = bonnet.map(BonnetCamera::new);
        self
    }

    /// One simulation tick; only the camera in use runs.
    pub fn tick(&mut self, dt: f32, subject: &Subject) {
        self.previous = self.camera.clone();
        match (self.kind, &mut self.bumper, &mut self.bonnet) {
            (PlayerCameraKind::Bumper, Some(b), _) => b.update(dt, subject, &mut self.camera),
            (PlayerCameraKind::Bonnet, _, Some(b)) => b.update(dt, subject, &mut self.camera),
            _ => self.camera_model.update(dt, subject, &mut self.camera),
        }
    }

    /// Camera cut: the model in use restarts from `subject` and nothing is interpolated towards it.
    pub fn cut(&mut self, subject: &Subject) {
        match (self.kind, &mut self.bumper, &mut self.bonnet) {
            (PlayerCameraKind::Bumper, Some(b), _) => b.reset(subject, &mut self.camera),
            (PlayerCameraKind::Bonnet, _, Some(b)) => b.reset(subject, &mut self.camera),
            _ => self.camera_model.reset(subject, &mut self.camera),
        }
        self.previous = self.camera.clone();
    }

    /// Switches to `kind` (when the car has that camera) with a cut.
    pub fn set_kind(&mut self, kind: PlayerCameraKind, subject: &Subject) {
        let have = match kind {
            PlayerCameraKind::Chase => true,
            PlayerCameraKind::Bumper => self.bumper.is_some(),
            PlayerCameraKind::Bonnet => self.bonnet.is_some(),
        };
        if have && kind != self.kind {
            self.kind = kind;
            self.cut(subject);
        }
    }

    /// Render-side state between the last two ticks (decision C9).
    pub fn at(&self, alpha: f32) -> Camera {
        self.previous.lerp(&self.camera, alpha)
    }
}

/// View matrix of a camera whose basis rows are right, up, forward: Direct3D, row-major, row vectors. The right row is negated:
/// the level data is mirrored in x against the picture of the original (docs/39 section 6a); front faces stay clockwise.
pub fn view(c: &Camera) -> [f32; 16] {
    let [r, u, f] = c.basis;
    let r = [-r[0], -r[1], -r[2]];
    let d = |a: [f32; 3]| -(a[0] * c.pos[0] + a[1] * c.pos[1] + a[2] * c.pos[2]);
    [r[0], u[0], f[0], 0.0, r[1], u[1], f[1], 0.0, r[2], u[2], f[2], 0.0, d(r), d(u), d(f), 1.0]
}

/// Scene camera of `c` for a render target of `width` x `height` (field of view rule of decision C4).
pub fn scene_camera(c: &Camera, width: u32, height: u32) -> ss_scene::Camera {
    let (w, h) = ss_engine::extents(c.fov, ss_engine::aspect(width, height), ss_engine::FovMode::Reference);
    let p = ss_engine::projection(w, h, c.near.max(NEAR), if c.far > 0.0 { c.far } else { FAR });
    ss_scene::Camera { view: view(c), proj: [p[0], p[1], p[2], p[3]].concat().try_into().unwrap(), eye: c.pos }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_on_the_data_side_of_plus_x_lands_on_the_left_of_the_picture() {
        let cam = Camera { basis: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], ..Camera::default() };
        let v = view(&cam);
        let x = 1.0 * v[0] + 5.0 * v[8] + v[12];
        println!("FIG view.plus_x_in_view_x={x}");
        assert_eq!(x, -1.0);
    }
}
