//! The Elimination messages of the HUD (docs/43 section 10, `0x4c81a0`) on the live sim: the human holds a third of the throttle and is last, so it is in the zone when
//! the first window runs low. Skipped without the game folder; no GPU. `HUD_OUT=<dir>` writes the frames.
mod common;
use ss_assets::ark::ArkSource;
use ss_driving::car::Controls;
use ss_frontend::screens::Language;
use ss_hud::feed::Labels;
use ss_sandbox::ai::AiOptions;
use ss_sandbox::hud::HudLayer;
use ss_sandbox::{Archives, Options, Sim};

#[test]
fn the_last_car_is_told_the_seconds_to_the_place_danger_and_that_it_is_eliminated() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "downtown").unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let file = ss_ai::difficulty::FILES.iter().position(|f| *f == "elimination").unwrap_or(0);
    let o = Options { level: "downtown".into(), subtrack: 'a', race: true, ai: Some(AiOptions { count: 7, file, ..AiOptions::default() }), game_mode: Some("Elimination".into()), ..Options::default() };
    let mut sim = Sim::new(&a, &o).unwrap();
    let mut layer = HudLayer::headless(&resident, Labels::english(), Some("Elimination"), Language::English).expect("hud assets");
    let go = Controls { throttle: 0.3, ..Controls::default() };
    let mut seen: Vec<(f32, String)> = Vec::new();
    let mut shots = 0;
    for _ in 0..60 * 110 {
        sim.tick(&go);
        layer.update_sim(&sim, 1.0 / 60.0);
        let t = sim.hud().unwrap().race_time;
        if let Some(m) = layer.message_texts().into_iter().filter(|m| m != "IGNORE ME").find(|m| seen.last().is_none_or(|l| l.1 != *m)) {
            if let (Ok(dir), true) = (std::env::var("HUD_OUT"), shots < 4 && !m.is_empty()) {
                for _ in 0..12 {
                    layer.update_sim(&sim, 1.0 / 30.0);
                }
                let mut px = [24u8, 28, 36, 255].repeat(1280 * 720);
                layer.canvas((1280, 720)).resolve_onto(&mut px);
                std::fs::write(format!("{dir}/elim_{shots}.png"), ss_hud::png::encode(1280, 720, &px)).unwrap();
                shots += 1;
            }
            seen.push((t, m));
        }
        if sim.elimination.as_ref().is_some_and(|e| e.elim.racers[0].eliminated) && seen.iter().any(|m| m.1 == "ELIMINATED") {
            break;
        }
    }
    println!("FIG i43.elim_messages={seen:?}");
    let texts: Vec<&str> = seen.iter().map(|m| m.1.as_str()).collect();
    assert!(texts.iter().any(|t| t.ends_with("S TO 7TH PLACE") || t.contains("TO 7TH PLACE")), "{texts:?}");
    assert!(texts.contains(&"DANGER"), "{texts:?}");
    assert!(texts.contains(&"ELIMINATED"), "{texts:?}");
    let t_danger = seen.iter().find(|m| m.1 == "DANGER").unwrap().0;
    assert!(t_danger > 50.0, "the warning opens at 10 s of the 60 s window: {t_danger}");
}
