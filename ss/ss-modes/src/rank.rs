//! The ranking manager's order (`cRankingManager` update `0x43c8a0`, docs/51 section 4): up to six keys read in turn, the first that differs between two
//! racers decides, and a complete tie goes to the lower racer index.
use std::cmp::Ordering;

/// `Rank By` values; the names are the strings at `0xba998c..0xba9a40`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Disqualified,
    DistanceRaced,
    TotalRaceTime,
    Score,
    TrucksOvertaken,
    OpponentsWrecked,
    OpponentsWreckedByDirectHit,
    CurrentLapTime,
    BestLapTime,
    TugOfWar,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    LowestFirst,
    HighestFirst,
}

impl Key {
    /// `None` for the value `None` (key unused) and for names that are not keys.
    pub fn parse(s: &str) -> Option<Key> {
        Some(match s {
            "Disqualified" => Key::Disqualified,
            "Distance Raced" => Key::DistanceRaced,
            "Total Race Time" => Key::TotalRaceTime,
            "Score" => Key::Score,
            "Trucks Overtaken" => Key::TrucksOvertaken,
            "Opponents Wrecked" => Key::OpponentsWrecked,
            "Opponents Wrecked by Direct Hit" => Key::OpponentsWreckedByDirectHit,
            "Current Lap Time" => Key::CurrentLapTime,
            "Best Lap Time" => Key::BestLapTime,
            "Tug-of-War" => Key::TugOfWar,
            _ => return None,
        })
    }
}

/// The values of one racer that the keys read.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Row {
    pub disqualified: bool,
    pub distance: f32,
    pub time: f32,
    pub score: f32,
}

impl Row {
    fn value(&self, k: Key) -> f32 {
        match k {
            Key::Disqualified => f32::from(u8::from(self.disqualified)),
            Key::DistanceRaced => self.distance,
            Key::TotalRaceTime => self.time,
            Key::Score => self.score,
            _ => 0.0,
        }
    }
}

/// 0-based rank of racer `me`: the number of racers ahead of it.
pub fn rank_of(keys: &[(Key, Order)], rows: &[Row], me: usize) -> usize {
    (0..rows.len()).filter(|&o| o != me && ahead(keys, rows, o, me)).count()
}

fn ahead(keys: &[(Key, Order)], rows: &[Row], other: usize, me: usize) -> bool {
    for &(k, order) in keys {
        let (a, b) = (rows[other].value(k), rows[me].value(k));
        match (a.partial_cmp(&b), order) {
            (Some(Ordering::Greater), Order::HighestFirst) | (Some(Ordering::Less), Order::LowestFirst) => return true,
            (Some(Ordering::Less), Order::HighestFirst) | (Some(Ordering::Greater), Order::LowestFirst) => return false,
            _ => {}
        }
    }
    other < me
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYS: [(Key, Order); 3] = [(Key::Disqualified, Order::LowestFirst), (Key::DistanceRaced, Order::HighestFirst), (Key::TotalRaceTime, Order::LowestFirst)];

    fn row(disqualified: bool, distance: f32) -> Row {
        Row { disqualified, distance, ..Row::default() }
    }

    #[test]
    fn the_first_differing_key_decides_and_ties_go_to_the_lower_index() {
        let rows = [row(false, 100.0), row(true, 900.0), row(false, 300.0), row(false, 300.0)];
        let ranks: Vec<usize> = (0..4).map(|i| rank_of(&KEYS, &rows, i)).collect();
        assert_eq!(ranks, vec![2, 3, 0, 1]);
    }
}
