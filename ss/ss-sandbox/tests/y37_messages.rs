//! The 2D messages of the plain race on the live sim (docs/43 section 10): the gap to the next place (`0x4c7dd0`, message `0x5b`) and the lap messages, through
//! `HudLayer::update_sim`. Skipped without the game folder; no GPU.
mod common;
use ss_assets::ark::ArkSource;
use ss_driving::car::Controls;
use ss_frontend::screens::Language;
use ss_hud::feed::Labels;
use ss_sandbox::ai::AiOptions;
use ss_sandbox::hud::HudLayer;
use ss_sandbox::race::Phase;
use ss_sandbox::{Archives, Options, Sim};

fn lang_tag(l: Language) -> &'static str {
    if l == Language::French { "fr" } else { "en" }
}

/// (race time, text) each time the message element's text changes while a race with seven AI cars runs and the human holds a third of the throttle straight.
fn run(data: &std::path::Path, lang: Language, secs: f32) -> Vec<(f32, String)> {
    let resident = common::resident(data);
    let (_, main, statics, stream) = common::levels(data).into_iter().find(|l| l.0 == "downtown").unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let o = Options { level: "downtown".into(), subtrack: 'a', race: true, ai: Some(AiOptions { count: 7, ..AiOptions::default() }), ..Options::default() };
    let mut sim = Sim::new(&a, &o).unwrap();
    let labels = if lang == Language::French { Labels::french() } else { Labels::english() };
    let mut layer = HudLayer::headless(&resident, labels, None, lang).expect("hud assets");
    let go = Controls { throttle: 0.3, ..Controls::default() };
    let mut out: Vec<(f32, String)> = Vec::new();
    let mut shots = 0u32;
    for _ in 0..60 * 120 {
        sim.tick(&go);
        assert!(layer.update_sim(&sim, 1.0 / 60.0));
        let t = sim.hud().unwrap().race_time;
        if let Some(m) = layer.message_texts().into_iter().filter(|m| m != "IGNORE ME").find(|m| out.last().is_none_or(|l| l.1 != *m)) {
            out.push((t, m));
        }
        if let (Ok(dir), Some(last)) = (std::env::var("HUD_OUT"), out.last()) {
            if (t - last.0 > 0.2 && shots == 0) || (t - last.0 > 0.6 && shots == 1) || (t - last.0 > 0.95 && shots == 2) {
                shots += 1;
                let mut px = [24u8, 28, 36, 255].repeat(1280 * 720);
                layer.canvas((1280, 720)).resolve_onto(&mut px);
                std::fs::write(format!("{dir}/gap_{}_{}.png", lang_tag(lang), shots), ss_hud::png::encode(1280, 720, &px)).unwrap();
            }
        }
        if sim.race.as_ref().is_some_and(|r| r.phase == Phase::Racing) && t > secs {
            break;
        }
    }
    out
}

#[test]
fn a_player_far_behind_gets_the_seconds_to_the_next_place_message_in_the_language_of_the_table() {
    let data = data_or_skip!();
    let fr = run(&data, Language::French, 32.0);
    println!("FIG y37.messages_fr={fr:?}");
    let (t, m) = fr.iter().find(|m| m.1.contains(" DE LA ")).expect("the gap message");
    let (secs, place) = m.strip_prefix("\u{c0} ").and_then(|r| r.split_once("s DE LA ")).expect("template of TEXT_X_SECONDS_TO_POSITION_Y");
    assert!(secs.parse::<f32>().is_ok() && place == "7E PLACE", "{m}");
    assert!(*t > 5.0, "not before the initial time of 5 s: {t}");
}

/// The Survival layout with its elements driven by hand: the "+N" award of the race-ends overlay, three multiplier pips and the overtake message. Writes the frame
/// to `HUD_OUT` when set.
#[test]
fn the_survival_award_and_pips_draw_on_the_real_layer() {
    let data = data_or_skip!();
    let resident = common::resident(&data);
    let mut layer = HudLayer::headless(&resident, Labels::english(), Some("Nemesis"), Language::English).expect("hud assets");
    let race = ss_hud::feed::RaceHud { position: 8, racers: 8, lap: 1, laps: 1, ..Default::default() };
    let bright = |l: &HudLayer| {
        let mut px = [24u8, 28, 36, 255].repeat(1280 * 720);
        l.canvas((1280, 720)).resolve_onto(&mut px);
        px
    };
    {
        let m = layer.movies_mut();
        m.set_survival_countdown("TEXT_COUNTDOWN", 40.0);
        m.set_large_score(125_000);
        m.update(&race, 1.0 / 30.0);
        for _ in 0..30 {
            m.update(&race, 1.0 / 30.0);
        }
    }
    let before = bright(&layer);
    {
        let m = layer.movies_mut();
        m.add_time("+5s");
        m.fill_pip(1);
        m.fill_pip(2);
        m.fill_pip(3);
        m.show_overtake("PASS", 5_000);
        for _ in 0..24 {
            m.update(&race, 1.0 / 30.0);
        }
    }
    let after = bright(&layer);
    let diff = before.chunks(4).zip(after.chunks(4)).filter(|(a, b)| a != b).count();
    println!("FIG y37.survival_award_changed_px={diff}");
    assert!(diff > 1500, "the award, the pips and the message change the frame: {diff}");
    if let Ok(dir) = std::env::var("HUD_OUT") {
        std::fs::write(format!("{dir}/survival_before.png"), ss_hud::png::encode(1280, 720, &before)).unwrap();
        std::fs::write(format!("{dir}/survival_award.png"), ss_hud::png::encode(1280, 720, &after)).unwrap();
    }
}
