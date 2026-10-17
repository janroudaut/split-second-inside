//! Settings object of the Nemesis keyframed truck (`NemesisTruckPhysics`, 0x260 bytes), registrar `0x82a2e0`.
//! Generated from `analysis/nemesis-truck-registry.tsv`; the group path is `GameLogic/Nemesis/Nemesis/...`.

use crate::curve::Curve;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NemesisTruck {
    /// `BasicPhysics/Mass` +0x0 range [1, 3000]
    pub mass: f32,
    /// `BasicPhysics/TopSpeed(MPH)` +0x8 range [0, 200]
    pub top_speed: f32,
    /// `BasicPhysics/Max steer angle(deg)` +0x4 range [0, 35]
    pub max_steer_angle: f32,
    /// `BasicPhysics/SteerDamping` +0x15c range [0, 1]
    pub steer_damping: f32,
    /// `BasicPhysics/AccelerationVsSpeed` +0xc
    pub acceleration_vs_speed: Curve,
    /// `BasicPhysics/DecelerationVsSpeed` +0x54
    pub deceleration_vs_speed: Curve,
    /// `BasicPhysics/AccelMultiplierVsSteerAngle` +0x114
    pub accel_multiplier_vs_steer_angle: Curve,
    /// `Suspension/SpringK` +0x160 range [0, 100]
    pub suspension_spring_k: f32,
    /// `Suspension/SpringDamp` +0x164 range [0, 100]
    pub suspension_spring_damp: f32,
    /// `Suspension/SpringLengthRear` +0x168 range [0, 2]
    pub suspension_spring_length_rear: f32,
    /// `Suspension/SpringLengthFront` +0x16c range [0, 2]
    pub suspension_spring_length_front: f32,
    /// `Suspension/HardPointRearZ` +0x170 range [-4, 4]
    pub suspension_hard_point_rear_z: f32,
    /// `Suspension/HardPointFrontZ` +0x174 range [-4, 4]
    pub suspension_hard_point_front_z: f32,
    /// `Suspension/HardPointRearY` +0x178 range [-4, 4]
    pub suspension_hard_point_rear_y: f32,
    /// `Suspension/HardPointFrontY` +0x17c range [-4, 4]
    pub suspension_hard_point_front_y: f32,
    /// `Suspension/HardPointRearX` +0x180 range [-4, 4]
    pub suspension_hard_point_rear_x: f32,
    /// `Suspension/HardPointFrontX` +0x184 range [-4, 4]
    pub suspension_hard_point_front_x: f32,
    /// `Trailers/Pivots/TruckPivotPointX` +0x188 range [-15, 15]
    pub trailer_pivots_truck_pivot_point_x: f32,
    /// `Trailers/Pivots/TruckPivotPointY` +0x18c range [-15, 15]
    pub trailer_pivots_truck_pivot_point_y: f32,
    /// `Trailers/Pivots/TruckPivotPointZ` +0x190 range [-15, 15]
    pub trailer_pivots_truck_pivot_point_z: f32,
    /// `Trailers/Pivots/TrailerPivotPointX` +0x1b0 range [-15, 15]
    pub trailer_pivots_trailer_pivot_point_x: f32,
    /// `Trailers/Pivots/TrailerPivotPointY` +0x1b4 range [-15, 15]
    pub trailer_pivots_trailer_pivot_point_y: f32,
    /// `Trailers/Pivots/TrailerPivotPointZ` +0x1b8 range [-15, 15]
    pub trailer_pivots_trailer_pivot_point_z: f32,
    /// `Trailers/RigidBody/Length` +0x1bc range [0, 20]
    pub trailer_rigidbody_length: f32,
    /// `Trailers/RigidBody/Width` +0x1c0 range [0, 20]
    pub trailer_rigidbody_width: f32,
    /// `Trailers/RigidBody/Height` +0x1c4 range [0, 20]
    pub trailer_rigidbody_height: f32,
    /// `Trailers/RigidBody/Mass` +0x1c8 range [0, 100000]
    pub trailer_rigidbody_mass: f32,
    /// `Trailers/RigidBody/LinearDamping` +0x1fc range [0, 100]
    pub trailer_rigidbody_linear_damping: f32,
    /// `Trailers/RigidBody/AngularDamping` +0x200 range [0, 100]
    pub trailer_rigidbody_angular_damping: f32,
    /// `Trailers/RigidBody/TrailerMaxAngularVelocity` +0x204 range [0.01, 100]
    pub trailer_rigidbody_trailer_max_angular_velocity: f32,
    /// `Trailers/RigidBody/COM` +0x1a0 range [-3, 3]
    pub trailer_rigidbody_com: [f32; 3],
    /// `Trailers/Suspension/SpringK` +0x208 range [0, 100]
    pub trailer_suspension_spring_k: f32,
    /// `Trailers/Suspension/SpringDamp` +0x20c range [0, 100]
    pub trailer_suspension_spring_damp: f32,
    /// `Trailers/Suspension/SpringLengthRear` +0x210 range [0, 2]
    pub trailer_suspension_spring_length_rear: f32,
    /// `Trailers/Suspension/SpringLengthFront` +0x214 range [0, 2]
    pub trailer_suspension_spring_length_front: f32,
    /// `Trailers/Suspension/Trailer0HardPointRearZ` +0x1cc range [-4, 4]
    pub trailer_suspension_trailer0_hard_point_rear_z: f32,
    /// `Trailers/Suspension/Trailer0HardPointFrontZ` +0x1d0 range [-4, 4]
    pub trailer_suspension_trailer0_hard_point_front_z: f32,
    /// `Trailers/Suspension/Trailer0HardPointRearY` +0x1d4 range [-4, 4]
    pub trailer_suspension_trailer0_hard_point_rear_y: f32,
    /// `Trailers/Suspension/Trailer0HardPointFrontY` +0x1d8 range [-4, 4]
    pub trailer_suspension_trailer0_hard_point_front_y: f32,
    /// `Trailers/Suspension/Trailer0HardPointRearX` +0x1dc range [-4, 4]
    pub trailer_suspension_trailer0_hard_point_rear_x: f32,
    /// `Trailers/Suspension/Trailer0HardPointFrontX` +0x1e0 range [-4, 4]
    pub trailer_suspension_trailer0_hard_point_front_x: f32,
    /// `Trailers/Suspension/Trailer1HardPointRearZ` +0x1e4 range [-4, 4]
    pub trailer_suspension_trailer1_hard_point_rear_z: f32,
    /// `Trailers/Suspension/Trailer1HardPointFrontZ` +0x1e8 range [-4, 4]
    pub trailer_suspension_trailer1_hard_point_front_z: f32,
    /// `Trailers/Suspension/Trailer1HardPointRearY` +0x1ec range [-4, 4]
    pub trailer_suspension_trailer1_hard_point_rear_y: f32,
    /// `Trailers/Suspension/Trailer1HardPointFrontY` +0x1f0 range [-4, 4]
    pub trailer_suspension_trailer1_hard_point_front_y: f32,
    /// `Trailers/Suspension/Trailer1HardPointRearX` +0x1f4 range [-4, 4]
    pub trailer_suspension_trailer1_hard_point_rear_x: f32,
    /// `Trailers/Suspension/Trailer1HardPointFrontX` +0x1f8 range [-4, 4]
    pub trailer_suspension_trailer1_hard_point_front_x: f32,
}

/// `(group, name, kind, offset)` as registered by `0x82a2e0`.
pub const REGISTRY: [(&str, &str, &str, u32); 47] = [
    ("BasicPhysics", "Mass", "float", 0x0),
    ("BasicPhysics", "TopSpeed(MPH)", "float", 0x8),
    ("BasicPhysics", "Max steer angle(deg)", "float", 0x4),
    ("BasicPhysics", "SteerDamping", "float", 0x15c),
    ("BasicPhysics", "AccelerationVsSpeed", "curve", 0xc),
    ("BasicPhysics", "DecelerationVsSpeed", "curve", 0x54),
    ("BasicPhysics", "AccelMultiplierVsSteerAngle", "curve", 0x114),
    ("Suspension", "SpringK", "float", 0x160),
    ("Suspension", "SpringDamp", "float", 0x164),
    ("Suspension", "SpringLengthRear", "float", 0x168),
    ("Suspension", "SpringLengthFront", "float", 0x16c),
    ("Suspension", "HardPointRearZ", "float", 0x170),
    ("Suspension", "HardPointFrontZ", "float", 0x174),
    ("Suspension", "HardPointRearY", "float", 0x178),
    ("Suspension", "HardPointFrontY", "float", 0x17c),
    ("Suspension", "HardPointRearX", "float", 0x180),
    ("Suspension", "HardPointFrontX", "float", 0x184),
    ("Trailers/Pivots", "TruckPivotPointX", "float", 0x188),
    ("Trailers/Pivots", "TruckPivotPointY", "float", 0x18c),
    ("Trailers/Pivots", "TruckPivotPointZ", "float", 0x190),
    ("Trailers/Pivots", "TrailerPivotPointX", "float", 0x1b0),
    ("Trailers/Pivots", "TrailerPivotPointY", "float", 0x1b4),
    ("Trailers/Pivots", "TrailerPivotPointZ", "float", 0x1b8),
    ("Trailers/RigidBody", "Length", "float", 0x1bc),
    ("Trailers/RigidBody", "Width", "float", 0x1c0),
    ("Trailers/RigidBody", "Height", "float", 0x1c4),
    ("Trailers/RigidBody", "Mass", "float", 0x1c8),
    ("Trailers/RigidBody", "LinearDamping", "float", 0x1fc),
    ("Trailers/RigidBody", "AngularDamping", "float", 0x200),
    ("Trailers/RigidBody", "TrailerMaxAngularVelocity", "float", 0x204),
    ("Trailers/RigidBody", "COM", "vec3", 0x1a0),
    ("Trailers/Suspension", "SpringK", "float", 0x208),
    ("Trailers/Suspension", "SpringDamp", "float", 0x20c),
    ("Trailers/Suspension", "SpringLengthRear", "float", 0x210),
    ("Trailers/Suspension", "SpringLengthFront", "float", 0x214),
    ("Trailers/Suspension", "Trailer0HardPointRearZ", "float", 0x1cc),
    ("Trailers/Suspension", "Trailer0HardPointFrontZ", "float", 0x1d0),
    ("Trailers/Suspension", "Trailer0HardPointRearY", "float", 0x1d4),
    ("Trailers/Suspension", "Trailer0HardPointFrontY", "float", 0x1d8),
    ("Trailers/Suspension", "Trailer0HardPointRearX", "float", 0x1dc),
    ("Trailers/Suspension", "Trailer0HardPointFrontX", "float", 0x1e0),
    ("Trailers/Suspension", "Trailer1HardPointRearZ", "float", 0x1e4),
    ("Trailers/Suspension", "Trailer1HardPointFrontZ", "float", 0x1e8),
    ("Trailers/Suspension", "Trailer1HardPointRearY", "float", 0x1ec),
    ("Trailers/Suspension", "Trailer1HardPointFrontY", "float", 0x1f0),
    ("Trailers/Suspension", "Trailer1HardPointRearX", "float", 0x1f4),
    ("Trailers/Suspension", "Trailer1HardPointFrontX", "float", 0x1f8),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_offsets_are_unique_and_inside_the_object() {
        let mut o: Vec<u32> = REGISTRY.iter().map(|r| r.3).collect();
        o.sort();
        o.dedup();
        assert_eq!(o.len(), REGISTRY.len());
        assert!(o.iter().all(|&x| x < 0x260));
    }
}
