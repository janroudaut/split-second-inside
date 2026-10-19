//! `ui/frontend/frontendmapv2.xml`: the 3D world of the front-end (docs/47 section 2.6). One `Layer` per screen; its models, the camera
//! viewpoints and the placeholders are placed in a shared world, and a model carries `TextureSwap` records that name the Flash movie or
//! Bink video shown on one of its surfaces.
//!
//! ```text
//! <Layer name>            worldOffset, worldRotation (3 rows, row vectors)
//!   <CameraViewPoint name>  worldOffset, worldRotation (quaternion X Y Z S)
//!   <Model name fileName animAxis animSpeed arcAngle oscillator>
//!     localOffset, localRotation (3 rows, scale included)   <TextureSwap type target replacement id/>   <Model/>...
//!   <Placeholder name><transform> Row0..Row3 (Row3 = position)
//!   <DynamicMenu> ... (not read)
//! ```
//!
//! A model's world matrix is `local * parent * layer` with row vectors, the offset in the translation row. Read from the data only; the
//! exe's reader is `0x458990` (docs/47).

/// Row-major 4 x 4, row vectors (`v * M`), translation in row 3.
pub type Mat = [f32; 16];

pub const IDENTITY: Mat = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];

pub fn mul(a: &Mat, b: &Mat) -> Mat {
    let mut o = [0.0; 16];
    for r in 0..4 {
        for c in 0..4 {
            o[r * 4 + c] = (0..4).map(|k| a[r * 4 + k] * b[k * 4 + c]).sum();
        }
    }
    o
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwapKind {
    /// A Flash movie drawn into the surface (`Resident|UI/Frontend/Flash/<replacement>`).
    Gfx,
    /// A Bink video (`data|Movies/<replacement>`; the data says `null` and the screen class supplies the file).
    Bink,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Swap {
    pub kind: SwapKind,
    /// Name of the texture of the model that is replaced.
    pub target: String,
    pub replacement: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub name: String,
    pub file: String,
    pub anim_axis: u32,
    pub anim_speed: f32,
    pub arc_angle: f32,
    pub oscillator: bool,
    pub local: Mat,
    pub swaps: Vec<Swap>,
    pub children: Vec<Model>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ViewPoint {
    pub name: String,
    pub pos: [f32; 3],
    /// `X Y Z S` of the file.
    pub quat: [f32; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Placeholder {
    pub name: String,
    pub transform: Mat,
}

/// `DynamicMenu`: a template model instanced once per item of the screen's list, at the slots of its behaviour (`left`, `selected`, `right` for
/// `MediaModuleBehaviour`; other kinds keep their own rows in `slots`).
#[derive(Clone, Debug, PartialEq)]
pub struct DynamicMenu {
    pub location: Mat,
    pub behaviour: String,
    pub max_left: usize,
    pub max_right: usize,
    pub template: Option<Model>,
    pub slots: Vec<(String, Mat)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub name: String,
    pub world: Mat,
    pub viewpoints: Vec<ViewPoint>,
    pub models: Vec<Model>,
    pub placeholders: Vec<Placeholder>,
    pub menus: Vec<DynamicMenu>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Map {
    pub layers: Vec<Layer>,
}

/// A model with its world matrix.
pub struct Placed<'a> {
    pub model: &'a Model,
    pub world: Mat,
    /// `parent * layer`: what the model's local matrix is multiplied by.
    pub parent: Mat,
}

impl Layer {
    /// Every model of the layer, children included, with `local * parent * layer`.
    pub fn placed(&self) -> Vec<Placed<'_>> {
        fn walk<'a>(ms: &'a [Model], parent: &Mat, out: &mut Vec<Placed<'a>>) {
            for m in ms {
                let world = mul(&m.local, parent);
                out.push(Placed { model: m, world, parent: *parent });
                walk(&m.children, &world, out);
            }
        }
        let mut out = Vec::new();
        walk(&self.models, &self.world, &mut out);
        out
    }

    pub fn viewpoint(&self, name: &str) -> Option<&ViewPoint> {
        self.viewpoints.iter().find(|v| v.name.eq_ignore_ascii_case(name))
    }

    pub fn placeholder(&self, name: &str) -> Option<&Placeholder> {
        self.placeholders.iter().find(|p| p.name.eq_ignore_ascii_case(name))
    }
}

impl ViewPoint {
    /// Rows right, up, forward of the camera (a unit quaternion rotating the +x, +y, +z axes, row-vector convention).
    pub fn basis(&self) -> [[f32; 3]; 3] {
        let [x, y, z, s] = self.quat;
        let n = (x * x + y * y + z * z + s * s).sqrt().max(1e-12);
        let (x, y, z, s) = (x / n, y / n, z / n, s / n);
        [
            [1. - 2. * (y * y + z * z), 2. * (x * y + z * s), 2. * (x * z - y * s)],
            [2. * (x * y - z * s), 1. - 2. * (x * x + z * z), 2. * (y * z + x * s)],
            [2. * (x * z + y * s), 2. * (y * z - x * s), 1. - 2. * (x * x + y * y)],
        ]
    }
}

impl Map {
    pub fn layer(&self, name: &str) -> Option<&Layer> {
        self.layers.iter().find(|l| l.name.eq_ignore_ascii_case(name))
    }

    pub fn parse(xml: &str) -> Result<Map, String> {
        let root = tree(xml)?;
        let mut map = Map::default();
        for l in root.kids("Layer") {
            map.layers.push(Layer {
                name: l.attr("name").to_string(),
                world: pose(l, "worldOffset", "worldRotation"),
                viewpoints: l.kids("CameraViewPoint").map(viewpoint).collect(),
                models: l.kids("Model").map(model).collect(),
                placeholders: l.kids("Placeholder").map(placeholder).collect(),
                menus: l.kids("DynamicMenu").map(menu).collect(),
            });
        }
        if map.layers.is_empty() {
            return Err("no Layer element".into());
        }
        Ok(map)
    }
}

struct Node {
    name: String,
    attrs: Vec<(String, String)>,
    kids: Vec<Node>,
}

impl Node {
    fn attr(&self, k: &str) -> &str {
        self.attrs.iter().find(|a| a.0 == k).map_or("", |a| a.1.as_str())
    }
    fn num(&self, k: &str) -> f32 {
        self.attr(k).parse().unwrap_or(0.0)
    }
    fn kids<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.kids.iter().filter(move |k| k.name == name)
    }
    fn first(&self, name: &str) -> Option<&Node> {
        self.kids.iter().find(|k| k.name == name)
    }
}

fn tree(xml: &str) -> Result<Node, String> {
    let mut stack = vec![Node { name: String::new(), attrs: Vec::new(), kids: Vec::new() }];
    let mut rest = xml;
    while let Some(i) = rest.find('<') {
        rest = &rest[i + 1..];
        let end = rest.find('>').ok_or("unterminated tag")?;
        let tag = &rest[..end];
        rest = &rest[end + 1..];
        if tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        if tag.starts_with('/') {
            let done = stack.pop().ok_or("unbalanced close")?;
            stack.last_mut().ok_or("unbalanced close")?.kids.push(done);
            continue;
        }
        let selfclose = tag.ends_with('/');
        let tag = tag.trim_end_matches('/');
        let (name, mut attrs_text) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
        let mut attrs = Vec::new();
        while let Some((k, r)) = attrs_text.split_once("=\"") {
            let (v, r) = r.split_once('"').ok_or("unterminated attribute")?;
            attrs.push((k.trim().to_string(), v.to_string()));
            attrs_text = r;
        }
        let node = Node { name: name.to_string(), attrs, kids: Vec::new() };
        if selfclose {
            stack.last_mut().ok_or("no parent")?.kids.push(node);
        } else {
            stack.push(node);
        }
    }
    if stack.len() != 1 {
        return Err("unbalanced tags".into());
    }
    let mut root = stack.pop().unwrap();
    root.kids.pop().ok_or_else(|| "empty document".to_string())
}

fn v3(n: &Node) -> [f32; 3] {
    [n.num("X"), n.num("Y"), n.num("Z")]
}

/// `offset` (a vector) and `rot` (rows `Row0..Row2`) children as a matrix.
fn pose(n: &Node, offset: &str, rot: &str) -> Mat {
    let mut m = IDENTITY;
    if let Some(r) = n.first(rot) {
        for (i, row) in (0..3).filter_map(|i| r.first(&format!("Row{i}")).map(|n| (i, v3(n)))) {
            m[i * 4..i * 4 + 3].copy_from_slice(&row);
        }
    }
    if let Some(o) = n.first(offset) {
        m[12..15].copy_from_slice(&v3(o));
    }
    m
}

fn viewpoint(n: &Node) -> ViewPoint {
    let q = n.first("worldRotation");
    ViewPoint {
        name: n.attr("name").to_string(),
        pos: n.first("worldOffset").map_or([0.0; 3], v3),
        quat: q.map_or([0., 0., 0., 1.], |q| [q.num("X"), q.num("Y"), q.num("Z"), q.num("S")]),
    }
}

fn placeholder(n: &Node) -> Placeholder {
    let mut m = IDENTITY;
    if let Some(t) = n.first("transform") {
        for i in 0..4 {
            if let Some(r) = t.first(&format!("Row{i}")) {
                m[i * 4..i * 4 + 3].copy_from_slice(&v3(r));
            }
        }
    }
    Placeholder { name: n.attr("name").to_string(), transform: m }
}

fn rows(n: &Node) -> Mat {
    let mut m = IDENTITY;
    for i in 0..4 {
        if let Some(r) = n.first(&format!("Row{i}")) {
            m[i * 4..i * 4 + 3].copy_from_slice(&v3(r));
        }
    }
    m
}

fn menu(n: &Node) -> DynamicMenu {
    let b = n.first("Behaviour").and_then(|b| b.kids.first());
    let count = |k: &str| b.map_or(0, |b| b.num(k) as usize);
    let mut slots = Vec::new();
    if let Some(b) = b {
        for k in &b.kids {
            slots.push((k.name.clone(), rows(k)));
        }
    }
    DynamicMenu {
        location: n.first("dynamicMenuLocation").map_or(IDENTITY, rows),
        behaviour: b.map_or(String::new(), |b| b.name.clone()),
        max_left: count("maxItemsOnLeft").max(count("maxItemsOnASide")),
        max_right: count("maxItemsOnRight").max(count("maxItemsOnASide")),
        template: n.first("Model").map(model),
        slots,
    }
}

fn model(n: &Node) -> Model {
    Model {
        name: n.attr("name").to_string(),
        file: n.attr("fileName").to_string(),
        anim_axis: n.attr("animAxis").parse().unwrap_or(0),
        anim_speed: n.num("animSpeed"),
        arc_angle: n.num("arcAngle"),
        oscillator: n.attr("oscillator") == "true",
        local: pose(n, "localOffset", "localRotation"),
        swaps: n
            .kids("TextureSwap")
            .map(|s| Swap {
                kind: if s.attr("type") == "bink" { SwapKind::Bink } else { SwapKind::Gfx },
                target: s.attr("target").to_string(),
                replacement: s.attr("replacement").to_string(),
                id: s.attr("id").to_string(),
            })
            .collect(),
        children: n.kids("Model").map(model).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<Root FileVersion="2.0">
  <Layer name="L">
    <worldOffset X="0" Y="0" Z="100"/>
    <worldRotation><Row0 X="1" Y="0" Z="0"/><Row1 X="0" Y="1" Z="0"/><Row2 X="0" Y="0" Z="1"/></worldRotation>
    <CameraViewPoint name="C"><worldOffset X="1" Y="2" Z="3"/><worldRotation X="0" Y="1" Z="0" S="0"/></CameraViewPoint>
    <Model name="a" fileName="FE_A" animAxis="0" animSpeed="0" arcAngle="0" oscillator="false">
      <localOffset X="1" Y="0" Z="-5"/>
      <localRotation><Row0 X="2" Y="0" Z="0"/><Row1 X="0" Y="2" Z="0"/><Row2 X="0" Y="0" Z="2"/></localRotation>
      <TextureSwap type="bink" target="ScaleFormTexture" replacement="null" id="movie"/>
      <Model name="b" fileName="FE_B" animAxis="3" animSpeed="0.5" arcAngle="1" oscillator="true">
        <localOffset X="0" Y="1" Z="0"/>
      </Model>
    </Model>
    <Placeholder name="p"><transform><Row0 X="1" Y="0" Z="0"/><Row3 X="7" Y="8" Z="9"/></transform></Placeholder>
  </Layer>
</Root>"#;

    #[test]
    fn a_child_is_placed_by_local_parent_layer() {
        let m = Map::parse(XML).unwrap();
        let l = m.layer("l").unwrap();
        let p = l.placed();
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].world[12..15], [1., 0., 95.]);
        // child offset (0,1,0) is scaled by the parent's 2 and then moved by the parent
        assert_eq!(p[1].world[12..15], [1., 2., 95.]);
        assert_eq!(p[0].model.swaps[0].kind, SwapKind::Bink);
        assert!(p[1].model.oscillator);
        assert_eq!(l.placeholder("P").unwrap().transform[12..15], [7., 8., 9.]);
    }

    #[test]
    fn a_half_turn_about_y_looks_down_minus_z() {
        let v = Map::parse(XML).unwrap().layers[0].viewpoints[0].clone();
        let b = v.basis();
        assert!((b[2][2] + 1.0).abs() < 1e-6, "{b:?}");
        assert!((b[0][0] + 1.0).abs() < 1e-6);
    }
}
