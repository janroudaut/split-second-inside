//! The screens' pure logic against the interpreter rows of `tools/career/golden_e41.py` and the real season data (each test skips without its input).
use ss_career::data::Season;
use ss_career::screens::{precedes, update_player_row, Kind, ModeWord, Objective, PreRow};
use ss_career::{Career, Profile};

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn golden(prefix: &str) -> Vec<String> {
    let t = std::fs::read_to_string(root().join("specs/data/career-screens-golden.tsv")).expect("golden file");
    t.lines().filter(|l| l.starts_with(prefix)).map(String::from).collect()
}

fn kind(c: &str) -> Kind {
    match c {
        "t" => Kind::Time,
        "s" => Kind::Score,
        _ => Kind::None,
    }
}

fn row(spec: &str) -> PreRow {
    let f: Vec<&str> = spec.split(':').collect();
    PreRow::new("x", f[0] == "0", kind(f[1]), u64::from_str_radix(f[2], 16).unwrap())
}

#[test]
fn the_mode_words_agree_with_the_interpreter() {
    let rows = golden("word ");
    assert!(rows.len() >= 16);
    for l in rows {
        let (name, w) = l.strip_prefix("word name=").unwrap().split_once(" => w=").unwrap();
        assert_eq!(ModeWord::from_game_mode(name) as u32, w.parse::<u32>().unwrap(), "{name}");
    }
}

#[test]
fn the_row_comparator_agrees_with_the_interpreter() {
    let rows = golden("less ");
    assert_eq!(rows.len(), 300);
    for l in rows {
        let f: Vec<&str> = l.split(' ').collect();
        let (a, b) = (f[1].strip_prefix("a=").unwrap(), f[2].strip_prefix("b=").unwrap());
        let idx = |s: &str| s.rsplit(':').next().unwrap().parse::<usize>().unwrap();
        let want = f[4] == "1";
        let ((ra, rb), (ia, ib)) = ((row(a), row(b)), (idx(a), idx(b)));
        assert_eq!(precedes((ia, &ra), (ib, &rb)), want, "{l}");
    }
}

#[test]
fn the_player_row_update_agrees_with_the_interpreter() {
    let rows = golden("update ");
    assert_eq!(rows.len(), 300);
    for l in rows {
        let (head, after) = l.split_once(" => rows=").unwrap();
        let word: u32 = head.split("word=").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
        let before = head.split("rows=").nth(1).unwrap().split(' ').next().unwrap();
        let result = u64::from_str_radix(head.rsplit("result=").next().unwrap(), 16).unwrap();
        let mode = [ModeWord::Race, ModeWord::TimeTrial, ModeWord::Elimination, ModeWord::AirStrike, ModeWord::AirRevenge, ModeWord::Survival, ModeWord::SurvivalSplit, ModeWord::Weekly, ModeWord::Other][word as usize];
        let mut t: Vec<PreRow> = before.split(',').map(row).collect();
        update_player_row(&mut t, mode, result);
        let me = t.iter().find(|r| r.player).unwrap();
        let want = after.split(',').map(row).find(|r| r.player).unwrap();
        assert_eq!((me.kind, me.value), (want.kind, want.value), "{l}");
    }
}

#[test]
fn the_credits_to_the_next_threshold_agree_with_the_interpreter() {
    let rows = golden("threshold ");
    assert_eq!(rows.len(), 80);
    for l in rows {
        let (head, want) = l.split_once(" => ").unwrap();
        let credits: i32 = head.split("credits=").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
        let thr: Vec<i32> = head.rsplit("thresholds=").next().unwrap().split(',').map(|x| x.parse().unwrap()).collect();
        let next = thr.iter().find(|&&t| credits < t).map_or(-1, |t| t - credits);
        assert_eq!(next, want.parse::<i32>().unwrap(), "{l}");
    }
}

fn season() -> Option<Season> {
    Some(Season::parse(&std::fs::read_to_string(root().join("out/resident/ui/logic/season.xml")).ok()?))
}

#[test]
fn a_fresh_profile_shows_the_first_car_as_the_goal_of_the_first_event() {
    let Some(s) = season() else { return };
    let c = Career::new(s, Profile::named("T"));
    assert_eq!(c.credits_to_next_threshold(), 150);
    let next = c.next_car().unwrap();
    assert_eq!((next.credits, c.all_cars_unlocked()), (100, false));
    let credits = c.season.credit_rewards.clone();
    assert_eq!(credits.len(), 8);
    // the lowest place that pays the 100 credits of the first car is the first one for which the reward is at least 100
    let want = (0..8).rev().find(|&p| credits[p] >= 100).map(|p| (p != 0).then_some(p));
    let got = match c.objective(0, 0) {
        Objective::Car { place, car } => {
            assert_eq!(car, next.car);
            Some(place)
        }
        _ => None,
    };
    assert_eq!(got, want);
    assert_eq!(c.objective(0, 5), Objective::Championship);
    assert_eq!(c.objective(11, 5), Objective::SeasonFinal);
}

#[test]
fn every_threshold_of_the_real_season_opens_the_next_car_in_order() {
    let Some(s) = season() else { return };
    let basics: Vec<(String, i32)> = s.basic_cars.iter().map(|c| (c.car.clone(), c.credits)).collect();
    assert_eq!(basics.len(), 20);
    let mut c = Career::new(s, Profile::named("T"));
    // Stat events do not matter here: pay credits through the qualifiers of each episode in order, checking the next car after every step.
    let mut seen = Vec::new();
    for ep in 0..12 {
        for ev in 0..4 {
            if !c.episode_open(ep) {
                break;
            }
            c.record_result(ep, ev, 0, -1, 100.0, [0; 7]);
            let credits = c.total_credits();
            let want = basics.iter().find(|b| b.1 > credits);
            assert_eq!(c.next_car().map(|n| (n.car, n.credits)), want.cloned(), "after {credits} credits");
            seen.push(credits);
        }
        c.record_result(ep, 5, 0, -1, 100.0, [0; 7]);
        c.record_championship(ep, &[0, 1, 2, 3, 4, 5, 6, 7]);
    }
    assert!(seen.len() >= 8, "{seen:?}");
}
