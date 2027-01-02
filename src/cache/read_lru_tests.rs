use std::sync::Arc;

use super::page::{Page, PAGE_SIZE};
use super::session::{SessionCache, MAX_READ_PAGES};

fn page(byte: u8) -> Page {
    Arc::new(vec![byte; PAGE_SIZE])
}

#[test]
fn hit_moves_page_to_most_recent() {
    let cache = SessionCache::new();
    cache.put_read(0, 1, page(1));
    cache.put_read(0, 2, page(2));
    assert_eq!(cache.get_read(0, 1).unwrap()[0], 1);
    cache.put_read(0, 3, page(3));
    for idx in 2..=MAX_READ_PAGES as u64 {
        cache.put_read(0, idx + 1, page(9));
    }
    assert!(cache.get_read(0, 1).is_some());
    assert!(cache.get_read(0, 2).is_none());
}

#[test]
fn eviction_respects_limit_and_remove() {
    let cache = SessionCache::new();
    for idx in 0..MAX_READ_PAGES as u64 {
        cache.put_read(0, idx, page(1));
    }
    cache.put_read(0, MAX_READ_PAGES as u64, page(2));
    assert!(cache.get_read(0, 0).is_none());
    assert_eq!(cache.get_read(0, MAX_READ_PAGES as u64).unwrap()[0], 2);
    cache.remove_read(0, MAX_READ_PAGES as u64);
    assert!(cache.get_read(0, MAX_READ_PAGES as u64).is_none());
}

#[test]
fn repeated_hits_keep_cache_compacted_and_consistent() {
    let cache = SessionCache::new();
    cache.put_read(0, 0, page(1));
    cache.put_read(0, 1, page(2));
    for _ in 0..(MAX_READ_PAGES * 4) {
        assert!(cache.get_read(0, 0).is_some());
    }
    assert!(cache.get_read(0, 1).is_some());
    cache.put_read(0, 2, page(3));
    assert!(cache.get_read(0, 0).is_some());
}
