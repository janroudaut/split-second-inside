//! The vehicle compositor against the game data (docs/40 section 17; skipped without the game folder).
mod common;
use ss_assets::params::parse;
use ss_sandbox::livery::{achievements, compose, slots, HEIGHT, WIDTH};
use ss_sandbox::Archives;

fn archives(data: &std::path::Path) -> (common::FileArk, common::FileArk, common::FileArk, common::FileArk) {
    let resident = common::resident(data);
    let (_, main, statics, stream) = common::levels(data).into_iter().find(|l| l.0 == "downtown").unwrap();
    (resident, main, statics, stream)
}

#[test]
fn the_slot_and_achievement_tables_read_back() {
    let data = data_or_skip!();
    let (resident, ..) = archives(&data);
    let rd = |p: &str| ss_sandbox::archives::entry(&resident, p).unwrap();
    let info = parse(&rd("vehicles/compositing/gamecompositinginfo.params"));
    let s = slots(&info, "musclecar_12");
    assert_eq!(s.len(), 32);
    assert!(s[0].used && s[0].achievement == "Number" && s[0].pos == [-0.2015625, 0.390625] && s[0].degrees == 180.0 && s[0].size == [0.1, 0.1]);
    let db = achievements(&parse(&rd("vehicles/compositing/achievementsdatabase.params")));
    assert_eq!(db.len(), 37);
    assert!(db.iter().any(|d| d.name == "A" && d.stages.len() == 5));
}

#[test]
fn with_no_stage_earned_only_the_base_layer_and_the_number_plate_are_drawn() {
    let data = data_or_skip!();
    let (resident, main, statics, stream) = archives(&data);
    let a = Archives { resident: &resident, main: &main, statics: &statics, stream: &stream };
    let none = compose(&a, "musclecar_12", 7, &|_| 0).unwrap();
    let all = compose(&a, "musclecar_12", 7, &|_| 1).unwrap();
    assert_eq!((none.width, none.height), (WIDTH, HEIGHT));
    let opaque = |i: &ss_sandbox::livery::Image| i.rgba.chunks(4).filter(|p| p[3] == 255).count() as f64 / (WIDTH * HEIGHT) as f64;
    let (a0, a1) = (opaque(&none), opaque(&all));
    println!("FIG livery.opaque_base_plate={a0:.4} livery.opaque_with_stages={a1:.4}");
    assert!(a0 > 0.08 && a0 < 0.1, "base layer coverage {a0}");
    assert!(a1 > a0 + 0.004, "earned stickers add coverage: {a0} -> {a1}");
}
