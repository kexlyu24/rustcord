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
    pub fn new(now: Instant, listeners: HashSet<u64>) -> Self {
        Self {
            since: now,
            playing: true,
            listeners,
            totals: HashMap::new(),
        }
    }

    /// Credit the segment since the last change to whoever was listening.
    fn close_segment(&mut self, now: Instant) {
        if self.playing {
            let secs = now.saturating_duration_since(self.since).as_secs_f64();
            for u in &self.listeners {
                *self.totals.entry(*u).or_default() += secs;
            }
        }
        self.since = now;
    }

    /// Current non-deafened people in the bot's channel.
    pub fn set_listeners(&mut self, now: Instant, users: HashSet<u64>) {
        self.close_segment(now);
        self.listeners = users;
    }

    pub fn pause(&mut self, now: Instant) {
        self.close_segment(now);
        self.playing = false;
    }

    pub fn resume(&mut self, now: Instant) {
        self.close_segment(now);
        self.playing = true;
    }

    /// Whole seconds per person; people with zero seconds are left out.
    pub fn finish(mut self, now: Instant) -> HashMap<u64, u64> {
        self.close_segment(now);
        self.totals
            .into_iter()
            .map(|(u, s)| (u, s.round() as u64))
            .filter(|(_, s)| *s > 0)
            .collect()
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
