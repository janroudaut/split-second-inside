//! The per-wheel forces. The original computes them in `0x8ce010` / `0x8ce780` and eight state handlers (13 KB, chapter 6b
//! section 6.2, not transcribed); [`WheelForceModel`] is the seam where the transcription goes. [`StandIn`] is a clearly
//! non-original placeholder that makes a car stand, drive and turn so the rest of the pipeline can be exercised.
use ss_physics::config::NOMINAL_GRAVITY;
use ss_physics::V3;
use ss_vehicle::interface::Command;
use ss_vehicle::interface::WheelRay;
use ss_vehicle::VehicleSettings;

use crate::car::{Controls, WheelSpec};

const MPS_PER_MPH: f32 = 0.44694445;

/// Everything a wheel handler may read for one wheel that has a ray hit.
pub struct WheelCtx<'a> {
    pub index: usize,
    pub spec: &'a WheelSpec,
    pub settings: &'a VehicleSettings,
    pub ray: WheelRay,
    /// World position of the hard point (ray start).
    pub hub: V3,
    /// Hard point to ground along the ray.
    pub distance: f32,
    pub distance_rate: f32,
    /// World velocity of the hard point.
    pub velocity: V3,
    pub forward: V3,
    pub up: V3,
    pub lateral: V3,
    /// Radians, 0 on the rear axle.
    pub steer_angle: f32,
    pub controls: Controls,
    pub forward_mph: f32,
    pub mass: f32,
    pub dt: f32,
}

/// TODO(chapter 6b section 6.2): replace by the transcription of `0x8cd730` and its handlers (suspension spring, drive torque of
/// `0x8bff30`, grip curves, handbrake, traction control, weight transfer feed). Pushes point forces for a wheel it acts on and nothing otherwise.
pub trait WheelForceModel {
    fn wheel_forces(&mut self, ctx: &WheelCtx, out: &mut Vec<Command>);
}

/// Placeholder, **[inf] everywhere**: each curve is read in the unit its registry label gives, the spring uses an equal share of the mass.
#[derive(Clone, Debug)]
pub struct StandIn {
    /// Multiplier on the `Engine/AccelerationVsSpeed` result (labelled mph per second). The literal reading (1.0) gives 0.04 to 0.3 m/s^2
    /// on the 71 cars, which is implausible; the unit of the original is open.
    pub accel_scale: f32,
    /// Compression fraction over which the spring force ramps from 0 (keeps the force continuous at the top of the stroke).
    pub contact_ramp: f32,
    pub damping_ratio: f32,
}

impl Default for StandIn {
    fn default() -> Self {
        StandIn { accel_scale: 1.0, contact_ramp: 0.1, damping_ratio: 0.5 }
    }
}

impl WheelForceModel for StandIn {
    fn wheel_forces(&mut self, c: &WheelCtx, out: &mut Vec<Command>) {
        let su = &c.settings.suspension;
        let (curve, _relax) = if c.spec.front {
            (&su.front_axle_suspension_force_vs_extension, &su.front_axle_suspension_relax_vs_susp_velocity)
        } else {
            (&su.rear_axle_suspension_force_vs_extension, &su.rear_axle_suspension_relax_vs_susp_velocity)
        };
        let reach = c.spec.spring_length + c.spec.radius;
        if c.distance >= reach || c.spec.spring_length <= 0.0 {
            return;
        }
        let share = c.mass * 0.25;
        let f = ((reach - c.distance) / c.spec.spring_length).clamp(0.0, 1.0);
        let stiffness = (curve.eval(1.0) - curve.eval(0.0)).max(1.0) / c.spec.spring_length;
        let damping = 2.0 * self.damping_ratio * stiffness.sqrt();
        let a = curve.eval(f) * (f / self.contact_ramp).min(1.0) - damping * c.distance_rate;
        let n = V3 { x: c.ray.normal[0], y: c.ray.normal[1], z: c.ray.normal[2] };
        let push = n * (share * a.max(0.0));
        let contact = c.hub + (c.ray_dir() * c.distance);
        out.push(Command::PointForce { dt: c.dt, force: [push.x, push.y, push.z, 0.0], point: [contact.x, contact.y, contact.z, 0.0] });

        let e = &c.settings.engine;
        let power = if c.spec.front { e.front_wheel_power } else { e.rear_wheel_power };
        let (ws, wc) = c.steer_angle.sin_cos();
        let heading = c.forward * wc + c.lateral * ws;
        let side = c.up.cross(heading).normalized();
        if power > 0.0 {
            let a = e.acceleration_vs_speed.eval(c.forward_mph.max(0.0)) * self.accel_scale * MPS_PER_MPH;
            let drive = heading * (c.mass * a * c.controls.throttle * 0.5 * power / (e.front_wheel_power + e.rear_wheel_power));
            out.push(Command::PointForce { dt: c.dt, force: [drive.x, drive.y, drive.z, 0.0], point: [contact.x, contact.y, contact.z, 0.0] });
        }
        let grip = if c.spec.front { c.settings.front_wheels.lat_adhesive_limit } else { c.settings.rear_wheels.lat_adhesive_limit };
        let limit = grip * NOMINAL_GRAVITY;
        let v_lat = c.velocity.dot(side);
        let a_lat = (-0.5 * v_lat / c.dt).clamp(-limit, limit);
        let mut lat = side * (share * a_lat);
        // coasting at crawl speed: hold the car (no longitudinal grip model yet, and the aero drag would walk a parked car backwards)
        let v_long = c.velocity.dot(heading);
        if c.controls.throttle < 0.05 && v_long.abs() < 1.0 {
            let a_long = (-0.5 * v_long / c.dt).clamp(-limit, limit);
            lat += heading * (share * a_long);
        }
        out.push(Command::PointForce { dt: c.dt, force: [lat.x, lat.y, lat.z, 0.0], point: [contact.x, contact.y, contact.z, 0.0] });
    }
}

impl WheelCtx<'_> {
    /// Unit vector of the ray.
    pub fn ray_dir(&self) -> V3 {
        let (f, t) = (self.ray.from, self.ray.to);
        V3 { x: t[0] - f[0], y: t[1] - f[1], z: t[2] - f[2] }.normalized()
    }
}
