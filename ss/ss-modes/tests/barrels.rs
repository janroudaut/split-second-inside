//! The barrels on the real `trucktemplate.params` (skipped without `out/resident`): counts per level, the order of a wave, the trigger, the launch.
use ss_modes::barrels::{launch, Barrel, Config, Release, ThrowIn, Thrower, BLUE, RED};
use ss_modes::Setup;

fn cfg() -> Option<Config> {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/resident/gamelogic/nemesis/trucktemplate.params");
    let t = std::fs::read(p).ok()?;
    Config::from_template(&Setup::parse(&String::from_utf8_lossy(&t)))
}

macro_rules! cfg_or_skip {
    () => {
        match cfg() {
            Some(c) => c,
            None => {
                eprintln!("out/resident absent: skipped");
                return;
            }
        }
    };
}

fn input(level: i32, sudden_death: bool, gap: f32) -> ThrowIn {
    ThrowIn { dt: 1.0 / 60.0, level, sudden_death, gained_since_sudden_death: sudden_death, gap_m: Some(gap), human_down: false, truck_pos: [0.0; 3], distance: gap }
}

#[test]
fn the_counts_per_level_follow_the_five_pools() {
    let c = cfg_or_skip!();
    let counts = |l: i32| c.pools.iter().map(|p| p.count.number_to_throw(l)).collect::<Vec<_>>();
    assert_eq!(counts(0), vec![3, 1, 0, 8, 0]);
    assert_eq!(counts(1), vec![4, 1, 0, 10, 0]);
    assert_eq!(counts(5), vec![6, 4, 0, 16, 0]);
    assert_eq!(counts(12), vec![6, 8, 0, 16, 0]);
    assert_eq!((c.pools[0].count.fire_interval(0, false), c.pools[1].count.fire_interval(9, false)), (0.3, 0.3));
    assert!((c.pools[0].count.fire_interval(12, false) - 0.2).abs() < 1e-6, "0.3 - 12 x 0.025 floors at 0.2");
}

fn wave(c: &Config, level: i32, seconds: f32) -> Vec<(f32, Release)> {
    let mut th = Thrower::new(c);
    let mut out = Vec::new();
    let mut t = 0.0;
    while t < seconds {
        if let Some(r) = th.step(c, &input(level, false, 100.0)) {
            out.push((t, r));
        }
        t += 1.0 / 60.0;
    }
    out
}

#[test]
fn a_wave_is_the_aoe_pool_then_the_death_pool_with_the_switch_waits_and_restarts() {
    let c = cfg_or_skip!();
    let r = wave(&c, 0, 14.0);
    let first: Vec<_> = r.iter().take(4).map(|(_, r)| (r.pool, r.k, r.n)).collect();
    assert_eq!(first, [(0, 0, 3), (0, 1, 3), (0, 2, 3), (1, 0, 1)]);
    let t: Vec<f32> = r.iter().map(|x| x.0).collect();
    assert!(t[0] > 5.0 && t[0] < 6.5, "5 s of Min Time Before Triggerable, the 0.5 s switch, the 0.3 s clock: {}", t[0]);
    assert!(t[3] - t[2] > 0.5 && t[3] - t[2] < 0.6, "the pool switch waits 0.5 s: {}", t[3] - t[2]);
    assert!(r.iter().filter(|(_, r)| r.pool == 0 && r.k == 0).count() >= 2, "a second wave follows the 2 s check timer");
    let heavy = wave(&c, 12, 10.0);
    assert_eq!(heavy.iter().take(14).filter(|(_, r)| r.pool == 0).count(), 6);
    assert_eq!(heavy.iter().take(14).filter(|(_, r)| r.pool == 1).count(), 8);
}

#[test]
fn the_target_zone_the_wreck_and_sudden_death_gate_the_throws() {
    let c = cfg_or_skip!();
    let mut th = Thrower::new(&c);
    let down = ThrowIn { human_down: true, dt: 1.0, ..input(0, false, 100.0) };
    for _ in 0..20 {
        assert!(th.step(&c, &down).is_none());
    }
    assert_eq!(th.timer, c.min_time);
    assert!(!Thrower::valid_target(&c, 50.0, false), "inside the 70 m zone");
    assert!(Thrower::valid_target(&c, 100.0, false));
    assert!(!Thrower::valid_target(&c, 200.0, false) && Thrower::valid_target(&c, 200.0, true), "175 m, 300 m in sudden death");
    assert!(!Thrower::valid_target(&c, -20.0, false), "a human ahead of the truck is no target");
    let mut th = Thrower::new(&c);
    let mut pools = Vec::new();
    for _ in 0..1800 {
        pools.extend(th.step(&c, &input(3, true, 120.0)).map(|r| r.pool));
    }
    assert!(pools.iter().all(|&p| p == 2 || p == 3) && pools.contains(&3), "{pools:?}");
}

#[test]
fn the_launch_goes_back_along_the_road_and_a_touch_ends_the_fuse() {
    let c = cfg_or_skip!();
    let mut r = |x: f32| x * 0.5;
    let blue = launch(&c.pools[0], Release { pool: 0, k: 1, n: 3 }, [0.0, 0.0, 1.0], [0.0, 0.0, 1.0], 150.0, &mut r);
    let a = -0.2f32 * 1.2;
    assert!((blue.velocity[2] - (35.0 * a.cos() - 50.0)).abs() < 1e-3 && (blue.velocity[0] - 35.0 * a.sin()).abs() < 1e-3, "the fan turns the forward axis: {:?}", blue.velocity);
    assert!((blue.fuse.unwrap() - (2.0 + 1.5)).abs() < 1e-6);
    let red = launch(&c.pools[1], Release { pool: 1, k: 0, n: 1 }, [0.0, 0.0, 1.0], [0.0, 0.0, 1.0], 0.0, &mut r);
    let a = -(1.0f32 / 3.0);
    assert!((red.velocity[2] - (35.0 * a.cos() - 20.0)).abs() < 1e-3, "{:?}", red.velocity);
    assert_eq!(red.fuse, Some(6.5));
    let mut b = Barrel::new(1, red.fuse);
    b.touch(&c.pools[1]);
    assert!(!b.step(0.05) && b.step(0.05), "0.07 s after a touch");
    assert!(c.pools[1].instant_kill && !c.pools[0].instant_kill);
    assert_eq!((ss_modes::barrels::Blast::of(&c.pools[1]), ss_modes::barrels::Blast::of(&c.pools[0])), (RED, BLUE));
}
