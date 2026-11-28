//! The slots of the card compare's results, in 32-bit words, given to plans
//! and taken back. From stellarr-studio/kelvaroq's patch 0023 (compare-result
//! reuse, `kelvaroq-render`'s `compare_slots.rs` and `heap_ranges.rs`,
//! GPL-3.0): with `VICTORY_RECYCLE_COMPARE_SLOTS=1` the slots of each landed
//! plan are free again at once; otherwise, as before, the area starts again
//! from the beginning only when no plan is out. A plan gives its range back
//! only after its fence and all readers of its results.

use std::collections::BTreeMap;

/// Free ranges of a fixed-size area, by offset: given out first fit and taken
/// back with their neighbours joined.
struct Ranges {
    free: BTreeMap<u64, u64>,
    used: u64,
}

impl Ranges {
    fn new(size: u64) -> Self {
        let mut free = BTreeMap::new();
        if size > 0 {
            free.insert(0, size);
        }
        Self { free, used: 0 }
    }

    /// The offset of `len`, first fit.
    fn alloc(&mut self, len: u64) -> Option<u64> {
        if len == 0 {
            return None;
        }
        let (start, size) = self.free.iter().find(|&(_, &size)| size >= len).map(|(&s, &l)| (s, l))?;
        self.free.remove(&start);
        if size > len {
            self.free.insert(start + len, size - len);
        }
        self.used += len;
        Some(start)
    }

    /// Takes back `[at, at + len)`, given out by [`Ranges::alloc`].
    fn release(&mut self, at: u64, len: u64) {
        let (mut start, mut end) = (at, at + len);
        if let Some((&before, &size)) = self.free.range(..start).next_back()
            && before + size == start
        {
            self.free.remove(&before);
            start = before;
        }
        if let Some(&size) = self.free.get(&end) {
            self.free.remove(&end);
            end += size;
        }
        self.free.insert(start, end - start);
        self.used -= len;
    }
}

pub(crate) struct CompareSlots {
    capacity: u32,
    tail: u32,
    free: Option<Ranges>,
}

impl CompareSlots {
    pub(crate) fn new(capacity: u32, recycle: bool) -> Self {
        Self { capacity, tail: 0, free: recycle.then(|| Ranges::new(u64::from(capacity))) }
    }

    /// `VICTORY_RECYCLE_COMPARE_SLOTS=1`: each plan's slots back when it lands.
    pub(crate) fn recycle_asked() -> bool {
        std::env::var_os("VICTORY_RECYCLE_COMPARE_SLOTS").is_some_and(|v| v == "1")
    }

    /// `words` slots for a plan, or `None` when there is no room (the range
    /// is then not compared).
    pub(crate) fn reserve(&mut self, words: u32) -> Option<u32> {
        if words == 0 {
            return None;
        }
        if let Some(free) = &mut self.free {
            // Every offset is within the u32 capacity given to new().
            return free.alloc(u64::from(words)).map(|at| at as u32);
        }
        let at = self.tail;
        let end = at.checked_add(words)?;
        if end > self.capacity {
            return None;
        }
        self.tail = end;
        Some(at)
    }

    /// A landed plan's slots, once its results were read.
    pub(crate) fn release(&mut self, at: u32, words: u32) {
        if let Some(free) = &mut self.free {
            free.release(u64::from(at), u64::from(words));
        }
    }

    /// No plan is out: the first-come area starts from the beginning again.
    pub(crate) fn drained(&mut self) {
        debug_assert!(self.free.as_ref().is_none_or(|free| free.used == 0));
        self.tail = 0;
    }

    /// Whether more than half of the slots are taken (the caller then lets
    /// the flights land before the next plan).
    pub(crate) fn more_than_half_used(&self) -> bool {
        let used = self.free.as_ref().map_or(u64::from(self.tail), |free| free.used);
        used * 2 > u64::from(self.capacity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_landed_middle_plan_frees_its_slots_and_keeps_the_others() {
        let mut slots = CompareSlots::new(12, true);
        assert_eq!(slots.reserve(3), Some(0));
        assert_eq!(slots.reserve(6), Some(3));
        assert_eq!(slots.reserve(3), Some(9));
        assert!(slots.more_than_half_used());
        slots.release(3, 6);
        assert!(!slots.more_than_half_used());
        assert_eq!(slots.reserve(7), None);
        assert_eq!(slots.reserve(6), Some(3));
        slots.release(9, 3);
        slots.release(3, 6);
        slots.release(0, 3);
        slots.drained();
        assert_eq!(slots.reserve(12), Some(0));
    }

    #[test]
    fn first_come_slots_start_again_only_when_no_plan_is_out() {
        let mut slots = CompareSlots::new(12, false);
        assert_eq!(slots.reserve(0), None);
        assert_eq!(slots.reserve(8), Some(0));
        slots.release(0, 8);
        assert!(slots.more_than_half_used());
        assert_eq!(slots.reserve(u32::MAX), None);
        assert_eq!(slots.reserve(4), Some(8));
        slots.release(8, 4);
        slots.drained();
        assert_eq!(slots.reserve(12), Some(0));
    }

    #[test]
    fn every_slot_is_given_out_at_most_once() {
        let mut ranges = Ranges::new(1 << 16);
        let mut owned = vec![false; 1 << 16];
        let mut live = Vec::new();
        for i in 0u64..600 {
            if i % 3 == 2 && !live.is_empty() {
                let (at, len): (u64, u64) = live.swap_remove((i as usize * 7) % live.len());
                owned[at as usize..(at + len) as usize].fill(false);
                ranges.release(at, len);
                continue;
            }
            let len = 1 + (i * 2_654_435_761) % 2_000;
            if let Some(at) = ranges.alloc(len) {
                assert!(owned[at as usize..(at + len) as usize].iter().all(|o| !o));
                owned[at as usize..(at + len) as usize].fill(true);
                live.push((at, len));
            }
        }
        for (at, len) in live {
            ranges.release(at, len);
        }
        assert_eq!(ranges.used, 0);
        assert_eq!(ranges.alloc(1 << 16), Some(0));
    }
}
