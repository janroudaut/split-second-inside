//! The two Havok motion operations the vehicle code relies on, read from the `hkpBoxMotion` vtable
//! (`0xbf077c`): slot `+0x58` = `0x644e10` (force over a step) and `0x629150` (mass from the inverse mass).
//! Fields of the motion object: `+0xcc` inverse mass, `+0xd0` linear velocity, `+0xe0` angular velocity.

/// `0x629150`: 1 / inverse mass, 0 for an infinite mass.
pub fn mass(inverse_mass: f32) -> f32 {
    if inverse_mass == 0.0 { 0.0 } else { 1.0 / inverse_mass }
}

/// `0x644e10`: `velocity += force * dt * inverse_mass`, on the four lanes of the vector.
pub fn apply_force(velocity: &mut [f32; 4], force: [f32; 4], dt: f32, inverse_mass: f32) {
    for i in 0..4 {
        velocity[i] += force[i] * dt * inverse_mass;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mass_of_infinite_and_finite() {
        assert_eq!(mass(0.0), 0.0);
        assert_eq!(mass(0.5), 2.0);
    }

    #[test]
    fn force_changes_velocity_by_f_dt_over_m() {
        // v = (1, 2, 3, 0); F = (10, 0, -20, 0); dt = 0.5; inverse mass = 0.1
        // x: 1 + 10*0.5*0.1 = 1.5   z: 3 + (-20)*0.5*0.1 = 2.0
        let mut v = [1.0, 2.0, 3.0, 0.0];
        apply_force(&mut v, [10.0, 0.0, -20.0, 0.0], 0.5, 0.1);
        assert!((v[0] - 1.5).abs() < 1e-6 && (v[1] - 2.0).abs() < 1e-6 && (v[2] - 2.0).abs() < 1e-6);
    }
}
