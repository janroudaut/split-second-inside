//! The vehicle compositor (docs/40 section 17): `<car>_bodyPaint`, the 1024 x 2048 diffuse map of a car whose alpha selects the decals over the
//! paint colours in the body shader. The exe clears an A8R8G8B8 target, draws the car's base layer `<car>_bodypaint.textures` and then the
//! 32 sticker slots of `GameCompositingInfo` (alpha blend SRCALPHA / INVSRCALPHA); the race number is a 128 x 128 plate of `Number_n` glyphs.
use crate::archives::{entry, Archives};
use ss_assets::params::{parse, Params, Value};
use ss_assets::texture::{Dds, Sxet};

pub const WIDTH: usize = 1024;
pub const HEIGHT: usize = 2048;
const PLATE: usize = 128;
const SLOTS: usize = 32;

#[derive(Clone)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl Image {
    fn clear(width: usize, height: usize) -> Image {
        Image { width, height, rgba: vec![0; width * height * 4] }
    }

    fn texel(&self, x: i64, y: i64) -> [f32; 4] {
        let (x, y) = (x.clamp(0, self.width as i64 - 1) as usize, y.clamp(0, self.height as i64 - 1) as usize);
        let p = &self.rgba[(y * self.width + x) * 4..][..4];
        [p[0] as f32, p[1] as f32, p[2] as f32, p[3] as f32]
    }

    /// Bilinear sample at texture coordinates `(u, v)` in `[0, 1]`, clamped at the border.
    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let (fx, fy) = (u * self.width as f32 - 0.5, v * self.height as f32 - 0.5);
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let (a, b, c, d) = (self.texel(x0, y0), self.texel(x0 + 1, y0), self.texel(x0, y0 + 1), self.texel(x0 + 1, y0 + 1));
        std::array::from_fn(|k| (a[k] * (1.0 - tx) + b[k] * tx) * (1.0 - ty) + (c[k] * (1.0 - tx) + d[k] * tx) * ty)
    }

    /// One layer of the chain of box-filtered levels the GPU texture needs (`levels` down to 1 x 1).
    pub fn mip_chain(&self) -> Vec<Image> {
        let mut out = vec![self.clone()];
        while out.last().is_some_and(|l| l.width > 1 || l.height > 1) {
            let p = out.last().unwrap();
            let (w, h) = ((p.width / 2).max(1), (p.height / 2).max(1));
            let mut n = Image::clear(w, h);
            for y in 0..h {
                for x in 0..w {
                    for k in 0..4 {
                        let s: u32 = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().map(|(dx, dy)| p.rgba[(((y * 2 + dy).min(p.height - 1)) * p.width + (x * 2 + dx).min(p.width - 1)) * 4 + k] as u32).sum();
                        n.rgba[(y * w + x) * 4 + k] = ((s + 2) / 4) as u8;
                    }
                }
            }
            out.push(n);
        }
        out
    }
}

/// A textured quad of the compositor: centre and half extents in the target's `-1..1` space, rotation in radians (`0xa1f110`).
struct Quad<'a> {
    tex: &'a Image,
    x: f32,
    y: f32,
    sx: f32,
    sy: f32,
    rot: f32,
}

/// Alpha-blends `q` into `dst`. The quad's corners are `centre + a r0 + b r1` with `r0 = (sx cos, sx sin)`, `r1 = (-sy sin, sy cos)` (the
/// exe's scale times a D3D rotation), `(u, v) = ((a + 1) / 2, (1 - b) / 2)`, so a zero rotation is upright; target y runs down.
fn draw(dst: &mut Image, q: &Quad) {
    let (c, s) = (q.rot.cos(), q.rot.sin());
    let (r0, r1) = ([q.sx * c, q.sx * s], [-q.sy * s, q.sy * c]);
    let det = r0[0] * r1[1] - r0[1] * r1[0];
    if det.abs() < 1e-12 {
        return;
    }
    let corners = [[1.0f32, 1.0], [1.0, -1.0], [-1.0, -1.0], [-1.0, 1.0]].map(|[a, b]| [q.x + a * r0[0] + b * r1[0], q.y + a * r0[1] + b * r1[1]]);
    let to_px = |p: [f32; 2]| [(p[0] + 1.0) * 0.5 * dst.width as f32, (1.0 - p[1]) * 0.5 * dst.height as f32];
    let px = corners.map(to_px);
    let (x0, x1) = (px.iter().map(|p| p[0]).fold(f32::MAX, f32::min).floor().max(0.0) as usize, px.iter().map(|p| p[0]).fold(f32::MIN, f32::max).ceil().min(dst.width as f32) as usize);
    let (y0, y1) = (px.iter().map(|p| p[1]).fold(f32::MAX, f32::min).floor().max(0.0) as usize, px.iter().map(|p| p[1]).fold(f32::MIN, f32::max).ceil().min(dst.height as f32) as usize);
    for y in y0..y1 {
        for x in x0..x1 {
            let (nx, ny) = ((x as f32 + 0.5) / dst.width as f32 * 2.0 - 1.0 - q.x, 1.0 - (y as f32 + 0.5) / dst.height as f32 * 2.0 - q.y);
            let a = (nx * r1[1] - ny * r1[0]) / det;
            let b = (r0[0] * ny - r0[1] * nx) / det;
            if !(-1.0..=1.0).contains(&a) || !(-1.0..=1.0).contains(&b) {
                continue;
            }
            let t = q.tex.sample((a + 1.0) * 0.5, (1.0 - b) * 0.5);
            let k = t[3] / 255.0;
            let d = &mut dst.rgba[(y * dst.width + x) * 4..][..4];
            for i in 0..4 {
                d[i] = (t[i] * k + d[i] as f32 * (1.0 - k) + 0.5) as u8;
            }
        }
    }
}

struct Container {
    data: Vec<u8>,
    sxet: Sxet,
}

impl Container {
    fn open(a: &Archives, path: &str) -> Option<Container> {
        let data = entry(a.resident, path)?;
        let sxet = Sxet::parse(&data).ok()?;
        Some(Container { data, sxet })
    }

    /// Mip 0 of the image named `name` (the tail of the container names its images), as RGBA8.
    fn image(&self, name: &str) -> Option<Image> {
        let i = self.sxet.names.iter().position(|(_, n)| n.eq_ignore_ascii_case(name))?;
        self.decode(i)
    }

    fn decode(&self, i: usize) -> Option<Image> {
        let d: Dds = self.sxet.dds(&self.data, i).ok()?;
        let src = d.subresource(0, 0)?;
        let rgba = match d.format {
            ss_assets::texture::PixelFormat::Bgra8 => src.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect(),
            f => ss_assets::bcdecode::decode(f, d.width, d.height, src)?,
        };
        Some(Image { width: d.width as usize, height: d.height as usize, rgba })
    }
}

/// One of the 32 `StickerSlots/Slot_NN` records of a car in `GameCompositingInfo`.
#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub achievement: String,
    pub used: bool,
    pub placeholder: bool,
    pub pos: [f32; 2],
    pub size: [f32; 2],
    pub degrees: f32,
}

fn float(p: &Params, group: &str, name: &str) -> f32 {
    p.entries.iter().find(|e| e.group == group && e.name == name).map_or(0.0, |e| match e.value {
        Value::Float(v) => v,
        Value::Int(v) => v as f32,
        _ => 0.0,
    })
}

fn flag(p: &Params, group: &str, name: &str) -> bool {
    p.entries.iter().find(|e| e.group == group && e.name == name).is_some_and(|e| e.value == Value::Bool(true))
}

/// The slots of `car` (case-insensitive); empty when the car has none.
pub fn slots(p: &Params, car: &str) -> Vec<Slot> {
    let root = format!("VehicleCompositor/GameCompositingInfo/{car}/StickerSlots");
    let group = |k: usize| p.entries.iter().map(|e| &e.group).find(|g| g.eq_ignore_ascii_case(&format!("{root}/Slot_{k:02}"))).cloned();
    (0..SLOTS)
        .filter_map(|k| {
            let g = group(k)?;
            let achievement = p.entries.iter().find(|e| e.group == g && e.name == "Achievement").and_then(|e| if let Value::Str { text, .. } = &e.value { Some(text.clone()) } else { None })?;
            Some(Slot {
                achievement,
                used: flag(p, &g, "Being Used"),
                placeholder: flag(p, &g, "Force Placeholder"),
                pos: [float(p, &g, "Position X"), float(p, &g, "Position Y")],
                size: [float(p, &g, "Size X"), float(p, &g, "Size Y")],
                degrees: float(p, &g, "Rotation (in degrees)"),
            })
        })
        .collect()
}

/// An achievement of `AchievementsDatabase.params`: its name, whether it is a generic one, and the sticker names of its stages.
#[derive(Debug, Clone, PartialEq)]
pub struct Achievement {
    pub name: String,
    pub generic: bool,
    pub stages: Vec<String>,
}

pub fn achievements(p: &Params) -> Vec<Achievement> {
    (0..64)
        .filter_map(|k| {
            let g = format!("VehicleCompositor/Achievements/Achievement_{k:02}");
            let find = |suffix: &str| p.entries.iter().find(|e| e.group == g && e.name.ends_with(suffix));
            let text = |suffix: &str| find(suffix).and_then(|e| if let Value::Str { text, .. } = &e.value { Some(text.clone()) } else { None });
            (find(";Valid")?.value == Value::Bool(true)).then(|| Achievement {
                name: text(";Name").unwrap_or_default(),
                generic: find(";Generic Achievement").is_some_and(|e| e.value == Value::Bool(true)),
                stages: (1..=10).filter_map(|s| text(&format!(";Texture for Stage {s}")).filter(|t| !t.is_empty())).collect(),
            })
        })
        .collect()
}

/// The 128 x 128 plate of the race number: `Number_d` glyphs of half the plate each (`0x41f990`: a single digit centred at `(0, 0)`, size
/// `(0.5, 1)`; two digits at `x = -0.5` and `x = 0.5`); a negative number `-1..-9` is the badge `Badge_n` over the whole plate.
fn plate(c: &Container, number: i32) -> Option<Image> {
    let mut img = Image::clear(PLATE, PLATE);
    let glyph = |img: &mut Image, name: String, x: f32, sx: f32, sy: f32| -> Option<()> {
        draw(img, &Quad { tex: &c.image(&name)?, x, y: 0.0, sx, sy, rot: 0.0 });
        Some(())
    };
    match number {
        -9..=-1 => glyph(&mut img, format!("Badge_{}", -number), 0.0, 1.0, 1.0)?,
        0..=9 => glyph(&mut img, format!("Number_{number}"), 0.0, 0.5, 1.0)?,
        _ => {
            glyph(&mut img, format!("Number_{}", (number / 10) % 10), -0.5, 0.5, 1.0)?;
            glyph(&mut img, format!("Number_{}", number % 10), 0.5, 0.5, 1.0)?;
        }
    }
    Some(img)
}

/// Stages earned of the achievement `name` (0 = none): the sandbox has no profile, `SS_LIVERY_STAGES=n` grants `n` stages of every one.
pub type Earned<'a> = &'a dyn Fn(&str) -> usize;

/// Composes the body paint map of `car` for the race number `number`. `None` when the car has no `<car>_bodypaint.textures` (the caller
/// keeps the transparent stand-in).
pub fn compose(a: &Archives, car: &str, number: i32, earned: Earned) -> Option<Image> {
    let base = Container::open(a, &format!("vehicles/bodies/{car}/{car}_bodypaint.textures")).and_then(|c| c.decode(0));
    let stickers = Container::open(a, "vehicles/compositing/stickers.textures")?;
    let info = entry(a.resident, "vehicles/compositing/gamecompositinginfo.params").map(|d| parse(&d))?;
    let db = entry(a.resident, "vehicles/compositing/achievementsdatabase.params").map(|d| achievements(&parse(&d))).unwrap_or_default();
    let mut out = Image::clear(WIDTH, HEIGHT);
    if let Some(b) = &base {
        draw(&mut out, &Quad { tex: b, x: 0.0, y: 0.0, sx: 1.0, sy: 1.0, rot: 0.0 });
    }
    let plate = plate(&stickers, number);
    let mut generic: Vec<&Achievement> = db.iter().filter(|d| d.generic && earned(&d.name) > 0).collect();
    for s in slots(&info, car).iter().filter(|s| s.used) {
        let texture = if s.placeholder {
            stickers.image("Placeholder")
        } else if s.achievement.eq_ignore_ascii_case("Generic") {
            generic.pop().and_then(|d| d.stages.first()).and_then(|n| stickers.image(n))
        } else if s.achievement.eq_ignore_ascii_case("Number") {
            plate.clone()
        } else {
            let stage = earned(&s.achievement);
            db.iter().find(|d| d.name == s.achievement).and_then(|d| d.stages.get(stage.checked_sub(1)?)).and_then(|n| stickers.image(n))
        };
        if let Some(t) = texture {
            draw(&mut out, &Quad { tex: &t, x: s.pos[0], y: s.pos[1], sx: s.size[0], sy: s.size[1], rot: s.degrees.to_radians() });
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: usize, h: usize, c: [u8; 4]) -> Image {
        Image { width: w, height: h, rgba: c.iter().copied().cycle().take(w * h * 4).collect() }
    }

    #[test]
    fn a_full_quad_copies_the_texture_and_zero_alpha_leaves_the_target() {
        let mut d = Image::clear(8, 16);
        draw(&mut d, &Quad { tex: &solid(4, 4, [200, 100, 50, 255]), x: 0.0, y: 0.0, sx: 1.0, sy: 1.0, rot: 0.0 });
        assert!(d.rgba.chunks(4).all(|p| p == [200, 100, 50, 255]));
        draw(&mut d, &Quad { tex: &solid(4, 4, [0, 0, 0, 0]), x: 0.0, y: 0.0, sx: 1.0, sy: 1.0, rot: 0.0 });
        assert!(d.rgba.chunks(4).all(|p| p == [200, 100, 50, 255]));
    }

    #[test]
    fn the_quad_is_upright_at_zero_rotation_and_turns_counter_clockwise() {
        let mut t = solid(2, 2, [0, 0, 255, 255]);
        t.rgba[..4].copy_from_slice(&[255, 0, 0, 255]);
        let mut d = Image::clear(8, 8);
        draw(&mut d, &Quad { tex: &t, x: 0.0, y: 0.0, sx: 1.0, sy: 1.0, rot: 0.0 });
        assert_eq!(&d.rgba[..4], [255, 0, 0, 255], "texture top-left lands top-left");
        let mut d = Image::clear(8, 8);
        draw(&mut d, &Quad { tex: &t, x: 0.0, y: 0.0, sx: 1.0, sy: 1.0, rot: std::f32::consts::FRAC_PI_2 });
        let bottom_left = &d.rgba[(7 * 8) * 4..][..4];
        assert_eq!(bottom_left, [255, 0, 0, 255], "a quarter turn moves the top-left corner to the bottom-left");
    }

    #[test]
    fn mips_halve_down_to_one_texel() {
        let m = solid(8, 4, [10, 20, 30, 40]).mip_chain();
        assert_eq!(m.iter().map(|l| (l.width, l.height)).collect::<Vec<_>>(), [(8, 4), (4, 2), (2, 1), (1, 1)]);
        assert_eq!(&m[3].rgba[..4], [10, 20, 30, 40]);
    }
}
