//! Vote skip threshold (spec §7.3): more than half of the human listeners.

use std::collections::HashSet;

pub fn needed(listeners: usize) -> usize {
    listeners / 2 + 1
}

/// Only votes from people still listening count.
pub fn passes(votes: &HashSet<u64>, listeners: &HashSet<u64>) -> bool {
    votes.intersection(listeners).count() >= needed(listeners.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_than_half() {
        assert_eq!(needed(0), 1);
        assert_eq!(needed(1), 1);
        assert_eq!(needed(2), 2);
        assert_eq!(needed(3), 2);
        assert_eq!(needed(6), 4);
        assert_eq!(needed(7), 4);
    }

    #[test]
    fn votes_from_people_who_left_do_not_count() {
        let listeners: HashSet<u64> = [1, 2, 3].into();
        assert!(!passes(&[1].into(), &listeners));
        assert!(passes(&[1, 2].into(), &listeners));
        assert!(!passes(&[1, 9].into(), &listeners), "9 left the channel");
    }
}
