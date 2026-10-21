//! The Nemesis convoy on the GPU (docs/51 section 6.15): the model of `cNemesisVehicleInstanceComponent/Visual model filename` (`NemesisTruck01`) placed on the circuit by the poses
//! the sim hands over. One scene per truck and part: the constants of a scene carry a single model matrix.
use crate::archives::{entry, Archives};
use crate::rig::Rig;
use crate::textures::Textures;
use ss_assets::model::{Model, StreamLoc};
use ss_materials::Library;
use ss_scene::pipeline::ShaderCache;
use ss_scene::{Camera, Scene};

pub const MODEL: &str = "nemesistruck01";
/// Trucks of the convoy (`Selection0..7` are `TruckTemplate`, docs/51 section 6.7).
pub const COUNT: usize = 8;

/// Wheel centres in the truck frame, read from the first 128 bytes of `nemesistruck01.rdata` (front pair, then the first rear wheel mirrored) **[inf]**: the file holds
/// ten records of which only the first three are complete in the archive.
const WHEELS: [[f32; 3]; 4] = [[-0.9835, 0.4836, 4.2074], [0.9988, 0.4829, 4.2055], [-1.0895, 0.4813, -2.5684], [1.0895, 0.4813, -2.5684]];

struct Part {
    scene: Scene,
    /// Wheel centre, `None` for the body.
    wheel: Option<([f32; 3], bool)>,
}

pub struct Layer {
    trucks: Vec<Vec<Part>>,
}

/// Pose of a truck at `pos` heading `forward` (unit): rows are the images of the local axes (x lateral, y up, z forward), as `session::model_matrix`.
pub fn pose(pos: [f32; 3], forward: [f32; 3]) -> [f32; 16] {
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let norm = |v: [f32; 3]| {
        let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
        [v[0] / n, v[1] / n, v[2] / n]
    };
    let lat = norm(cross([0.0, 1.0, 0.0], forward));
    let up = cross(forward, lat);
    [lat[0], lat[1], lat[2], 0.0, up[0], up[1], up[2], 0.0, forward[0], forward[1], forward[2], 0.0, pos[0], pos[1], pos[2], 1.0]
}

/// The helicopter of Air Strike and Air Revenge (`cNemesisVisualComponent/Visual model filename` of the helicopter files, `Generic\\Models\\Helicopter_Bell206B_01`).
const HELI_DIR: &str = "generic/models/helicopter_bell206b_01";
const HELI: &str = "helicopter_bell206b_01";

async fn part(device: &wgpu::Device, queue: &wgpu::Queue, a: &Archives<'_>, tex: &Textures<'_>, lib: &Library, rig: Option<&Rig>, cache: &mut ShaderCache, dir: &str, model: &str, textures: &str) -> Option<Scene> {
    let d = entry(a.resident, &format!("{dir}/{model}.model"))?;
    let m = Model::parse(&d).ok()?;
    let StreamLoc::Internal(s) = m.stream_loc(&d) else { return None };
    let mut scene = Scene::new(device, queue);
    scene.swap_shader_cache(cache);
    scene.set_missing_texture(device, queue, 10, 0, false);
    if let Some(r) = rig {
        crate::visual::car_constants(&mut scene, r, None, crate::rig::surface_colours(a), 1.0);
    }
    let scoped = tex.scoped(&format!("{dir}/{textures}.textures"));
    let r = scene.add_model_textured(device, Some((queue, &scoped)), &m, &d[s..], &[lib], 1).await;
    scene.finish();
    scene.swap_shader_cache(cache);
    (r.draws > 0).then_some(scene)
}

impl Layer {
    pub async fn load(device: &wgpu::Device, queue: &wgpu::Queue, a: &Archives<'_>, tex: &Textures<'_>, lib: &Library, rig: Option<&Rig>) -> Option<Layer> {
        let mut cache = ShaderCache::default();
        let mut trucks = Vec::new();
        for _ in 0..COUNT {
            let dir = format!("vehicles/bodies/{MODEL}");
            let mut parts = vec![Part { scene: part(device, queue, a, tex, lib, rig, &mut cache, &dir, &format!("{MODEL}_high"), MODEL).await?, wheel: None }];
            for (k, c) in WHEELS.iter().enumerate() {
                let axle = if k < 2 { "fw" } else { "bw" };
                if let Some(scene) = part(device, queue, a, tex, lib, rig, &mut cache, &dir, &format!("{MODEL}_{axle}_high"), &format!("{MODEL}_whls")).await {
                    parts.push(Part { scene, wheel: Some((*c, c[0] >= 0.0)) });
                }
            }
            trucks.push(parts);
        }
        Some(Layer { trucks })
    }

    /// The layer of an Air Strike or Air Revenge event: one helicopter in the place of the convoy, a single static model.
    pub async fn load_heli(device: &wgpu::Device, queue: &wgpu::Queue, a: &Archives<'_>, tex: &Textures<'_>, lib: &Library, rig: Option<&Rig>) -> Option<Layer> {
        let mut cache = ShaderCache::default();
        let scene = part(device, queue, a, tex, lib, rig, &mut cache, HELI_DIR, HELI, HELI).await?;
        Some(Layer { trucks: vec![vec![Part { scene, wheel: None }]] })
    }

    /// Sets the constants of the first `poses.len()` trucks for `cam`; `class` is 0 for the camera passes, 1 for the shadow passes.
    pub fn place(&self, queue: &wgpu::Queue, cam: &Camera, poses: &[[f32; 16]], class: usize) {
        for (parts, p) in self.trucks.iter().zip(poses) {
            for part in parts {
                let m = part.wheel.map_or(*p, |(c, right)| ss_scene::scene::mul(&crate::visual::wheel_matrix(right, &crate::visual::WheelPose { centre: c, ..Default::default() }), p));
                part.scene.set_camera_for(queue, cam, &m, class);
            }
        }
    }

    pub fn scenes<'a>(&'a self, cam: &'a Camera, n: usize) -> impl Iterator<Item = (&'a Scene, &'a Camera)> {
        self.trucks.iter().take(n).flatten().map(move |p| (&p.scene, cam))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pose_maps_the_local_forward_to_the_heading_and_stays_upright() {
        let m = pose([1.0, 2.0, 3.0], [1.0, 0.0, 0.0]);
        assert_eq!(&m[8..12], [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(&m[4..7], [0.0, 1.0, 0.0]);
        assert_eq!(&m[12..], [1.0, 2.0, 3.0, 1.0]);
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let m = pose([0.0; 3], [0.0, s, s]);
        assert!(m[5] > 0.0 && (m[4] * m[8] + m[5] * m[9] + m[6] * m[10]).abs() < 1e-6);
    }
}
