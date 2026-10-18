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

/// Direction the light travels for a `rotation` (units of pi radians about the vertical) and an `elevation` (units of pi/2 above the horizon).
/// The axis convention is an inference (docs/40 section 3).
pub fn travel(rotation: f32, elevation: f32) -> [f32; 3] {
    let (r, e) = (rotation * std::f32::consts::PI, elevation * std::f32::consts::FRAC_PI_2);
    [-e.cos() * r.sin(), -e.sin(), -e.cos() * r.cos()]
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
        let f = |g: &str, n: &str| get(&p, g, n).unwrap_or(0.0);
        let rot = f("Lighting/sun", "rotation");
        let elev = f("Lighting/sun", "elevation");
        let diffuse = std::array::from_fn(|i| colour(&p, "Lighting/sun/diffuse", &i.to_string()));
        let amb = |g: &str| [colour(&p, g, "ambient"), colour(&p, g, "sky"), colour(&p, g, "ground")];
        Some(Rig {
            light: LightRig {
                travel: travel(rot, elev),
                travel_spec: travel(rot + f("Lighting/sun", "rotation spec offset"), elev + f("Lighting/sun", "elevation spec offset")),
                specular: colour(&p, "Lighting/sun", "specular"),
                diffuse,
                unlit_scale: f("Lighting/Emissive", "Sky Emissive Scale"),
            },
            shadow: {
                let g = "Lighting/sun shadow/single player";
                ss_scene::shadow::ShadowRig { range: f(g, "range"), split_weight: f(g, "split weight"), fadeout: f(g, "fadeout range"), filter_scale: f(g, "filter scale") }
            },
            post_file: text(&p, "Lighting/Params", "Post Process").unwrap_or_default(),
            sky: text(&p, "Lighting/Sky", "Filename").unwrap_or_default(),
            sky_rotation: f("Lighting/Sky", "Rotation"),
            sky_height: f("Lighting/Sky", "Height"),
            radiosity: {
                let c = colour(&p, "Lighting/Radiosity", "Tweak Color");
                [c[0], c[1], c[2], f("Lighting/Radiosity", "Tweak")]
            },
            ambience_vehicle: amb("Lighting/ambience_vehicle"),
            kicker: (colour(&p, "Lighting/kicker", "diffuse"), travel(f("Lighting/kicker", "rotation"), f("Lighting/kicker", "elevation"))),
            name,
        })
    }
}

/// Paint, lacquer and flake colours of palette entry `index` of a car (`Vehicles/ColorPalettes/<Car>/NN` of `vehicles/vehiclecolors.params`).
pub fn palette(a: &Archives, car: &str, index: usize) -> Option<[[f32; 3]; 3]> {
    let p = parse(&entry(a.resident, "vehicles/vehiclecolors.params")?);
    let g = p.entries.iter().map(|e| &e.group).find(|g| g.eq_ignore_ascii_case(&format!("Vehicles/ColorPalettes/{car}/{index:02}")))?.clone();
    Some(["Paint Color", "Lacquer Color", "Flake Color"].map(|b| colour(&p, &g, b)))
}
