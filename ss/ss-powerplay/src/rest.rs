//! The animated systems of a powerplay before it starts: each model at the first pose of its clip, with its keyframed bodies fixed in the
//! world at their authored transforms (docs/46 section 9).
use crate::library::{timeline_path, Library};
use crate::pose::{self, Affine};
use crate::runner::affine_of;
use ss_level::powerplay::Effect;
use ss_physics::{filter::{info, LAYER_ENVIRONMENT}, v3, BodyDesc, BodyId, World};
use std::collections::{BTreeSet, HashMap};

#[derive(Debug, Clone)]
pub struct RestPiece {
    pub model: String,
    pub system: usize,
    pub placement: Affine,
    /// Skinning matrices at clip time 0 ([`pose::skin`]).
    pub palette: Vec<Affine>,
}

#[derive(Debug, Default)]
pub struct Rest {
    pub pieces: Vec<RestPiece>,
    bodies: HashMap<String, Vec<BodyId>>,
    /// Authored name of each body, for reports.
    pub names: HashMap<BodyId, String>,
}

fn standing(e: &Effect) -> bool {
    let n = e.name.to_ascii_lowercase().replace('\\', "/");
    e.kind == 5 && !n.contains("/pre/") && !n.contains("/post/")
}

/// Models a timeline reveals with a script event (`ShowStandardTimelineModels`, `ShowPostTimelineModels`): they start hidden. The others are drawn from the start;
/// the end of the timeline hides them with `HideStandardTimelineModels` **[inf]**.
fn hidden_at_rest(tl: &ss_level::powerplay::Timeline) -> BTreeSet<&str> {
    let mut out = BTreeSet::new();
    for e in &tl.effects {
        for ev in e.extra.iter().filter(|c| c.name == "Event" && matches!(c.attr("Type"), Some("ShowStandardTimelineModels" | "ShowPostTimelineModels"))) {
            out.extend(ev.children_named("Param").filter_map(|p| p.attr("Value")));
        }
    }
    out
}

impl Rest {
    /// Pieces and fixed bodies of every standing animated entry of the timelines of the definitions (nested timelines included).
    pub fn bind(world: &mut World, lib: &Library, defs: impl IntoIterator<Item = usize>) -> Rest {
        let mut rest = Rest::pieces(lib, defs);
        rest.add_bodies(world, lib);
        rest
    }

    /// The pieces alone, for a caller that draws them and adds the bodies later ([`Rest::add_bodies`]).
    pub fn pieces(lib: &Library, defs: impl IntoIterator<Item = usize>) -> Rest {
        let mut rest = Rest::default();
        let mut systems = BTreeSet::new();
        for def in defs {
            let Some(d) = lib.defs.get(def) else { continue };
            for t in &d.timelines {
                let base = affine_of(&t.transform).after_chain(&affine_of(&d.world));
                rest.walk(lib, &timeline_path(&t.name), base, &mut systems, 0);
            }
        }
        rest
    }

    fn walk(&mut self, lib: &Library, path: &str, base: Affine, systems: &mut BTreeSet<usize>, depth: usize) {
        let Some(tl) = lib.timelines.get(path) else { return };
        let hidden = hidden_at_rest(tl);
        for e in &tl.effects {
            let placement = affine_of(&e.transform).after_chain(&base);
            if e.kind == 4 && depth < 4 {
                self.walk(lib, &timeline_path(&e.name), placement, systems, depth + 1);
            }
            if !standing(e) || hidden.contains(e.event_id_string.as_str()) {
                continue;
            }
            let Some(si) = lib.system_for(&e.name) else { continue };
            if !systems.insert(si) {
                continue;
            }
            let s = &lib.pack.systems[si];
            let (Some(sk), Some(sp), Some(clip)) = (&s.skeleton, lib.splines.get(si).and_then(Option::as_ref), s.clips.first()) else { continue };
            let model = ss_level::names::model_path(&e.name);
            let palette = pose::skin(sk, &pose::palette(sk, &sp.sample(0.0), &clip.bone_of_track), crate::runner::model_offset(e));
            self.pieces.push(RestPiece { model, system: si, placement, palette });
        }
    }

    pub fn add_bodies(&mut self, world: &mut World, lib: &Library) {
        for p in &self.pieces {
            let s = &lib.pack.systems[p.system];
            for b in lib.pack.bodies.iter().filter(|b| b.system == s.event_name) {
                let Some(pb) = lib.bodies.iter().find(|q| q.name == b.name && q.tf.pos == v3(b.position[0], b.position[1], b.position[2])) else { continue };
                let Some(shape) = pb.shape.clone() else { continue };
                let id = world.add_body(BodyDesc::fixed(shape, pb.tf).material(pb.friction, pb.restitution).layer(info(LAYER_ENVIRONMENT, 0)));
                self.bodies.entry(p.model.clone()).or_default().push(id);
                self.names.insert(id, format!("{}/{}", p.model.rsplit('/').next().unwrap_or(""), pb.name));
            }
        }
    }

    /// The model's timeline has started: its pose instance moves and its bodies are replaced by the keyframed ones.
    pub fn release(&mut self, world: &mut World, model: &str) {
        for id in self.bodies.remove(model).unwrap_or_default() {
            world.remove_body(id);
        }
        self.pieces.retain(|p| p.model != model);
    }

    pub fn bodies(&self) -> usize {
        self.bodies.values().map(Vec::len).sum()
    }
}
