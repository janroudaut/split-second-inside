//! Checks against the extracted game data and the user's backed-up save; each test skips when its input is absent.
use ss_career::bin::{scramble, Tree};
use ss_career::data::{Catalog, DcbInfo, Season};
use ss_career::original::{import, Names};
use ss_career::{Career, EventKind, EventState};

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> Option<Vec<u8>> {
    std::fs::read(root().join(rel)).ok()
}

fn text(rel: &str) -> Option<String> {
    read(rel).map(|b| String::from_utf8_lossy(&b).into_owned())
}

#[test]
fn season_xml_has_the_documented_shape() {
    let Some(x) = text("out/resident/ui/logic/season.xml") else { return };
    let s = Season::parse(&x);
    assert_eq!(s.episodes.len(), 12);
    assert!(s.episodes.iter().all(|e| e.events.len() == 6));
    let count = |k: EventKind| s.episodes.iter().flat_map(|e| &e.events).filter(|v| v.kind == k).count();
    assert_eq!((count(EventKind::Qualifier), count(EventKind::Extra), count(EventKind::Championship)), (48, 12, 12));
    assert_eq!((s.initial_cars.len(), s.basic_cars.len(), s.elite_cars.len(), s.dlc_cars.len()), (3, 20, 4, 17));
    assert_eq!((s.thresholds.len(), s.credit_rewards.len(), s.point_rewards.len()), (12, 8, 8));
    assert_eq!(s.thresholds[11], 2850);
    assert_eq!(s.elite_cars[1].car, "Unique_01");
    assert_eq!(s.elite_cars[1].points, 64);
    assert_eq!(s.episodes[11].events[5].game_mode, "FinalChampRace");
}

#[test]
fn trackfiltration_and_dcb_files_parse() {
    if let Some(x) = text("out/resident/ui/logic/trackfiltration.xml") {
        let c = Catalog::parse(&x);
        assert_eq!((c.single_player.len(), c.multi_player.len(), c.split_screen.len(), c.modes.len()), (6, 3, 3, 6));
        assert_eq!(c.mode("QuickRace").unwrap().tracks.len(), 11);
    }
    if let Some(x) = text("out/resident/ui/logic/seasondcbinfo.params") {
        let d = DcbInfo::parse(&x);
        assert_eq!((d.per_episode.len(), d.min_vehicle_skill.len()), (12, 12));
        assert_eq!(d.per_episode[11], 0.6999999);
    }
}

#[test]
fn the_backed_up_save_decodes_and_re_encodes_byte_for_byte() {
    let Some(raw) = read("scratchpad/ref/saves_backup/Disney Interactive Studios/Split Second/_4a616e.sav") else { return };
    let tree = Tree::parse(&scramble(&raw)).unwrap();
    assert_eq!(scramble(&tree.encode()), raw);
    let cars: Vec<String> = text("out/resident/vehicles/vehicledatabase.xml").map(|x| x.split("ID=\"").skip(1).filter_map(|t| t.split('"').next()).map(str::to_string).collect()).unwrap_or_default();
    let cat = text("out/resident/ui/logic/trackfiltration.xml").map(|x| Catalog::parse(&x)).unwrap_or_default();
    let imp = import(&raw, &Names::from_catalog(&cat, &cars)).unwrap();
    assert!(imp.warnings.is_empty(), "{:?}", imp.warnings);
    let p = imp.profile;
    assert_eq!(p.name, "Jan");
    assert_eq!(p.episodes[0].play_order, 0);
    assert!(p.episodes[1..].iter().all(|e| e.play_order == -1));
    assert!(p.episodes.iter().all(|e| e.events.iter().all(|v| v.position == -1)));
    assert_eq!(p.palettes.len(), 84);
    assert_eq!(p.decals.len(), 100);
    if !cars.is_empty() {
        assert!(p.favourites[0].is_some());
    }
    let Some(x) = text("out/resident/ui/logic/season.xml") else { return };
    let c = Career::new(Season::parse(&x), p);
    assert_eq!(c.event_state(0, 0), EventState::Open);
    assert_eq!(c.event_state(0, 4), EventState::Locked);
    assert_eq!(c.event_state(1, 0), EventState::Locked);
    assert_eq!(c.unlocked_cars(), ["Musclecar_01", "Supercar_04", "Truck_03"]);
}
