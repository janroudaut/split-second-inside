//! The per-frame HUD call of the interactive loops (`HudLayer::frame` = `update_sim` + `canvas`) on the CPU rasteriser, one event per HUD layout, over the real data
//! (docs/43 section 9, docs/51 section 4.2). Skipped without the game folder; no GPU.
mod common;
use ss_assets::ark::ArkSource;
use ss_driving::car::Controls;
use ss_frontend::screens::Language;
use ss_hud::feed::Labels;
use ss_sandbox::ai::AiOptions;
use ss_sandbox::hud::HudLayer;
use ss_sandbox::race::Phase;
use ss_sandbox::{Archives, Options, Sim};

const SIZE: (u32, u32) = (1280, 720);

/// Frame counts of the regions of the 1280 x 720 canvas, resolved over black.
#[derive(Debug, Default)]
struct Shot {
    lit: usize,
    /// Cyan pixels: the power-bar arc once charged; at power 0 the ring is dark and only the plain race keeps some.
    cyan: usize,
    /// Cyan pixels inside the box of the power ring (x 370..710, y 270..550 of 720 lines): the Survival multiplier's cyan pips and text sit below it.
    ring: usize,
    /// Lit pixels in the top-centre band where the race-ends overlay sits.
    top: usize,
    /// Lit pixels of the infobar band (the lower half).
    bar: usize,
    px: Vec<u8>,
}

fn shot(layer: &HudLayer) -> Shot {
    let mut px = [0u8, 0, 0, 255].repeat((SIZE.0 * SIZE.1) as usize);
    layer.canvas(SIZE).resolve_onto(&mut px);
    let mut s = Shot::default();
    for (i, p) in px.chunks(4).enumerate() {
        let (x, y) = (i as u32 % SIZE.0, i as u32 / SIZE.0);
        if p[0] <= 24 && p[1] <= 24 && p[2] <= 24 {
            continue;
        }
        s.lit += 1;
        s.cyan += usize::from(p[2] > 150 && p[1] > 110 && p[0] < 90);
        s.ring += usize::from(p[2] > 150 && p[1] > 110 && p[0] < 90 && (370..710).contains(&x) && (270..550).contains(&y));
        s.top += usize::from(y < SIZE.1 / 4 && (SIZE.0 * 3 / 10..SIZE.0 * 7 / 10).contains(&x));
        s.bar += usize::from(y >= SIZE.1 / 2);
    }
    s.px = px;
    s
}

/// Runs `o` for `secs` of racing and feeds the layer the way a loop does: every rendered frame (60 Hz here), from the live sim.
fn run(data: &std::path::Path, o: &Options, secs: u32) -> (Sim, HudLayer) {
    let resident = common::resident(data);
    let (_, main, statics, stream) = common::levels(data).into_iter().find(|l| l.0 == o.level).unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let mut sim = Sim::new(&a, o).unwrap();
    let mut layer = HudLayer::headless(&resident, Labels::english(), o.game_mode.as_deref(), Language::English).expect("hud assets");
    let mut racing = 0u32;
    for _ in 0..60 * 60 {
        sim.tick(&Controls::default());
        assert!(layer.update_sim(&sim, 1.0 / 60.0), "a race sim feeds the HUD");
        racing += u32::from(sim.race.as_ref().is_some_and(|r| r.phase == Phase::Racing));
        if racing >= 60 * secs {
            break;
        }
    }
    (sim, layer)
}

fn auto(count: usize, file: Option<&str>) -> Option<AiOptions> {
    let file = file.and_then(|f| ss_ai::difficulty::FILES.iter().position(|x| *x == f)).unwrap_or(0);
    Some(AiOptions { count, file, drive_player: true, ..AiOptions::default() })
}

#[test]
fn each_mode_layout_draws_its_elements_from_the_live_sim() {
    let data = data_or_skip!();
    let base = Options { level: "downtown".into(), subtrack: 'a', race: true, ..Options::default() };
    let (_, layer) = run(&data, &Options { ai: auto(7, None), ..base.clone() }, 6);
    let t = std::time::Instant::now();
    for _ in 0..10 {
        std::hint::black_box(layer.canvas(SIZE));
    }
    println!("FIG hud_loops.canvas_ms_1280x720={:.1}", t.elapsed().as_secs_f64() * 100.0);
    let race = shot(&layer);
    let elim = shot(&run(&data, &Options { ai: auto(7, Some("elimination")), game_mode: Some("Elimination".into()), ..base.clone() }, 20).1);
    let tt = shot(&run(&data, &Options { ai: auto(0, None), laps: 1, game_mode: Some("TimeTrial".into()), time_trial: Some([0.0, 69.0, 70.0, 77.0, 81.0, 85.0, 88.0, 89.0]), ..base.clone() }, 6).1);
    let sv = Options { level: "nem_downtown".into(), game_mode: Some("Nemesis".into()), survival: Some([0.0, 90_000.0, 80_000.0, 70_000.0, 60_000.0, 50_000.0, 40_000.0, 30_000.0]), laps: 42, ai: auto(0, None), ..base.clone() };
    let sv = shot(&run(&data, &sv, 12).1);
    for (n, s) in [("race", &race), ("elimination", &elim), ("timetrial", &tt), ("survival", &sv)] {
        println!("FIG hud_loops.{n}=lit {} cyan {} ring {} top {} bar {}", s.lit, s.cyan, s.ring, s.top, s.bar);
    }
    assert!(race.lit > 5_000 && race.cyan > 120 && race.top == 0, "plain race: infobar, no overlay, cyan above the power-less modes: {race:?}");
    assert!(elim.top > 2_000, "Elimination: countdown overlay at the top centre");
    assert!(tt.bar > 5_000 && tt.cyan < 120 && tt.top == 0, "Time Trial: target time and timer, power bar off");
    assert!(sv.top > 2_000 && sv.ring < 120 && sv.lit > 5_000, "Survival: countdown overlay and score, power bar off");
    assert!(race.px != tt.px && tt.px != sv.px && race.px != elim.px, "the layouts differ");

    let free = Options { race: false, ..base };
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "downtown").unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let sim = Sim::new(&a, &free).unwrap();
    let mut layer = HudLayer::headless(&resident, Labels::english(), None, Language::English).unwrap();
    assert!(!layer.update_sim(&sim, 0.016), "a free-drive sim has no HUD");
}
