//! Fair queue: plays rotate between requesters (spec §7.2).

use std::collections::{HashMap, VecDeque};

#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// YouTube video id, playable now.
    Youtube(String),
    /// Resolved to YouTube when its turn comes (spec §7.1).
    Spotify { query: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub duration_secs: Option<u64>,
    pub thumbnail: Option<String>,
    pub source: Source,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QueueItem {
    pub track: Track,
    pub requester: u64,
}

#[derive(Default)]
pub struct FairQueue {
    /// Requesters in turn order; front plays next.
    turns: VecDeque<u64>,
    songs: HashMap<u64, VecDeque<Track>>,
}

impl FairQueue {
    pub fn push(&mut self, _user: u64, _tracks: Vec<Track>) {
        todo!()
    }

    pub fn pop(&mut self) -> Option<QueueItem> {
        todo!()
    }

    /// The exact order `pop` would return.
    pub fn order(&self) -> Vec<QueueItem> {
        todo!()
    }

    /// Remove by position in `order()` (0-based).
    pub fn remove(&mut self, _pos: usize) -> Option<QueueItem> {
        todo!()
    }

    pub fn clear(&mut self) {
        self.turns.clear();
        self.songs.clear();
    }

    pub fn len(&self) -> usize {
        self.songs.values().map(VecDeque::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
pub(crate) fn track(title: &str) -> Track {
    Track {
        title: title.into(),
        artist: String::new(),
        duration_secs: Some(180),
        thumbnail: None,
        source: Source::Youtube(title.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: u64 = 1;
    const B: u64 = 2;

    fn titles(items: impl IntoIterator<Item = QueueItem>) -> Vec<String> {
        items.into_iter().map(|i| i.track.title).collect()
    }

    fn drain(q: &mut FairQueue) -> Vec<String> {
        titles(std::iter::from_fn(|| q.pop()))
    }

    #[test]
    fn round_robin_between_users() {
        let mut q = FairQueue::default();
        q.push(A, vec![track("a1"), track("a2"), track("a3")]);
        q.push(B, vec![track("b1")]);
        assert_eq!(q.len(), 4);
        assert_eq!(drain(&mut q), ["a1", "b1", "a2", "a3"]);
        assert!(q.is_empty());
    }

    #[test]
    fn user_who_empties_rejoins_at_back() {
        let mut q = FairQueue::default();
        q.push(A, vec![track("a1")]);
        q.push(B, vec![track("b1"), track("b2")]);
        assert_eq!(q.pop().unwrap().track.title, "a1");
        q.push(A, vec![track("a3")]);
        assert_eq!(drain(&mut q), ["b1", "a3", "b2"]);
    }

    #[test]
    fn order_matches_pop_sequence() {
        let mut q = FairQueue::default();
        q.push(A, vec![track("a1"), track("a2")]);
        q.push(B, vec![track("b1"), track("b2"), track("b3")]);
        let order = titles(q.order());
        assert_eq!(order, ["a1", "b1", "a2", "b2", "b3"]);
        assert_eq!(drain(&mut q), order);
    }

    #[test]
    fn requester_is_kept() {
        let mut q = FairQueue::default();
        q.push(B, vec![track("b1")]);
        assert_eq!(q.pop().unwrap().requester, B);
    }

    #[test]
    fn remove_by_position() {
        let mut q = FairQueue::default();
        q.push(A, vec![track("a1"), track("a2")]);
        q.push(B, vec![track("b1")]);
        // order: a1, b1, a2
        assert_eq!(q.remove(1).unwrap().track.title, "b1");
        assert!(q.remove(5).is_none());
        assert_eq!(drain(&mut q), ["a1", "a2"]);
    }

    #[test]
    fn clear_empties() {
        let mut q = FairQueue::default();
        q.push(A, vec![track("a1")]);
        q.clear();
        assert!(q.pop().is_none());
        assert!(q.order().is_empty());
    }
}
