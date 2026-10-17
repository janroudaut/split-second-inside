//! `Subtracks/<s>/tl.xml`: instances of track-level objects (barriers, signs, ships) with a 4x3 matrix each.
//!
//! No string of the exe names this file and `InstanceData` occurs nowhere in the exe: it is an authoring export that
//! the shipped game does not read (docs/34 section 6). The model names (`Environments/Objects/TL_Instances/x/x`)
//! match no archive entry under any suffix tried, so references cannot be resolved.
use crate::read::{Error, Result};
use crate::xml;

#[derive(Debug, Clone, PartialEq)]
pub struct Instance {
    pub name: String,
    /// Rows 0..2 rotation, row 3 translation (`Matrix{row}{col}`).
    pub matrix: [[f32; 3]; 4],
}

pub fn parse(src: &[u8]) -> Result<Vec<Instance>> {
    let root = xml::parse(src)?;
    let bad = |what| Error { what, at: 0 };
    let inst = root.child("Instances").ok_or(bad("no Instances element"))?;
    let out = inst
        .children_named("InstanceData")
        .map(|d| {
            let t = d.child("InstanceData_Transform").ok_or(bad("no transform"))?;
            let mut m = [[0f32; 3]; 4];
            for (r, row) in m.iter_mut().enumerate() {
                for (c, v) in row.iter_mut().enumerate() {
                    *v = t.f32(&format!("Matrix{r}{c}")).ok_or(bad("missing matrix element"))?;
                }
            }
            Ok(Instance { name: d.attr("InstanceData_Name").unwrap_or("").to_owned(), matrix: m })
        })
        .collect::<Result<Vec<_>>>()?;
    if inst.u32("Instances_NumberInstances").map(|n| n as usize) != Some(out.len()) {
        return Err(bad("instance count differs from the header"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn count_is_checked() {
        let t = |n| format!(r#"<Root><Instances Instances_NumberInstances="{n}"><InstanceData InstanceData_Name="a"><InstanceData_Transform Matrix00="1" Matrix01="0" Matrix02="0" Matrix10="0" Matrix11="1" Matrix12="0" Matrix20="0" Matrix21="0" Matrix22="1" Matrix30="5" Matrix31="6" Matrix32="7"/></InstanceData></Instances></Root>"#);
        assert_eq!(super::parse(t(1).as_bytes()).unwrap()[0].matrix[3], [5.0, 6.0, 7.0]);
        assert!(super::parse(t(2).as_bytes()).is_err());
    }
}
