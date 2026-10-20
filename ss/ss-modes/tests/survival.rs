//! A Survival event on the real parameter files (skipped without `out/resident`): the countdown, the sudden death, the lives and the score.
use ss_modes::convoy::{Pool, TruckSpeedConfig};
use ss_modes::run::{Frame, Survival};
use ss_modes::setup::file_of;
use ss_modes::survival::{place_of, rider, PlaceTables};
use ss_modes::Setup;

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn text(rel: &str) -> Option<String> {
    std::fs::read(root().join(rel)).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

fn hash_path(p: &str) -> u32 {
    p.bytes().fold(0u32, |h, c| h.wrapping_mul(31).wrapping_add(u32::from(c)))
}

fn files() -> Option<(Setup, Setup, Setup)> {
    let h = |p: &str| text(&format!("out/resident/_unnamed/{:08x}.txt", hash_path(p)));
    Some((
        Setup::parse(&h(&file_of("Nemesis"))?),
        Setup::parse(&text("out/resident/gamelogic/nemesis/trucktemplate.params")?),
        Setup::parse(&h("gamelogic/tracks/nem_downtown/params/racesetupoverlay_a.params")?),
    ))
}

const STARTS: [f32; 8] = [50.0, 100.0, 150.0, 200.0, 250.0, 300.0, 350.0, 400.0];

/// The human drives `mph` and is wrecked for one second from `wreck_at` (seconds after the call) when given.
fn run(s: &mut Survival, dist: &mut f32, mph: f32, seconds: f32, wreck_at: Option<f32>) {
    let dt = 1.0f32 / 60.0;
    let mut t = 0.0f32;
    while t < seconds && !s.over() {
        t += dt;
        *dist += mph * 0.447_04 * dt;
        let wrecked = wreck_at.is_some_and(|w| t >= w && t < w + 1.0);
        s.update(&Frame { dt, distance: *dist, speed_mph: mph, state: if wrecked { rider::CRASHED_RACING } else { rider::ON_TRACK }, ..Frame::default() });
    }
}

#[test]
fn the_survival_files_give_the_documented_rules() {
    let Some((n, t, o)) = files() else { return };
    let s = Survival::new(&n, &t, 1777.0, 0.0, &STARTS).unwrap();
    assert_eq!((s.countdown.remaining, s.lives.lives, s.convoy.trucks.len()), (45.0, 1, 8));
    let c = TruckSpeedConfig::from_template(&t);
    assert_eq!((c.drive, c.slowdown, c.initial, c.per_level, c.max), (60.0, 0.6, 1.0, 0.075, 1.3));
    let tables = PlaceTables::from_overlay(&o).unwrap();
    assert_eq!((tables.episode2, tables.randomness, tables.scores[0][1], tables.scores[1][7]), (10, 2000.0, 110000.0, 25000.0));
    let aoe = Pool::from_template(&t, "1. AoE Pool");
    assert_eq!((aoe.initial_amount, aoe.maximum, aoe.fire_initial), (3, 6, 0.3));
    assert_eq!(Pool::from_template(&t, "4. Sudden Death - Death Pool").maximum, 16);
}

#[test]
fn without_overtakes_the_countdown_ends_in_sudden_death_and_a_wreck_ends_the_race() {
    let Some((n, t, _)) = files() else { return };
    let mut s = Survival::new(&n, &t, 1777.0, 0.0, &STARTS).unwrap();
    let mut d = 0.0;
    run(&mut s, &mut d, 30.0, 44.0, None);
    assert!(s.countdown.remaining > 0.0 && !s.lives.sudden_death);
    run(&mut s, &mut d, 30.0, 3.0, None);
    assert_eq!(s.countdown.remaining, 0.0);
    assert!(s.lives.sudden_death && s.sudden_death_at.is_some_and(|x| (44.9..45.3).contains(&x)), "{:?}", s.sudden_death_at);
    assert!(!s.over() && s.lives.lives == 1, "time out alone does not end the race");
    let mut w = s.clone();
    let before = w.clock;
    let mut dw = d;
    run(&mut w, &mut dw, 30.0, 10.0, Some(0.2));
    assert!(w.lives.out_of_lives && w.over());
    let wait = w.finished_at.unwrap() - before;
    assert!((1.4..1.7).contains(&wait), "{wait}");
}

#[test]
fn a_wreck_while_the_countdown_runs_costs_no_life() {
    let Some((n, t, _)) = files() else { return };
    let mut s = Survival::new(&n, &t, 1777.0, 0.0, &STARTS).unwrap();
    run(&mut s, &mut 0.0, 30.0, 10.0, Some(5.0));
    assert!(s.lives.lives == 1 && !s.lives.out_of_lives && !s.over());
}

#[test]
fn passing_the_convoy_pays_time_and_score_and_raises_the_level() {
    let Some((n, t, o)) = files() else { return };
    let mut s = Survival::new(&n, &t, 1777.0, 0.0, &STARTS).unwrap();
    run(&mut s, &mut 0.0, 90.0, 30.0, None);
    assert!(s.trucks_passed >= 8, "{}", s.trucks_passed);
    assert_eq!(s.level(), s.trucks_passed);
    assert!(s.points() > 5000 * 8, "{}", s.points());
    let aoe = Pool::from_template(&t, "1. AoE Pool");
    assert_eq!(aoe.number_to_throw(s.level()), 6);
    let tables = PlaceTables::from_overlay(&o).unwrap();
    let generated = tables.generate(4, || 0.5);
    assert_eq!(generated[1], 111000.0, "table 1 plus half the randomness, in hundreds");
    assert_eq!(place_of(1.0, &generated), 7);
    let out = s.outcome(&generated);
    assert_eq!(out.order.len(), 8);
}
