//! Tests on the 136 shipped movies (`out/resident/**/*.gfx`); they skip when the extraction is absent.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use ss_gfx_formats::{Coverage, GfxFile};
use ss_gfx_vm::{Arg, Recorder, Vm, scenario};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).canonicalize().unwrap()
}

fn resident() -> PathBuf {
    root().join("../../out/resident")
}

fn movies() -> Vec<(PathBuf, GfxFile)> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "gfx") {
                out.push(p);
            }
        }
    }
    let mut paths = Vec::new();
    walk(&resident(), &mut paths);
    paths.sort();
    paths.into_iter().map(|p| (p.clone(), GfxFile::parse(&std::fs::read(&p).unwrap()).unwrap())).collect()
}

fn golden_dir() -> PathBuf {
    root().join("tests/golden")
}

/// `UPDATE_GOLDEN=1 cargo test -p ss-gfx-vm` rewrites the expected files.
fn check_golden(path: &Path, got: &str) {
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(path, got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(path).unwrap_or_else(|_| panic!("{} missing: run with UPDATE_GOLDEN=1", path.display()));
    assert_eq!(got, want, "{} differs", path.display());
}

/// Diagnostics that mean the VM failed, as opposed to the movie referring to something its container provides.
fn is_vm_failure(d: &str) -> bool {
    ["script error", "unsupported opcode", "step budget", "call depth", "is not implemented", "outside the pool"].iter().any(|k| d.contains(k))
}

#[test]
fn every_movie_runs_without_vm_failures() {
    let m = movies();
    if m.is_empty() {
        return;
    }
    assert_eq!(m.len(), 136);
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for (p, f) in &m {
        let mut vm = Vm::new(Recorder::default());
        vm.load(f);
        for _ in 0..200 {
            vm.tick();
        }
        for d in &vm.diag {
            assert!(!is_vm_failure(d), "{}: {d}", p.display());
            *kinds.entry(format!("{}: {d}", p.file_name().unwrap().to_string_lossy())).or_default() += 1;
        }
    }
    let got: String = kinds.iter().map(|(k, n)| format!("{k} x{n}\n")).collect();
    check_golden(&golden_dir().join("residual.txt"), &got);
}

/// The typed commands the movies define as functions can be called with their argument count; the 49 opcodes are reached.
#[test]
fn typed_commands_can_be_invoked_and_opcodes_reached() {
    let m = movies();
    let tsv = root().join("../../specs/data/gfx_commands.tsv");
    let Ok(tsv) = std::fs::read_to_string(tsv) else { return };
    if m.is_empty() {
        return;
    }
    let cmds: BTreeMap<String, usize> = tsv
        .lines()
        .filter(|l| !l.starts_with('#'))
        .skip(1)
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            let name = *c.get(1)?;
            if name.is_empty() {
                return None;
            }
            Some((name.to_string(), c.get(2)?.parse().ok()?))
        })
        .collect();
    let (mut called, mut nested, mut hits) = (BTreeSet::new(), BTreeSet::new(), vec![0u64; 256]);
    let mut used = BTreeSet::new();
    for (p, f) in &m {
        let mut cov = Coverage::default();
        cov.add(f);
        let mut vm = Vm::new(Recorder::default());
        cov.opcodes.keys().for_each(|c| {
            used.insert(*c);
        });
        vm.load(f);
        for _ in 0..100 {
            vm.tick();
        }
        for (name, nargs) in cmds.iter().filter(|(n, _)| cov.function_names.contains_key(n.rsplit('.').next().unwrap())) {
            let args: Vec<Arg> = (0..*nargs).map(|i| if i % 2 == 0 { Arg::Num(1.0) } else { Arg::str("x") }).collect();
            match vm.invoke(name, &args) {
                Ok(_) => {
                    called.insert(name.clone());
                }
                Err(e) if e.0.starts_with("no function") => {
                    nested.insert((p.file_name().unwrap().to_string_lossy().to_string(), name.clone()));
                }
                Err(e) => panic!("{}: {name}: {e}", p.display()),
            }
            for _ in 0..3 {
                vm.tick();
            }
        }
        for (h, n) in hits.iter_mut().zip(vm.opcode_hits()) {
            *h += n;
        }
        assert!(!vm.diag.iter().any(|d| is_vm_failure(d)), "{}: {:?}", p.display(), vm.diag.iter().find(|d| is_vm_failure(d)));
    }
    assert_eq!(nested.into_iter().collect::<Vec<_>>(), [("fe_ingameeventselect2.gfx".to_string(), "SetCar".to_string())], "commands defined below _root");
    assert_eq!(used.len(), 50, "49 opcodes and End");
    let missed: Vec<&str> = used.iter().filter(|c| hits[**c as usize] == 0).map(|c| ss_gfx_formats::mnemonic(*c).unwrap()).collect();
    assert_eq!(missed, ["Delete", "Decrement", "GotoFrame2"], "decoded and unit-tested, never executed by these runs");
    assert_eq!(called.len(), 252, "typed-command paths resolved and called");
}


#[test]
fn golden_traces() {
    let mut n = 0;
    let mut scripts: Vec<PathBuf> = std::fs::read_dir(golden_dir()).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "scn")).collect();
    scripts.sort();
    for scn in scripts {
        let text = std::fs::read_to_string(&scn).unwrap();
        let movie = text.lines().next().and_then(|l| l.strip_prefix("movie ")).expect("first line `movie <path>`").trim();
        let Ok(bytes) = std::fs::read(resident().join(movie)) else { continue };
        let got = scenario(&GfxFile::parse(&bytes).unwrap(), &text).unwrap();
        check_golden(&scn.with_extension("trace"), &got);
        n += 1;
    }
    eprintln!("{n} golden traces checked");
}
