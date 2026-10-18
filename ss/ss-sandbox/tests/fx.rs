//! Particle classes and the car effects against the game data (docs/48; skipped without the game folder).
mod common;
use ss_assets::ark::ArkSource;
use ss_game::{DisplayHost, DisplayLoop, DisplayRate};
use ss_particles::class::{Env, Params};
use ss_particles::data::{self, FieldType, Layout};
use ss_sandbox::fx::{class_files, Fx};
use ss_sandbox::replay::{run, Script};
use ss_sandbox::{Archives, Options, Sim};

fn all_class_files(data_dir: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = class_files(&common::resident(data_dir)).into_iter().map(|d| ("resident".to_owned(), d)).collect();
    for (name, main, _, _) in common::levels(data_dir) {
        out.extend(class_files(&main).into_iter().map(|d| (name.clone(), d)));
    }
    out
}

#[test]
fn class_files_are_found_by_header_and_fields_fit_their_declared_ranges() {
    let data_dir = data_or_skip!();
    let files = all_class_files(&data_dir);
    let table = data::fields();
    let (mut records, mut checked, mut bad) = (0usize, 0usize, Vec::new());
    let (mut vehicle_files, mut std_files) = (0, 0);
    for (src, d) in &files {
        let f = data::parse(d).expect("a class file");
        match f.layout {
            Layout::Vehicle => vehicle_files += 1,
            Layout::Standard => std_files += 1,
        }
        for rec in &f.records {
            records += 1;
            for fl in &table {
                let Some(o) = f.layout.shift(fl.offset) else { continue };
                checked += 1;
                let ok = match fl.ty {
                    FieldType::Float => {
                        let v = f32::from_le_bytes(rec[o..o + 4].try_into().unwrap());
                        let editor_slider = fl.name.starts_with("LFO_") && fl.name.ends_with("_Rate");
                        v.is_finite() && (editor_slider || (v >= fl.min - 1e-4 && v <= fl.max + 1e-4) || (fl.min == f32::MIN))
                    }
                    FieldType::Enum => (u32::from_le_bytes(rec[o..o + 4].try_into().unwrap()) as usize) < fl.labels.len(),
                    FieldType::Bool => rec[o] <= 1,
                    FieldType::Int => true,
                };
                if !ok {
                    bad.push(format!("{src}/{} {}", data::record_name(f.layout, rec), fl.name));
                }
            }
        }
    }
    println!("FIG particles.class_files={} vehicle={vehicle_files} standard={std_files} records={records} fields_checked={checked} out_of_range={}", files.len(), bad.len());
    // the ranges are the editor's sliders: three distance / softness settings of three graveyard classes were authored outside them
    let stray = bad.iter().filter(|b| !b.starts_with("graveyard/") || !["FarClipDistance", "FadeInDistance", "SoftScale"].iter().any(|n| b.ends_with(n))).count();
    assert_eq!(stray, 0, "{:?}", &bad[..bad.len().min(10)]);
    assert!(bad.len() <= 12, "{}", bad.len());
    assert_eq!(vehicle_files, 1);
    assert!(std_files >= 11 && records > 1000);
}

#[test]
fn envelope_times_are_ordered_except_for_steps() {
    let data_dir = data_or_skip!();
    let (mut n, mut bad) = (0usize, Vec::new());
    let mut check = |nm: &str, e: &Env| {
        n += 1;
        if !(e.attack <= e.hold_t + 1e-6 && e.hold_t <= e.decay + 1e-6) {
            bad.push(format!("{nm} {e:?}"));
        }
    };
    for (_, d) in all_class_files(&data_dir) {
        let f = data::parse(&d).unwrap();
        for p in Params::all(&f) {
            for e in p.size_env.iter().chain([&p.rot_env, &p.alpha_env, &p.emissivity_env, &p.tint_env]).chain(p.color_env.iter().take(1)) {
                check(&p.name, e);
            }
            for m in &p.modulation {
                check(&p.name, &m.env);
            }
        }
    }
    println!("FIG particles.envelopes_checked={n} unordered={}", bad.len());
    for b in bad.iter().take(6) {
        println!("unordered {b}");
    }
    assert!(bad.len() * 100 <= n, "{} of {n}: {:?}", bad.len(), &bad[..bad.len().min(5)]);
}

#[test]
fn the_vehicle_classes_are_the_29_of_the_controller_template() {
    let data_dir = data_or_skip!();
    let res = common::resident(&data_dir);
    let file = class_files(&res).into_iter().find(|d| data::parse(d).is_some_and(|f| f.kind == 2)).unwrap();
    let f = data::parse(&file).unwrap();
    let names: Vec<String> = f.records.iter().map(|r| data::record_name(f.layout, r)).collect();
    assert_eq!(names.len(), 29);
    for want in ["SMOKE_SLIDE", "SMOKE_SPIN", "SAND_SLIDE", "CRASH_SPARKS_S", "CRASH_SPARKS_L", "WATER_SPLASH", "slip_stream"] {
        assert!(names.iter().any(|n| n == want), "{want}");
    }
    let smoke = Params::all(&f).into_iter().find(|p| p.name == "SMOKE_SLIDE").unwrap();
    assert!((smoke.life - 0.5).abs() < 1e-6 && (smoke.rate - 50.0).abs() < 1e-6);
    assert_eq!(smoke.modulation.first().map(|m| (m.src, m.dst)), Some((3, 2)), "wheel slide modulates the rate");
}

fn archives_for<'a>(res: &'a common::FileArk, l: &'a (String, common::FileArk, common::FileArk, common::FileArk)) -> Archives<'a> {
    Archives { resident: res as &dyn ArkSource, main: &l.1, statics: &l.2, stream: &l.3 }
}

struct Host<'a> {
    sim: &'a mut Sim,
    fx: &'a mut Fx,
    script: &'a Script,
    limit: u64,
}

impl DisplayHost for Host<'_> {
    fn sleep_ms(&mut self, _: u32) {}
    fn pump(&mut self) {}
    fn update(&mut self, ticks: u32) {
        for _ in 0..ticks {
            if self.sim.ticks >= self.limit {
                return;
            }
            let c = self.script.at(self.sim.ticks);
            let t = self.sim.tick_with(&c, Default::default());
            self.fx.tick(self.sim, &t);
        }
    }
    fn render(&mut self, _: f32) {}
}

fn digest(rate: DisplayRate, hz: f32, ticks: u64) -> Option<(u64, usize, usize)> {
    let data_dir = common::game_data()?;
    let res = common::resident(&data_dir);
    let levels = common::levels(&data_dir);
    let l = levels.iter().find(|l| l.0 == "downtown")?;
    let a = archives_for(&res, l);
    let o = Options::default();
    let mut sim = Sim::new(&a, &o).unwrap();
    let mut fx = Fx::new(&a, &o, &mut sim).expect("vehicle class file");
    let script = Script::first_lap();
    let mut host = Host { sim: &mut sim, fx: &mut fx, script: &script, limit: ticks };
    let mut lp = DisplayLoop::new(rate);
    while host.sim.ticks < ticks {
        lp.frame(1.0 / hz, ss_game::clock::TICK_RATE_MAX, &mut host);
    }
    let sprites = fx.sprites([0.0, 0.0, 0.0]);
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for s in &sprites {
        for v in s.pos.iter().chain(&s.size).chain(&s.color).chain([&s.alpha, &s.rot]) {
            h = (h ^ u64::from(v.to_bits())).wrapping_mul(0x100_0000_01b3);
        }
    }
    Some((h, sprites.len(), fx.sys.len()))
}

#[test]
fn the_particles_do_not_depend_on_the_display_rate() {
    let Some(base) = digest(DisplayRate::Hz60, 60.0, 400) else { return eprintln!("game data absent: skipped") };
    println!("FIG particles.live_after_400_ticks={} digest={:#x}", base.1, base.0);
    assert!(base.1 > 0, "the launch smokes the tyres");
    for (rate, hz) in [(DisplayRate::Hz30, 30.0), (DisplayRate::Hz60, 144.0), (DisplayRate::Hz240, 240.0), (DisplayRate::Uncapped, 1000.0)] {
        assert_eq!(base, digest(rate, hz, 400).unwrap(), "{rate:?} at {hz} Hz");
    }
}

#[test]
fn the_contact_tap_does_not_change_the_replay() {
    let data_dir = data_or_skip!();
    let res = common::resident(&data_dir);
    let levels = common::levels(&data_dir);
    let l = levels.iter().find(|l| l.0 == "downtown").unwrap();
    let a = archives_for(&res, l);
    let o = Options::default();
    let mut plain = Sim::new(&a, &o).unwrap();
    let base = run(&mut plain, &Script::first_lap(), 600, DisplayRate::Hz60, 60.0);
    let mut tapped = Sim::new(&a, &o).unwrap();
    let _fx = Fx::new(&a, &o, &mut tapped).unwrap();
    assert_eq!(base, run(&mut tapped, &Script::first_lap(), 600, DisplayRate::Hz60, 60.0));
}

#[test]
fn timeline_particle_entries_resolve_to_classes_by_name() {
    use ss_level::description::{LevelArchives, LevelDescription};
    let data_dir = data_or_skip!();
    let pp: Vec<common::FileArk> = common::all_arks(&data_dir).into_iter().filter(|a| a.name().ends_with("powerplays.ark")).collect();
    let res = common::resident(&data_dir);
    let mut per_kind = std::collections::BTreeMap::<i32, (usize, usize)>::new();
    for (name, main, _st, stream) in common::levels(&data_dir) {
        let classes: std::collections::HashSet<String> = class_files(&main).iter().filter_map(|d| data::parse(d)).filter(|f| f.kind == 3).flat_map(|f| f.records.iter().map(|r| data::record_name(f.layout, r).to_ascii_lowercase()).collect::<Vec<_>>()).collect();
        let a = LevelArchives { name: &name, main: &main, stream: &stream, powerplays: pp.iter().map(|x| x as &dyn ArkSource).collect(), resident: Some(&res) };
        for st in &LevelDescription::build(&a).subtracks {
            for (_, tl) in &st.timelines {
                for e in tl.effects.iter().filter(|e| matches!(e.kind, 0 | 1 | 3 | 14 | 15)) {
                    let base = e.name.rsplit(['\\', '/']).next().unwrap().trim_end_matches(".cat").to_ascii_lowercase();
                    let c = per_kind.entry(e.kind).or_default();
                    c.0 += 1;
                    c.1 += classes.contains(&base) as usize;
                }
            }
        }
    }
    for (k, (n, r)) in &per_kind {
        println!("FIG particles.entries.type{k}={n} in_standard_classes={r}");
    }
    let (n0, r0) = per_kind[&0];
    assert!(n0 > 5000 && r0 * 100 >= n0 * 85, "standard entries {r0} of {n0}");
}
