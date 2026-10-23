//! The game-event powerplays (docs/46 section 5.6, docs/51 section 6.23): `cGameEventPowerPlay` (`0x441f70` calls `0x441b10`) starts the powerplays that
//! `RaceSetup/Powerplays/GameEvents` names on the race intro, the start, before the end of a lap and before the end of the race. The powerplays of the shipped
//! files are the start-line effects (particles, lights, sounds, the animated gate): nothing that touches a car. Pure scheduler: the caller plays the names.

use crate::setup::Setup;

/// The four lists of the component (`+0x38`, `+0x44`, `+0x50`, `+0x5c`), in the order of `0x4423e0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Intro,
    Start,
    Lap,
    End,
}

/// `Powerplay to play on ...` lists and the two lead times of `RaceSetupStatic/Logic/GameEventPowerPlay` (2.5 s in the shipped file).
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub names: [Vec<String>; 4],
    pub lap_s: f32,
    pub race_s: f32,
}

impl Config {
    pub fn from_setup(race: &Setup, statics: Option<&Setup>) -> Config {
        let list = |key: &str| race.get("Powerplays/GameEvents", &format!("Powerplay to play on {key}")).map(|v| v.split([',', ' ']).filter(|s| !s.is_empty()).map(str::to_string).collect()).unwrap_or_default();
        let t = |key: &str| statics.and_then(|s| s.num("RaceSetupStatic/Logic/GameEventPowerPlay", key)).unwrap_or(2.0);
        Config { names: [list("race intro"), list("race start"), list("lap complete"), list("race end")], lap_s: t("Time Before End Of Lap To Trigger Event"), race_s: t("Time Before End Of Race To Trigger Event") }
    }
}

/// What `0x441b10` reads each frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    /// The race state word (`[world + 4] + 0x10`): 5 intro, 6 racing, 7 finished.
    pub state: u32,
    /// `cRollingStart` output `+6`: the rolling start released the cars this frame.
    pub rolling_start: bool,
    /// The racer's input bytes `+0xc` set and `+0xd` clear: a local human.
    pub human: bool,
    /// Speed (m/s), the fraction of the lap done (follower `+0x5c`), the circuit length and the seconds driven against the link (`cTrackLogic` `+0xc`).
    pub speed: f32,
    pub fraction: f32,
    pub circuit: f32,
    pub wrong_way_s: f32,
    /// `cLaps` output `+8` (the lap index) and `+0xc` (laps in the race), and whether the lap number rose this frame (`cTrackLogic` `+0x35`).
    pub lap: i32,
    pub laps: i32,
    pub lap_rose: bool,
}

#[derive(Clone, Debug)]
pub struct Events {
    pub cfg: Config,
    /// One-shot entries that fired (`+4` cleared); the lap list repeats.
    spent: [Vec<bool>; 4],
    /// `+0x34`: the lap index the lap event fired for.
    last_lap: i32,
}

impl Events {
    pub fn new(cfg: Config) -> Events {
        let spent = std::array::from_fn(|i| vec![false; cfg.names[i].len()]);
        Events { cfg, spent, last_lap: -1 }
    }

    /// The lap event: with a lead time, when the speed covers the rest of the lap within it and the car is not driving the wrong way; with none, on the frame the lap rises.
    fn lead(&self, lead: f32, i: &Input) -> bool {
        i.speed * lead > (1.0 - i.fraction) * i.circuit && i.wrong_way_s == 0.0
    }

    /// One frame (`0x441b10`): the names to start now, each with the list it came from. Nothing fires without a local human.
    pub fn step(&mut self, i: &Input) -> Vec<(Event, String)> {
        let mut out = Vec::new();
        if !i.human {
            return out;
        }
        let play = |ev: Event, out: &mut Vec<(Event, String)>, spent: &mut Vec<bool>, names: &[String], one_shot: bool| {
            for (k, n) in names.iter().enumerate() {
                if !spent[k] {
                    out.push((ev, n.clone()));
                    spent[k] |= one_shot;
                }
            }
        };
        let final_lap = i.laps - 1 == i.lap;
        let n = &self.cfg.names;
        if i.state == 5 {
            play(Event::Intro, &mut out, &mut self.spent[0], &n[0], true);
        }
        if i.state == 6 || i.rolling_start {
            play(Event::Start, &mut out, &mut self.spent[1], &n[1], true);
        }
        if i.state == 6 {
            let due = if self.cfg.lap_s > 0.0 {
                self.lead(self.cfg.lap_s, i) && i.lap > -1 && !final_lap && self.last_lap != i.lap && {
                    self.last_lap = i.lap;
                    true
                }
            } else {
                i.lap_rose && i.lap > 0
            };
            if due {
                play(Event::Lap, &mut out, &mut self.spent[2], &n[2], false);
            }
        }
        if i.state == 6 && self.cfg.race_s > 0.0 && self.lead(self.cfg.race_s, i) && final_lap {
            self.last_lap = i.lap;
            play(Event::End, &mut out, &mut self.spent[3], &n[3], true);
        } else if self.cfg.race_s <= 0.0 && i.state == 7 {
            play(Event::End, &mut out, &mut self.spent[3], &n[3], true);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        Config { names: [vec!["Intro".into()], vec!["StartR".into(), "StartL".into()], vec!["LapL".into(), "LapR".into()], vec!["EndR".into()]], lap_s: 2.5, race_s: 2.5 }
    }

    fn at(state: u32, lap: i32, fraction: f32) -> Input {
        Input { state, human: true, speed: 50.0, fraction, circuit: 4000.0, lap, laps: 3, ..Input::default() }
    }

    #[test]
    fn the_intro_and_the_start_fire_once_each() {
        let mut e = Events::new(cfg());
        assert_eq!(e.step(&at(5, 0, 0.0)).len(), 1);
        assert!(e.step(&at(5, 0, 0.0)).is_empty());
        assert_eq!(e.step(&at(6, 0, 0.0)).iter().map(|f| f.1.as_str()).collect::<Vec<_>>(), ["StartR", "StartL"]);
        assert!(e.step(&at(6, 0, 0.001)).is_empty());
    }

    #[test]
    fn the_lap_event_fires_two_and_a_half_seconds_of_speed_before_the_line_on_every_lap_but_the_last() {
        let mut e = Events::new(cfg());
        e.step(&at(6, 0, 0.0));
        assert!(e.step(&at(6, 0, 0.95)).is_empty(), "200 m left, 125 m in 2.5 s");
        assert_eq!(e.step(&at(6, 0, 0.97)).len(), 2, "120 m left");
        assert!(e.step(&at(6, 0, 0.98)).is_empty(), "once per lap");
        assert_eq!(e.step(&at(6, 1, 0.97)).len(), 2, "again on the next lap");
        let last = e.step(&at(6, 2, 0.97));
        assert_eq!(last.iter().map(|f| f.0).collect::<Vec<_>>(), [Event::End], "the last lap plays the end event, not the lap one");
        assert!(e.step(&at(6, 2, 0.98)).is_empty(), "the end event is one-shot");
    }

    #[test]
    fn driving_the_wrong_way_holds_the_lap_event_back_and_a_zero_lead_fires_on_the_lap_rising() {
        let mut e = Events::new(cfg());
        assert!(e.step(&Input { wrong_way_s: 0.5, ..at(6, 0, 0.99) }).iter().all(|f| f.0 == Event::Start));
        let mut z = Events::new(Config { lap_s: 0.0, ..cfg() });
        assert!(z.step(&at(6, 0, 0.99)).iter().all(|f| f.0 == Event::Start));
        assert_eq!(z.step(&Input { lap_rose: true, ..at(6, 1, 0.0) }).len(), 2);
        assert!(z.step(&Input { lap_rose: true, ..at(6, 0, 0.0) }).is_empty(), "lap 0 is not a completed lap");
    }

    #[test]
    fn nobody_fires_without_a_local_human() {
        let mut e = Events::new(cfg());
        assert!(e.step(&Input { human: false, ..at(5, 0, 0.0) }).is_empty());
    }
}
