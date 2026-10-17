//! Boundary between the driving model and the rigid-body world (docs/review/06b-vehicle-update.md section 7).
//!
//! The update reads the body, the wheel ray results and the contact data of the substep, and writes back only
//! through the six motion slots below (offsets are the `hkpBoxMotion` vtable slots resolved in section 4.3 of the
//! chapter). `ss-physics` is not a dependency: an adapter in the game crate implements these traits over its `World`.

/// State of the rigid body at the start of the update (`body = [veh+0x584]`, offsets of the Havok body).
pub trait RigidBodyView {
    /// `0x629150`: `1 / inverse mass`, 0 for an infinite mass.
    fn mass(&self) -> f32;
    /// `+0x110`: translation of the body transform (the origin); what `0x6319d0` sets and the nudge moves.
    fn origin(&self) -> [f32; 3];
    /// `+0x130`: world centre of mass (`motion+0x60`); the lever arm of point forces (`0x644f60` subtracts it) and
    /// of the steering point velocity. Differs from the origin by the rotated `Chassis/COM`.
    fn center_of_mass(&self) -> [f32; 3];
    /// `+0x150` orientation quaternion x y z w
    fn orientation(&self) -> [f32; 4];
    /// rotation columns `+0xe0` (lateral), `+0xf0` (up), `+0x100` (forward), x y z w
    fn rotation_columns(&self) -> [[f32; 4]; 3];
    /// `+0x1a0`, 4 lanes
    fn linear_velocity(&self) -> [f32; 4];
    /// `+0x1b0`, 4 lanes
    fn angular_velocity(&self) -> [f32; 4];
}

/// What the update does to the body. Every call is preceded by the wake-up `0x6345f0` in the original; an
/// implementation wakes the body in each of them.
pub trait RigidBodyCommands {
    /// slot `+0x40` (`0x629240`): replace the linear velocity.
    fn set_linear_velocity(&mut self, v: [f32; 4]);
    /// slot `+0x44` (`0x629270`): replace the angular velocity.
    fn set_angular_velocity(&mut self, w: [f32; 4]);
    /// slot `+0x48` (`0x6292a0`): `v += impulse * inverse_mass`, 4 lanes.
    fn apply_impulse(&mut self, impulse: [f32; 4]);
    /// slot `+0x54` (`0x644e80`): `impulse = force * dt` applied at the world `point`, lever arm `point - center of mass` (slot `+0x4c`).
    fn apply_force_at_point(&mut self, dt: f32, force: [f32; 4], point: [f32; 4]);
    /// slot `+0x58` (`0x644e10`): `v += (force * dt) * inverse_mass`.
    fn apply_force(&mut self, dt: f32, force: [f32; 4]);
    /// slot `+0x5c` (`0x644ed0`): angular counterpart of `+0x58`.
    fn apply_torque(&mut self, dt: f32, torque: [f32; 4]);
    /// `0x6319d0` (sets the origin, motion slot `+0x30`) / `0x631a00` (orientation, slot `+0x34`): used by the rest freeze and the steering nudge.
    fn set_position(&mut self, p: [f32; 4]);
    fn set_orientation(&mut self, q: [f32; 4]);
}

/// Result of one wheel ray of the substep (`veh+0x1908` and `veh+0x190c` batches, read by `0x8bfd60` and the wheel
/// state machine). The ray starts at `from = origin + dir * len` and ends 50.0 further along `dir`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelRay {
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub hit: bool,
    /// fraction of `from -> to` at the hit
    pub fraction: f32,
    /// surface normal at the hit; `0x8c5c60` rejects hits whose normal is too far from vertical
    /// (`RejectWheelRaycastWithNonVerticalSurfacesCosLimit` 0.35)
    pub normal: [f32; 3],
    /// surface type compared with 11 by `0x8d1890` and used to index `HandlingModifiers/SurfaceMaterials`
    /// **[?]** how the physics material maps to this index (chapter 6b section 11, question 5)
    pub surface_type: u32,
}

/// Rays are cast against the world, with the chassis listener rejecting hits on the car's own body (`0x8c4c00`).
pub trait WheelRayCaster {
    fn cast(&self, from: [f32; 3], to: [f32; 3], ignore_own_chassis: bool) -> Option<WheelRay>;
}

/// Contact data of the substep consumed by the collision correction `0x8d2720` and the nudge `0x8d3170`:
/// the fields written by the Havok contact callback into the vehicle (`veh+0x30/0x31`, `+0x38..+0x50`, `+0x60`).
/// **[?]** the writer of these fields (the chassis collision callback of docs/19) is not ported yet.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContactState {
    /// `veh+0x30`, `veh+0x31`
    pub world_collision: bool,
    pub car_collision: bool,
    /// `veh+0x38`, `veh+0x3c`: seconds since the two last hits
    pub time_since_hit: [f32; 2],
    /// `veh+0x40`, `veh+0x48`: direction of the last hit in the car frame (x, z)
    pub hit_direction: [f32; 2],
    /// `veh+0x50`
    pub lateral_speed: f32,
}

/// Force and torque outputs of one update, in the order they are issued; a driver replays them on a
/// [`RigidBodyCommands`]. Useful for tests and for recording what a vehicle asked of the world.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    LinearVelocity([f32; 4]),
    AngularVelocity([f32; 4]),
    Impulse([f32; 4]),
    PointForce { dt: f32, force: [f32; 4], point: [f32; 4] },
    Force { dt: f32, force: [f32; 4] },
    Torque { dt: f32, torque: [f32; 4] },
    Position([f32; 4]),
    Orientation([f32; 4]),
}

impl Command {
    pub fn apply(&self, b: &mut dyn RigidBodyCommands) {
        match *self {
            Command::LinearVelocity(v) => b.set_linear_velocity(v),
            Command::AngularVelocity(w) => b.set_angular_velocity(w),
            Command::Impulse(i) => b.apply_impulse(i),
            Command::PointForce { dt, force, point } => b.apply_force_at_point(dt, force, point),
            Command::Force { dt, force } => b.apply_force(dt, force),
            Command::Torque { dt, torque } => b.apply_torque(dt, torque),
            Command::Position(p) => b.set_position(p),
            Command::Orientation(q) => b.set_orientation(q),
        }
    }
}

/// Motion state with the exact semantics of slots `+0x40`, `+0x44`, `+0x48`, `+0x58` and `+0x5c`, so the commands can be
/// checked without a physics world.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SimpleMotion {
    pub inverse_mass: f32,
    pub velocity: [f32; 4],
    pub angular: [f32; 4],
    pub inverse_inertia: f32,
}

impl RigidBodyCommands for SimpleMotion {
    fn set_linear_velocity(&mut self, v: [f32; 4]) {
        self.velocity = v;
    }
    fn set_angular_velocity(&mut self, w: [f32; 4]) {
        self.angular = w;
    }
    fn apply_impulse(&mut self, impulse: [f32; 4]) {
        for i in 0..4 {
            self.velocity[i] += impulse[i] * self.inverse_mass;
        }
    }
    fn apply_force_at_point(&mut self, _dt: f32, _force: [f32; 4], _point: [f32; 4]) {}
    fn apply_force(&mut self, dt: f32, force: [f32; 4]) {
        crate::motion::apply_force(&mut self.velocity, force, dt, self.inverse_mass);
    }
    fn apply_torque(&mut self, dt: f32, torque: [f32; 4]) {
        crate::motion::apply_force(&mut self.angular, torque, dt, self.inverse_inertia);
    }
    fn set_position(&mut self, _p: [f32; 4]) {}
    fn set_orientation(&mut self, _q: [f32; 4]) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_replay_in_order() {
        // v = 0 -> set (1, 0, 0) -> force (0, 0, 10) over 0.5 s with inverse mass 0.1: z = 0.5
        let mut m = SimpleMotion { inverse_mass: 0.1, inverse_inertia: 0.5, ..Default::default() };
        for c in [
            Command::LinearVelocity([1.0, 0.0, 0.0, 0.0]),
            Command::Force { dt: 0.5, force: [0.0, 0.0, 10.0, 0.0] },
            Command::Torque { dt: 1.0, torque: [0.0, 4.0, 0.0, 0.0] },
        ] {
            c.apply(&mut m);
        }
        assert_eq!(m.velocity, [1.0, 0.0, 0.5, 0.0]);
        assert_eq!(m.angular, [0.0, 2.0, 0.0, 0.0]);
    }
}
