//! The light rig of a level (docs/40 section 3): `lightrigs/<rig>/<rig>.params` of the level archive, chosen by `environments/subtracklightrigs.txt`
//! of the resident archive, and the colour palette of a car.
use crate::archives::{entry, Archives};
use ss_assets::params::{parse, Params, Value};
use ss_scene::lighting::LightRig;

#[derive(Debug, Clone)]
pub struct Rig {
    pub name: String,
    pub light: LightRig,
    /// `Lighting/Sky`: dome model `skydome/<sky>.model`, rotation about the vertical in degrees, height offset.
    pub sky: String,
    pub sky_rotation: f32,
    pub sky_height: f32,
    /// `sslighting_radiosityTweaks`: `Lighting/Radiosity` tweak colour, then `Tweak` (the exponent applied to the baked vertex colour).
    pub radiosity: [f32; 4],
    /// `Lighting/sun shadow/single player`.
    pub shadow: ss_scene::shadow::ShadowRig,
    /// `Lighting/Params/Post Process`: the post-process settings file of the level archive (`params/<name>`).
    pub post_file: String,
    /// `Lighting/ambience_vehicle`: ambient, sky and ground colours of a car.
    pub ambience_vehicle: [[f32; 3]; 3],
    /// `Lighting/kicker`: diffuse colour and the direction its light travels.
    pub kicker: ([f32; 3], [f32; 3]),
    pub reflection: ReflectionRig,
}

/// `Lighting/ReflectionMap` and the constants the exe derives from it for the car shaders (docs/40 section 18).
#[derive(Debug, Clone, Default)]
pub struct ReflectionRig {
    /// `Files/Env`, `Skydome`, `SunLight`, `PointLight`, `SpotLight`: models of `reflectionmap/{environments,skydomes,sunlights,lights}/`.
    pub env: String,
    pub skydome: String,
    pub sun_light: String,
    /// `Emissive/Emissive scale`: `sslighting_reflectionConstants.y`, the factor of the alpha (HDR scale) channel of the map in the car shader.
    pub emissive_scale: f32,
    /// `ReflectionMap_ReflectionMapEmissiveContrib` = (sun, lights, skydome, environment) contributions.
    pub contrib: [f32; 4],
    pub sun_diffuse: [f32; 3],
    /// `Sun/Elevation` (units of pi/2), `Sun/Rotation` (turns) and `Sun/Scale` of the sun sprite.
    pub sun_elevation: f32,
    pub sun_rotation: f32,
    pub sun_scale: f32,
    /// `Unlit/Sigmoid offset` (`reflectionConstants.x`) and `ReflectionMap/Debug/Render vehicle paint` (`.z`).
    pub sigmoid_offset: f32,
    pub render_vehicle_paint: f32,
}

pub(crate) fn get(p: &Params, group: &str, name: &str) -> Option<f32> {
    p.entries.iter().find(|e| e.group == group && e.name == name).and_then(|e| match e.value {
        Value::Float(v) => Some(v),
        Value::Int(v) => Some(v as f32),
        _ => None,
    })
}

fn text(p: &Params, group: &str, name: &str) -> Option<String> {
    p.entries.iter().find(|e| e.group == group && e.name == name).and_then(|e| match &e.value {
        Value::Str { text, .. } => Some(text.clone()),
        _ => None,
    })
}

fn colour(p: &Params, group: &str, base: &str) -> [f32; 3] {
    ["r", "g", "b"].map(|c| get(p, group, &format!("{base}_{c}")).unwrap_or(0.0))
}

/// Direction the light travels for a `rotation` (turns of 2 pi about the vertical) and an `elevation` (units of pi/2 above the horizon):
/// the exe's `0x88ac50` stores `(sin r cos e, -sin e, cos r cos e)` for the sun, its specular offset and the kicker (docs/40 section 16).
pub fn travel(rotation: f32, elevation: f32) -> [f32; 3] {
    let (r, e) = (rotation * std::f32::consts::TAU, elevation * std::f32::consts::FRAC_PI_2);
    [e.cos() * r.sin(), -e.sin(), e.cos() * r.cos()]
}

impl Rig {
    /// The lines of `level` in `subtracklightrigs.txt`: (subtrack, rig), in file order.
    fn lines(a: &Archives, level: &str) -> Vec<(char, String)> {
        let Some(t) = entry(a.resident, "environments/subtracklightrigs.txt") else { return Vec::new() };
        String::from_utf8_lossy(&t)
            .lines()
            .filter_map(|l| {
                let mut it = l.trim().split(':');
                let (lv, sub, rig) = (it.next()?, it.next()?, it.next()?);
                (lv.eq_ignore_ascii_case(level)).then(|| (sub.chars().next().unwrap_or('A').to_ascii_uppercase(), rig.to_owned()))
            })
            .collect()
    }

    /// Index among the lines of `level` of the first rig named for (`level`, `subtrack`) (`level:A:rig`, several lines per subtrack are time-of-day
    /// variants) whose file is in the level archive; `SS_RIG=<name>` picks one of them. The sector models `<sector>_rig<k>` are indexed the same way
    /// (docs/37 section 7).
    pub fn index_for(a: &Archives, level: &str, subtrack: char) -> Option<usize> {
        Rig::lines(a, level).iter().position(|(sub, rig)| {
            let chosen = std::env::var("SS_RIG").map_or(true, |r| r.eq_ignore_ascii_case(rig));
            sub.eq_ignore_ascii_case(&subtrack) && chosen && entry(a.main, &format!("lightrigs/{rig}/{rig}.params")).is_some()
        })
    }

    /// The first rig named for (`level`, `subtrack`): see [`Rig::index_for`].
    pub fn name_for(a: &Archives, level: &str, subtrack: char) -> Option<String> {
        Rig::index_for(a, level, subtrack).map(|i| Rig::lines(a, level)[i].1.clone())
    }

    pub fn load(a: &Archives, level: &str, subtrack: char) -> Option<Rig> {
        let name = Rig::name_for(a, level, subtrack)?;
        let p = parse(&entry(a.main, &format!("lightrigs/{name}/{name}.params"))?);
        Some(Rig::from_params(name, &p))
    }

    /// The rig of a parsed `.params` file.
    pub fn from_params(name: String, p: &Params) -> Rig {
        let f = |g: &str, n: &str| get(p, g, n).unwrap_or(0.0);
        let rot = f("Lighting/sun", "rotation");
        let elev = f("Lighting/sun", "elevation");
        let diffuse = std::array::from_fn(|i| colour(p, "Lighting/sun/diffuse", &i.to_string()));
        let amb = |g: &str| [colour(p, g, "ambient"), colour(p, g, "sky"), colour(p, g, "ground")];
        Rig {
            light: LightRig {
                travel: travel(rot, elev),
                travel_spec: travel(rot + f("Lighting/sun", "rotation spec offset"), elev + f("Lighting/sun", "elevation spec offset")),
                specular: colour(p, "Lighting/sun", "specular"),
                diffuse,
                unlit_scale: f("Lighting/Emissive", "Sky Emissive Scale"),
                packing: Some(f("Lighting/Unlit", "Sigmoid offset")).filter(|k| *k > 0.0).unwrap_or(1.0),
                scatter: {
                    let g = "Lighting/ATV_LS";
                    let tone = colour(p, g, "Extinction Tone");
                    let ext = f(g, "Extinction Rate") * 0.001;
                    let (to, from) = (colour(p, g, "Inscattering Colour To"), colour(p, g, "Inscattering Colour From"));
                    [
                        [1.0 - (1.0 - tone[0]) * ext, 1.0 - (1.0 - tone[1]) * ext, 1.0 - (1.0 - tone[2]) * ext, 1.0],
                        [f(g, "Inscattering Rate") * 0.001, f(g, "Inscattering Intensity"), f(g, "Inscattering Focus"), f(g, "Start Distance")],
                        [to[0], to[1], to[2], 1.0],
                        [from[0], from[1], from[2], 1.0],
                    ]
                },
            },
            shadow: {
                let g = "Lighting/sun shadow/single player";
                let ps3 = format!("{g}/ps3");
                ss_scene::shadow::ShadowRig { range: f(g, "range"), split_weight: f(g, "split weight"), fadeout: f(g, "fadeout range"), filter_scale: f(g, "filter scale"), bias: [0, 1, 2].map(|k| f(&ps3, &format!("bias{k}"))) }
            },
            post_file: text(p, "Lighting/Params", "Post Process").unwrap_or_default(),
            sky: text(p, "Lighting/Sky", "Filename").unwrap_or_default(),
            sky_rotation: f("Lighting/Sky", "Rotation"),
            sky_height: f("Lighting/Sky", "Height"),
            radiosity: {
                let c = colour(p, "Lighting/Radiosity", "Tweak Color");
                [c[0], c[1], c[2], f("Lighting/Radiosity", "Tweak")]
            },
            reflection: {
                let (g, e) = ("Lighting/ReflectionMap", "Lighting/ReflectionMap/Emissive");
                ReflectionRig {
                    env: text(p, "Lighting/ReflectionMap/Files", "Env").unwrap_or_default(),
                    skydome: text(p, "Lighting/ReflectionMap/Files", "Skydome").unwrap_or_default(),
                    sun_light: text(p, "Lighting/ReflectionMap/Files", "SunLight").unwrap_or_default(),
                    emissive_scale: f(e, "Emissive scale"),
                    contrib: [f(e, "Sun contrib"), f(e, "Lights contrib"), f(e, "Skydome contrib"), f(e, "Environment contrib")],
                    sun_diffuse: colour(p, &format!("{g}/Sun"), "Diffuse"),
                    sun_elevation: f(&format!("{g}/Sun"), "Elevation"),
                    sun_rotation: f(&format!("{g}/Sun"), "Rotation"),
                    sun_scale: f(&format!("{g}/Sun"), "Scale"),
                    sigmoid_offset: f("Lighting/Unlit", "Sigmoid offset"),
                    render_vehicle_paint: f(&format!("{g}/Debug"), "Render vehicle paint"),
                }
            },
            ambience_vehicle: amb("Lighting/ambience_vehicle"),
            kicker: (colour(p, "Lighting/kicker", "diffuse"), travel(f("Lighting/kicker", "rotation"), f("Lighting/kicker", "elevation"))),
            name,
        }
    }
}

/// Exponent of `0xac2c40` (the double at `0xc15670`), applied to every colour the car shaders read while `game_setup/enable_srgb` is on (default 1).
pub const SRGB_EXPONENT: f32 = 2.2;

fn linear(c: [f32; 3]) -> [f32; 3] {
    c.map(|x| x.powf(SRGB_EXPONENT))
}

/// Paint, lacquer and flake colours of palette entry `index` of a car (`Vehicles/ColorPalettes/<Car>/NN` of `vehicles/vehiclecolors.params`),
/// converted as the exe does when it builds the vehicle's render data (`0x484b50` through `0xac2c40`).
pub fn palette(a: &Archives, car: &str, index: usize) -> Option<[[f32; 3]; 3]> {
    let p = parse(&entry(a.resident, "vehicles/vehiclecolors.params")?);
    let g = p.entries.iter().map(|e| &e.group).find(|g| g.eq_ignore_ascii_case(&format!("Vehicles/ColorPalettes/{car}/{index:02}")))?.clone();
    Some(["Paint Color", "Lacquer Color", "Flake Color"].map(|b| linear(colour(&p, &g, b))))
}

/// Dirt, undercoat and base metal colours (`/Vehicles/SurfaceDamage/Common` of `vehicles/generic/surfacedamagecommon.params`), linearised
/// like the palette (`0xac5070` builds them into the shader state).
pub fn surface_colours(a: &Archives) -> Option<[[f32; 3]; 3]> {
    let p = parse(&entry(a.resident, "vehicles/generic/surfacedamagecommon.params")?);
    let g = "Vehicles/SurfaceDamage/Common";
    Some(["Dirt color", "Undercoat color", "Base metal color"].map(|b| linear(colour(&p, g, b))))
}

#[cfg(test)]
mod tests {
    use super::travel;

    #[test]
    fn the_sun_travels_along_the_exe_formula() {
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6);
        assert!(near(travel(0.0, 0.0), [0.0, 0.0, 1.0]));
        assert!(near(travel(0.25, 0.0), [1.0, 0.0, 0.0]));
        assert!(near(travel(0.0, 1.0), [0.0, -1.0, 0.0]));
        let t = travel(-0.3613, 0.4023);
        assert!((t.iter().map(|x| x * x).sum::<f32>() - 1.0).abs() < 1e-6 && t[1] < 0.0);
    }
}
