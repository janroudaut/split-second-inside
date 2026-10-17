//! Level manifests of the 11 levels (docs/17 sections 6.2, 6.6).
mod common;
use ss_assets::level::{LevelSources, Manifest, ModelStream};
use ss_assets::ark::{find, stream_hash, ArkSource, Kind};

#[test]
fn manifests_of_all_levels() {
    let data = data_or_skip!();
    let mut tot = std::collections::BTreeMap::<&str, u64>::new();
    let mut add = |k, n: u64| *tot.entry(k).or_default() += n;
    let lv = common::levels(&data);
    assert_eq!(lv.len(), 11);
    for (name, main, st, stream) in &lv {
        let mf = Manifest::build(&LevelSources { main, statics: st, stream });
        println!(
            "level {name}: models {} textures {} streamed {} assets {} unknown_bins {} mismatch {}",
            mf.models.len(),
            mf.textures.len(),
            mf.textures.iter().filter(|t| t.streamed.is_some()).count(),
            mf.assets.len(),
            mf.stream_unknown.len(),
            mf.stream_mismatch
        );
        add("levels", 1);
        add("models", mf.models.len() as u64);
        add("model_errors", mf.model_errors.len() as u64);
        add("ext", mf.models.iter().filter(|m| matches!(m.stream, ModelStream::External { .. })).count() as u64);
        add("ext_present", mf.models.iter().filter(|m| matches!(m.stream, ModelStream::External { present: true, .. })).count() as u64);
        add("internal", mf.models.iter().filter(|m| m.stream == ModelStream::Internal).count() as u64);
        add("no_stream", mf.models.iter().filter(|m| m.stream == ModelStream::Missing).count() as u64);
        add("internal_with_bin", mf.models.iter().filter(|m| m.stream == ModelStream::Internal && find(stream.entries(), stream_hash(m.hash)).is_some()).count() as u64);
        add("textures", mf.textures.len() as u64);
        add("streamed", mf.textures.iter().filter(|t| t.streamed.is_some()).count() as u64);
        add("streamed_named", mf.textures.iter().filter(|t| t.streamed.is_some() && t.name.is_some()).count() as u64);
        add("stream_unknown", mf.stream_unknown.len() as u64);
        add("stream_mismatch", u64::from(mf.stream_mismatch));
        add("irds", mf.assets.iter().filter(|a| a.1 == Kind::Irds).count() as u64);
        add("params", mf.assets.iter().filter(|a| a.1 == Kind::Params).count() as u64);
        add("materials_distinct_sum", mf.models.iter().map(|m| m.materials.len() as u64).sum());
    }
    for (k, v) in &tot {
        println!("FIG level.{k}={v}");
    }
    assert_eq!((tot["models"], tot["model_errors"], tot["no_stream"]), (8_424, 0, 0));
    assert_eq!((tot["ext"], tot["ext_present"], tot["internal"], tot["internal_with_bin"]), (4_165, 4_165, 4_259, 39));
    assert_eq!((tot["streamed"], tot["streamed_named"], tot["stream_unknown"], tot["stream_mismatch"]), (5_409, 5_409, 0, 0));
    assert_eq!(tot["irds"], 340);
}
