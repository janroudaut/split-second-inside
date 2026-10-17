//! Fixed-capacity circular history: base / capacity / start / count, as in the vehicle manager's two rings.

#[derive(Clone, Debug)]
pub struct Ring<T> {
    buf: Vec<Option<T>>,
    start: usize,
    count: usize,
}

impl<T> Ring<T> {
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0);
        Self { buf: (0..capacity).map(|_| None).collect(), start: 0, count: 0 }
    }

    pub fn capacity(&self) -> usize {
        self.buf.len()
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Appends; when full the oldest element is overwritten.
    pub fn push(&mut self, v: T) {
        let cap = self.capacity();
        let at = (self.start + self.count) % cap;
        self.buf[at] = Some(v);
        if self.count < cap {
            self.count += 1;
        } else {
            self.start = (self.start + 1) % cap;
        }
    }

    /// Element `i` counted from the oldest.
    pub fn get(&self, i: usize) -> Option<&T> {
        if i >= self.count {
            return None;
        }
        self.buf[(self.start + i) % self.capacity()].as_ref()
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        (0..self.count).filter_map(|i| self.get(i))
    }

    pub fn clear(&mut self) {
        self.start = 0;
        self.count = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_and_drops_oldest() {
        let mut r = Ring::new(4);
        for i in 0..6 {
            r.push(i);
        }
        assert_eq!(r.iter().copied().collect::<Vec<_>>(), [2, 3, 4, 5]);
        assert_eq!((r.len(), r.get(0), r.get(3), r.get(4)), (4, Some(&2), Some(&5), None));
    }

    #[test]
    fn partial_fill_and_clear() {
        let mut r = Ring::new(3);
        r.push('a');
        assert_eq!(r.get(0), Some(&'a'));
        assert_eq!(r.len(), 1);
        r.clear();
        assert!(r.is_empty() && r.get(0).is_none());
    }

    #[test]
    fn many_laps_keep_order() {
        let mut r = Ring::new(7);
        for i in 0..1000u32 {
            r.push(i);
        }
        assert!(r.iter().copied().eq(993..1000));
    }
}
