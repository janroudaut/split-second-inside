//! Constants measured on the real exe; skipped when the game data is absent.
use ss_rewind::rule::FRAMES_PER_SECOND_OF_OFFSET;

const EXE: &str = "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second/SplitSecond.exe";

#[test]
fn offset_factor_matches_the_exe() {
    let Ok(exe) = std::fs::read(EXE) else { return };
    let o = 0x79B000 + (0xC5C124 - 0xB9B000);
    assert_eq!(f32::from_le_bytes(exe[o..o + 4].try_into().unwrap()), FRAMES_PER_SECOND_OF_OFFSET);
}
