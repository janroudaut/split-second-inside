//! The event catalogue against the real FEV files and banks (skipped without the game folder).
use ss_audio::bank::{Catalog, Found, FsbFile};
use ss_audio_formats::Fev;
use std::path::PathBuf;

fn release() -> Option<PathBuf> {
    let root = std::env::var("SS_GAME_DIR").unwrap_or_else(|_| "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second".into());
    let p = PathBuf::from(root).join("data/audio/release");
    p.is_dir().then_some(p)
}

fn catalog(dir: &PathBuf) -> Catalog {
    let mut fevs = Vec::new();
    for sub in std::fs::read_dir(dir).unwrap().flatten().filter(|e| e.path().is_dir()) {
        for f in std::fs::read_dir(sub.path()).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|x| x == "fev")) {
            fevs.push(Fev::parse(&std::fs::read(f.path()).unwrap()).unwrap());
        }
    }
    Catalog::new(fevs)
}

#[test]
fn music_sections_and_powerplay_events_resolve_to_bank_samples() {
    let Some(dir) = release() else { return eprintln!("game data absent: skipped") };
    let cat = catalog(&dir);
    let music = FsbFile::open(std::fs::File::open(dir.join("music/music.fsb")).unwrap()).unwrap();
    let mut names = Vec::new();
    for path in ["InGame_Track_01/RaceSection01", "InGame_Track_01/RaceSection02", "InGame_Track_01/RaceSection03", "InGame_Track_01/RaceSectionDash", "InGame_Track_01/ResultScreen", "FinishStingers/1st_place", "FinishStingers/loose"] {
        let Found::Wave { bank, index, file } = cat.locate(&format!("Music/{path}")) else { panic!("{path} not found") };
        assert_eq!(bank, "music");
        let got = &music.fsb.samples[index].name;
        assert!(got.to_ascii_lowercase().starts_with(&file.to_ascii_lowercase()), "{path}: sample {index} is {got}, the event says {file}");
        names.push(got.clone());
    }
    println!("FIG catalog.music_track1={names:?}");
    let pp = ["GenericPowerPlays/CARS/CAR_ROLL", "GenericPowerPlays/EXPLOSIONS/FIRE_EXPL", "GenericPowerPlays/EXPLOSIONS/BIG_EXPL", "locale/GENERIC/DUST", "_GenericPowerPlays/CARS/SQUEAL"];
    let found: Vec<_> = pp.iter().map(|n| cat.locate(n)).collect();
    println!("FIG catalog.powerplay={found:?}");
    assert!(matches!(found[0], Found::Wave { .. }) && matches!(found[1], Found::Wave { .. }));
    assert!(matches!(found[2], Found::Wave { .. }), "BIG_EXPL resolves since the FEV layers are decoded");
    assert_eq!(found[3], Found::None);
    assert!(matches!(found[4], Found::Wave { .. }), "a leading underscore in the project name is ignored");
}

#[test]
fn decoded_clip_keeps_the_bank_format() {
    let Some(dir) = release() else { return eprintln!("game data absent: skipped") };
    let mut f = FsbFile::open(std::fs::File::open(dir.join("collision/debug_collision.fsb")).unwrap()).unwrap();
    let i = f.find(|n| n == "small1.wav").unwrap();
    let c = f.clip(i).unwrap();
    println!("FIG catalog.small1_frames={} channels={} rate={}", c.frames(), c.channels, c.rate);
    assert_eq!((c.frames(), c.channels, c.rate), (33408, 2, 44100));
}
