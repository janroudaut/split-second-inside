//! Scripted drive on a real level (skipped without the game folder): the same state per tick at every display rate.
mod common;
use ss_assets::ark::ArkSource;
use ss_game::DisplayRate;
use ss_sandbox::replay::{run, Script};
use ss_sandbox::{Archives, Options, Sim};
use std::time::Instant;

fn session(opt: &Options) -> Option<Sim> {
    let data = common::game_data()?;
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == opt.level)?;
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    Some(Sim::new(&a, opt).unwrap())
}

const TICKS: u64 = 720;

fn drive(rate: DisplayRate, hz: f32) -> Option<String> {
    let mut sim = session(&Options::default())?;
    Some(run(&mut sim, &Script::first_lap(), TICKS, rate, hz))
}

#[test]
fn the_scripted_drive_is_deterministic_and_independent_of_the_display_rate() {
    let Some(base) = drive(DisplayRate::Hz60, 60.0) else { return eprintln!("game data absent: skipped") };
    assert_eq!(base.lines().count() as u64, TICKS + 1);
    assert_eq!(base, drive(DisplayRate::Hz60, 60.0).unwrap(), "two runs differ");
    for (rate, hz) in [(DisplayRate::Hz30, 30.0), (DisplayRate::Hz60, 144.0), (DisplayRate::Hz240, 240.0), (DisplayRate::Uncapped, 1000.0)] {
        assert_eq!(base, drive(rate, hz).unwrap(), "{rate:?} at {hz} Hz differs");
    }
    let col = |line: &str, i: usize| line.split('\t').nth(i).unwrap().parse::<f32>().unwrap();
    let rows: Vec<&str> = base.lines().skip(1).collect();
    let (first, last) = (rows[0], rows[rows.len() - 1]);
    let travelled = ((col(last, 1) - col(first, 1)).powi(2) + (col(last, 3) - col(first, 3)).powi(2)).sqrt();
    let peak = rows.iter().map(|r| col(r, 9)).fold(0.0, f32::max);
    let min_wheels = rows.iter().skip(120).map(|r| col(r, 10)).fold(4.0, f32::min);
    println!("FIG replay.travelled_m={travelled:.1} replay.peak_forward_mph={peak:.1} replay.min_wheels_after_2s={min_wheels}");
    assert!(travelled > 150.0, "the car must move: {travelled} m");
    assert!(peak > 40.0, "peak {peak} mph");
    assert!(min_wheels >= 2.0, "wheels in contact {min_wheels}");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/first-lap");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("replay.tsv"), &base).unwrap();
}

fn turn(steer: f32) -> Option<f32> {
    use ss_driving::car::Controls;
    use ss_sandbox::replay::Segment;
    let mut sim = session(&Options::default())?;
    let c = |steer| Controls { steer, throttle: 1.0, brake: 0.0, handbrake: false };
    let script = Script(vec![Segment { from: 0, controls: c(0.0) }, Segment { from: 180, controls: c(steer) }, Segment { from: 215, controls: c(0.0) }]);
    let tsv = run(&mut sim, &script, 240, DisplayRate::Hz60, 60.0);
    let fwd = |line: &str| {
        let q: Vec<f32> = line.split('\t').skip(4).take(4).map(|v| v.parse().unwrap()).collect();
        let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
        [2.0 * (x * z + y * w), 2.0 * (y * z - x * w), 1.0 - 2.0 * (x * x + y * y)]
    };
    let rows: Vec<&str> = tsv.lines().skip(1).collect();
    let (a, b) = (fwd(rows[179]), fwd(rows[239]));
    // right-hand side of the heading on screen: the picture is mirrored (chase::view), so right = forward x up
    let right = [-a[2], a[0]];
    Some((b[0] - a[0]) * right[0] + (b[2] - a[2]) * right[1])
}

#[test]
fn a_positive_steer_value_turns_right_on_screen() {
    let Some(r) = turn(0.3) else { return eprintln!("game data absent: skipped") };
    let (l, s) = (turn(-0.3).unwrap(), turn(0.0).unwrap());
    println!("FIG replay.turn_toward_right_steer_pos={r:.3} replay.turn_toward_right_steer_neg={l:.3} replay.turn_toward_right_straight={s:.3}");
    assert!(r > s + 0.05 && l < s - 0.05, "right {r}, left {l}, straight {s}");
}
