//! The local leaderboard cache against the extracted data and a COPY (in memory) of the user's backed-up save; each test skips when its input is
//! absent. The real save in Documents is never opened.
use ss_career::bin::{scramble, Tree};
use ss_career::original::{import, Names};
use ss_career::records::{self, board_name, export, time_score, Boards};
use ss_career::{Career, Profile, Season};

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn text(rel: &str) -> Option<String> {
    std::fs::read(root().join(rel)).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

fn boards() -> Option<Boards> {
    text("out/resident/ui/network/leaderboard_def.xml").map(|x| Boards::parse(&x))
}

#[test]
fn the_definitions_list_forty_boards_that_the_season_tracks_can_reach() {
    let Some(b) = boards() else { return };
    assert_eq!(b.0.len(), 40);
    assert_eq!(b.0[0], "AIRPORT_TEST_03_A_QUICKRACE");
    assert_eq!(b.find(&board_name("Downtown", "B", "TimeTrial")), Some("DOWNTOWN_B_TIMETRIAL"));
    assert_eq!(b.find(&board_name("docks", "D", "TimeTrial")), None);
    assert_eq!(b.find(&board_name("downtown", "A", "Elimination")), None);
}

#[test]
fn the_save_copy_round_trips_with_records_in_it() {
    let Some(raw) = std::fs::read(root().join("scratchpad/ref/saves_backup/Disney Interactive Studios/Split Second/_4a616e.sav")).ok() else { return };
    let Some(b) = boards() else { return };
    let imp = import(&raw, &Names::default()).unwrap();
    assert!(imp.warnings.is_empty(), "{:?}", imp.warnings);
    assert_eq!(imp.profile.records.used(), 0);
    assert_eq!(export(&raw, &imp.profile.records).unwrap(), raw, "an empty table leaves the file byte for byte");

    let mut p = imp.profile;
    let name = board_name("downtown", "A", "QuickRace");
    assert_eq!(p.records.update(&b, &name, time_score(8_765)), Some(0));
    assert_eq!(p.records.update(&b, "NEM_STORM_A_NEMESIS", records::points_score(123_456)), Some(1));
    p.records.slots[40] = (0x9 << 32 | 0x55, 7);
    let copy = export(&raw, &p.records).unwrap();
    assert_eq!(copy.len(), raw.len());
    let changed = raw.iter().zip(&copy).filter(|(a, b)| a != b).count();
    assert!((1..=24).contains(&changed), "{changed} bytes differ");

    let again = import(&copy, &Names::default()).unwrap();
    assert!(again.warnings.is_empty());
    assert_eq!(again.profile.records, p.records);
    assert_eq!(again.profile.records.best(&b, &name), Some(time_score(8_765)));
    assert_eq!(Tree::parse(&scramble(&copy)).unwrap().encode(), scramble(&copy));

    let (q, warn) = Profile::parse(&again.profile.to_text());
    assert!(warn.is_empty(), "{warn:?}");
    assert_eq!(q.records, p.records);
    assert_eq!(export(&copy, &Default::default()).unwrap(), raw, "clearing the table gives the original bytes back");
}

#[test]
fn a_career_records_a_quick_race_and_keeps_the_best() {
    let (Some(b), Some(x)) = (boards(), text("out/resident/ui/logic/season.xml")) else { return };
    let mut c = Career::new(Season::parse(&x), Profile::default());
    let name = board_name("docks", "A", "QuickRace");
    assert_eq!(c.record_board(&b, &name, time_score(9_000)), Some(0));
    assert_eq!(c.record_board(&b, &name, time_score(9_100)), Some(0));
    assert_eq!(c.profile.records.best(&b, &name), Some(time_score(9_000)));
}

#[test]
fn matches_the_executable_rows() {
    let Ok(t) = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../specs/data/career-records-golden.tsv")) else { panic!("golden file missing") };
    let (mut hashes, mut updates) = (0, 0);
    for l in t.lines() {
        let (i, o) = l.split_once(" => ").unwrap();
        if let Some(name) = i.strip_prefix("hash name=") {
            assert_eq!(format!("h={:08x}", records::key_hash(name)), o, "{name}");
            hashes += 1;
            continue;
        }
        let field = |k: &str| i.split(&format!(" {k}=")).nth(1).unwrap().split(' ').next().unwrap();
        let b = Boards(i.strip_prefix("update boards=").unwrap().split(' ').next().unwrap().split(',').map(str::to_string).collect());
        let mut r = records::Records::default();
        for c in field("table").split(',').filter(|c| *c != "-") {
            let p: Vec<&str> = c.split(':').collect();
            r.slots[p[0].parse::<usize>().unwrap()] = (u64::from_str_radix(p[1], 16).unwrap(), u64::from_str_radix(p[2], 16).unwrap());
        }
        r.update(&b, field("name"), u64::from_str_radix(field("score"), 16).unwrap());
        let got: Vec<String> = r.slots.iter().enumerate().filter(|(_, s)| s.1 != 0 || s.0 as u32 != 0).map(|(n, s)| format!("{n}:{:x}:{:x}", s.0, s.1)).collect();
        assert_eq!(format!("table={}", if got.is_empty() { "-".into() } else { got.join(",") }), o, "{l}");
        updates += 1;
    }
    assert_eq!((hashes, updates), (47, 164));
}
