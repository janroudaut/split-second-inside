//! Per-car AI settings (`SSAI/PerCarInfo.params`, 62 cars) and the car-and-track overrides (47 files, same layout, one car each).
//!
//! ```text
//! !directory: /SSAI/PerCarInfo
//! /SSAI/PerCarInfo/<car>/Drift:   Curvature ahead factor, Distance ahead to check at 180mph, Sideways factor
//! /SSAI/PerCarInfo/<car>/Driving: Max Speed for Turn Radius of 20 / 40 / 60 meters
//! ```

use crate::params;
pub use crate::percar_gen::PerCarInfo;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PerCarTable {
    pub cars: Vec<(String, PerCarInfo)>,
}

impl PerCarTable {
    pub fn parse(text: &str) -> PerCarTable {
        let mut t = PerCarTable::default();
        t.apply(text);
        t
    }

    pub fn get(&self, car: &str) -> Option<&PerCarInfo> {
        self.cars.iter().find(|(n, _)| n == car).map(|(_, i)| i)
    }

    /// Merges a file (full table or single-car override): values of the file replace the existing ones. Returns the number of
    /// variables that matched none of the six names.
    pub fn apply(&mut self, text: &str) -> usize {
        let mut unmatched = 0;
        for g in params::parse(text).groups {
            let mut parts = g.path.trim_start_matches('/').split('/');
            let (Some("SSAI"), Some("PerCarInfo"), Some(car), Some(group), None) =
                (parts.next(), parts.next(), parts.next(), parts.next(), parts.next())
            else {
                unmatched += g.entries.len();
                continue;
            };
            let idx = match self.cars.iter().position(|(n, _)| n == car) {
                Some(i) => i,
                None => {
                    self.cars.push((car.to_string(), PerCarInfo::default()));
                    self.cars.len() - 1
                }
            };
            for e in &g.entries {
                if !self.cars[idx].1.set(group, &e.name, &e.value) {
                    unmatched += 1;
                }
            }
        }
        unmatched
    }
}
