//! The results screen columns (`0x8003a0`, `0x802420`, docs/51 section 7): which figure a mode shows and how a score is written.
use crate::rank::Key;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Time,
    Points,
}

/// `0x8003a0`: the keys are read in order; `Score` (id 8) ends the scan on points, `Total Race Time` (id 2) on time, the others are skipped, and running out of keys is points.
pub fn column(keys: &[Key]) -> Column {
    for k in keys {
        match k {
            Key::Score => return Column::Points,
            Key::TotalRaceTime => return Column::Time,
            _ => {}
        }
    }
    Column::Points
}

/// `%d,%03d,%03d`, `%d,%03d` or `%d` by magnitude (`0x80253f..0x8025c4`).
pub fn points_text(n: i32) -> String {
    let (m, k, u) = (n / 1_000_000, (n / 1000) % 1000, n % 1000);
    if m > 0 {
        format!("{m},{k:03},{u:03}")
    } else if n / 1000 > 0 {
        format!("{},{u:03}", n / 1000)
    } else {
        format!("{n}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_and_time_keys_pick_the_column_and_points_are_grouped_by_thousands() {
        assert_eq!(column(&[Key::Score, Key::DistanceRaced]), Column::Points);
        assert_eq!(column(&[Key::Disqualified, Key::DistanceRaced, Key::TotalRaceTime]), Column::Time);
        assert_eq!(column(&[Key::Score, Key::TotalRaceTime]), Column::Points);
        assert_eq!(column(&[Key::Disqualified, Key::TotalRaceTime]), Column::Time);
        assert_eq!(column(&[]), Column::Points);
        assert_eq!([5, 999, 1000, 834_635, 1_234_567].map(points_text), ["5", "999", "1,000", "834,635", "1,234,567"]);
    }
}
