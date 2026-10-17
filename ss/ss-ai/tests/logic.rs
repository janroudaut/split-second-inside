//! Tests with analytic expectations (no game data).

use ss_ai::control::{Controls, DriveInput, DriveTarget, Driver, FRAME_DT, Tweaks, VehicleControl};
use ss_ai::dcb::{Mode, ProfileOverride, RaceSetupDcb, SkillTerms};
use ss_ai::difficulty_gen::DifficultySetting;
use ss_ai::manager::{Actor, Cooldowns, Hooks, Manager, PendingRoute, RouteKind, arm};
use ss_ai::params::{self, Value};
use ss_ai::player::{self, Action, Context, Kind};
use ss_ai::queue::{CAPACITY, EventQueue};
use ss_ai::skill::{Amplitudes, Config, DriverScript, Frame, Neighbour, neighbour_rules, skill_gain};
use std::cell::RefCell;
use std::rc::Rc;

fn close(a: f32, b: f32, eps: f32) -> bool {
    (a - b).abs() <= eps
}

#[test]
fn params_reader_handles_escapes_prefixes_and_values() {
    let text = "!directory: /A\n\n/A/G:\n\t'002;Distance for the AI just ahead of the player to start reducing it\\'s skill' = 100.0 (0.0, 500.0);\n\
                \t'000;Speed multiplier' = [ 0.6 0.65 1.0 ] (0.0, 2.0);\n\tName = THE HAMMER;\n\t'001;Fail Safe mechanism enabled' = true;\n\t'Player  3 Final Distance' = -300.0 (-10000.0, 10000.0);\n";
    let p = params::parse(text);
    let g = p.group("/A/G").unwrap();
    assert_eq!(g.entries[0].name, "Distance for the AI just ahead of the player to start reducing it's skill");
    assert_eq!(g.entries[0].range, Some((0.0, 500.0)));
    assert_eq!(g.get("Speed multiplier"), Some(&Value::List(vec![0.6, 0.65, 1.0])));
    assert_eq!(g.get("Name"), Some(&Value::Str("THE HAMMER".into())));
    assert_eq!(g.get("Fail Safe mechanism enabled"), Some(&Value::Bool(true)));
    assert_eq!(g.float("Player  3 Final Distance"), Some(-300.0));
}

#[test]
fn setter_binds_loops_and_the_duplicate_registration() {
    let mut s = DifficultySetting::default();
    assert!(s.set("Player  2 Initial Distance", &Value::Float(-175.0)));
    assert!(s.set("Player  7 Final Distance", &Value::Float(5.0)));
    assert!(!s.set("Player  8 Final Distance", &Value::Float(5.0)));
    assert!(s.set("Powerplay chances multiplier when player is in the 8 leaderboard position", &Value::Float(0.5)));
    assert_eq!((s.initial_distance[2], s.final_distance[7], s.place_multiplier[7]), (-175.0, 5.0, 0.5));
    // both names write +0xd4; +0xe4 is never written by a file variable
    assert!(s.set("Distance for the AI just behind the player to use the maximum skill", &Value::Float(900.0)));
    assert_eq!((s.just_behind_max, s.any_behind_max), (900.0, 700.0));
    assert!(s.set("Distance for any AI behind the player to force the maximum skill", &Value::Float(950.0)));
    assert_eq!((s.just_behind_max, s.any_behind_max), (950.0, 700.0));
    assert!(!s.set("Fail Safe mechanism enabled", &Value::Float(1.0)));
}

#[test]
fn constructor_defaults_are_replayed_from_the_exe() {
    let d = DifficultySetting::default();
    assert_eq!((d.max_distance_powerplay_m, d.powerbar_gain_skill0, d.shortcut_chance_per_lap), (75.0, 1.0, 0.1));
    assert_eq!(d.place_multiplier, [1.0, 0.9, 0.75, 0.55, 0.4, 0.25, 0.1, 0.0]);
    assert_eq!((d.just_ahead_start, d.just_ahead_min, d.just_behind_start, d.just_behind_max), (250.0, 350.0, 250.0, 350.0));
    assert_eq!((d.any_ahead_start, d.any_ahead_min, d.any_behind_start, d.any_behind_max), (500.0, 700.0, 500.0, 700.0));
    assert!(d.fail_safe);
    assert_eq!(d.speed_multiplier.values, vec![1.0; 10]);
    assert_eq!((d.end_distance_start_reducing, d.end_distance_no_increase, d.script_end_race_fraction), (800.0, 300.0, 0.9));
    assert_eq!(d.initial_distance, [0.0; 8]);
    assert_eq!(d.time_to_set_skill1, 10.0);
}

#[test]
fn speed_curve_is_piecewise_linear_over_ten_points() {
    let mut d = DifficultySetting::default();
    d.speed_multiplier.values = vec![0.6, 0.65, 0.7, 0.75, 0.8, 0.8, 0.85, 0.9, 0.95, 1.0];
    assert!(close(d.speed_multiplier_at(0.0), 0.6, 1e-6));
    assert!(close(d.speed_multiplier_at(1.0), 1.0, 1e-6));
    assert!(close(d.speed_multiplier_at(2.0 / 9.0), 0.7, 1e-6));
    assert!(close(d.speed_multiplier_at(0.05), 0.6 + 0.05 * 0.45, 1e-6));
    assert!(close(d.speed_multiplier_at(0.5), 0.8, 1e-6));
}

#[test]
fn gain_is_linear_in_the_normalised_gap_and_asymmetric() {
    let b = DifficultySetting::default();
    let amp = Amplitudes::default();
    assert_eq!((amp.initial_min, amp.initial_max, amp.final_min, amp.final_max), (0.3, 0.3, 0.1, 0.2));
    // start of the race, t = 0: both sides 0.3
    assert!(close(skill_gain(100.0, 5000.0, 200.0, 0.0, &amp, &b), 0.15, 1e-6));
    assert!(close(skill_gain(-100.0, 5000.0, 200.0, 0.0, &amp, &b), -0.15, 1e-6));
    // saturated gap
    assert!(close(skill_gain(900.0, 5000.0, 200.0, 0.0, &amp, &b), 0.3, 1e-6));
    // end of the race, t = 1: raise 0.2, lower 0.1
    assert!(close(skill_gain(900.0, 5000.0, 200.0, 1.0, &amp, &b), 0.2, 1e-6));
    assert!(close(skill_gain(-900.0, 5000.0, 200.0, 1.0, &amp, &b), -0.1, 1e-6));
    // midway amplitudes: min 0.2, max 0.25
    assert!(close(skill_gain(-200.0, 5000.0, 200.0, 0.5, &amp, &b), -0.2, 1e-6));
    assert!(close(skill_gain(200.0, 5000.0, 200.0, 0.5, &amp, &b), 0.25, 1e-6));
    assert_eq!(skill_gain(0.0, 5000.0, 200.0, 0.3, &amp, &b), 0.0);
}

#[test]
fn raising_is_cut_near_the_finish_but_lowering_is_not() {
    let b = DifficultySetting::default(); // 300 .. 800 m
    let amp = Amplitudes::default();
    assert_eq!(skill_gain(200.0, 299.0, 200.0, 0.0, &amp, &b), 0.0);
    assert!(close(skill_gain(200.0, 550.0, 200.0, 0.0, &amp, &b), 0.3 * 0.5, 1e-6)); // ramp midway
    assert!(close(skill_gain(200.0, 800.0, 200.0, 0.0, &amp, &b), 0.3, 1e-6));
    assert!(close(skill_gain(-200.0, 100.0, 200.0, 0.0, &amp, &b), -0.3, 1e-6));
}

#[test]
fn neighbour_rules_pull_toward_one_or_zero() {
    let b = DifficultySetting::default();
    let n = |my_place, ref_place, my, rf| Neighbour { my_place, ref_place, my_progress_m: my, ref_progress_m: rf };
    // human directly ahead in the ranking (ref_place = my_place - 1), 300 m in front: halfway between 250 and 350
    assert!(close(neighbour_rules(0.4, &n(3, 2, 0.0, 300.0), &b), 0.7, 1e-6));
    assert_eq!(neighbour_rules(0.4, &n(3, 2, 0.0, 249.0), &b), 0.4);
    assert_eq!(neighbour_rules(0.4, &n(3, 2, 0.0, 350.0), &b), 1.0);
    // human directly behind (place + 1), AI 300 m ahead: halfway toward 0
    assert!(close(neighbour_rules(0.4, &n(2, 3, 300.0, 0.0), &b), 0.2, 1e-6));
    assert_eq!(neighbour_rules(0.4, &n(2, 3, 350.0, 0.0), &b), 0.0);
    // not adjacent, AI ahead by 600 m (500..700): halfway toward 0
    assert!(close(neighbour_rules(0.4, &n(2, 6, 600.0, 0.0), &b), 0.2, 1e-6));
    assert_eq!(neighbour_rules(0.4, &n(2, 6, 700.0, 0.0), &b), 0.0);
    // not adjacent, AI behind by 600 m: toward 1 (500..700)
    assert!(close(neighbour_rules(0.4, &n(6, 2, 0.0, 600.0), &b), 0.7, 1e-6));
    assert_eq!(neighbour_rules(0.4, &n(6, 2, 0.0, 800.0), &b), 1.0);
    assert_eq!(neighbour_rules(0.4, &n(6, 2, 0.0, 400.0), &b), 0.4);
}

#[test]
fn fail_safe_off_disables_the_neighbour_rules() {
    let mut b = DifficultySetting::default();
    b.fail_safe = false;
    let n = Neighbour { my_place: 3, ref_place: 2, my_progress_m: 0.0, ref_progress_m: 1000.0 };
    assert_eq!(neighbour_rules(0.4, &n, &b), 0.4);
}

fn cfg() -> Config {
    Config { block: DifficultySetting { time_to_set_skill1: 0.0, ..DifficultySetting::default() }, amplitudes: Amplitudes::default(), buffer_m: 200.0, human_skill: 1.0 }
}

fn frame(progress: f32, rf: f32, elapsed: f32) -> Frame {
    Frame {
        reference: Some(Neighbour { my_place: 3, ref_place: 4, my_progress_m: progress, ref_progress_m: rf }),
        laps_completed: 0,
        lap_fraction: 0.25,
        lap_count: 3,
        lap_length_m: 5000.0,
        progress_m: progress,
        elapsed_s: elapsed,
    }
}

#[test]
fn tick_at_the_ideal_gap_keeps_the_base_skill() {
    let mut s = DriverScript { initial_distance_m: -250.0, final_distance_m: -700.0, base_skill: 0.55, progress: 0.0, forced: None };
    // t = (0.25 / 3) / 0.9, ideal = -250 + (-450) t; the AI sits exactly at the ideal gap, human directly behind but far
    let t = (0.25_f32 / 3.0) / 0.9;
    let ideal = -250.0 - 450.0 * t;
    let r = s.tick(&frame(1000.0 + ideal, 1000.0, 5.0), &cfg());
    assert!(close(s.progress, t, 1e-6));
    assert!(close(r.ideal_distance_m, ideal, 1e-3));
    assert!(close(r.distance_from_player_m, ideal, 1e-3));
    // 250 m behind a human who is in front in the ranking (ref_place 4 = place + 1 means the human is behind) -> no rule fires
    assert!(close(r.skill, 0.55, 1e-5), "{}", r.skill);
}

#[test]
fn tick_boosts_an_ai_that_fell_behind_its_slot() {
    let mut s = DriverScript { initial_distance_m: -250.0, final_distance_m: -250.0, base_skill: 0.5, progress: 0.0, forced: None };
    // 200 m further back than the ideal -> x = 1, amplitude 0.3 - 0.2 t (t = 0.0926): positive side = 0.3 + (0.2-0.3) t
    let t = (0.25_f32 / 3.0) / 0.9;
    let pos = 0.3 + (0.2 - 0.3) * t;
    let r = s.tick(&frame(1000.0 - 450.0, 1000.0, 5.0), &cfg());
    assert!(close(r.skill, (0.5 + pos).min(1.0), 1e-5), "{}", r.skill);
}

#[test]
fn skill_is_one_before_the_start_delay_and_without_reference() {
    let mut s = DriverScript { initial_distance_m: 0.0, final_distance_m: 0.0, base_skill: 0.2, progress: 0.0, forced: None };
    let mut c = cfg();
    c.block.time_to_set_skill1 = 6.0;
    assert_eq!(s.tick(&frame(0.0, 0.0, 5.9), &c).skill, 1.0);
    assert!(s.tick(&frame(0.0, 0.0, 6.0), &c).skill < 1.0);
    let mut f = frame(0.0, 0.0, 10.0);
    f.reference = None;
    c.human_skill = 0.9;
    assert_eq!(s.tick(&f, &c).skill, 0.9);
    s.forced = Some(0.33);
    assert_eq!(s.tick(&f, &c).skill, 0.33);
}

#[test]
fn skill_is_clamped_to_unit_interval() {
    let mut s = DriverScript { initial_distance_m: 0.0, final_distance_m: 0.0, base_skill: 1.1, progress: 0.0, forced: None };
    assert_eq!(s.tick(&frame(-300.0, 0.0, 9.0), &cfg()).skill, 1.0);
    s.base_skill = -0.4;
    assert_eq!(s.tick(&frame(300.0, 0.0, 9.0), &cfg()).skill, 0.0);
}

fn input() -> DriveInput {
    DriveInput { dt: 1.0 / 30.0, heading: [0.0, 1.0], speed: 50.0, forward: 1.0, speed_limit: 200.0, ..DriveInput::default() }
}

#[test]
fn steering_demand_is_angle_over_half_pi() {
    let d = Driver::default();
    let i = input();
    let t = |x: f32, z: f32| DriveTarget { pos: [x, z], dest_speed: 50.0, controls_override: None };
    assert_eq!(d.steering_demand(&i, &t(0.0, 10.0)), 0.0);
    assert!(close(d.steering_demand(&i, &t(10.0, 10.0)), 0.5, 1e-5)); // 45 degrees
    assert!(close(d.steering_demand(&i, &t(10.0, 0.0)), 1.0, 1e-5)); // 90 degrees
    assert!(close(d.steering_demand(&i, &t(10.0, -10.0)), 1.0, 1e-5)); // behind: capped at 90 degrees
    // below 0.1 rad: 10 * a^2 * 2/pi
    let a = 0.05_f32;
    let want = 10.0 * a * a * (2.0 / std::f32::consts::PI);
    assert!(close(d.steering_demand(&i, &t(a.sin() * 10.0, a.cos() * 10.0)), want, 1e-5));
    assert_eq!(d.steering_demand(&i, &t(0.0, 0.0)), 0.0);
}

#[test]
fn pedals_follow_the_speed_error_bands() {
    let d = Driver::default(); // +10 full throttle, -10 start braking, -30 full braking
    let mut i = input();
    let mut t = DriveTarget { dest_speed: 100.0, ..DriveTarget::default() };
    i.speed = 60.0; // e = 40
    assert_eq!(d.pedals(&i, &t), (1.0, 0.0));
    i.speed = 100.0; // e = 0 -> (0 + 10) / 20
    assert_eq!(d.pedals(&i, &t), (0.5, 0.0));
    i.speed = 115.0; // e = -15 -> brake 1 - (15) / 20 = 0.25
    let (th, br) = d.pedals(&i, &t);
    assert_eq!(th, 0.0);
    assert!(close(br, 1.0 - (-15.0 + 30.0) / 20.0, 1e-6));
    i.speed = 140.0; // e = -40
    assert_eq!(d.pedals(&i, &t), (0.0, 1.0));
    // limit below the destination: target is the limit, full throttle
    i.speed_limit = 80.0;
    i.speed = 79.0;
    assert_eq!(d.pedals(&i, &t), (1.0, 0.0));
    // reversing counts as a negative speed
    i.speed_limit = 200.0;
    i.speed = 5.0;
    i.forward = -1.0;
    t.dest_speed = 0.0;
    assert_eq!(d.pedals(&i, &t), (0.75, 0.0)); // e = 0 - (-5)
    t.controls_override = Some((0.3, 0.7));
    assert_eq!(d.pedals(&i, &t), (0.3, 0.7));
}

#[test]
fn pi_steer_signs_the_error_and_has_a_dead_zone() {
    let mut d = Driver::default();
    let i = input();
    // heading (0, 1): a target at +x gives a negative error, at -x a positive one
    let t_left = DriveTarget { pos: [-10.0, 10.0], dest_speed: 50.0, controls_override: None };
    let t_right = DriveTarget { pos: [10.0, 10.0], dest_speed: 50.0, controls_override: None };
    let a = d.steering_demand(&i, &t_left);
    let l = d.pi_steer(&i, &t_left, a);
    let mut d2 = Driver::default();
    let r = d2.pi_steer(&i, &t_right, a);
    assert_eq!(l, -r);
    assert_eq!(l, 1.0); // KP = 10, demand 0.5: saturated
    // tiny error under the dead zone: 10 * err < 0.01
    let mut d3 = Driver::default();
    assert_eq!(d3.pi_steer(&i, &t_right, 0.0009), 0.0);
    assert!(close(d3.pi_steer(&i, &t_right, 0.05), -0.5, 1e-6));
}

#[test]
fn pi_history_feeds_the_derivative_term() {
    let mut d = Driver::default();
    d.tweaks.kp = 0.0;
    d.tweaks.kd = 1.0;
    let i = input();
    let t = DriveTarget { pos: [-1.0, 10.0], dest_speed: 50.0, controls_override: None };
    // history is zero at first: derivative = err - h[5] = err; after 5 more pushes h[5] holds the first error
    let first = d.pi_steer(&i, &t, 0.1);
    assert!(close(first, 0.1, 1e-6));
    for _ in 0..4 {
        d.pi_steer(&i, &t, 0.1);
    }
    // five pushes filled indices 5..=9 with 0.1: the derivative is now 0 and the mean 0.5 / 10
    let v = d.pi_steer(&i, &t, 0.1);
    assert_eq!(v, 0.0);
    assert!(close(d.last_mean, 0.05, 1e-7) && d.last_derivative == 0.0);
}

#[test]
fn drive_rate_limits_steering_and_caps_steer_plus_brake() {
    let mut d = Driver::default();
    let i = input();
    let t = DriveTarget { pos: [10.0, 10.0], dest_speed: 50.0, controls_override: None };
    // PI saturates at 1.0; the rate limit is 10 * (1/30) per call
    let c = d.drive(&i, &t, 0.0);
    assert!(close(c.steer, -10.0 * FRAME_DT, 1e-6));
    assert_eq!(c.brake, 0.0);
    // from 0.9 the step saturates at 1.0
    let c = d.drive(&i, &t, -0.9);
    assert!(close(c.steer, -1.0, 1e-6));
    // braking hard at full steering: |brake| + |steer| capped at 1.2
    let mut slow = input();
    slow.speed = 160.0;
    let t2 = DriveTarget { pos: [10.0, 10.0], dest_speed: 100.0, controls_override: None };
    let mut d2 = Driver::default();
    let c = d2.drive(&slow, &t2, -1.0);
    assert!(close(c.steer.abs() + c.brake.abs(), 1.2, 1e-5), "{c:?}");
    assert!(close(c.brake / c.steer.abs(), 1.0, 1e-5));
    // a human-controlled car is not limited
    let mut h = slow;
    h.is_human = true;
    let c = Driver::default().drive(&h, &t2, 0.0);
    assert_eq!((c.steer, c.brake), (-1.0, 1.0));
}

#[test]
fn controls_record_writes_through_the_vehicle_interface() {
    #[derive(Default)]
    struct V(Vec<(&'static str, f32)>);
    impl VehicleControl for V {
        fn set_steer(&mut self, v: f32) {
            self.0.push(("steer", v));
        }
        fn set_throttle(&mut self, v: f32) {
            self.0.push(("throttle", v));
        }
        fn set_brake(&mut self, v: f32) {
            self.0.push(("brake", v));
        }
    }
    let mut v = V::default();
    Controls { brake: 0.1, throttle: 0.2, steer: -0.3, flag_cd: true }.apply(&mut v);
    assert_eq!(v.0, vec![("steer", -0.3), ("throttle", 0.2), ("brake", 0.1)]);
    let t = Tweaks::default();
    assert_eq!((t.kp, t.ki, t.kd, t.max_steering_velocity, t.steer_brake_sum_limit), (10.0, 0.0, 0.0, 10.0, 1.2));
}

#[test]
fn queue_holds_512_ids_and_ignores_the_rest() {
    let mut q = EventQueue::default();
    for i in 0..CAPACITY as u32 {
        assert!(q.push(i));
    }
    assert!(!q.overflowed());
    assert!(!q.push(9999));
    assert!(q.overflowed());
    assert_eq!((q.len(), q.ids()[511]), (512, 511));
    q.clear();
    assert!(q.is_empty());
}

#[test]
fn producer_pushes_type_4_events_from_the_last_entry_down() {
    let mut q = EventQueue::default();
    q.collect_type4([&[(10, 4), (11, 2), (12, 4)], &[(20, 4), (21, 3)]]);
    assert_eq!(q.ids(), &[12, 10, 20]);
}

#[test]
fn driver_kinds_build_contexts_then_actions() {
    use Action::*;
    assert_eq!(player::contexts(Kind::Player), &[Context::PlayerDriving, Context::Powerplay]);
    assert_eq!(player::contexts(Kind::DemolitionBoss), &[Context::DemolitionBossDriving, Context::Powerplay]);
    assert_eq!(player::contexts(Kind::NemesisTruck), &[Context::NemesisTruckDriving]);
    assert!(player::FORZA_LIKE_DEFAULT);
    let on = |c| player::actions(c, true);
    let off = |c| player::actions(c, false);
    assert_eq!(on(Context::PlayerDriving), &[FollowCloseRacingLine, Drift, Respawn, TurnAround, HoldFormation]);
    assert_eq!(off(Context::PlayerDriving), &[FollowRacingLine, Respawn, TurnAround, HoldFormation]);
    assert_eq!(on(Context::DemolitionBossDriving), on(Context::PlayerDriving));
    assert_eq!(on(Context::NemesisDemolitionDriving), &[DroneFollowRacingLane]);
    assert_eq!(off(Context::NemesisDemolitionDriving), &[FollowRacingLine]);
    assert_eq!(on(Context::NemesisTruckDriving), &[TruckFollowRacingLine, NemesisBlockVehicle]);
    assert_eq!(on(Context::NemesisTruckDriving), off(Context::NemesisTruckDriving));
    assert_eq!(on(Context::Powerplay), &[TriggerPowerplay, GainPowerBar, TriggerNemesis]);
    assert!(player::has_powerplay(Kind::Player) && player::has_powerplay(Kind::DemolitionBoss));
    assert!(!player::has_powerplay(Kind::TutorialDrone) && !player::has_powerplay(Kind::NemesisDemolition));
    assert_eq!(Kind::from_index(4), Some(Kind::TutorialDrone));
    assert_eq!(Kind::from_index(5), None);
    assert_eq!(player::PLAYER_TICK.len(), 17);
}

struct Rec {
    id: usize,
    log: Rc<RefCell<Vec<String>>>,
    route: Option<RouteKind>,
}

impl Actor for Rec {
    type In = f32;
    type Out = f32;
    fn pre(&mut self, _: &mut f32) {
        self.log.borrow_mut().push(format!("pre{}", self.id));
    }
    fn update(&mut self, i: &f32, o: &mut f32) {
        *o = *i * 2.0;
        self.log.borrow_mut().push(format!("upd{}", self.id));
    }
    fn post(&mut self, _: &f32, _: &mut f32) {
        self.log.borrow_mut().push(format!("post{}", self.id));
    }
    fn pending_route(&mut self) -> Option<PendingRoute> {
        self.route.take().map(|kind| PendingRoute { kind })
    }
}

struct H {
    log: Rc<RefCell<Vec<String>>>,
    paused: bool,
}

impl Hooks for H {
    fn paused(&self) -> bool {
        self.paused
    }
    fn race_script(&mut self, running: bool, dt: f32) {
        self.log.borrow_mut().push(format!("script({running},{dt})"));
    }
    fn blackboards(&mut self) {
        self.log.borrow_mut().push("bb".into());
    }
}

fn mgr(log: &Rc<RefCell<Vec<String>>>, routes: [Option<RouteKind>; 2]) -> Manager<Rec> {
    Manager::new(vec![Rec { id: 0, log: log.clone(), route: routes[0] }, Rec { id: 1, log: log.clone(), route: routes[1] }])
}

#[test]
fn update_order_is_pause_pre_actors_post_blackboards() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut m = mgr(&log, [None, None]);
    let mut h = H { log: log.clone(), paused: false };
    let mut out = [0.0, 0.0];
    m.update(1.0 / 30.0, &[1.0, 2.0], &mut out, &mut h, &DifficultySetting::default(), 0.5);
    assert_eq!(*log.borrow(), ["script(false,0.033333335)", "pre0", "pre1", "upd0", "upd1", "post0", "post1", "bb"]);
    assert_eq!(out, [2.0, 4.0]);
    assert!(close(m.timer, 1.0 / 30.0, 1e-7) && close(m.clock, 1.0 / 30.0, 1e-7));
}

#[test]
fn paused_manager_only_advances_its_wrapper_clock() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut m = mgr(&log, [None, None]);
    let mut h = H { log: log.clone(), paused: true };
    m.update(0.5, &[1.0, 2.0], &mut [0.0; 2], &mut h, &DifficultySetting::default(), 0.5);
    assert!(log.borrow().is_empty());
    assert_eq!((m.clock, m.timer), (0.5, 0.0));
}

#[test]
fn race_start_latches_the_timer_and_enables_the_script() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut m = mgr(&log, [None, None]);
    let mut h = H { log: log.clone(), paused: false };
    m.update(2.0, &[0.0; 2], &mut [0.0; 2], &mut h, &DifficultySetting::default(), 0.5);
    m.set_mode(2);
    assert!(m.running);
    m.update(0.5, &[0.0; 2], &mut [0.0; 2], &mut h, &DifficultySetting::default(), 0.5);
    assert_eq!(m.elapsed(), 0.5);
    assert!(log.borrow().iter().any(|l| l.starts_with("script(true,0.5")));
    m.set_mode(0);
    assert_eq!(m.timer, 0.0);
}

#[test]
fn first_pending_route_arms_one_cooldown_and_cooldowns_count_down() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut m = mgr(&log, [Some(RouteKind::Shortcut), Some(RouteKind::Powerplay)]);
    let mut h = H { log: log.clone(), paused: false };
    let b = DifficultySetting::default(); // shortcut cooldown 20 .. 10, powerplay 10 .. 2
    m.update(0.0, &[0.0; 2], &mut [0.0; 2], &mut h, &b, 0.5);
    assert_eq!(m.cooldowns, Cooldowns { powerplay: 0.0, shortcut: 15.0, route_changer: 0.0 });
    m.update(1.0, &[0.0; 2], &mut [0.0; 2], &mut h, &b, 0.5);
    assert_eq!(m.cooldowns.shortcut, 14.0);
    let mut c = Cooldowns::default();
    arm(&mut c, RouteKind::Powerplay, &b, 2.0); // skill clamped to 1
    assert_eq!(c.powerplay, 2.0);
    arm(&mut c, RouteKind::RouteChanger, &b, -1.0);
    assert_eq!(c.route_changer, 20.0);
}

#[test]
fn initial_skill_is_the_sum_of_four_terms() {
    let mut dcb = RaceSetupDcb::default();
    dcb.easy = 0.55;
    dcb.medium = 0.8;
    dcb.hard = 1.1;
    let t = SkillTerms { profile: dcb.difficulty_choice(2), event: 0.05, vehicle: -0.02, track_circuit: 0.1 };
    assert!(close(t.initial_skill(ProfileOverride::None, &dcb), 1.1 + 0.05 - 0.02 + 0.1, 1e-6));
    assert!(close(t.initial_skill(ProfileOverride::Difficulty(0), &dcb), 0.55 + 0.05 - 0.02 + 0.1, 1e-6));
    assert!(close(t.initial_skill(ProfileOverride::Value(5.0), &dcb), 0.5 + 0.05 - 0.02 + 0.1, 1e-6));
    assert_eq!(dcb.difficulty_choice(1), 0.8);
    assert_eq!(dcb.difficulty_choice(7), 0.8);
    assert_eq!(dcb.difficulty_choice(3), dcb.demo);
    assert_eq!(RaceSetupDcb::default().demo, 0.7);
    assert_eq!(dcb.increment(Mode::Race, 9), None);
}
