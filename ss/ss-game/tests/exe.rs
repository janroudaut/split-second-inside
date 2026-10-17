//! Constants measured on the real exe; skipped when the game data is absent.
use ss_game::clock::{SLICE, STEP};

const EXE: &str = "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second/SplitSecond.exe";

fn rdata_f32(exe: &[u8], va: usize) -> f32 {
    let o = 0x79B000 + (va - 0xB9B000);
    f32::from_le_bytes(exe[o..o + 4].try_into().unwrap())
}

#[test]
fn loop_constants_match_the_exe() {
    let Ok(exe) = std::fs::read(EXE) else { return };
    assert_eq!(rdata_f32(&exe, 0xba0c14), SLICE);
    assert_eq!(rdata_f32(&exe, 0xba0d20), STEP);
}
