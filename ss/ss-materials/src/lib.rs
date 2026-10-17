//! Material system data: IRDS records, RDHS schemas, CXF shader libraries, and the link from a model's material keys to
//! shader pairs and bindings. Pure and byte-based, no I/O (docs/33).
#![forbid(unsafe_code)]

pub mod cxf;
pub mod irds;
pub mod library;
pub mod materials;
pub mod passes;
pub mod rdhs;
pub mod render_state;
pub mod sampler;
pub mod variant;

mod reader;
pub use library::{Library, ShaderRef};
pub use materials::{model_materials, resolve, Material, Missing, ModelMaterials};
