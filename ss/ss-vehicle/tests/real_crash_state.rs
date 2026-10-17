//! Loads `Vehicles/CrashState/Generic.params` (hash 59d7379a, extracted under `out/`) into `CrashConfig`. Skipped when absent.

use std::collections::HashMap;
use std::path::PathBuf;

use ss_vehicle::crash_state::{CrashConfig, CrashParams};

pub struct Text(HashMap<(String, String), f32>);

impl Text {
    pub fn parse(text: &str) -> Text {
        let mut m = HashMap::new();
        let mut group = String::new();
        for line in text.lines() {
            if let Some(p) = line.strip_prefix("/Vehicles/CrashState/Config/Generic/") {
                group = p.trim_end_matches(':').to_string();
            } else if let Some(rest) = line.strip_prefix('\t') {
                let (key, val) = rest.split_once(" = ").unwrap();
                let key = key.trim_matches('\'');
                let val = val.split(" (").next().unwrap().trim_end_matches(';');
                let v = match val {
                    "true" => 1.0,
                    "false" => 0.0,
                    s => s.parse().unwrap(),
                };
                m.insert((group.clone(), key.to_string()), v);
            }
        }
        Text(m)
    }
}

impl CrashParams for Text {
    fn value(&self, group: &str, name: &str) -> Option<f32> {
        self.0.get(&(group.to_string(), name.to_string())).copied()
    }
}

pub fn file() -> Option<Text> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/resident/_unnamed/59d7379a.txt");
    Some(Text::parse(&std::fs::read_to_string(root).ok()?))
}

#[test]
fn every_registered_setting_is_in_the_file() {
    let Some(t) = file() else { return };
    let (c, missing) = CrashConfig::load(&t);
    assert!(missing.is_empty(), "{:?}", missing.iter().map(|e| (e.group, e.name)).take(5).collect::<Vec<_>>());
    // Simple, Friction ramp: initial / final / hold / change (record 0 + 0x60)
    let fr = c.ramp(CrashConfig::record(0) + 0x60);
    assert!(fr.initial >= 0.0 && fr.initial <= 1.0 && fr.hold >= 0.0);
    // weights of the Human table, kind Simple: Simple column
    assert!((0.0..=1.0).contains(&c.f(0)));
}
