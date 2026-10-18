//! The lens flare against the game data (docs/48 section 6.3; skipped without the game folder).
mod common;
use ss_assets::ark::ArkSource;
use ss_sandbox::flare::params_of;

#[test]
fn every_post_file_with_a_sun_group_parses_into_settings_and_a_placement() {
    let data = data_or_skip!();
    let (mut files, mut parsed) = (0, 0);
    for (_, main, ..) in common::levels(&data) {
        for e in main.entries().iter().filter(|e| e.stored > 0) {
            let Some(head) = main.head(e, 64) else { continue };
            if !head.starts_with(b"!directory: /PostProcess") {
                continue;
            }
            let Some(d) = main.read(e) else { continue };
            const NEEDLE: &[u8] = b"/PostProcess/SSLensFlare/";
            if !d.windows(NEEDLE.len()).any(|w| w == NEEDLE) {
                continue;
            }
            let p = ss_assets::params::parse(&d);
            files += 1;
            let Some((s, at)) = params_of(&p) else { panic!("{}: SSLensFlare without a Sun group", e.hash) };
            assert!(at.dist > 0.0 && at.scale > 0.0 && s.exposure > 0.0 && s.exposure <= 2.4001, "{at:?} exposure {}", s.exposure);
            assert!(s.pass1.colour.iter().flatten().chain(s.pass2.colour.iter().flatten()).all(|c| (0.0..=1.0).contains(c)));
            assert!(s.blur_passes >= 1 && s.downsamples <= 8 && s.blur_sigma > 0.0);
            parsed += 1;
        }
    }
    println!("FIG flare.post_files={files} flare.parsed={parsed}");
    assert!(files == 45 && files == parsed);
}
