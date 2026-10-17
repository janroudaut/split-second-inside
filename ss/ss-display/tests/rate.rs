use ss_display::*;
use PresentMode::*;

fn caps(mhz: Option<u32>, vrr: bool, modes: &[PresentMode]) -> Caps {
    Caps { monitor_mhz: mhz, variable_refresh: vrr, modes: modes.to_vec() }
}
const ALL: [PresentMode; 4] = [Fifo, FifoRelaxed, Mailbox, Immediate];

#[test]
fn original_on_realistic_monitors() {
    // (mHz, expected cadence of a 30 Hz target)
    let table = [
        (60_000, Cadence::Smooth),
        (75_000, Cadence::Uneven { min_vblanks: 2, max_vblanks: 3 }),
        (100_000, Cadence::Uneven { min_vblanks: 3, max_vblanks: 4 }),
        (120_000, Cadence::Smooth),
        (144_000, Cadence::Uneven { min_vblanks: 4, max_vblanks: 5 }),
        (165_000, Cadence::Uneven { min_vblanks: 5, max_vblanks: 6 }),
        (240_000, Cadence::Smooth),
    ];
    for (mhz, cad) in table {
        let p = plan(RateSetting::Original30, &caps(Some(mhz), false, &ALL));
        assert_eq!(p.target_hz, Some(30.0), "{mhz}");
        assert_eq!(p.present, Fifo);
        assert_eq!(p.cadence, cad, "{mhz}");
        assert!(matches!(p.pacing, Pacing::Timer { .. }));
        assert_eq!(p.renders_per_tick, Some(0.5));
        assert_eq!(p.reason, None);
    }
}

#[test]
fn fixed_rate_equal_to_monitor_is_vsync_locked() {
    for mhz in [60_000, 75_000, 120_000, 144_000, 165_000, 240_000] {
        let p = plan(RateSetting::Fixed(f64::from(mhz) / 1000.0), &caps(Some(mhz), false, &ALL));
        assert_eq!((p.pacing, p.present, p.cadence, p.reason), (Pacing::VsyncLocked, Fifo, Cadence::Smooth, None), "{mhz}");
    }
    let p = plan(RateSetting::Fixed(60.0), &caps(Some(59_940), false, &ALL));
    assert_eq!(p.target_hz, Some(59.94));
    assert_eq!(p.pacing, Pacing::VsyncLocked);
}

#[test]
fn request_above_monitor_is_clamped_with_reason() {
    let p = plan(RateSetting::Fixed(240.0), &caps(Some(144_000), false, &ALL));
    assert_eq!(p.target_hz, Some(144.0));
    assert_eq!(p.pacing, Pacing::VsyncLocked);
    assert_eq!(p.reason, Some(Reason::ExceedsMonitor { monitor_hz: 144.0 }));
    assert!((p.renders_per_tick.unwrap() - 2.4).abs() < 1e-9);
    assert!(p.describe().contains("capped to 144.00 Hz"));
}

#[test]
fn any_rate_is_accepted_not_only_multiples_of_30() {
    let p = plan(RateSetting::Fixed(100.0), &caps(Some(144_000), false, &ALL));
    assert_eq!(p.target_hz, Some(100.0));
    assert_eq!(p.cadence, Cadence::Uneven { min_vblanks: 1, max_vblanks: 2 });
    let p = plan(RateSetting::Fixed(72.0), &caps(Some(144_000), false, &ALL));
    assert_eq!(p.cadence, Cadence::Smooth);
    match p.pacing {
        Pacing::Timer { period_s, .. } => assert!((period_s - 1.0 / 72.0).abs() < 1e-12),
        o => panic!("{o:?}"),
    }
}

#[test]
fn variable_refresh_has_no_judder() {
    let p = plan(RateSetting::Fixed(100.0), &caps(Some(144_000), true, &ALL));
    assert_eq!(p.cadence, Cadence::Smooth);
    assert!(matches!(p.pacing, Pacing::Timer { .. }));
}

#[test]
fn unknown_monitor() {
    let c = caps(None, false, &[Fifo]);
    let p = plan(RateSetting::Original30, &c);
    assert_eq!((p.reason, p.cadence), (None, Cadence::Unknown));
    let p = plan(RateSetting::Fixed(144.0), &c);
    assert_eq!((p.target_hz, p.reason), (Some(144.0), Some(Reason::MonitorUnknown)));
    let p = plan(RateSetting::MatchMonitor, &c);
    assert_eq!((p.target_hz, p.pacing, p.reason), (None, Pacing::VsyncLocked, Some(Reason::MonitorUnknown)));
}

#[test]
fn absurd_requests_are_bounded() {
    let p = plan(RateSetting::Fixed(1e9), &caps(None, false, &[Fifo]));
    assert_eq!(p.target_hz, Some(1000.0));
    assert_eq!(p.reason, Some(Reason::AboveMax));
    assert!(RateSetting::parse("0").is_err() && RateSetting::parse("-3").is_err() && RateSetting::parse("nan").is_err());
}

#[test]
fn match_monitor_and_uncapped() {
    let p = plan(RateSetting::MatchMonitor, &caps(Some(165_000), false, &ALL));
    assert_eq!((p.target_hz, p.pacing, p.present), (Some(165.0), Pacing::VsyncLocked, Fifo));
    let p = plan(RateSetting::Uncapped, &caps(Some(144_000), false, &ALL));
    assert_eq!((p.present, p.pacing, p.target_hz), (Mailbox, Pacing::Unpaced, None));
    let p = plan(RateSetting::Uncapped, &caps(Some(144_000), false, &[Fifo, Immediate]));
    assert_eq!(p.present, Immediate);
    let p = plan(RateSetting::Uncapped, &caps(Some(144_000), false, &[Fifo, FifoRelaxed]));
    assert_eq!((p.pacing, p.target_hz, p.reason), (Pacing::VsyncLocked, Some(144.0), Some(Reason::UncappedNeedsMailboxOrImmediate)));
}

#[test]
fn menu_offers_only_what_the_monitor_can_show() {
    let o = |mhz| offered_rates(&caps(mhz, false, &ALL));
    assert_eq!(o(Some(60_000)), [30.0, 60.0]);
    assert_eq!(o(Some(59_940)), [30.0, 59.94]);
    assert_eq!(o(Some(75_000)), [30.0, 60.0, 75.0]);
    assert_eq!(o(Some(100_000)), [30.0, 60.0, 100.0]);
    assert_eq!(o(Some(144_000)), [30.0, 60.0, 120.0, 144.0]);
    assert_eq!(o(Some(165_000)), [30.0, 60.0, 120.0, 144.0, 165.0]);
    assert_eq!(o(Some(240_000)), [30.0, 60.0, 120.0, 144.0, 165.0, 240.0]);
    assert_eq!(o(None), [30.0, 60.0, 120.0, 144.0, 165.0, 240.0]);
}

#[test]
fn raf_estimate() {
    let ts: Vec<f64> = (0..20).map(|i| f64::from(i) * 1000.0 / 144.0).collect();
    let mhz = refresh_mhz_from_timestamps(&ts).unwrap();
    assert!((143_990..=144_010).contains(&mhz), "{mhz}");
    let mut ts: Vec<f64> = (0..20).map(|i| f64::from(i) * 16.6667).collect();
    for t in &mut ts[10..] {
        *t += 40.0; // one long stall
    }
    assert!((59_990..=60_020).contains(&refresh_mhz_from_timestamps(&ts).unwrap()));
    assert_eq!(refresh_mhz_from_timestamps(&ts[..4]), None);
}

#[test]
fn parse_settings() {
    assert_eq!(RateSetting::parse("original"), Ok(RateSetting::Original30));
    assert_eq!(RateSetting::parse("144"), Ok(RateSetting::Fixed(144.0)));
    assert_eq!(RateSetting::parse("143.9Hz"), Ok(RateSetting::Fixed(143.9)));
    assert_eq!(RateSetting::parse("Match"), Ok(RateSetting::MatchMonitor));
    assert_eq!(RateSetting::parse("uncapped"), Ok(RateSetting::Uncapped));
}

#[test]
fn pacer_does_not_catch_up() {
    let mut p = Pacer::new(0.01);
    assert!((p.next_deadline(1.0) - 1.01).abs() < 1e-12);
    assert!((p.next_deadline(1.01) - 1.02).abs() < 1e-12);
    assert!((p.next_deadline(1.5) - 1.5).abs() < 1e-12, "late frame restarts at once");
    assert!((p.next_deadline(1.5) - 1.51).abs() < 1e-12, "and re-anchors, no burst");
}

#[test]
fn quantised_raf_timestamps_snap_to_the_nominal_rate() {
    // Chrome rounds rAF timestamps to 0.1 ms: a 240 Hz panel (4.1667 ms) shows 4.2 ms steps.
    let ts: Vec<f64> = (0..31).map(|i| (i as f64 * 4.1667 * 10.0).round() / 10.0).collect();
    assert_eq!(ss_display::refresh_mhz_from_timestamps(&ts), Some(240_000));
    let steady_144: Vec<f64> = (0..31).map(|i| i as f64 * 6.9444).collect();
    assert_eq!(ss_display::refresh_mhz_from_timestamps(&steady_144), Some(144_000));
    let dropped: Vec<f64> = [0.0, 8.33, 16.67, 25.0, 41.67, 50.0, 58.33, 66.67].to_vec();
    assert_eq!(ss_display::refresh_mhz_from_timestamps(&dropped), Some(120_000));
}
