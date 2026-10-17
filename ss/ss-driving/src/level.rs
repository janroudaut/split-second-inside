//! Physics world of a level from its collision packfiles.
use ss_physics::body::BodyDesc;
use ss_physics::filter::{info, LAYER_ENVIRONMENT};
use ss_physics::{BodyId, Tf, World};

use crate::mesh::{self, Error};
use crate::props;

/// Layer of the dynamic props: `COLLIDABLE_RIGIDBODIES` (furniture). **[inf]** the loader's choice per body was not read.
pub const PROP_LAYER: u32 = 2;

#[derive(Default)]
pub struct LevelFiles<'a> {
    /// `physics/<level>.hkcoll`
    pub world: Option<&'a [u8]>,
    /// `subtracks/<s>/tl.hkcoll`
    pub track: Vec<&'a [u8]>,
    /// `subtracks/<s>/<level>.hkrbs`
    pub props: Vec<&'a [u8]>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats {
    pub mesh_bodies: usize,
    pub mesh_triangles: usize,
    pub prop_bodies: usize,
    pub dynamic_props: usize,
    /// Bodies whose shape class has no conversion yet (class name, count).
    pub skipped: Vec<(String, usize)>,
}

pub struct Level {
    pub world: World,
    pub statics: Vec<BodyId>,
    pub props: Vec<BodyId>,
    pub stats: Stats,
    /// `cHavokMeshMaterial.type` of every triangle of each static mesh body
    pub materials: std::collections::HashMap<BodyId, Vec<u32>>,
}

impl crate::car::MaterialMap for std::collections::HashMap<BodyId, Vec<u32>> {
    fn material_type(&self, body: BodyId, triangle: u32) -> u32 {
        self.get(&body).and_then(|m| m.get(triangle as usize)).copied().unwrap_or(ss_vehicle::suspension::DEFAULT_MATERIAL)
    }
}

fn add_mesh(world: &mut World, pack: &mesh::MeshPack, crop: Option<([f32; 3], [f32; 3])>, stats: &mut Stats) -> Option<(BodyId, Vec<u32>)> {
    let (shape, materials) = pack.to_shape_and_materials(crop)?;
    stats.mesh_bodies += 1;
    stats.mesh_triangles += match &shape {
        ss_physics::Shape::Mesh(m) => m.tris.len(),
        _ => 0,
    };
    // Body filter info is 0 in the file; exactly 9 makes the layer-9 rule read the per-triangle info (docs/review/05 5.3). [inf]
    Some((world.add_body(BodyDesc::fixed(shape, Tf::at(ss_physics::V3::ZERO)).material(pack.friction, pack.restitution).layer(info(LAYER_ENVIRONMENT, 0))), materials))
}

/// `crop` keeps the triangles overlapping a world box (tests on a 6 MB mesh); `None` keeps everything.
pub fn build(files: &LevelFiles, crop: Option<([f32; 3], [f32; 3])>) -> Result<Level, Error> {
    let mut world = World::shipped();
    let (mut statics, mut prop_ids, mut stats) = (Vec::new(), Vec::new(), Stats::default());
    let mut materials = std::collections::HashMap::new();
    let mut skipped: std::collections::BTreeMap<String, usize> = Default::default();
    for bytes in files.world.iter().chain(files.track.iter()).chain(files.props.iter()) {
        if let Some(pack) = mesh::parse(bytes)?
            && let Some((id, mats)) = add_mesh(&mut world, &pack, crop, &mut stats)
        {
            statics.push(id);
            materials.insert(id, mats);
        }
    }
    for bytes in &files.props {
        for p in props::parse_bodies(bytes)? {
            let Some(shape) = p.shape else {
                if p.skipped_shape.as_deref() != Some("hkpMoppBvTreeShape") {
                    *skipped.entry(p.skipped_shape.unwrap_or_default()).or_default() += 1;
                }
                continue;
            };
            let desc = if p.dynamic { BodyDesc::dynamic(shape, p.tf, p.mass).layer(info(PROP_LAYER, 0)) } else { BodyDesc::fixed(shape, p.tf).layer(info(LAYER_ENVIRONMENT, 0)) };
            stats.prop_bodies += 1;
            stats.dynamic_props += usize::from(p.dynamic);
            prop_ids.push(world.add_body(desc.material(p.friction, p.restitution)));
        }
    }
    stats.skipped = skipped.into_iter().collect();
    Ok(Level { world, statics, props: prop_ids, stats, materials })
}
