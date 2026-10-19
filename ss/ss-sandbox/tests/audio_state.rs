//! The Tonic state engine driving the grains of a real car (skipped without the game folder): a scripted drive rendered offline to
//! `out/tonic/c2/` (WAV and per-frame log) for `specs/checks/check_c2_engine.py`. Nothing is played.
mod common;
use ss_assets::ark::ArkSource;
use ss_audio::state::update::Input;
use ss_sandbox::audio::Feeder;
use ss_sandbox::Archives;

/// `(duration s, gas, brake, speed mph at the end)` of each leg.
const SCRIPT: [(f32, f32, f32, f32); 6] = [(2.0, 0.0, 0.0, 0.0), (14.0, 1.0, 0.0, 135.0), (3.0, 0.0, 0.0, 95.0), (6.0, 1.0, 0.0, 130.0), (3.0, 0.0, 1.0, 40.0), (3.0, 0.5, 0.0, 60.0)];

#[test]
fn a_scripted_drive_renders_through_the_state_engine() {
    let Some(data) = common::game_data() else { return eprintln!("game data absent: skipped") };
    let resident = common::resident(&data);
    let (_, main, statics, stream) = common::levels(&data).into_iter().find(|l| l.0 == "downtown").unwrap();
    let a = Archives { resident: &resident as &dyn ArkSource, main: &main, statics: &statics, stream: &stream };
    let out_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/tonic/c2");
    std::fs::create_dir_all(&out_dir).unwrap();
    for car in ["supercar_04", "musclecar_12"] {
        let f = Feeder::new(&a, car);
        let mut grains = f.grain_engine(44100).expect("bank");
        let mut st = f.state_engine();
        let (mut pcm, mut log) = (Vec::new(), String::from("t\tspeed\tgas\trpm\tload\tplayer_rpm\tactive\ttriggers\n"));
        let (mut speed, mut t) = (0.0f32, 0.0f32);
        let dt = 1.0 / 60.0;
        for (dur, gas, brake, end) in SCRIPT {
            let frames = (dur * 60.0) as usize;
            let step = (end - speed) / frames as f32;
            for _ in 0..frames {
                speed += step;
                let input = Input { gas, brake, speed_mph: speed, ..Input::default() };
                let block = st.update(&input, dt, grains.player_rpm());
                let p = block.player_params();
                let fired: Vec<String> = p.triggers.iter().enumerate().filter(|(_, tr)| tr.armed && tr.strength > 0.0).map(|(k, _)| k.to_string()).collect();
                log += &format!("{t:.4}\t{speed:.2}\t{gas}\t{:.4}\t{:.4}\t{:.4}\t{:?}\t{}\n", p.rpm, p.load, grains.player_rpm(), st.machine.active, fired.join(","));
                grains.drive(&p);
                let mut blk = vec![0.0f32; 735];
                grains.render_driven(&mut blk);
                pcm.extend(blk);
                t += dt;
            }
        }
        assert!(pcm.iter().all(|x| x.is_finite()) && pcm.iter().any(|x| x.abs() > 0.01), "{car}");
        std::fs::write(out_dir.join(format!("{car}.wav")), ss_audio::wav::wav_bytes(&pcm, 1, 44100)).unwrap();
        std::fs::write(out_dir.join(format!("{car}.tsv")), log).unwrap();
    }
}
