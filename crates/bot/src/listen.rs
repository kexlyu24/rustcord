//! Listening time per person for one track (spec §7.7): counts only while
//! the track plays and the person is in the channel and not deafened.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

pub struct ListenTracker {
    since: Instant,
    playing: bool,
    listeners: HashSet<u64>,
    totals: HashMap<u64, f64>,
}

impl ListenTracker {
    pub fn new(_now: Instant, _listeners: HashSet<u64>) -> Self {
        todo!()
    }

    /// Current non-deafened people in the bot's channel.
    pub fn set_listeners(&mut self, _now: Instant, _users: HashSet<u64>) {
        todo!()
    }

    pub fn pause(&mut self, _now: Instant) {
        todo!()
    }

    pub fn resume(&mut self, _now: Instant) {
        todo!()
    }

    /// Whole seconds per person; people with zero seconds are left out.
    pub fn finish(self, _now: Instant) -> HashMap<u64, u64> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn at(t0: Instant, secs: u64) -> Instant {
        t0 + Duration::from_secs(secs)
    }

    #[test]
    fn everyone_listening_gets_full_time() {
        let t0 = Instant::now();
        let l = ListenTracker::new(t0, [1, 2].into());
        let r = l.finish(at(t0, 10));
        assert_eq!(r[&1], 10);
        assert_eq!(r[&2], 10);
    }

    #[test]
    fn deafened_person_stops_counting() {
        let t0 = Instant::now();
        let mut l = ListenTracker::new(t0, [1, 2].into());
        l.set_listeners(at(t0, 4), [2].into()); // 1 deafens
        let r = l.finish(at(t0, 10));
        assert_eq!(r[&1], 4);
        assert_eq!(r[&2], 10);
    }

    #[test]
    fn pause_does_not_count() {
        let t0 = Instant::now();
        let mut l = ListenTracker::new(t0, [1].into());
        l.pause(at(t0, 3));
        l.set_listeners(at(t0, 5), [1, 2].into()); // joins while paused
        l.resume(at(t0, 7));
        let r = l.finish(at(t0, 10));
        assert_eq!(r[&1], 6);
        assert_eq!(r[&2], 3);
    }

    #[test]
    fn late_joiner_counts_from_join() {
        let t0 = Instant::now();
        let mut l = ListenTracker::new(t0, [1].into());
        l.set_listeners(at(t0, 5), [1, 2].into());
        let r = l.finish(at(t0, 10));
        assert_eq!(r[&2], 5);
        assert!(!r.contains_key(&3));
    }
}
