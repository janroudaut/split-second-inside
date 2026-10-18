//! Stand-in for the car's paraboloid environment map (docs/40 section 12.9): the pixel shader of the paint (`texldd s12`, constants
//! `ParaboloidEnvMap_paraboloidBasis` c103..c105) reads one texture holding two paraboloids side by side.
//!
//! ```text
//! u in [0, 0.5]   front paraboloid, centre (0.25, 0.5):  u = 0.25 + 0.25 x / (1 + z)     v = 0.5 - 0.5 y / (1 + z)
//! u in [0.5, 1]   back paraboloid,  centre (0.75, 0.5):  u = 0.75 + 0.25 x / (1 - z)     v = 0.5 - 0.5 y / (1 - z)
//! ```
//!
//! with `(x, y, z) = R.x c103 + R.y c104 + R.z c105` the reflection vector `R` in the basis of the constants. The shader is read from the exe;
//! the exe fills the map by rendering the surroundings (`Lighting/ReflectionMap` names the skydome, sun, point and spot light files and an
//! `Env` model). This module paints an analytic sky, sun and ground from the light rig instead **[inf]**.
use crate::rig::Rig;

pub const WIDTH: u32 = 512;
pub const HEIGHT: u32 = 256;

/// Rows of the basis constants: the paraboloid axis `z` is the world up axis, `x` is world x, `y` world z.
pub const BASIS: [[f32; 4]; 3] = [[1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 1.0, 0.0, 0.0]];

const SUN_COLOUR: [f32; 3] = [1.0, 0.949, 0.824];

/// RGBA8 pixels of the map for a rig.
pub fn build(rig: &Rig) -> Vec<u8> {
    let [_, sky, ground] = rig.ambience_vehicle;
    let sun = rig.light.travel.map(|c| -c);
    let mut px = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    for j in 0..HEIGHT {
        for i in 0..WIDTH {
            let (u, v) = ((i as f32 + 0.5) / WIDTH as f32, (j as f32 + 0.5) / HEIGHT as f32);
            let c = direction(u, v).map_or([0.0; 3], |r| radiance(r, sky, ground, sun));
            px.extend(c.map(|x| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8));
            px.push(255);
        }
    }
    px
}

/// World direction of a texel (`None` outside both disks), inverse of the shader's mapping with [`BASIS`].
pub fn direction(u: f32, v: f32) -> Option<[f32; 3]> {
    let back = u >= 0.5;
    let (px, py) = ((u - if back { 0.75 } else { 0.25 }) / 0.25, (0.5 - v) / 0.5);
    let s = px * px + py * py;
    if s > 1.0 {
        return None;
    }
    let z = if back { -(1.0 - s) / (1.0 + s) } else { (1.0 - s) / (1.0 + s) };
    let k = if back { 1.0 - z } else { 1.0 + z };
    let d = [px * k, py * k, z];
    Some([d[0], d[2], d[1]])
}

fn radiance(r: [f32; 3], sky: [f32; 3], ground: [f32; 3], sun: [f32; 3]) -> [f32; 3] {
    let up = r[1];
    let blend = ((up + 0.1) / 0.2).clamp(0.0, 1.0);
    let sky_c = sky.map(|c| c * (1.2 - 0.4 * up.max(0.0)));
    let glow = (r[0] * sun[0] + r[1] * sun[1] + r[2] * sun[2]).max(0.0).powf(120.0) * 6.0;
    std::array::from_fn(|k| ground[k] * (1.0 - blend) + (sky_c[k] + SUN_COLOUR[k] * glow) * blend)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texel_centres_map_to_the_poles() {
        let up = direction(0.25, 0.5).unwrap();
        assert!((up[1] - 1.0).abs() < 1e-6, "front pole is world up");
        let down = direction(0.75, 0.5).unwrap();
        assert!((down[1] + 1.0).abs() < 1e-6, "back pole is world down");
        assert!(direction(0.0, 0.0).is_none());
    }

    #[test]
    fn mapping_inverts_the_shader_formula() {
        let r = [0.3f32, 0.5, -0.8];
        let n = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt();
        let (x, y, z) = (r[0] / n, r[2] / n, r[1] / n);
        let (u, v) = if z >= 0.0 { (0.25 + 0.25 * x / (1.0 + z), 0.5 - 0.5 * y / (1.0 + z)) } else { (0.75 + 0.25 * x / (1.0 - z), 0.5 - 0.5 * y / (1.0 - z)) };
        let back = direction(u, v).unwrap();
        for k in 0..3 {
            assert!((back[k] - r[k] / n).abs() < 1e-5);
        }
    }
}
