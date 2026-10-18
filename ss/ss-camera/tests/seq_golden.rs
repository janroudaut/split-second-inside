//! Golden vectors produced by running the executable's own functions (`tools/cameras/seq_golden.py`, `specs/data/seq-golden-*.tsv`).

use ss_camera::spline::{ControlPoint, Spline};

fn floats(words: &[&str]) -> Vec<f32> {
    words.iter().map(|w| f32::from_bits(u32::from_str_radix(w, 16).unwrap())).collect()
}

fn data(name: &str) -> String {
    std::fs::read_to_string(format!("{}/../../specs/data/seq-golden-{name}.tsv", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn v3(f: &[f32]) -> [f32; 3] {
    [f[0], f[1], f[2]]
}

#[test]
fn spline_evaluation_matches_the_executable() {
    let (mut worst_pos, mut worst_rot, mut n) = (0.0f32, 0.0f32, 0);
    let mut sp = Spline { id: 0, length: 0.0, points: vec![] };
    for line in data("spline").lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        match w[0] {
            "spline" => sp = Spline { id: 0, length: floats(&w[2..3])[0], points: vec![] },
            "cp" => {
                let f = floats(&w[1..]);
                sp.points.push(ControlPoint { pos: v3(&f), rows: [v3(&f[3..]), v3(&f[6..]), v3(&f[9..])], segment: f[12] });
            }
            _ => {
                let d = floats(&w[1..2])[0];
                let f = floats(&w[3..]);
                let s = sp.sample(d);
                for a in 0..3 {
                    worst_pos = worst_pos.max((s.pos[a] - f[a]).abs());
                    for r in 0..3 {
                        worst_rot = worst_rot.max((s.rows[r][a] - f[3 + 3 * r + a]).abs());
                    }
                }
                n += 1;
            }
        }
    }
    println!("FIG spline.samples={n} worst_pos={worst_pos:e} worst_rot={worst_rot:e}");
    assert!(worst_pos < 2e-4, "position {worst_pos}");
    assert!(worst_rot < 2e-4, "rotation {worst_rot}");
}
