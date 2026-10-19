//! The victim weight rule of the AI candidate evaluation against `tools/ai/golden_ai_weight.py` (the executable's `0x4363ba..0x43642c` in the interpreter).
use ss_powerplay::ai::victim_ok;

const DATA: &str = include_str!("../../../specs/data/ai-golden-victim-weight.tsv");

#[test]
fn the_weight_rule_matches_the_executable() {
    let (mut n, mut yes) = (0, 0);
    for l in DATA.lines() {
        let p: Vec<&str> = l.split_whitespace().collect();
        let f = |s: &str| f32::from_bits(u32::from_str_radix(s, 16).unwrap());
        let (w, start, end) = (f(p[1]), f(p[2]), f(p[3]));
        let got = victim_ok(w, end - start);
        assert_eq!(got as u8, p[5].parse::<u8>().unwrap(), "{l}");
        n += 1;
        yes += got as usize;
    }
    println!("FIG ai_weight.rows={n} ai_weight.accepted={yes}");
    assert!(n == 600 && yes > 100 && yes < n);
}
