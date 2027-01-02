use super::prefetch::PrefetchTracker;

#[test]
fn sequential_reads_grow_window_and_random_resets() {
    let tracker = PrefetchTracker::new();
    assert_eq!(tracker.plan(0, 0, 0, 100), vec![1]);
    for page in [1u64, 2, 3, 4] {
        tracker.finish(0, page);
    }
    tracker.plan(0, 1, 1, 100);
    tracker.finish(0, 2);
    tracker.finish(0, 3);
    assert_eq!(tracker.plan(0, 2, 2, 100), vec![3, 4]);
    assert_eq!(tracker.plan(50, 50, 50, 100), vec![51]);
}

#[test]
fn window_is_bounded_and_stops_at_end() {
    let tracker = PrefetchTracker::new();
    let mut end = 0u64;
    let mut last = Vec::new();
    for _ in 0..20 {
        let start = end;
        end += 1;
        last = tracker.plan(0, start, end - 1, 8);
        for page in last.iter().copied() {
            tracker.finish(0, page);
        }
    }
    assert!(last.len() <= 7);
    assert!(last.iter().all(|&page| page < 8));
}

#[test]
fn inflight_pages_are_not_duplicated() {
    let tracker = PrefetchTracker::new();
    assert_eq!(tracker.plan(0, 0, 0, 100), vec![1]);
    assert!(tracker.plan(0, 0, 0, 100).is_empty());
    tracker.finish(0, 1);
    let third = tracker.plan(0, 1, 1, 100);
    assert_eq!(third, vec![2, 3]);
}
