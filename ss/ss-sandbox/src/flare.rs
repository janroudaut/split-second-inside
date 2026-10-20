//! The lens flare of a level (docs/48 section 6.3): the `SSLensFlare` settings of the rig's post-process file, the `lensflare/flaresun.model` sprite drawn
//! at `camera + D x Sun Flare Dist` (`0x499220`), and the passes of [`ss_scene::flare::LensFlare`].
use crate::archives::{entry, Archives};
use crate::envmap::{load, sprite_matrix};
use crate::rig::{get, Rig};
use crate::textures::Textures;
use ss_assets::params::{parse, Params};
use ss_materials::library::Library;
use ss_scene::flare::{FlareParams, Ghosts, LensFlare, GHOSTS};
use ss_scene::state::Pass;
use ss_scene::{Camera, Scene};

const NAMES: [&str; GHOSTS] = ["Mir", "R", "Y", "G", "C", "B", "Muv"];

/// Placement of the sun sprite: `Sun/Sun Flare Scale`, `Dist`, `Elevation` and `Rotation`, the last two in units of pi/2 (`0x499220`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunPlacement {
    pub scale: f32,
    pub dist: f32,
    pub elevation: f32,
    pub rotation: f32,
}

impl SunPlacement {
    /// The direction to the sun, the same formula as the reflection sun of docs/40 section 18.
    pub fn direction(&self) -> [f32; 3] {
        let (e, r) = (self.elevation * std::f32::consts::FRAC_PI_2, self.rotation * std::f32::consts::FRAC_PI_2);
        [-r.sin() * e.cos(), e.sin(), -r.cos() * e.cos()]
    }
}

fn ghosts_of(p: &Params, pass: &str) -> Ghosts {
    let group = format!("PostProcess/SSLensFlare/{pass}");
    let mut g = Ghosts::default();
    for (k, name) in NAMES.iter().enumerate() {
        let l = (b'a' + k as u8) as char;
        for (c, key) in ["r", "g", "b"].iter().enumerate() {
            g.colour[k][c] = get(p, &group, &format!("{l}1; {name} RGB_{key}")).unwrap_or(g.colour[k][c]);
        }
        g.dist[k] = get(p, &group, &format!("{l}2; {name} Dist")).unwrap_or(g.dist[k]);
    }
    g
}

/// The settings of a level's post-process file, a missing key keeping the default of the exe's params constructor; `None` when the file has no
/// `SSLensFlare/Sun` group (the placement has no default here). `Sun Tracking` is absent from many files: 0 then, the value of the database states
/// **[inf]**. The keys are numbered by position (`a6; f_Exposure` or `a7; ...`), so both numberings are read.
pub fn params_of(p: &Params) -> Option<(FlareParams, SunPlacement)> {
    let root = |n: &str| get(p, "PostProcess/SSLensFlare", n);
    let cfg = |n: &str| get(p, "PostProcess/SSLensFlare/Config", n);
    let sun = |n: &str| get(p, "PostProcess/SSLensFlare/Sun", n);
    let d = FlareParams::default();
    let params = FlareParams {
        threshold: [cfg("a1; t_ModGrad MUL").unwrap_or(d.threshold[0]), cfg("a2; t_ModGrad ADD").unwrap_or(d.threshold[1])],
        aberration: [cfg("a3; a_ModGrad MUL").unwrap_or(d.aberration[0]), cfg("a4; a_ModGrad ADD").unwrap_or(d.aberration[1])],
        angle: root("a1; a_Angle").unwrap_or(d.angle),
        sep1: [root("a2; a_SepU1").unwrap_or(d.sep1[0]), root("a3; a_SepV1").unwrap_or(d.sep1[1])],
        sep2: [root("a4; a_SepU2").unwrap_or(d.sep2[0]), root("a5; a_SepV2").unwrap_or(d.sep2[1])],
        sun_tracking: root("a6; Sun Tracking").unwrap_or(d.sun_tracking),
        exposure: root("a7; f_Exposure").or_else(|| root("a6; f_Exposure")).unwrap_or(d.exposure),
        blur_sigma: root("a8; Blur Amount").or_else(|| root("a7; Blur Amount")).unwrap_or(d.blur_sigma),
        blur_passes: cfg("a5; Num Blur Passes").map_or(d.blur_passes, |v| v as u32),
        downsamples: cfg("a6; Num Blur Downsamples").map_or(d.downsamples, |v| v as u32),
        pass1: ghosts_of(p, "Pass1"),
        pass2: ghosts_of(p, "Pass2"),
    };
    let placement = SunPlacement { scale: sun("a1; Sun Flare Scale")?, dist: sun("a2; Sun Flare Dist")?, elevation: sun("a3; Sun Flare Elevation")?, rotation: sun("a4; Sun Flare Rotation")? };
    Some((params, placement))
}

/// The sun's `(x / w, y / w)` in the clip space of `cam` (row vectors, as in `Camera::view_proj`), no visibility test (the exe has none).
pub fn sun_ndc(cam: &Camera, p: [f32; 3]) -> [f32; 2] {
    let m = cam.view_proj();
    let clip = |k: usize| p[0] * m[k] + p[1] * m[4 + k] + p[2] * m[8 + k] + m[12 + k];
    let w = clip(3);
    let w = if w.abs() < 1e-6 { 1e-6f32.copysign(w) } else { w };
    [clip(0) / w, clip(1) / w]
}

/// `SS_FLARE_DIR=x,y,z`: a world direction to the sun in place of the level's, to look at the flare from a view that does not face the sun.
fn parse_dir(v: &str) -> Option<[f32; 3]> {
    let n: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    let [x, y, z] = n[..] else { return None };
    let l = (x * x + y * y + z * z).sqrt();
    (l > 0.0).then(|| [x / l, y / l, z / l])
}

pub struct Flare {
    lens: LensFlare,
    sun: Scene,
    params: FlareParams,
    at: SunPlacement,
    /// Distance the sprite is drawn at so that the far plane does not cut it; its scale follows so that the picture is the same.
    far: f32,
}

impl Flare {
    pub async fn new(device: &wgpu::Device, queue: &wgpu::Queue, a: &Archives<'_>, tex: &Textures<'_>, lib: &Library, rig: &Rig, size: (u32, u32), far: f32) -> Option<Flare> {
        let text = entry(a.main, &format!("params/{}", rig.post_file.to_ascii_lowercase()))?;
        let (params, at) = params_of(&parse(&text))?;
        let sun = load(device, queue, a.main, tex, lib, "lensflare/flaresun.model").await?;
        Some(Flare { lens: LensFlare::new(device, size, params.downsamples), sun, params, at, far })
    }

    pub fn resize(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        self.lens = LensFlare::new(device, size, self.params.downsamples);
    }

    /// Draws the sun into the source target and runs the passes, adding the result to `hdr`.
    pub fn render(&self, device: &wgpu::Device, queue: &wgpu::Queue, cam: &Camera, hdr: &wgpu::Texture) {
        let d = std::env::var("SS_FLARE_DIR").ok().and_then(|v| parse_dir(&v)).unwrap_or_else(|| self.at.direction());
        let world = [cam.eye[0] + d[0] * self.at.dist, cam.eye[1] + d[1] * self.at.dist, cam.eye[2] + d[2] * self.at.dist];
        let k = (0.9 * self.far / self.at.dist.max(1e-3)).min(1.0);
        self.sun.set_camera_model(queue, cam, &sprite_matrix(cam.eye, d, self.at.dist * k, self.at.scale * k));
        let (source, depth) = self.lens.source();
        let sv = source.create_view(&Default::default());
        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("flare source"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &sv, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Store }),
                }),
                ..Default::default()
            });
            self.sun.draw_passes(&mut rp, &[Pass::SpriteReflection], cam);
        }
        self.lens.encode(device, &mut enc, &self.params, sun_ndc(cam, world), hdr);
        queue.submit([enc.finish()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sun_direction_uses_pi_over_two_units_for_both_angles() {
        let s = SunPlacement { scale: 666.0, dist: 10000.0, elevation: 0.03, rotation: -3.105 };
        let d = s.direction();
        assert!((d.iter().map(|x| x * x).sum::<f32>() - 1.0).abs() < 1e-6);
        assert!((d[1] - (0.03 * std::f32::consts::FRAC_PI_2).sin()).abs() < 1e-6);
        assert!(d[0] < -0.98, "rotation -3.105 x pi/2 = -279 degrees points the sun along -x: {d:?}");
    }

    #[test]
    fn a_point_straight_ahead_projects_to_the_centre() {
        let cam = Camera { view: ss_scene::scene::IDENTITY, proj: [1.0, 0., 0., 0., 0., 1.0, 0., 0., 0., 0., 1.0, 1.0, 0., 0., -0.1, 0.0], eye: [0.0; 3] };
        let n = sun_ndc(&cam, [0.0, 0.0, 5.0]);
        assert!(n[0].abs() < 1e-6 && n[1].abs() < 1e-6, "{n:?}");
        let n = sun_ndc(&cam, [2.0, 1.0, 4.0]);
        assert!((n[0] - 0.5).abs() < 1e-5 && (n[1] - 0.25).abs() < 1e-5, "{n:?}");
    }
}
