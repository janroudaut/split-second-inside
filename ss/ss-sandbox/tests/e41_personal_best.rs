//! The `TEXT_NEW_PERSONAL_BEST` message of the HUD feeder (`0x4c7570`, docs/43 section 10) on a Survival event of the live sim: posted once when the points pass a
//! stored best, never without one. Skipped without the game folder; no GPU.
mod common;
use ss_assets::ark::ArkSource;
use ss_driving::car::Controls;
use ss_frontend::screens::Language;
use ss_hud::feed::Labels;
use ss_sandbox::ai::AiOptions;
use ss_sandbox::hud::HudLayer;
use ss_sandbox::{Archives, Options, Sim};

fn run(data: &std::path::Path, stored: Option<u64>) -> Vec<String> {
    let resident = common::resident(data);
    let (_, main, statics, stream) = common::levels(data).into_iter().find(|l| l.0 == "nem_downtown").unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let o = Options {
        level: "nem_downtown".into(),
        game_mode: Some("Nemesis".into()),
        survival: Some([0.0, 90_000.0, 80_000.0, 70_000.0, 60_000.0, 50_000.0, 40_000.0, 30_000.0]),
        laps: 42,
        subtrack: 'a',
        race: true,
        ai: Some(AiOptions { count: 0, drive_player: true, ..AiOptions::default() }),
        ..Options::default()
    };
    let mut sim = Sim::new(&a, &o).unwrap();
    let mut layer = HudLayer::headless(&resident, Labels::english(), o.game_mode.as_deref(), Language::English).expect("hud assets");
    layer.set_personal_best(stored);
    let mut seen = Vec::new();
    for _ in 0..60 * 150 {
        sim.tick(&Controls::default());
        layer.update_sim(&sim, 1.0 / 60.0);
        seen.extend(layer.message_texts().into_iter().filter(|m| m.contains("PERSONAL BEST")));
        if !seen.is_empty() {
            break;
        }
    }
    seen
}

#[test]
fn the_points_passing_the_stored_best_post_the_message_and_no_record_posts_nothing() {
    let data = data_or_skip!();
    assert!(run(&data, Some(1)).iter().any(|m| m == "NEW PERSONAL BEST"));
    assert!(run(&data, None).is_empty());
}
