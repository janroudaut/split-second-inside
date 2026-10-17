//! Engine holder at vehicle `+0x100` (settings `Engine`, `cfg+0x48c`): `0x8bdbb0` gathers the inputs, `0x8d0af0` computes
//! the acceleration term, `0x8d0530` the hammer-on launch assist and `0x8d0720` the gas turning torque.
//!
//! Outputs the drive routine reads: `+0x08` (`veh+0x108`, acceleration), `+0x0c` (`veh+0x10c`, hammer-on torque) and
//! `+0x10` (`veh+0x110`, traction-control factor). There is no gearbox in this model: the engine is a speed to
//! acceleration curve (`AccelerationVsSpeed`) with a skid variant, braking and reversing curves (docs/review/06b section 7.3).

use crate::interface::CarBody;
use crate::kinematics::MPH_PER_MPS;
use crate::settings::Engine;

const MPS_PER_MPH: f32 = 0.44694445; // 0xba7b7c
const STEER_FOR_HAMMER_ON: f32 = 0.7; // 0xbad4e0
const STEER_FOR_GAS_TURNING: f32 = 0.9; // 0xba1c50
const SKID_MIN_TIME: f32 = 2.0; // 0xbc4e78
const GAS_FULL_BAND: f32 = 0.2; // .data 0xd48b98
const YAW_RATE_FULL: f32 = 2.0; // .data 0xd48b88
const REVERSE_SPEED: f32 = 0.05; // 0xba108c
const PEDAL_THRESHOLD: f32 = 0.1; // 0xba0d5c
const TURNING_BRAKE_SPEED_MPH: f32 = 5.0; // 0xbc17a8

/// Fields of the holder. Constructor `0x8d04e0`: everything 0 except `+0x14` = 1.0 (overwritten each update with `veh+0x548`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineState {
    /// `+0x08` acceleration, `+0x0c` hammer-on engine torque, `+0x10` traction-control factor
    pub accel: f32,
    pub hammer_torque: f32,
    pub traction: f32,
    /// `+0x14` divisor of the wheel-speed argument of the acceleration curve (`veh+0x548`)
    pub speed_scale: f32,
    /// `+0x18` copy of the gas input
    pub gas: f32,
    /// `+0x1c` blend between the plain and the skid acceleration curves
    pub skid_blend: f32,
    /// `+0x20` time the gas has been held above `ThresholdForLettingOff`, `+0x24` extra steering grip while hammering on
    pub hammer_time: f32,
    pub extra_grip: f32,
    /// `+0x28` gas turning torque ramp in [0, 1]
    pub turning_ramp: f32,
    /// `+0x2c` hammer-on active, `+0x2d` reversing, `+0x2e` engine cut
    pub hammering: bool,
    pub reversing: bool,
    pub cut: bool,
}

impl Default for EngineState {
    fn default() -> Self {
        Self {
            accel: 0.0,
            hammer_torque: 0.0,
            traction: 0.0,
            speed_scale: 1.0,
            gas: 0.0,
            skid_blend: 0.0,
            hammer_time: 0.0,
            extra_grip: 0.0,
            turning_ramp: 0.0,
            hammering: false,
            reversing: false,
            cut: false,
        }
    }
}

/// Arguments of `0x8d0af0` after the body and the input state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EngineInputs {
    /// input state `veh+0x500`: steering `+0x00`, `+0x18`, `+0x38`
    pub steer: f32,
    pub p18: f32,
    pub p38: f32,
    /// mean of the two rear wheels' spins (times the settings word `+0xe0`, times 0.5)
    pub rear_wheel_speed: f32,
    /// body velocity along column 2
    pub forward_speed: f32,
    /// lateral speed of the rear mid-point
    pub rear_lateral_speed: f32,
    /// mean of the two rear wheels' `+0x64` (slip speed)
    pub rear_slip: f32,
    /// `max(0, -veh+0x14c)`, `veh+0x1890`, `veh+0x8c`
    pub gate: f32,
    pub all_wheels_time: f32,
    pub t8c: f32,
    /// `veh+0x1924 > 2.0 && veh+0x67c == 0x1d`
    pub flag: bool,
    pub dt: f32,
}

fn abs(x: f32) -> f32 {
    if 0.0 > x { -0.0 - x } else { x }
}

fn scale4(c: [f32; 4], m: f32) -> [f32; 4] {
    [m * c[0], m * c[1], m * c[2], m * c[3]]
}

impl EngineState {
    /// `0x8d0af0`.
    pub fn update<B: CarBody>(&mut self, s: &Engine, i: &EngineInputs, body: &mut B) {
        let x = (i.rear_wheel_speed * MPH_PER_MPS) / self.speed_scale;
        let gas = i.p38;
        let mut accel = s.acceleration_vs_speed.eval(x);
        let lateral_opposes = 0.0 > i.steer * i.rear_lateral_speed;
        if !(lateral_opposes || SKID_MIN_TIME > i.t8c || SKID_MIN_TIME > i.all_wheels_time) {
            let slip = abs(i.rear_lateral_speed);
            self.skid_blend = s.rear_slip_to_apply_skid_accel_curve.eval(slip);
            let skid = s.skid_acceleration_vs_speed.eval(x);
            accel = (skid - accel) * self.skid_blend + accel;
        } else {
            self.skid_blend = 0.0;
        }
        let braking_curve = s.engine_braking_vs_speed.eval(abs(x));
        let v = i.forward_speed;
        let sign = if 0.0 > v { -1.0 } else { 1.0 };
        let braking = -0.0 - (sign * braking_curve);
        let mut pedal = gas;
        if self.reversing {
            if gas > 0.0 {
                self.reversing = false;
            } else {
                accel = -s.reversing_vs_speed.eval(abs(x));
                pedal = i.p18;
            }
        } else if REVERSE_SPEED > gas && REVERSE_SPEED > v && i.p18 > PEDAL_THRESHOLD {
            self.reversing = true;
        }
        let mut out = if pedal >= GAS_FULL_BAND {
            let r = (pedal - GAS_FULL_BAND) / (1.0 - GAS_FULL_BAND);
            accel * (if r > 1.0 { 1.0 } else { r })
        } else {
            let t = 1.0 - pedal / GAS_FULL_BAND;
            (if t > 1.0 { 1.0 } else { t }) * braking
        };
        out *= MPS_PER_MPH;
        self.accel = out;
        self.traction = 1.0;
        if (i.gate > 0.0 && s.time_to_stabalise_drift_exit > i.gate)
            || s.time_to_stabalise_collision > i.t8c
            || s.time_to_stabalise_jump_landing > i.all_wheels_time
        {
            self.traction = s.stabalise_wheel_spin_traction_control_curve.eval(i.rear_slip);
        }
        if i.gate > 0.0 {
            let std = s.standard_driving_wheel_spin_traction_control_curve.eval(i.rear_slip);
            if self.traction > std {
                self.traction = std;
            }
        }
        self.hammer_on(s, i, body);
        self.gas_turning_torque(s, i, body);
        self.gas = gas;
        let mph = i.forward_speed * MPH_PER_MPS;
        let cut = self.cut
            || (!self.reversing && i.p18 > PEDAL_THRESHOLD && abs(i.steer) > PEDAL_THRESHOLD && mph > TURNING_BRAKE_SPEED_MPH);
        if cut {
            self.accel = 0.0;
        }
        if s.front_wheel_power > 0.0 && TURNING_BRAKE_SPEED_MPH > mph && i.p18 > PEDAL_THRESHOLD && i.p38 > PEDAL_THRESHOLD {
            self.accel = 0.0;
        }
    }

    /// `0x8d0530`: launch assist. Full gas with the wheel turned arms it; while armed it adds engine torque and a yaw torque.
    fn hammer_on<B: CarBody>(&mut self, s: &Engine, i: &EngineInputs, body: &mut B) {
        let armed_input = abs(i.steer) > STEER_FOR_HAMMER_ON && i.p38 >= 1.0;
        if !self.hammering {
            if s.threshold_for_letting_off > i.p38 {
                self.hammer_time = 0.0;
                self.hammering = false;
            } else {
                self.hammer_time = i.dt + self.hammer_time;
                self.hammering = armed_input && s.time_to_hammer_on > self.hammer_time && i.flag;
            }
        } else {
            self.hammering = i.p38 >= 1.0 && armed_input;
        }
        self.hammering = self.hammering && !self.reversing;
        if !self.hammering {
            self.extra_grip = 0.0;
            self.hammer_torque = 0.0;
            return;
        }
        self.extra_grip = s.extra_hammer_on_steering_grip;
        self.hammer_torque = s.hammer_on_engine_torque;
        let c1 = body.rotation_columns()[1];
        let w = body.angular_velocity();
        let yaw = ((w[2] * c1[2]) + (w[1] * c1[1])) + (w[0] * c1[0]);
        let ratio = abs(yaw) / YAW_RATE_FULL;
        let m = if ratio > 1.0 { 1.0 } else { ratio };
        let mag = -0.0 - (((1.0 - m) * s.hammer_on_yaw_torque) * i.steer);
        body.apply_torque(i.dt, scale4(c1, mag));
    }

    /// `0x8d0720`: gas turning torque.
    fn gas_turning_torque<B: CarBody>(&mut self, s: &Engine, i: &EngineInputs, body: &mut B) {
        if abs(i.steer) > STEER_FOR_GAS_TURNING && s.gas_threshold > i.p38 {
            self.turning_ramp = s.increment * i.dt + self.turning_ramp;
            if self.turning_ramp > 1.0 {
                self.turning_ramp = 1.0;
            }
            return;
        }
        let c1 = body.rotation_columns()[1];
        let w = body.angular_velocity();
        let yaw = ((w[2] * c1[2]) + (w[1] * c1[1])) + (c1[0] * w[0]);
        if self.turning_ramp > 0.0 && s.max_yaw > abs(yaw) {
            let r = (i.p38 - s.gas_threshold) / (1.0 - s.gas_threshold);
            let r = if 0.0 > r { 0.0 } else if r > 1.0 { 1.0 } else { r };
            let sg = if 0.0 > yaw { -1.0 } else { 1.0 };
            let mag = ((s.torque * self.turning_ramp) * sg) * r;
            body.apply_torque(i.dt, scale4(c1, mag));
        }
        let t = self.turning_ramp - s.decrement * i.dt;
        self.turning_ramp = if 0.0 > t { 0.0 } else { t };
    }
}

/// `0x8bdbb0`: the arguments of `0x8d0af0` from the body and the wheels. `rear_mid` is the mid-point of the rear
/// ray contacts; `rear_wheels` are wheels 3 and 2 in the order the original adds them.
#[allow(clippy::too_many_arguments)]
pub fn gather<B: CarBody>(
    body: &B,
    rear_mid: [f32; 3],
    spins: [f32; 2],
    slips: [f32; 2],
    settings_e0: f32,
    input: [f32; 3],
    v14c: f32,
    all_wheels_time: f32,
    t8c: f32,
    v1924: f32,
    normal_state: bool,
    dt: f32,
) -> EngineInputs {
    let c = body.rotation_columns();
    let (v, w) = (body.linear_velocity(), body.angular_velocity());
    let com = body.center_of_mass();
    let forward = ((c[2][2] * v[2]) + (c[2][1] * v[1])) + (c[2][0] * v[0]);
    let rear_wheel_speed = ((spins[0] + spins[1]) * settings_e0) * 0.5;
    let d = [rear_mid[0] - com[0], rear_mid[1] - com[1], rear_mid[2] - com[2]];
    let vp = [
        v[0] + (w[1] * d[2] - w[2] * d[1]),
        v[1] + (w[2] * d[0] - w[0] * d[2]),
        v[2] + (w[0] * d[1] - w[1] * d[0]),
    ];
    let lateral = ((c[0][2] * vp[2]) + (c[0][1] * vp[1])) + (c[0][0] * vp[0]);
    let rear_slip = (slips[0] + slips[1]) * 0.5;
    let neg = -0.0 - v14c;
    EngineInputs {
        steer: input[0],
        p18: input[1],
        p38: input[2],
        rear_wheel_speed,
        forward_speed: forward,
        rear_lateral_speed: lateral,
        rear_slip,
        gate: if 0.0 > neg { 0.0 } else { neg },
        all_wheels_time,
        t8c,
        flag: v1924 > SKID_MIN_TIME && normal_state,
        dt,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::{close, parse, Row};
    use crate::interface::SimpleBody;
    use crate::Curve;
    use std::collections::HashMap;

    fn curve(m: &HashMap<String, u32>, name: &str) -> Curve {
        let mut v = Vec::new();
        let mut j = 0;
        while let Some(x) = m.get(&format!("{name}.{j}")) {
            v.push(f32::from_bits(*x));
            j += 1;
        }
        let n = v.len() - 2;
        Curve::new(v[..n].to_vec(), v[n], v[n + 1])
    }

    fn settings(m: &HashMap<String, u32>) -> Engine {
        let f = |k: &str| Row::f(m, k);
        Engine {
            acceleration_vs_speed: curve(m, "c50"),
            skid_acceleration_vs_speed: curve(m, "cc0"),
            rear_slip_to_apply_skid_accel_curve: curve(m, "c130"),
            engine_braking_vs_speed: curve(m, "c1a0"),
            reversing_vs_speed: curve(m, "c210"),
            standard_driving_wheel_spin_traction_control_curve: curve(m, "c288"),
            stabalise_wheel_spin_traction_control_curve: curve(m, "c2d0"),
            rear_wheel_power: f("p280"),
            front_wheel_power: f("p284"),
            time_to_stabalise_drift_exit: f("t318"),
            time_to_stabalise_jump_landing: f("t31c"),
            time_to_stabalise_collision: f("t320"),
            hammer_on_engine_torque: f("h324"),
            hammer_on_yaw_torque: f("h328"),
            extra_hammer_on_steering_grip: f("h32c"),
            threshold_for_letting_off: f("h330"),
            time_to_hammer_on: f("h334"),
            increment: f("g338"),
            decrement: f("g33c"),
            torque: f("g340"),
            gas_threshold: f("g344"),
            max_yaw: f("g348"),
            ..Default::default()
        }
    }

    #[test]
    fn matches_the_original_bytes_on_the_golden_vectors() {
        let rows = parse(include_str!("../../../specs/data/vehicle-golden-engine.tsv"));
        assert!(rows.len() >= 120);
        let (mut hammered, mut reversed, mut skid, mut turning) = (0, 0, 0, 0);
        for (n, r) in rows.iter().enumerate() {
            let m = &r.inp;
            let cols = Row::fv::<12>(m, "fcols");
            let mut body = SimpleBody {
                inverse_mass: Row::f(m, "finvm"),
                inverse_inertia: Row::fv::<3>(m, "finvi"),
                com: Row::fv::<3>(m, "fcom"),
                columns: [[cols[0], cols[1], cols[2], cols[3]], [cols[4], cols[5], cols[6], cols[7]], [cols[8], cols[9], cols[10], cols[11]]],
                velocity: Row::fv::<4>(m, "fvel"),
                angular: Row::fv::<4>(m, "fang"),
                ..Default::default()
            };
            let cfg = settings(m);
            let mut st = EngineState {
                speed_scale: Row::f(m, "fspeedscale"),
                hammer_time: Row::f(m, "hf20"),
                turning_ramp: Row::f(m, "hf28"),
                hammering: Row::i(m, "hb2c") != 0,
                reversing: Row::i(m, "hb2d") != 0,
                cut: Row::i(m, "hb2e") != 0,
                ..Default::default()
            };
            let inp = gather(
                &body,
                Row::fv::<3>(m, "fmid"),
                [Row::f(m, "fsp3"), Row::f(m, "fsp2")],
                [Row::f(m, "fsl3"), Row::f(m, "fsl2")],
                1.0,
                [Row::f(m, "fsteer"), Row::f(m, "fp18"), Row::f(m, "fp38")],
                Row::f(m, "v14c"),
                Row::f(m, "t1890"),
                Row::f(m, "t8c"),
                Row::f(m, "v1924"),
                Row::i(m, "i67c") == 0x1d,
                Row::f(m, "fdt"),
            );
            st.update(&cfg, &inp, &mut body);
            let w = &r.out;
            let ctx = format!("case {n}");
            let hf = Row::fv::<9>(w, "hf");
            let got = [st.accel, st.hammer_torque, st.traction, st.speed_scale, st.gas, st.skid_blend, st.hammer_time, st.extra_grip, st.turning_ramp];
            for (k, (a, b)) in got.iter().zip(hf).enumerate() {
                assert!(close(*a, b, 0), "{ctx} holder float {k}: {a} vs {b}");
            }
            let hb = Row::iv::<3>(w, "hb");
            assert_eq!([st.hammering as u32, st.reversing as u32, st.cut as u32], hb, "{ctx} bytes");
            for (k, (a, b)) in body.angular.iter().zip(Row::fv::<4>(w, "fang")).enumerate() {
                assert!(close(*a, b, 0), "{ctx} angular[{k}] {a} vs {b}");
            }
            hammered += st.hammering as u32;
            reversed += st.reversing as u32;
            skid += (st.skid_blend != 0.0) as u32;
            turning += (st.turning_ramp > 0.0) as u32;
        }
        assert!(hammered > 3 && reversed > 3 && skid > 3 && turning > 3, "{hammered} {reversed} {skid} {turning}");
    }

    #[test]
    fn plain_acceleration_scales_the_curve_with_the_gas_above_the_dead_band() {
        // constant curve 10, gas 0.6 -> r = (0.6 - 0.2) / 0.8 = 0.5 -> 10 * 0.5 * 0.44694445 = 2.2347222; traction factor 1
        let cfg = Engine { acceleration_vs_speed: Curve::new(vec![10.0, 10.0], 100.0, 1.0), ..Default::default() };
        let mut st = EngineState::default();
        let mut body = SimpleBody::default();
        let i = EngineInputs { p38: 0.6, steer: 0.0, forward_speed: 5.0, t8c: 0.0, all_wheels_time: 0.0, dt: 0.1, ..Default::default() };
        st.update(&cfg, &i, &mut body);
        assert!((st.accel - 2.2347222).abs() < 1e-5 && st.traction == 1.0);
    }

    #[test]
    fn lifting_off_blends_in_the_engine_braking_against_the_direction_of_travel() {
        // gas 0.05 < 0.2: t = 1 - 0.05 / 0.2 = 0.75; braking curve 4, moving forward -> -(1 * 4) * 0.75 * 0.44694445 = -1.3408333
        let cfg = Engine { engine_braking_vs_speed: Curve::new(vec![4.0, 4.0], 100.0, 1.0), ..Default::default() };
        let mut st = EngineState::default();
        let mut body = SimpleBody::default();
        let i = EngineInputs { p38: 0.05, forward_speed: 3.0, t8c: 0.0, all_wheels_time: 0.0, dt: 0.1, ..Default::default() };
        st.update(&cfg, &i, &mut body);
        assert!((st.accel + 1.3408333).abs() < 1e-5, "{}", st.accel);
    }
}
