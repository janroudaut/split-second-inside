//! Number of frames to rewind for a shot (`0xa9b4b0`, docs/review/07 §6).

/// `float(1 / 0.016)`, constant `0xc5c124` [obs]. Not 60: see the chapter's quirk.
pub const FRAMES_PER_SECOND_OF_OFFSET: f32 = 62.499996;
pub const TAKEDOWN_CLAMP: i32 = 360;
pub const EVENT_SEQUENCE_CLAMP: i32 = 180;
/// `N <= 10` plays live [obs].
pub const DEAD_ZONE: i32 = 10;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reference {
    /// "Use most recent marker": `N = last - marker_frame`; `None` (frame -1) gives 0 [inf].
    Marker(Option<i32>),
    /// "From current time" off: relative to the shot's impact frame (`+0x154`) [inf on the name].
    Impact(i32),
    /// "From current time" on: relative to `0x7bdce0`.
    Now(i32),
}

/// `None` = no rewind (plays live). The offset is truncated to whole frames first (`cvttss2si`) [obs].
pub fn rewind_frames(last: i32, offset_s: f32, reference: Reference, clamp: i32) -> Option<u32> {
    let off = (offset_s * FRAMES_PER_SECOND_OF_OFFSET) as i32;
    let n = match reference {
        Reference::Marker(m) => m.map_or(0, |f| last - f),
        Reference::Impact(f) | Reference::Now(f) => last - off - f,
    };
    if n < 0 {
        None
    } else if n > clamp {
        Some(clamp as u32)
    } else if n <= DEAD_ZONE {
        None
    } else {
        Some(n as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Reference::*;

    #[test]
    fn dead_zone_and_clamps() {
        assert_eq!(rewind_frames(1000, 0.0, Impact(990), 360), None);
        assert_eq!(rewind_frames(1000, 0.0, Impact(989), 360), Some(11));
        assert_eq!(rewind_frames(1000, 0.0, Impact(0), 360), Some(360));
        assert_eq!(rewind_frames(1000, 0.0, Impact(0), 180), Some(180));
        assert_eq!(rewind_frames(1000, 0.0, Impact(1200), 360), None);
    }

    #[test]
    fn offset_uses_62_5_not_60() {
        assert_eq!(rewind_frames(1000, 2.0, Now(800), 360), Some(1000 - 124 - 800));
        assert_eq!(rewind_frames(1000, -2.0, Now(800), 360), Some(1000 + 124 - 800));
    }

    #[test]
    fn marker_mode_ignores_offset() {
        assert_eq!(rewind_frames(1000, 5.0, Marker(Some(900)), 360), Some(100));
        assert_eq!(rewind_frames(1000, 5.0, Marker(None), 360), None);
        assert_eq!(rewind_frames(1000, 0.0, Marker(Some(300)), 360), Some(360));
    }
}
