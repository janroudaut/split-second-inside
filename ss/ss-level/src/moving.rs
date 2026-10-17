//! `NODE_FACTORY` scene graphs of `moving_assets.xml` (level and powerplay archives) and of the `<Ambient>` element of
//! powerplay definitions: models moving on splines or rotating (ambient traffic, cranes). Loader strings at 0xc66d8c..0xc670f8.
//!
//! ```xml
//! <NODE_FACTORY Type NumberOfInstances NumberOfChildren [starting_CP]>
//!   <STATIC_POSITION><node_transform><Row0..3/></node_transform></STATIC_POSITION>
//!   <SPLINEPOSITIONER Speed TraversalType OrientationType ScaleByControlPoints IsClosed NumberOfCPs><CP><Trans><Row0..3/></Trans></CP>...
//!   | <ROTATION_POSITIONER Axis Speed/> | <OSCILLATION_POSITIONER Frequency MaxArcAngle/>
//!   <INSTANCE Name Path Id Flags/>      model <Path><Name> (the model `Id` is not an archive hash nor a CRC of any name tried)
//!   <NODE_FACTORY .../>...
//! ```
use crate::read::{Error, Result};
use crate::xml::{self, Node};

#[derive(Debug, Clone, PartialEq)]
pub enum Positioner {
    Spline { speed: f32, traversal: i32, orientation: i32, scale_by_control_points: bool, closed: bool, points: Vec<[[f32; 3]; 4]> },
    Rotation { axis: String, speed: f32 },
    Oscillation { frequency: f32, max_arc_angle: f32 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelInstance {
    pub name: String,
    /// Windows-style directory, e.g. `Powerplays\Animations\AA\`.
    pub path: String,
    pub id: u32,
    pub flags: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MovingNode {
    pub kind: i32,
    pub starting_cp: Option<i32>,
    pub transform: Option<[[f32; 3]; 4]>,
    pub positioner: Option<Positioner>,
    pub instance: Option<ModelInstance>,
    pub declared_instances: u32,
    pub declared_children: u32,
    pub children: Vec<MovingNode>,
}

impl MovingNode {
    pub fn walk<'a>(&'a self, f: &mut dyn FnMut(&'a MovingNode)) {
        f(self);
        for c in &self.children {
            c.walk(f);
        }
    }

    /// Normalised archive path of the instance's model (`<dir>/<name>`, lower case, without extension).
    pub fn model_stem(&self) -> Option<String> {
        let i = self.instance.as_ref()?;
        Some(crate::names::normalize(&format!("{}{}", i.path, i.name)))
    }
}

fn bad(what: &'static str) -> Error {
    Error { what, at: 0 }
}

pub fn from_node(n: &Node, depth: usize) -> Result<MovingNode> {
    if depth > 32 {
        return Err(bad("NODE_FACTORY nesting too deep"));
    }
    let mut out = MovingNode {
        kind: n.attr("Type").and_then(|v| v.parse().ok()).ok_or(bad("no Type"))?,
        starting_cp: n.attr("starting_CP").and_then(|v| v.parse().ok()),
        transform: None,
        positioner: None,
        instance: None,
        declared_instances: n.u32("NumberOfInstances").ok_or(bad("no NumberOfInstances"))?,
        declared_children: n.u32("NumberOfChildren").ok_or(bad("no NumberOfChildren"))?,
        children: Vec::new(),
    };
    for c in &n.children {
        match c.name.as_str() {
            "STATIC_POSITION" => out.transform = c.child("node_transform").and_then(|t| t.matrix4x3()),
            "SPLINEPOSITIONER" => {
                let points = c.children_named("CP").map(|p| p.child("Trans").and_then(|t| t.matrix4x3()).ok_or(bad("bad CP"))).collect::<Result<Vec<_>>>()?;
                out.positioner = Some(Positioner::Spline {
                    speed: c.f32("Speed").ok_or(bad("no Speed"))?,
                    traversal: c.attr("TraversalType").and_then(|v| v.parse().ok()).unwrap_or(0),
                    orientation: c.attr("OrientationType").and_then(|v| v.parse().ok()).unwrap_or(0),
                    scale_by_control_points: c.bool("ScaleByControlPoints").unwrap_or(false),
                    closed: c.bool("IsClosed").unwrap_or(false),
                    points,
                });
            }
            "ROTATION_POSITIONER" => out.positioner = Some(Positioner::Rotation { axis: c.attr("Axis").unwrap_or("").to_owned(), speed: c.f32("Speed").unwrap_or(0.0) }),
            "OSCILLATION_POSITIONER" => out.positioner = Some(Positioner::Oscillation { frequency: c.f32("Frequency").unwrap_or(0.0), max_arc_angle: c.f32("MaxArcAngle").unwrap_or(0.0) }),
            "INSTANCE" => {
                out.instance = Some(ModelInstance {
                    name: c.attr("Name").unwrap_or("").to_owned(),
                    path: c.attr("Path").unwrap_or("").to_owned(),
                    id: c.u32("Id").ok_or(bad("no instance Id"))?,
                    flags: c.u32("Flags").unwrap_or(0),
                })
            }
            "NODE_FACTORY" => out.children.push(from_node(c, depth + 1)?),
            _ => {}
        }
    }
    Ok(out)
}

/// Roots of a `moving_assets.xml`.
pub fn parse(src: &[u8]) -> Result<Vec<MovingNode>> {
    let root = xml::parse(src)?;
    root.children_named("NODE_FACTORY").map(|n| from_node(n, 0)).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn small_graph() {
        let x = br#"<Root><NODE_FACTORY Type="0" NumberOfInstances="0" NumberOfChildren="1"><STATIC_POSITION><node_transform><Row0 X="1" Y="0" Z="0"/><Row1 X="0" Y="1" Z="0"/><Row2 X="0" Y="0" Z="1"/><Row3 X="7" Y="8" Z="9"/></node_transform></STATIC_POSITION>
          <NODE_FACTORY Type="4" starting_CP="0" NumberOfInstances="1" NumberOfChildren="0"><INSTANCE Name="A_b" Path="Powerplays\Animations\AA\" Id="0xC7E6BD24" Flags="255"/></NODE_FACTORY></NODE_FACTORY></Root>"#;
        let r = super::parse(x).unwrap();
        assert_eq!(r[0].transform.unwrap()[3], [7.0, 8.0, 9.0]);
        assert_eq!(r[0].children[0].model_stem().unwrap(), "powerplays/animations/aa/a_b");
        assert_eq!(r[0].children[0].instance.as_ref().unwrap().id, 0xC7E6BD24);
    }
}
