//! Race state of the slice (docs/41): countdown, lap counter, lap times, progress along the AI track and the respawn point.
//!
//! Data from `ss-level` (docs/34 section 5): the lap checkpoint (`Location`, `Size`; every shipped `.checkpoints` file holds only that
//! one), `.logicinfo` (`mCircuitLength`) and the link/node graph with `.linkorigins` (distance of every link along the lap). Everything
//! the data does not give is **[inf]**: the lap count, the countdown length, the half-lap gate and the respawn height.
use crate::archives::{entry, Archives};
use ss_level::names::LevelFile;
use ss_level::track::{parse_checkpoints, parse_link_origins, parse_lip, parse_logic_info, Checkpoint};

/// Simulation ticks per second; every time of the race is a tick count, so it does not depend on the display rate.
pub const TICK_HZ: f32 = 60.0;
/// 3, 2, 1 then go, one second each **[inf]**.
pub const COUNTDOWN_TICKS: u32 = 180;
/// How long the "GO" flash stays in the HUD data **[inf]**.
pub const GO_FLASH_TICKS: u32 = 60;
/// The scripted start `startline_p`: 5.0 s measured from the Enter leaving the briefing to the end of the letterbox (docs/38).
pub const FLYING_START_TICKS: u32 = 300;
/// The cars leave in tyre smoke about 2.5 s before the end of the sequence (docs/38, +-0.1 s).
pub const LAUNCH_BEFORE_GO_TICKS: u32 = 150;
pub const DEFAULT_LAPS: u32 = 3;
/// A node is the car's checkpoint while the car is within this distance of it (metres) **[inf]**.
const ON_TRACK_RADIUS: f32 = 60.0;
/// Search window around the last progress, in metres, before falling back to the whole circuit **[inf]**.
const WINDOW: f32 = 250.0;
/// Respawn drop above the node, as the authored start slots sit about 0.5 m above the road (docs/36) **[inf]**.
pub const RESPAWN_HEIGHT: f32 = 0.5;

#[derive(Clone, Debug)]
pub struct TrackNode {
    pub position: [f32; 3],
    /// Unit direction of travel: towards the end node of the first outgoing link (the frame of the node, `Node::forward`, is the fallback, docs/41 section 2).
    pub forward: [f32; 3],
    /// Metres from the lap line along the lap, in `[0, circuit)`.
    pub distance: f32,
}

#[derive(Clone, Debug)]
pub struct Track {
    pub line: Checkpoint,
    pub circuit: f32,
    pub nodes: Vec<TrackNode>,
    /// The main route: from the node with the smallest distance, the end node of each node's first outgoing link, in increasing distance.
    route: Vec<TrackNode>,
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

impl Track {
    /// Nodes that start a link are the checkpoints; a node's distance is the origin of its first outgoing link, counted from the lap line
    /// (the origin of the line's link plus the hit fraction of that link).
    pub fn new(line: Checkpoint, circuit: f32, origins: &[f32], lip: &ss_level::track::Lip) -> Track {
        let at = |l: usize| origins.get(l).copied();
        let line_at = at(line.link as usize).map_or(0.0, |o| o + line.hit_fraction * at(line.link as usize + 1).map_or(0.0, |n| (n - o).max(0.0)));
        let all: Vec<Option<TrackNode>> = lip
            .nodes
            .iter()
            .map(|n| {
                let link = *n.out_links.first()? as usize;
                let o = at(link)?;
                let ahead = sub(lip.nodes.get(lip.links.get(link)?.end_node as usize)?.position, n.position);
                let len = dot(ahead, ahead).sqrt();
                let forward = if len > 1e-3 { [ahead[0] / len, ahead[1] / len, ahead[2] / len] } else { n.forward() };
                Some(TrackNode { position: n.position, forward, distance: (o - line_at).rem_euclid(circuit) })
            })
            .collect();
        let nodes: Vec<TrackNode> = all.iter().flatten().cloned().collect();
        let mut route: Vec<TrackNode> = Vec::new();
        let mut cur = (0..all.len()).filter(|&i| all[i].is_some()).min_by(|&a, &b| all[a].as_ref().map(|n| n.distance).partial_cmp(&all[b].as_ref().map(|n| n.distance)).unwrap_or(std::cmp::Ordering::Equal));
        while let Some(i) = cur {
            let Some(n) = &all[i] else { break };
            if route.last().is_some_and(|l| l.distance >= n.distance) {
                break;
            }
            route.push(n.clone());
            cur = lip.links.get(lip.nodes[i].out_links[0] as usize).map(|l| l.end_node as usize);
        }
        Track { line, circuit, nodes, route }
    }

    /// Position and unit direction of travel at `s` metres along the main route (wrapped to the circuit), between the two nodes around it.
    pub fn at(&self, s: f32) -> Option<([f32; 3], [f32; 3])> {
        let (r, c) = (&self.route, self.circuit);
        let s = s.rem_euclid(c);
        let i = r.partition_point(|n| n.distance <= s).checked_sub(1).unwrap_or(r.len().checked_sub(1)?);
        let (a, b) = (r.get(i)?, r.get((i + 1) % r.len())?);
        let (da, db) = (a.distance, if b.distance > a.distance { b.distance } else { b.distance + c });
        let s = if s < da { s + c } else { s };
        let f = if db > da { ((s - da) / (db - da)).clamp(0.0, 1.0) } else { 0.0 };
        let d = sub(b.position, a.position);
        let n = dot(d, d).sqrt();
        let dir = if n > 1e-3 { [d[0] / n, d[1] / n, d[2] / n] } else { a.forward };
        Some((std::array::from_fn(|k| a.position[k] + d[k] * f), dir))
    }

    /// Loads the `.checkpoints`, `.logicinfo`, `.linkorigins` and `.lip` files of `subtrack` of `level`.
    pub fn load(a: &Archives, level: &str, subtrack: char) -> Result<Track, String> {
        let get = |f: LevelFile| entry(a.main, &f.path(level)).ok_or_else(|| format!("missing track file {f:?}"));
        let line = parse_checkpoints(&get(LevelFile::TrackCheckpoints(subtrack))?).map_err(|e| format!("checkpoints: {e:?}"))?.remove(0);
        let info = parse_logic_info(&get(LevelFile::TrackLogicInfo(subtrack))?).map_err(|e| format!("logicinfo: {e:?}"))?;
        let origins = parse_link_origins(&get(LevelFile::TrackLinkOrigins(subtrack))?).map_err(|e| format!("linkorigins: {e:?}"))?;
        let lip = parse_lip(&get(LevelFile::TrackLip(subtrack))?).map_err(|e| format!("lip: {e:?}"))?;
        Ok(Track::new(line, info.circuit_length, &origins, &lip))
    }

    /// Position of `p` in the frame of the lap line: along the travel direction (`Row0`), then the two other rows.
    fn local(&self, p: [f32; 3]) -> [f32; 3] {
        let d = sub(p, self.line.position);
        [dot(d, self.line.rows[0]), dot(d, self.line.rows[1]), dot(d, self.line.rows[2])]
    }

    /// Signed distance in front of the line, and whether `p` is within the gate's extents (`Size` read as half extents).
    pub fn line_side(&self, p: [f32; 3]) -> (f32, bool) {
        let l = self.local(p);
        (l[0], l[1].abs() <= self.line.size[1] && l[2].abs() <= self.line.size[2])
    }

    /// Nearest node to `p`, among those whose distance along the lap is within `WINDOW` of `near` when given.
    fn nearest(&self, p: [f32; 3], near: Option<f32>) -> Option<(usize, f32)> {
        let c = self.circuit;
        let ok = |n: &TrackNode| near.is_none_or(|d| {
            let g = (n.distance - d).rem_euclid(c);
            g.min(c - g) <= WINDOW
        });
        let best = |windowed: bool| {
            self.nodes
                .iter()
                .enumerate()
                .filter(|(_, n)| !windowed || ok(n))
                .map(|(i, n)| (i, dot(sub(n.position, p), sub(n.position, p))))
                .min_by(|a, b| a.1.total_cmp(&b.1))
        };
        best(true).or_else(|| best(false))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Countdown,
    Racing,
    Finished,
}

/// What the HUD draws (the drawing itself comes later): all times in seconds from tick counts.
#[derive(Clone, Debug, PartialEq)]
pub struct Hud {
    /// 3, 2 or 1 during the countdown.
    pub countdown: Option<u32>,
    pub go: bool,
    /// 1-based lap in progress, capped at `laps`.
    pub lap: u32,
    pub laps: u32,
    pub lap_time: f32,
    pub last_lap: Option<f32>,
    pub best_lap: Option<f32>,
    pub race_time: f32,
    pub position: u32,
    pub racers: u32,
    pub finished: bool,
}

impl Hud {
    pub fn line(&self) -> String {
        let t = |s: f32| format!("{}:{:06.3}", (s / 60.0) as u32, s % 60.0);
        let head = match (self.countdown, self.go) {
            (Some(n), _) => format!("{n}"),
            (None, true) => "GO".to_string(),
            _ => format!("lap {}/{} {}", self.lap, self.laps, t(self.lap_time)),
        };
        format!("{head} | pos {}/{} | race {} | best {}{}", self.position, self.racers, t(self.race_time), self.best_lap.map_or("-".into(), t), if self.finished { " | finished" } else { "" })
    }
}

#[derive(Clone, Debug)]
pub struct Race {
    pub phase: Phase,
    pub laps: u32,
    pub laps_done: u32,
    /// Ticks since the go (frozen while a replay runs).
    pub race_ticks: u32,
    /// Ticks of start cinematic before the countdown (docs/27 section 9); the controls stay locked.
    pub pre: u32,
    countdown_left: u32,
    /// Rolling start of the original: the sequence is the whole wait, no 3-2-1 and no GO flash.
    flying: bool,
    lap_start: u32,
    pub lap_ticks: Vec<u32>,
    /// Side of the lap line at the previous tick; `None` after a teleport so that a jump is never a crossing.
    last_side: Option<f32>,
    pub crossed_start: bool,
    tracked: bool,
    mid_lap: bool,
    /// Distance along the lap of the car (node resolution), metres from the line.
    pub progress: f32,
    /// Node index of the last checkpoint passed (respawn point).
    pub checkpoint: usize,
}

impl Race {
    pub fn new(laps: u32) -> Race {
        Race { phase: Phase::Countdown, laps, laps_done: 0, race_ticks: 0, pre: 0, countdown_left: COUNTDOWN_TICKS, flying: false, lap_start: 0, lap_ticks: Vec::new(), last_side: None, crossed_start: false, tracked: false, mid_lap: false, progress: 0.0, checkpoint: 0 }
    }

    /// The rolling start of the original (docs/38): `FLYING_START_TICKS` of sequence, the cars launching in its last
    /// `LAUNCH_BEFORE_GO_TICKS`, then the race is live with no countdown.
    pub fn flying(laps: u32) -> Race {
        Race { flying: true, pre: FLYING_START_TICKS, ..Race::new(laps) }
    }

    /// The scripted launch is running: the cars drive off before the controls are released.
    pub fn launching(&self) -> bool {
        self.flying && self.phase == Phase::Countdown && self.pre <= LAUNCH_BEFORE_GO_TICKS
    }

    /// Controls are neutral until the go and after the finish.
    pub fn locked(&self) -> bool {
        self.phase != Phase::Racing
    }

    /// The car was moved by something other than driving (respawn, replay): forget the previous side of the line.
    pub fn teleported(&mut self) {
        self.last_side = None;
    }

    /// The car was put `s` metres along the lap, beyond the window of the node search.
    pub fn reseed(&mut self, track: &Track, s: f32) {
        self.teleported();
        self.progress = s.rem_euclid(track.circuit);
        self.tracked = true;
    }

    /// One tick with the car origin at `p`.
    pub fn update(&mut self, track: &Track, p: [f32; 3]) {
        if self.phase == Phase::Countdown && self.pre > 0 {
            self.pre -= 1;
            if self.flying && self.pre == 0 {
                self.phase = Phase::Racing;
            }
        } else if self.phase == Phase::Countdown {
            self.countdown_left -= 1;
            if self.countdown_left == 0 {
                self.phase = Phase::Racing;
            }
        } else if self.phase == Phase::Racing {
            self.race_ticks += 1;
        }
        if let Some((i, d2)) = track.nearest(p, self.tracked.then_some(self.progress)) {
            self.progress = track.nodes[i].distance;
            self.tracked = true;
            if d2 <= ON_TRACK_RADIUS * ON_TRACK_RADIUS {
                self.checkpoint = i;
            }
        }
        let half = track.circuit * 0.5;
        if (self.progress - half).abs() <= track.circuit * 0.1 {
            self.mid_lap = true;
        }
        let (side, inside) = track.line_side(p);
        let crossed = self.last_side.is_some_and(|s| s < 0.0) && side >= 0.0 && inside;
        self.last_side = Some(side);
        if crossed && self.phase == Phase::Racing {
            self.crossed_start = true;
            if self.mid_lap {
                self.mid_lap = false;
                self.lap_ticks.push(self.race_ticks - self.lap_start);
                self.lap_start = self.race_ticks;
                self.laps_done += 1;
                if self.laps_done >= self.laps {
                    self.phase = Phase::Finished;
                }
            }
        }
    }

    /// Where the last checkpoint puts the car: origin and forward direction.
    pub fn respawn_point(&self, track: &Track) -> Option<([f32; 3], [f32; 3])> {
        let n = track.nodes.get(self.checkpoint)?;
        Some(([n.position[0], n.position[1] + RESPAWN_HEIGHT, n.position[2]], n.forward))
    }

    /// Metres covered since the grid, to rank racers: laps done plus the part of the current one.
    pub fn distance(&self, track: &Track) -> f32 {
        let p = if self.crossed_start { self.progress } else { self.progress - track.circuit };
        self.laps_done as f32 * track.circuit + p
    }

    /// Place among this racer and `others` (their `distance`), 1 is first.
    pub fn place(&self, track: &Track, others: &[f32]) -> u32 {
        let me = self.distance(track);
        1 + others.iter().filter(|&&d| d > me).count() as u32
    }

    pub fn hud(&self, others: usize, place: u32) -> Hud {
        let s = |t: u32| t as f32 / TICK_HZ;
        let counting = self.phase == Phase::Countdown;
        let lap_time = if counting { 0.0 } else { s(self.race_ticks - self.lap_start) };
        Hud {
            countdown: (counting && self.pre == 0 && !self.flying).then(|| self.countdown_left.div_ceil(60)),
            go: self.phase == Phase::Racing && self.race_ticks < GO_FLASH_TICKS && !self.flying,
            lap: (self.laps_done + 1).min(self.laps),
            laps: self.laps,
            lap_time,
            last_lap: self.lap_ticks.last().map(|&t| s(t)),
            best_lap: self.lap_ticks.iter().min().map(|&t| s(t)),
            race_time: s(self.race_ticks),
            position: place,
            racers: others as u32 + 1,
            finished: self.phase == Phase::Finished,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A straight 1000 m circuit along +x (as a loop in the distance), line at x = 0, a node every 100 m, 25 m half width.
    fn track() -> Track {
        let line = Checkpoint { position: [0.0; 3], rows: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], size: [0.1, 10.0, 25.0], link: 0, hit_fraction: 0.0, next_checkpoint: 0, next_link: 0 };
        let nodes: Vec<TrackNode> = (0..10).map(|i| TrackNode { position: [i as f32 * 100.0, 0.0, 0.0], forward: [1.0, 0.0, 0.0], distance: i as f32 * 100.0 }).collect();
        Track { line, circuit: 1000.0, route: nodes.clone(), nodes }
    }

    #[test]
    fn at_places_a_point_between_the_nodes_and_wraps_the_lap() {
        let t = track();
        assert_eq!(t.at(150.0), Some(([150.0, 0.0, 0.0], [1.0, 0.0, 0.0])));
        assert_eq!(t.at(1000.0 + 25.0).map(|p| p.0), Some([25.0, 0.0, 0.0]));
    }

    fn lap(r: &mut Race, t: &Track) {
        // from x = -10 around the loop: positions jump along the circuit like a fast car
        for x in [-10.0, 50.0, 250.0, 450.0, 550.0, 750.0, 950.0] {
            r.update(t, [x, 0.0, 0.0]);
        }
    }

    #[test]
    fn countdown_locks_the_controls_for_three_seconds_then_goes() {
        let t = track();
        let mut r = Race::new(3);
        for k in 0..COUNTDOWN_TICKS {
            assert!(r.locked(), "tick {k}");
            let hud = r.hud(0, 1);
            assert_eq!(hud.countdown, Some(3 - k / 60), "tick {k}");
            r.update(&t, [-10.0, 0.0, 0.0]);
        }
        assert_eq!(r.phase, Phase::Racing);
        assert!(r.hud(0, 1).go && r.hud(0, 1).countdown.is_none());
        for _ in 0..GO_FLASH_TICKS {
            r.update(&t, [-10.0, 0.0, 0.0]);
        }
        assert!(!r.hud(0, 1).go);
    }

    #[test]
    fn flying_start_is_live_after_five_seconds_with_no_countdown_and_launches_2_5_s_before() {
        let t = track();
        let mut r = Race::flying(3);
        for k in 0..FLYING_START_TICKS {
            assert!(r.locked(), "tick {k}");
            assert_eq!(r.launching(), k >= FLYING_START_TICKS - LAUNCH_BEFORE_GO_TICKS, "tick {k}");
            let hud = r.hud(0, 1);
            assert!(hud.countdown.is_none() && !hud.go, "tick {k}");
            r.update(&t, [-10.0, 0.0, 0.0]);
        }
        assert_eq!((r.phase, r.locked(), r.launching()), (Phase::Racing, false, false));
        assert!(!r.hud(0, 1).go);
        println!("FIG flying.live_after_ticks={FLYING_START_TICKS} flying.launch_before_go_ticks={LAUNCH_BEFORE_GO_TICKS}");
    }

    #[test]
    fn start_line_crossing_is_not_a_lap_and_a_full_circuit_is() {
        let t = track();
        let mut r = Race::new(2);
        r.phase = Phase::Racing;
        lap(&mut r, &t);
        assert_eq!(r.laps_done, 0, "crossing the line from the grid starts lap 1");
        lap(&mut r, &t);
        assert_eq!((r.laps_done, r.phase), (1, Phase::Racing));
        assert_eq!(r.hud(0, 1).lap, 2);
        lap(&mut r, &t);
        assert_eq!((r.laps_done, r.phase), (2, Phase::Finished));
        assert!(r.hud(0, 1).finished && r.locked());
        assert_eq!(r.lap_ticks.len(), 2);
    }

    #[test]
    fn a_shortcut_across_the_line_without_the_half_lap_gate_is_not_a_lap() {
        let t = track();
        let mut r = Race::new(3);
        r.phase = Phase::Racing;
        for x in [-10.0, 50.0] {
            r.update(&t, [x, 0.0, 0.0]);
        }
        for _ in 0..3 {
            for x in [-5.0, 5.0] {
                r.update(&t, [x, 0.0, 0.0]);
            }
        }
        assert_eq!(r.laps_done, 0);
    }

    #[test]
    fn outside_the_gate_or_backwards_is_not_a_crossing_and_a_teleport_never_is() {
        let t = track();
        let mut r = Race::new(3);
        r.phase = Phase::Racing;
        r.mid_lap = true;
        r.update(&t, [-5.0, 0.0, 40.0]);
        r.update(&t, [5.0, 0.0, 40.0]);
        r.update(&t, [5.0, 0.0, 0.0]);
        r.update(&t, [-5.0, 0.0, 0.0]);
        assert_eq!(r.laps_done, 0);
        r.teleported();
        r.update(&t, [5.0, 0.0, 0.0]);
        assert_eq!(r.laps_done, 0);
    }

    #[test]
    fn checkpoint_follows_the_car_and_respawn_point_is_above_it() {
        let t = track();
        let mut r = Race::new(3);
        r.phase = Phase::Racing;
        for x in [-10.0, 30.0, 120.0, 330.0] {
            r.update(&t, [x, 0.0, 3.0]);
        }
        assert_eq!(r.checkpoint, 3);
        let (p, f) = r.respawn_point(&t).unwrap();
        assert_eq!((p, f), ([300.0, RESPAWN_HEIGHT, 0.0], [1.0, 0.0, 0.0]));
        // far from every node (off the track): the checkpoint stays
        r.update(&t, [330.0, 0.0, 500.0]);
        assert_eq!(r.checkpoint, 3);
    }

    #[test]
    fn places_rank_by_laps_then_distance() {
        let t = track();
        let mut r = Race::new(3);
        r.phase = Phase::Racing;
        r.update(&t, [-10.0, 0.0, 0.0]);
        r.update(&t, [10.0, 0.0, 0.0]);
        let me = r.distance(&t);
        assert_eq!(r.place(&t, &[me + 1.0, me - 1.0]), 2);
        assert_eq!(r.hud(2, 2).racers, 3);
    }

    #[test]
    fn hud_line_formats_times() {
        let mut r = Race::new(3);
        r.phase = Phase::Racing;
        r.race_ticks = 60 * 75 + 30;
        assert_eq!(r.hud(0, 1).line(), "lap 1/3 1:15.500 | pos 1/1 | race 1:15.500 | best -");
    }
}
