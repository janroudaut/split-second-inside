//! Constants of the shipped game. [obs] = measured by `specs/checks/check_physics_rest.py` (replay of `hkpWorldCinfo`
//! 0x634190 + overrides 0x53a110, tweak defaults) and re-compared by `specs/checks/check_physics_crate.py`.

/// Fixed substep (docs/review/03): the exe calls the world with dt = 1/60. [obs]
pub const FIXED_DT: f32 = 1.0 / 60.0;
/// `Physics/ArtificialGravity/Gravity` of `artificialgravity.params`; the world gravity is (0, -G, 0). [obs]
pub const SHIPPED_GRAVITY: f32 = 16.0;
/// Default of the tweak variable 0xd37b30; the vehicle compensation action pushes up by `(G - 9.81) * m`. [obs]
pub const NOMINAL_GRAVITY: f32 = 9.81;

pub const SOLVER_TAU: f32 = 0.9;
pub const SOLVER_DAMPING: f32 = 1.1;
pub const SOLVER_ITERATIONS: u32 = 8;
pub const COLLISION_TOLERANCE: f32 = 0.05;
pub const EXPECTED_MAX_LINEAR_VELOCITY: f32 = 200.0;
pub const EXPECTED_MIN_PSI_DELTA_TIME: f32 = 1.0 / 30.0;
pub const WORLD_HALF_EXTENT: f32 = 3500.0;
pub const TOI_EVENT_QUEUE_SIZE: u32 = 100;
pub const MIN_DESIRED_ISLAND_SIZE: u32 = 8;
pub const DEACTIVATION_REFERENCE_DISTANCE: f32 = 0.1;
pub const LINEAR_CAST_EARLY_OUT_DISTANCE: f32 = 0.005;
pub const LINEAR_CAST_MAX_ITERATIONS: u32 = 20;
pub const TOI_RESPONSE_ROTATE_NORMAL: f32 = 0.0;
/// `broadPhaseBorderBehaviour`: 1. [obs] value; the 5.5 enum order (assert, fix, remove, ...) is [?], 1 is read as "fix the entity".
pub const BORDER_BEHAVIOUR: u32 = 1;
/// `contactPointGeneration`: 2. [obs] value; read as "reject many" (small manifolds) [?].
pub const CONTACT_POINT_GENERATION: u32 = 2;
pub const SNAP_CONVEX_EDGE_THRESHOLD: f32 = 0.524;
pub const SNAP_CONCAVE_EDGE_THRESHOLD: f32 = 0.698;

/// `highFrequency/lowFrequencyDeactivationPeriod`: neither 0x634190 nor 0x53a110 writes them. [obs] absence, value [?].
/// `None` makes the world use `WorldConfig::deactivation_periods`, which is also `None` by default (deactivation never starts).
pub const DEACTIVATION_PERIODS: Option<(f32, f32)> = None;

/// Per-body TOI history and effort schedule of `cHavokToiResourceManager` (docs/review/05 section 9). [obs]
pub const TOI_LOWEST_ITERATIONS_ABOVE: u32 = 18;
pub const TOI_LOW_ITERATIONS_ABOVE: u32 = 12;
pub const TOI_REJECTION_DOT: f32 = 0.8;
pub const TOI_MAX_PER_BODY: u32 = 4;
pub const TOI_TIME_EPSILON: f32 = 0.004;
/// Limits written to every accepted TOI: `(2, 1000, 1000, 1000)`. [obs]
pub const TOI_LIMITS: [f32; 4] = [2.0, 1000.0, 1000.0, 1000.0];

/// Restitution is stored in 1/128 units (`sqrt(rA*rB) * 128` rounded into a byte, 0x63bd90). [obs]
pub const RESTITUTION_SCALE: f32 = 128.0;

/// Body family of `rigidbodies.params`. `mass` is `None` for the static family. [obs]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Family {
    pub mass: Option<f32>,
    pub friction: f32,
    pub restitution: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
}

pub const FAMILY_HEAVY: Family = Family { mass: Some(50.0), friction: 0.3, restitution: 0.1, linear_damping: 0.05, angular_damping: 0.1 };
pub const FAMILY_MEDIUM: Family = Family { mass: Some(10.0), friction: 0.6, restitution: 0.1, linear_damping: 0.05, angular_damping: 0.1 };
pub const FAMILY_LIGHT: Family = Family { mass: Some(2.0), friction: 0.12, restitution: 0.1, linear_damping: 0.05, angular_damping: 0.1 };
pub const FAMILY_STATIC: Family = Family { mass: None, friction: 0.5, restitution: 0.5, linear_damping: 0.0, angular_damping: 0.0 };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderBehaviour {
    /// Body leaving the world box becomes fixed. Matches `BORDER_BEHAVIOUR` = 1 [inf].
    Fix,
    /// Body leaving the world box is removed.
    Remove,
    /// Nothing happens.
    Ignore,
}

/// Run-time world settings; `Default` is the shipped game.
#[derive(Clone, Debug)]
pub struct WorldConfig {
    pub gravity: V3Cfg,
    pub tau: f32,
    pub damping: f32,
    pub iterations: u32,
    pub tolerance: f32,
    pub half_extent: f32,
    pub border: BorderBehaviour,
    pub deactivation_enabled: bool,
    pub deactivation_distance: f32,
    /// `(high, low)` periods in seconds; `None` = never deactivate. Havok's own defaults are not in the exe [?].
    pub deactivation_periods: Option<(f32, f32)>,
    pub continuous: bool,
    /// `enableToiWeldRejection` (on in the shipped cinfo): a time of impact on the vertex or edge of a mesh triangle that other triangles share is dropped when its normal is not one a
    /// face around that feature could produce (`ccd::weld_rejected`).
    pub toi_weld_rejection: bool,
    pub max_linear_velocity: f32,
    /// `None` derives twice the speed gravity adds in one step; the cinfo holds HK_REAL_MAX with unknown semantics (docs/25 section 3).
    pub contact_resting_velocity: Option<f32>,
    pub penetration_recovery_max_speed: f32,
    /// Off by default. Applies the exe's order of work to the velocities (damping before the gravity, `island::step_body` = `0x656de0` instead of `motion_step`); the rows and
    /// the sweeps stay the crate's (docs/25 section 16.3).
    pub exe_island: bool,
    /// Off by default. Runs the contacts of the bodies that touch something through the exe's chain (accumulators, `0x6dbee0`, `0x6bf460`, `0x656de0`) instead of the crate's rows; implies the
    /// order of work of `exe_island`. Inputs the crate cannot read from the exe are in `exe_params` (docs/25 section 17).
    pub exe_solver: bool,
    pub exe_params: crate::exe_solve::ExeParams,
}

pub type V3Cfg = crate::math::V3;

impl Default for WorldConfig {
    fn default() -> Self {
        WorldConfig {
            gravity: crate::math::v3(0.0, -SHIPPED_GRAVITY, 0.0),
            tau: SOLVER_TAU,
            damping: SOLVER_DAMPING,
            iterations: SOLVER_ITERATIONS,
            tolerance: COLLISION_TOLERANCE,
            half_extent: WORLD_HALF_EXTENT,
            border: BorderBehaviour::Fix,
            deactivation_enabled: true,
            deactivation_distance: DEACTIVATION_REFERENCE_DISTANCE,
            deactivation_periods: DEACTIVATION_PERIODS,
            continuous: true,
            toi_weld_rejection: true,
            max_linear_velocity: EXPECTED_MAX_LINEAR_VELOCITY,
            contact_resting_velocity: None,
            penetration_recovery_max_speed: 5.0,
            exe_island: false,
            exe_solver: false,
            exe_params: Default::default(),
        }
    }
}
