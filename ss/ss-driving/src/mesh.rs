//! World collision mesh of a `.hkcoll` packfile as triangles.
//!
//! The `hkpExtendedMeshShape` subparts carry null `vertexBase` / `indexBase`; the geometry sits in the
//! `HavokMaterialExport` records (`Vertices` as vector4, `Indices` as i32 triples) next to the subpart's
//! `cHavokMeshMaterial` (filter info, material type). [obs] on the 11 levels (`check_driving_crate.py`).
use hkx::{Packfile, Reflection, Value};
use ss_physics::shape::Mesh;
use ss_physics::{v3, Shape};
use std::sync::Arc;

#[derive(Debug)]
pub struct Error(pub &'static str);

#[derive(Clone, Debug, PartialEq)]
pub struct Subpart {
    pub index: u32,
    /// `cHavokMeshMaterial.filterInfo`
    pub filter_info: u32,
    pub material_type: u32,
    pub verts: Vec<[f32; 3]>,
    pub tris: Vec<[u32; 3]>,
    /// `numTriangleShapes` / `numVertices` / `flipAlternateTriangles` / `triangleOffset` of the shape's subpart record
    pub declared: (u32, u32, bool, u32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct MeshPack {
    pub body_name: String,
    pub friction: f32,
    pub restitution: f32,
    pub subparts: Vec<Subpart>,
}

fn int(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Int(i)) => *i,
        _ => 0,
    }
}

fn real(v: Option<&Value>) -> f32 {
    match v {
        Some(Value::Real(r)) => *r,
        _ => 0.0,
    }
}

/// `None` when the file has no mesh shape (some track-level files are empty).
pub fn parse(d: &[u8]) -> Result<Option<MeshPack>, Error> {
    let pf = Packfile::parse(d).map_err(|_| Error("not a Havok packfile"))?;
    let refl = Reflection::from_packfile(&pf).map_err(|_| Error("no reflection data"))?;
    let Some(shape_obj) = pf.objects.iter().find(|o| o.class == "hkpExtendedMeshShape") else { return Ok(None) };
    let shape = refl.decode_object(&pf, shape_obj.at, "hkpExtendedMeshShape").map_err(|_| Error("undecodable mesh shape"))?;
    let declared: Vec<(u32, u32, bool, u32)> = match shape.field("trianglesSubparts") {
        Some(Value::Array(a)) => a
            .iter()
            .map(|s| (int(s.field("numTriangleShapes")) as u32, int(s.field("numVertices")) as u32, int(s.field("flipAlternateTriangles")) != 0, int(s.field("triangleOffset")) as u32))
            .collect(),
        _ => return Err(Error("mesh without subparts")),
    };
    let mut subparts: Vec<Option<Subpart>> = vec![None; declared.len()];
    let (mut body_name, mut friction, mut restitution) = (String::new(), 0.5, 0.4);
    for o in pf.objects.iter().filter(|o| o.class == "HavokMaterialExport") {
        let e = refl.decode_object(&pf, o.at, "HavokMaterialExport").map_err(|_| Error("undecodable material export"))?;
        let idx = int(e.field("SubpartIndex")) as usize;
        let slot = subparts.get_mut(idx).ok_or(Error("subpart index out of range"))?;
        let (filter_info, material_type) = match e.field("MeshMaterial") {
            Some(Value::Ptr(Some(r))) => {
                let m = refl.decode_object(&pf, *r, "cHavokMeshMaterial").map_err(|_| Error("undecodable mesh material"))?;
                (int(m.field("filterInfo")) as u32, int(m.field("type")) as u32)
            }
            _ => (0, 0),
        };
        let verts = match e.field("Vertices") {
            Some(Value::Array(a)) => a
                .iter()
                .map(|v| match v {
                    Value::Floats(f) if f.len() >= 3 => Ok([f[0], f[1], f[2]]),
                    _ => Err(Error("vertex is not a vector4")),
                })
                .collect::<Result<Vec<_>, _>>()?,
            _ => Vec::new(),
        };
        let flat: Vec<u32> = match e.field("Indices") {
            Some(Value::Array(a)) => a.iter().map(|i| int(Some(i)) as u32).collect(),
            _ => Vec::new(),
        };
        if !flat.len().is_multiple_of(3) || flat.iter().any(|&i| i as usize >= verts.len()) {
            return Err(Error("indices do not describe triangles of the vertex list"));
        }
        let tris = flat.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect();
        *slot = Some(Subpart { index: idx as u32, filter_info, material_type, verts, tris, declared: declared[idx] });
        if let Some(Value::Ptr(Some(r))) = e.field("rigidBody")
            && let Ok(b) = refl.decode_object(&pf, *r, "hkpRigidBody")
        {
            if let Some(Value::Str(Some(n))) = b.field("name") {
                body_name = n.clone();
            }
            friction = real(b.field("material").and_then(|m| m.field("friction")));
            restitution = real(b.field("material").and_then(|m| m.field("restitution")));
        }
    }
    let subparts = subparts.into_iter().collect::<Option<Vec<_>>>().ok_or(Error("subpart without material export"))?;
    Ok(Some(MeshPack { body_name, friction, restitution, subparts }))
}

impl MeshPack {
    pub fn triangles(&self) -> usize {
        self.subparts.iter().map(|s| s.tris.len()).sum()
    }

    /// One `ss-physics` mesh; every triangle carries the filter info of its subpart. `crop` selects triangles by their bounds
    /// (world box `(min, max)`) so tests can crop a large level around a point.
    pub fn to_shape(&self, crop: Option<([f32; 3], [f32; 3])>) -> Option<Shape> {
        self.to_shape_and_materials(crop).map(|x| x.0)
    }

    /// As [`MeshPack::to_shape`], with the `cHavokMeshMaterial.type` of every kept triangle (indexed by the triangle key of a ray hit).
    pub fn to_shape_and_materials(&self, crop: Option<([f32; 3], [f32; 3])>) -> Option<(Shape, Vec<u32>)> {
        let (mut verts, mut tris, mut filt, mut mats) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for s in &self.subparts {
            let mut remap = vec![u32::MAX; s.verts.len()];
            for t in &s.tris {
                let p = t.map(|i| s.verts[i as usize]);
                if let Some((lo, hi)) = crop {
                    let outside = (0..3).any(|a| p.iter().all(|v| v[a] > hi[a]) || p.iter().all(|v| v[a] < lo[a]));
                    if outside {
                        continue;
                    }
                }
                let mut o = [0u32; 3];
                for k in 0..3 {
                    let i = t[k] as usize;
                    if remap[i] == u32::MAX {
                        remap[i] = verts.len() as u32;
                        verts.push(v3(s.verts[i][0], s.verts[i][1], s.verts[i][2]));
                    }
                    o[k] = remap[i];
                }
                tris.push(o);
                filt.push(s.filter_info);
                mats.push(s.material_type);
            }
        }
        (!tris.is_empty()).then(|| (Shape::Mesh(Arc::new(Mesh::new(verts, tris).with_tri_filter(filt))), mats))
    }
}
