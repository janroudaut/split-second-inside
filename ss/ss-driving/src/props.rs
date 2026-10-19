//! Rigid bodies of a `.hkRBs` packfile (dynamic props) converted to `ss-physics` shapes.
//! Convex hulls (`hkpConvexVerticesShape`), boxes and cylinders are converted; any other shape class is counted in
//! [`PropBody::skipped_shape`] and left out (`hkpConvexTranslateShape` and the MOPP mesh of the fixed body).
use crate::mesh::Error;
use hkx::{Packfile, Reflection, Value};
use ss_physics::math::{M3, Quat};
use ss_physics::{v3, Shape, Tf, V3};

#[derive(Clone, Debug)]
pub struct PropBody {
    pub name: String,
    pub dynamic: bool,
    pub mass: f32,
    pub tf: Tf,
    pub friction: f32,
    pub restitution: f32,
    pub shape: Option<Shape>,
    pub skipped_shape: Option<String>,
}

/// Havok transform floats: rotation axes as the first three columns of four floats, translation in `[12..15]`.
pub fn tf_from_havok(t: &[f32]) -> Tf {
    let m = M3::from_cols(v3(t[0], t[1], t[2]), v3(t[4], t[5], t[6]), v3(t[8], t[9], t[10]));
    Tf { pos: v3(t[12], t[13], t[14]), rot: quat_from_m3(&m) }
}

pub fn quat_from_m3(m: &M3) -> Quat {
    let (a, b, c) = (m.col(0), m.col(1), m.col(2));
    let tr = a.x + b.y + c.z;
    let (x, y, z, w);
    if tr > 0.0 {
        let s = (tr + 1.0).sqrt() * 2.0;
        w = 0.25 * s;
        x = (b.z - c.y) / s;
        y = (c.x - a.z) / s;
        z = (a.y - b.x) / s;
    } else if a.x > b.y && a.x > c.z {
        let s = (1.0 + a.x - b.y - c.z).sqrt() * 2.0;
        w = (b.z - c.y) / s;
        x = 0.25 * s;
        y = (b.x + a.y) / s;
        z = (c.x + a.z) / s;
    } else if b.y > c.z {
        let s = (1.0 + b.y - a.x - c.z).sqrt() * 2.0;
        w = (c.x - a.z) / s;
        x = (b.x + a.y) / s;
        y = 0.25 * s;
        z = (c.y + b.z) / s;
    } else {
        let s = (1.0 + c.z - a.x - b.y).sqrt() * 2.0;
        w = (a.y - b.x) / s;
        x = (c.x + a.z) / s;
        y = (c.y + b.z) / s;
        z = 0.25 * s;
    }
    Quat { x, y, z, w }.normalized()
}

fn floats(v: Option<&Value>) -> &[f32] {
    match v {
        Some(Value::Floats(f)) => f,
        _ => &[],
    }
}

fn real(v: Option<&Value>) -> f32 {
    match v {
        Some(Value::Real(r)) => *r,
        _ => 0.0,
    }
}

/// `hkpMoppBvTreeShape` over a `hkpStorageExtendedMeshShape`: the triangles sit in the shape's own storage (vertices scaled by `scaling`,
/// four index words per triangle, the first three being the corners; the fourth is not read).
fn storage_mesh(pf: &Packfile, refl: &Reflection, mopp: &hkx::Value) -> Option<Shape> {
    let child = match mopp.field("child").and_then(|c| c.field("childShape")) {
        Some(Value::Ptr(Some(r))) => *r,
        _ => return None,
    };
    if pf.objects.iter().find(|x| x.at == child)?.class != "hkpStorageExtendedMeshShape" {
        return None;
    }
    let ext = refl.decode_object(pf, child, "hkpStorageExtendedMeshShape").ok()?;
    let k = floats(ext.field("scaling"));
    let k = if k.len() >= 3 { [k[0], k[1], k[2]] } else { [1.0; 3] };
    let (Some(Value::Array(subparts)), Some(Value::Array(storage))) = (ext.field("trianglesSubparts"), ext.field("meshstorage")) else { return None };
    let (mut verts, mut tris) = (Vec::new(), Vec::new());
    for (sp, st) in subparts.iter().zip(storage) {
        let Value::Ptr(Some(r)) = st else { return None };
        let st = refl.decode_object(pf, *r, "hkpStorageExtendedMeshShapeMeshSubpartStorage").ok()?;
        let base = verts.len() as u32;
        let Some(Value::Array(vs)) = st.field("vertices") else { return None };
        for v in vs {
            let f = floats(Some(v));
            if f.len() < 3 {
                return None;
            }
            verts.push(v3(f[0] * k[0], f[1] * k[1], f[2] * k[2]));
        }
        let n = match sp.field("numTriangleShapes") {
            Some(Value::Int(n)) => *n as usize,
            _ => 0,
        };
        let idx = |name: &str| match st.field(name) {
            Some(Value::Array(a)) => a.iter().map(|i| if let Value::Int(i) = i { *i as u32 } else { 0 }).collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        let words = if idx("indices32").is_empty() { idx("indices16") } else { idx("indices32") };
        for t in words.chunks_exact(4).take(n) {
            if t[..3].iter().any(|&i| i as usize >= vs.len()) {
                return None;
            }
            tris.push([base + t[0], base + t[1], base + t[2]]);
        }
    }
    (!tris.is_empty()).then(|| Shape::Mesh(std::sync::Arc::new(ss_physics::shape::Mesh::new(verts, tris))))
}

fn convert(pf: &Packfile, refl: &Reflection, at: hkx::Ref, class: &str, meshes: bool) -> Option<Shape> {
    let s = refl.decode_object(pf, at, class).ok()?;
    match class {
        "hkpMoppBvTreeShape" if meshes => storage_mesh(pf, refl, &s),
        "hkpBoxShape" => {
            let h = floats(s.field("halfExtents"));
            (h.len() >= 3).then(|| Shape::cuboid(h[0], h[1], h[2]))
        }
        "hkpCylinderShape" => {
            let (a, b, r) = (floats(s.field("vertexA")), floats(s.field("vertexB")), real(s.field("cylRadius")));
            (a.len() >= 3 && b.len() >= 3).then(|| {
                let d = (v3(b[0], b[1], b[2]) - v3(a[0], a[1], a[2])).len();
                Shape::Cylinder { half_height: d * 0.5, radius: r }
            })
        }
        "hkpConvexVerticesShape" => {
            let n = match s.field("numVertices") {
                Some(Value::Int(n)) => *n as usize,
                _ => 0,
            };
            let mut pts: Vec<V3> = Vec::new();
            if let Some(Value::Array(groups)) = s.field("rotatedVertices") {
                for g in groups {
                    let (x, y, z) = (floats(g.field("x")), floats(g.field("y")), floats(g.field("z")));
                    if x.len() < 4 || y.len() < 4 || z.len() < 4 {
                        return None;
                    }
                    pts.extend((0..4).map(|i| v3(x[i], y[i], z[i])));
                }
            }
            pts.truncate(n);
            Shape::hull(&pts)
        }
        _ => None,
    }
}

pub fn parse_bodies(d: &[u8]) -> Result<Vec<PropBody>, Error> {
    parse_bodies_with(d, false)
}

/// As [`parse_bodies`], also reading the MOPP-wrapped storage meshes (the powerplay packfiles; in the level props the MOPP body is the world mesh, read by `mesh`).
pub fn parse_bodies_meshes(d: &[u8]) -> Result<Vec<PropBody>, Error> {
    parse_bodies_with(d, true)
}

fn parse_bodies_with(d: &[u8], meshes: bool) -> Result<Vec<PropBody>, Error> {
    let pf = Packfile::parse(d).map_err(|_| Error("not a Havok packfile"))?;
    let refl = Reflection::from_packfile(&pf).map_err(|_| Error("no reflection data"))?;
    let mut out = Vec::new();
    for o in pf.objects.iter().filter(|o| o.class == "hkpRigidBody") {
        let b = refl.decode_object(&pf, o.at, "hkpRigidBody").map_err(|_| Error("undecodable rigid body"))?;
        let motion = b.field("motion").ok_or(Error("body without motion"))?;
        let t = floats(motion.field("motionState").and_then(|m| m.field("transform")));
        if t.len() < 16 {
            return Err(Error("body without transform"));
        }
        let inv_mass = floats(motion.field("inertiaAndMassInv")).get(3).copied().unwrap_or(0.0);
        let dynamic = !matches!(motion.field("type"), Some(Value::Enum(_, Some(n))) if n == "MOTION_FIXED");
        let (shape, skipped_shape) = match b.field("collidable").and_then(|c| c.field("shape")) {
            Some(Value::Ptr(Some(r))) => {
                let class = pf.objects.iter().find(|x| x.at == *r).map(|x| x.class.clone()).unwrap_or_default();
                match convert(&pf, &refl, *r, &class, meshes) {
                    Some(s) => (Some(s), None),
                    None => (None, Some(class)),
                }
            }
            _ => (None, Some(String::new())),
        };
        out.push(PropBody {
            name: match b.field("name") {
                Some(Value::Str(Some(n))) => n.clone(),
                _ => String::new(),
            },
            dynamic,
            mass: if dynamic && inv_mass > 0.0 { 1.0 / inv_mass } else { 0.0 },
            tf: tf_from_havok(t),
            friction: real(b.field("material").and_then(|m| m.field("friction"))),
            restitution: real(b.field("material").and_then(|m| m.field("restitution"))),
            shape,
            skipped_shape,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quaternion_round_trips_a_yaw() {
        let q = Quat::from_axis_angle(v3(0.0, 1.0, 0.0), 1.1);
        let m = q.to_m3();
        let r = quat_from_m3(&m);
        let p = v3(1.0, 2.0, 3.0);
        assert!((r.rotate(p) - q.rotate(p)).len() < 1e-5);
    }

    #[test]
    fn havok_transform_columns_are_the_axes() {
        let t = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 5.0, 6.0, 7.0, 1.0];
        let tf = tf_from_havok(&t);
        assert!((tf.rot.rotate(v3(1.0, 0.0, 0.0)) - v3(0.0, 1.0, 0.0)).len() < 1e-6);
        assert_eq!(tf.pos, v3(5.0, 6.0, 7.0));
    }
}
