//! The interpreter against `tools/shaders/sm3sim.py` (f64) on random inputs; vectors made by `specs/checks/shader_golden.py`.
use ss_shader::interp::{Host, Inputs, Lod, run};
use ss_shader::*;
use std::path::{Path, PathBuf};

struct Affine;

impl Host for Affine {
    fn sample(&mut self, unit: u32, _lod: Lod, x: [f32; 4]) -> [f32; 4] {
        let s = unit as f32;
        std::array::from_fn(|k| {
            let k = k as f32;
            0.2 + 0.05 * s + 0.1 * k + (0.1 + 0.02 * k) * x[0] + (0.05 + 0.03 * k) * x[1]
        })
    }
}

fn floats(s: &str) -> Vec<f32> {
    s.split_whitespace().map(|x| x.parse::<f64>().unwrap() as f32).collect()
}

#[test]
fn interpreter_matches_sm3sim() {
    let Ok(path) = std::env::var("SS_SHADER_GOLDEN") else {
        eprintln!("skip: SS_SHADER_GOLDEN unset");
        return;
    };
    let out: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out");
    let text = std::fs::read_to_string(path).unwrap();
    let (mut n, mut excluded, mut bad) = (0, 0, Vec::new());
    for line in text.lines() {
        let parts: Vec<&str> = line.split(" | ").collect();
        let head: Vec<&str> = parts[0].split_whitespace().collect();
        let data = std::fs::read(out.join(head[1])).unwrap();
        let off: usize = head[2].parse().unwrap();
        let code = scan(&data).into_iter().find(|(o, _)| *o == off).unwrap().1;
        let sh = parse(code).unwrap();
        let (c, v, want) = (floats(parts[1]), floats(parts[2]), floats(parts[3]));
        let mut inp = Inputs::default();
        inp.consts = c.chunks(4).map(|q| [q[0], q[1], q[2], q[3]]).collect();
        for (i, q) in v.chunks(4).enumerate() {
            inp.v[i] = [q[0], q[1], q[2], q[3]];
        }
        let res = run(&sh, &inp, &mut Affine).unwrap();
        if res.abs_domain {
            excluded += 1;
            continue;
        }
        let got = res.oc[0];
        n += 1;
        let ok = (0..4).all(|k| (got[k] - want[k]).abs() <= 2e-3 * want[k].abs().max(1.0));
        if !ok {
            bad.push(format!("{} @{}: got {got:?} want {want:?}", head[1], head[2]));
        }
    }
    println!("GOLDEN cases={n} excluded_abs_domain={excluded} mismatches={}", bad.len());
    for b in bad.iter().take(10) {
        println!("  {b}");
    }
    assert!(n > 0 && bad.is_empty());
}
