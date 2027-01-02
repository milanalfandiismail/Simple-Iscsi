use std::collections::{HashMap, VecDeque};
use parking_lot::Mutex;

use super::page::Page;
use super::session::{CacheKey, MAX_READ_PAGES};

struct Entry {
    page: Page,
    stamp: u64,
}

struct ReadState {
    pages: HashMap<CacheKey, Entry>,
    order: VecDeque<(CacheKey, u64)>,
    clock: u64,
}

pub struct ReadCache {
    state: Mutex<ReadState>,
}

impl ReadCache {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(ReadState {
                pages: HashMap::new(),
                order: VecDeque::new(),
                clock: 0,
            }),
        }
    }

    pub fn get(&self, disk_id: u64, page: u64) -> Option<Page> {
        let key = (disk_id, page);
        let mut st = self.state.lock();
        let data = st.pages.get(&key)?.page.clone();
        st.clock = st.clock.wrapping_add(1);
        let stamp = st.clock;
        if let Some(entry) = st.pages.get_mut(&key) {
            entry.stamp = stamp;
        }
        st.order.push_back((key, stamp));
        compact_if_needed(&mut st);
        Some(data)
    }

    pub fn put(&self, disk_id: u64, page: u64, data: Page) {
        let key = (disk_id, page);
        let mut st = self.state.lock();
        st.clock = st.clock.wrapping_add(1);
        let stamp = st.clock;
        if !st.pages.contains_key(&key) {
            while st.pages.len() >= MAX_READ_PAGES {
                if !evict_one(&mut st) {
                    break;
                }
            }
        }
        st.pages.insert(key, Entry { page: data, stamp });
        st.order.push_back((key, stamp));
        compact_if_needed(&mut st);
    }

    pub fn remove(&self, disk_id: u64, page: u64) {
        let key = (disk_id, page);
        let mut st = self.state.lock();
        st.pages.remove(&key);
        compact_if_needed(&mut st);
    }
}

impl Default for ReadCache {
    fn default() -> Self {
        Self::new()
    }
}

fn evict_one(st: &mut ReadState) -> bool {
    while let Some((key, stamp)) = st.order.pop_front() {
        if st.pages.get(&key).map_or(false, |entry| entry.stamp == stamp) {
            st.pages.remove(&key);
            return true;
        }
    }
    false
}

fn compact_if_needed(st: &mut ReadState) {
    if st.order.len() <= MAX_READ_PAGES * 2 {
        return;
    }
    let pages = &st.pages;
    st.order.retain(|(key, stamp)| pages.get(key).map_or(false, |entry| entry.stamp == *stamp));
}
