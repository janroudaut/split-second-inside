//! `cCollisionFilter` (an `hkpGroupFilter`, docs/review/05 section 5): layer table, system groups, layer-9 sub-shape rule.
use crate::shape::Shape;
use crate::tables::LAYER_FILTER;

pub const LAYER_DONT_ASSIGN: u32 = 0;
pub const LAYER_CAR_VS_ENV_SKIN: u32 = 3;
pub const LAYER_CARWHEELS: u32 = 8;
pub const LAYER_ENVIRONMENT: u32 = 9;
pub const LAYER_TRIGGERBOX: u32 = 10;
pub const LAYER_DEBRIS: u32 = 16;
pub const LAYER_KEYFRAMED_RIGIDBODIES: u32 = 19;

/// Filter info: layer bits 0-4, sub-system id 5-9, "don't collide with" sub-system id 10-14, system group 16-31. [obs] (0x606050)
pub const fn info(layer: u32, group: u32) -> u32 {
    (layer & 31) | (group << 16)
}
pub const fn layer(info: u32) -> u32 {
    info & 31
}
pub const fn group(info: u32) -> u32 {
    info >> 16
}
pub const fn sub_system(info: u32) -> u32 {
    (info >> 5) & 31
}
pub const fn dont_collide(info: u32) -> u32 {
    (info >> 10) & 31
}
pub const fn with_sub_system(info: u32, id: u32, dont_collide_with: u32) -> u32 {
    (info & !0x7fe0) | ((id & 31) << 5) | ((dont_collide_with & 31) << 10)
}

#[derive(Clone, Debug)]
pub struct CollisionFilter {
    table: [u32; 32],
    next_group: u32,
}

impl CollisionFilter {
    /// The table `0x7da200` builds with the shipped flag values, and the 32 pre-allocated system groups (next free id 32). [obs]
    pub fn shipped() -> CollisionFilter {
        CollisionFilter { table: LAYER_FILTER, next_group: 32 }
    }
    /// Base `hkpGroupFilter` state (constructor 0x606280): everything collides.
    pub fn all_enabled() -> CollisionFilter {
        CollisionFilter { table: [u32::MAX; 32], next_group: 0 }
    }
    pub fn enable_pair(&mut self, a: u32, b: u32) {
        self.table[a as usize] |= 1 << b;
        self.table[b as usize] |= 1 << a;
    }
    pub fn disable_pair(&mut self, a: u32, b: u32) {
        self.table[a as usize] &= !(1 << b);
        self.table[b as usize] &= !(1 << a);
    }
    pub fn table(&self) -> &[u32; 32] {
        &self.table
    }
    pub fn new_system_group(&mut self) -> u32 {
        self.next_group += 1;
        self.next_group
    }

    /// `hkpGroupFilter::isCollisionEnabled(infoA, infoB)` (0x606050).
    pub fn is_collision_enabled(&self, a: u32, b: u32) -> bool {
        let (ga, gb) = (group(a), group(b));
        if ga != gb || ga == 0 {
            return self.table[layer(a) as usize] >> layer(b) & 1 != 0;
        }
        !(sub_system(a) == dont_collide(b) || sub_system(b) == dont_collide(a))
    }

    /// Per-sub-shape variant (0x7da090 then 0x6060f0): a collidable whose info is exactly 9 and whose shape carries per-key
    /// filter info is judged by the info of the sub-shape it touches. [obs] rule, [inf] meaning.
    pub fn is_collision_enabled_keyed(&self, a: u32, sa: &Shape, ka: u32, b: u32, sb: &Shape, kb: u32) -> bool {
        self.is_collision_enabled(resolve(a, sa, ka), resolve(b, sb, kb))
    }
}

fn resolve(info: u32, s: &Shape, key: u32) -> u32 {
    if info == LAYER_ENVIRONMENT { s.sub_shape_filter(key).unwrap_or(info) } else { info }
}
