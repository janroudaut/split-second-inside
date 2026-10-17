//! Event queue of the manager (`0x519190`, storage `mgr+0x210`, counter `mgr+0xa10`): 512 identifiers, additions ignored when full.
//! The producer is `0x4bd520` (events of type 4, from inside the sub-step loop); the consumer was not found ([?]).

pub const CAPACITY: usize = 512;

#[derive(Debug, Clone)]
pub struct EventQueue {
    ids: Vec<u32>,
    overflowed: bool,
}

impl Default for EventQueue {
    fn default() -> Self {
        EventQueue { ids: Vec::with_capacity(CAPACITY), overflowed: false }
    }
}

impl EventQueue {
    /// Returns false when the queue is full; the exe then raises a global flag (`0xd72528`) once.
    pub fn push(&mut self, id: u32) -> bool {
        if self.ids.len() >= CAPACITY {
            self.overflowed = true;
            return false;
        }
        self.ids.push(id);
        true
    }

    /// Producer `0x4bd520`: walks the two event lists, each from its last entry to its first, and pushes the id of every
    /// event whose kind is 4. Entries are `(id, kind)`; the meaning of the lists and of kind 4 is not known ([?]).
    pub fn collect_type4(&mut self, lists: [&[(u32, u32)]; 2]) {
        for list in lists {
            for &(id, kind) in list.iter().rev() {
                if kind == 4 {
                    self.push(id);
                }
            }
        }
    }

    /// Manager reset (`0x519330`).
    pub fn clear(&mut self) {
        self.ids.clear();
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    pub fn ids(&self) -> &[u32] {
        &self.ids
    }

    pub fn overflowed(&self) -> bool {
        self.overflowed
    }
}
