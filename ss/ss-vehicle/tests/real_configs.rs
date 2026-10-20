//! Loads every `/Vehicles/Config/<car>` text file extracted from the game archives into `VehicleSettings`.
//! Skipped when `out/` (the extraction) is absent.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use ss_vehicle::params::missing;
use ss_vehicle::{Params, VehicleSettings};

struct File {
    groups: HashMap<String, Vec<(String, String)>>,
}

fn strip(key: &str) -> &str {
    match key.split_once(';') {
        Some((n, rest)) if n.len() == 3 && n.bytes().all(|b| b.is_ascii_digit()) => rest,
        _ => key,
    }
}

impl File {
    fn parse(text: &str) -> Option<File> {
        if !text.starts_with("!directory: /Vehicles/Config") {
            return None;
        }
        let mut groups: HashMap<String, Vec<(String, String)>> = HashMap::new();
        let mut cur = String::new();
        for line in text.lines() {
            if let Some(path) = line.strip_prefix("/Vehicles/Config/") {
                let path = path.strip_suffix(':').unwrap_or(path);
                cur = path.split_once('/').map(|x| x.1).unwrap_or("").to_string();
            } else if let Some(rest) = line.strip_prefix("\t'") {
                let (key, rest) = rest.split_once("' = ")?;
                let value = rest.rsplit_once(" (").map_or(rest.trim_end_matches(';'), |x| x.0);
                groups.entry(cur.clone()).or_default().push((key.to_string(), value.to_string()));
            }
        }
        Some(File { groups })
    }

    fn find(&self, group: &str, name: &str) -> Option<&str> {
        let list = self.groups.get(group)?;
        let exact = strip(name) != name;
        list.iter().find(|(k, _)| if exact { k == name } else { strip(k) == name }).map(|(_, v)| v.as_str())
    }
}

fn number(v: &str) -> Option<f32> {
    match v {
        "true" => Some(1.0),
        "false" => Some(0.0),
        _ => v.parse().ok(),
    }
}

impl Params for File {
    fn float(&self, group: &str, name: &str) -> Option<f32> {
        number(self.find(group, name)?)
    }
    fn array(&self, group: &str, name: &str) -> Option<Vec<f32>> {
        let v = self.find(group, name)?.trim().strip_prefix('[')?.strip_suffix(']')?;
        v.split_whitespace().map(|t| t.parse().ok()).collect()
    }
    fn vec3(&self, group: &str, stem: &str) -> Option<[f32; 3]> {
        Some([self.float(group, &format!("{stem}.x"))?, self.float(group, &format!("{stem}.y"))?, self.float(group, &format!("{stem}.z"))?])
    }
    fn materials(&self, name: &str) -> Option<[f32; 12]> {
        let mut out = [0.0; 12];
        for (slot, o) in out.iter_mut().enumerate() {
            *o = self.float(&format!("HandlingModifiers/SurfaceMaterials/{}", ss_vehicle::params::surface_section(slot)), name)?;
        }
        Some(out)
    }
}

fn config_files() -> Vec<(PathBuf, File)> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            // out/preview and out/viewer hold copies of extracted files
            if p.is_dir() && p.parent().is_some_and(|q| q.ends_with("out")) && matches!(p.file_name().and_then(|n| n.to_str()), Some("preview" | "viewer")) {
                continue;
            }
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "txt") {
                out.push(p);
            }
        }
    }
    let mut all = Vec::new();
    walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out"), &mut all);
    all.sort();
    all.into_iter()
        .filter_map(|p| {
            let bytes = std::fs::read(&p).ok()?;
            let text = String::from_utf8_lossy(&bytes);
            File::parse(&text).map(|f| (p, f))
        })
        .collect()
}

#[test]
fn all_71_car_configs_load() {
    let files = config_files();
    if files.is_empty() {
        eprintln!("skipped: no extracted /Vehicles/Config files under out/");
        return;
    }
    // 71 vehicle configuration files [obs] (check_vehicle_configs.py)
    assert_eq!(files.len(), 71);
    let (mut worst, mut complete) = (0, 0);
    for (_, f) in &files {
        let miss = missing(f);
        worst = worst.max(miss.len());
        complete += usize::from(miss.is_empty());
        let s = VehicleSettings::load(f);
        assert!(!s.brake.braking_vs_speed.samples().is_empty() || miss.iter().any(|e| e.name.ends_with("BrakingVsSpeed")));
    }
    // 54 of the 71 files carry all 227 registered settings; the thinnest (the `Default`-like files) lack up to 137
    assert_eq!(complete, 54);
    assert!(worst <= 137, "worst file misses {worst} registered settings");
}

#[test]
fn musclecar_12_brake_matches_the_file() {
    let files = config_files();
    let Some((_, f)) = files.iter().find(|(p, _)| p.ends_with("resident/_unnamed/be57bff7.txt")) else {
        eprintln!("skipped: Musclecar_12 file absent");
        return;
    };
    let s = VehicleSettings::load(f);
    // Brake section of Musclecar_12: BrakingVsSpeed [1.0 0.9473684 0.8947369 0.8421053 0.7894738], x max 140, scale 150
    assert_eq!(s.brake.braking_vs_speed.samples().len(), 5);
    assert!((s.brake.braking_vs_speed.eval(52.5) - 138.1579).abs() < 1e-3);
    assert_eq!(s.brake.front_axle_brake_percent, 0.1);
    assert_eq!(s.brake.hand_brake_accel, 250.0);
    // Chassis COM 0.0 0.2 0.2; HardPoint of the front axle 0.8 0.808 1.36
    assert_eq!(s.chassis.com, [0.0, 0.2, 0.2]);
    assert_eq!(s.suspension.front_axle_hard_point, [0.8, 0.808, 1.36]);
    assert_eq!(s.suspension.rear_axle_hard_point[2], -1.36);
}
