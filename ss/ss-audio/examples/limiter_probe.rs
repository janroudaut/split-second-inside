//! THD and gain reduction of `ss_audio::limiter` on steady sines (docs/42 section 12): `limiter_probe` prints one TSV row per frequency and level.
use ss_audio::limiter::Limiter;

const RATE: u32 = 48_000;

fn thd_pct(x: &[f32], hz: usize) -> f64 {
    let amp = |k: usize| {
        let w = std::f64::consts::TAU * (k * hz) as f64 / RATE as f64;
        let (re, im) = x.iter().enumerate().fold((0.0, 0.0), |(r, i), (n, &v)| (r + f64::from(v) * (w * n as f64).cos(), i + f64::from(v) * (w * n as f64).sin()));
        2.0 * re.hypot(im) / x.len() as f64
    };
    let h: f64 = (2..=12).take_while(|k| k * hz < RATE as usize / 2).map(|k| amp(k).powi(2)).sum();
    100.0 * h.sqrt() / amp(1)
}

fn main() {
    println!("hz\tamp\tthd_limiter_pct\tthd_hard_clamp_pct\tpeak_out\tmax_reduction_db");
    for hz in [60usize, 220, 1000, 4000] {
        for amp in [0.5f32, 0.85, 1.2, 1.5, 1.9] {
            let x: Vec<f32> = (0..2 * RATE as usize).flat_map(|i| { let v = amp * (std::f32::consts::TAU * hz as f32 * i as f32 / RATE as f32).sin(); [v, v] }).collect();
            let mut y = x.clone();
            let mut l = Limiter::new(RATE, false);
            l.process(&mut y);
            let left: Vec<f32> = y.iter().step_by(2).copied().collect();
            let tail = &left[RATE as usize..];
            let hard: Vec<f32> = x.iter().step_by(2).map(|v| v.clamp(-1.0, 1.0)).skip(RATE as usize).collect();
            println!("{hz}\t{amp}\t{:.3}\t{:.3}\t{:.4}\t{:.2}", thd_pct(tail, hz), thd_pct(&hard, hz), tail.iter().fold(0f32, |a, v| a.max(v.abs())), l.take_stats().max_db);
        }
    }
}
