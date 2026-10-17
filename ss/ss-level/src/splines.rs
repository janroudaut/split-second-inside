//! Camera spline files (`cameras/camerasplines.xml`; the exe loads `Environments/Levels/%s/Cameras/CameraSplines.xml`
//! and `Cameras/CommonCameras/CameraSplines.xml`, 0xc59320 and 0xc594a4, with the reader at 0xa56540).
//!
//! ```xml
//! <Spline ID Length><Transform><Row0..3/></Transform>
//!   <Control_Point ID SegmentLength><Transform><Row0..3/></Transform></Control_Point>...</Spline>
//! ```
//! `SplineID` fields of camera data (`.params`, signed) compare as `u32` to the unsigned `ID` here.
use crate::read::{Error, Result};
use crate::xml;

#[derive(Debug, Clone, PartialEq)]
pub struct ControlPoint {
    pub id: u32,
    pub segment_length: f32,
    pub transform: [[f32; 3]; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spline {
    pub id: u32,
    pub length: f32,
    pub transform: [[f32; 3]; 4],
    pub points: Vec<ControlPoint>,
}

pub fn parse(src: &[u8]) -> Result<Vec<Spline>> {
    let root = xml::parse(src)?;
    let bad = |what| Error { what, at: 0 };
    root.children_named("Spline")
        .map(|s| {
            let tf = |n: &xml::Node| n.child("Transform").and_then(|t| t.matrix4x3()).ok_or(bad("missing transform"));
            Ok(Spline {
                id: s.u32("ID").ok_or(bad("missing spline ID"))?,
                length: s.f32("Length").ok_or(bad("missing Length"))?,
                transform: tf(s)?,
                points: s
                    .children_named("Control_Point")
                    .map(|c| Ok(ControlPoint { id: c.u32("ID").ok_or(bad("missing point ID"))?, segment_length: c.f32("SegmentLength").ok_or(bad("missing SegmentLength"))?, transform: tf(c)? }))
                    .collect::<Result<_>>()?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn spline() {
        let t = r#"<Transform><Row0 X="1" Y="0" Z="0"/><Row1 X="0" Y="1" Z="0"/><Row2 X="0" Y="0" Z="1"/><Row3 X="1" Y="2" Z="3"/></Transform>"#;
        let x = format!(r#"<Root><Spline ID="2414842772" Length="5.5">{t}<Control_Point ID="7" SegmentLength="1.5">{t}</Control_Point></Spline></Root>"#);
        let s = super::parse(x.as_bytes()).unwrap();
        assert_eq!((s[0].id, s[0].points[0].transform[3]), (2414842772, [1.0, 2.0, 3.0]));
    }
}
