use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use parking_lot::Mutex;

use super::page::{Page, PAGE_SIZE};

pub const MAX_READ_PAGES: usize = 320;
pub const WRITE_LIMIT_PAGES: usize = 320;
pub const FLUSH_THRESHOLD_PAGES: usize = 256;
pub const IDLE_FLUSH: Duration = Duration::from_secs(2);

pub type CacheKey = (u64, u64);

#[derive(Clone, Default)]
pub struct CacheStats {
    pub read_hits: u64,
    pub read_misses: u64,
    pub dirty_pages: usize,
    pub flushes: u64,
}

struct ReadState {
    pages: HashMap<CacheKey, Page>,
    order: VecDeque<CacheKey>,
}

struct WriteState {
    pages: BTreeMap<CacheKey, Page>,
    last_write: Instant,
}

pub struct SessionCache {
    read: Mutex<ReadState>,
    write: Mutex<WriteState>,
    hits: AtomicU64,
    misses: AtomicU64,
    flushes: AtomicU64,
    prefetching: Mutex<HashSet<CacheKey>>,
}

impl SessionCache {
    pub fn new() -> Self {
        Self {
            read: Mutex::new(ReadState { pages: HashMap::new(), order: VecDeque::new() }),
            write: Mutex::new(WriteState { pages: BTreeMap::new(), last_write: Instant::now() }),
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
            flushes: AtomicU64::new(0),
            prefetching: Mutex::new(HashSet::new()),
        }
    }

    pub fn get_read(&self, disk_id: u64, page: u64) -> Option<Page> {
        let key = (disk_id, page);
        let mut st = self.read.lock();
        let data = st.pages.get(&key).cloned()?;
        if let Some(pos) = st.order.iter().position(|&k| k == key) {
            st.order.remove(pos);
        }
        st.order.push_back(key);
        Some(data)
    }

    pub fn put_read(&self, disk_id: u64, page: u64, data: Page) {
        let key = (disk_id, page);
        let mut st = self.read.lock();
        if st.pages.contains_key(&key) {
            if let Some(pos) = st.order.iter().position(|&k| k == key) {
                st.order.remove(pos);
            }
        } else if st.pages.len() >= MAX_READ_PAGES {
            if let Some(old) = st.order.pop_front() {
                st.pages.remove(&old);
            }
        }
        st.pages.insert(key, data);
        st.order.push_back(key);
    }

    pub fn remove_read(&self, disk_id: u64, page: u64) {
        let key = (disk_id, page);
        let mut st = self.read.lock();
        st.pages.remove(&key);
        if let Some(pos) = st.order.iter().position(|&k| k == key) {
            st.order.remove(pos);
        }
    }

    pub fn get_write(&self, disk_id: u64, page: u64) -> Option<Page> {
        self.write.lock().pages.get(&(disk_id, page)).cloned()
    }

    pub fn put_write(&self, disk_id: u64, page: u64, data: Page) {
        let mut st = self.write.lock();
        st.pages.insert((disk_id, page), data);
        st.last_write = Instant::now();
    }

    pub fn dirty_len(&self) -> usize {
        self.write.lock().pages.len()
    }

    pub fn should_flush(&self) -> bool {
        self.write.lock().pages.len() >= FLUSH_THRESHOLD_PAGES
    }

    pub fn should_idle_flush(&self) -> bool {
        let st = self.write.lock();
        !st.pages.is_empty() && st.last_write.elapsed() >= IDLE_FLUSH
    }

    pub fn dirty_pages(&self, disk_id: u64) -> Vec<(u64, Page)> {
        self.write.lock().pages.iter()
            .filter(|((d, _), _)| *d == disk_id)
            .map(|((_, idx), page)| (*idx, page.clone()))
            .collect()
    }

    pub fn flush_complete(&self, disk_id: u64, pages: &[u64]) {
        let mut st = self.write.lock();
        for page in pages {
            st.pages.remove(&(disk_id, *page));
        }
        self.flushes.fetch_add(1, Ordering::Relaxed);
    }

    pub fn begin_prefetch(&self, disk_id: u64, page: u64) -> bool {
        self.prefetching.lock().insert((disk_id, page))
    }

    pub fn finish_prefetch(&self, disk_id: u64, page: u64) {
        self.prefetching.lock().remove(&(disk_id, page));
    }

    pub fn record_hit(&self) {
        self.hits.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_miss(&self) {
        self.misses.fetch_add(1, Ordering::Relaxed);
    }

    pub fn stats(&self) -> CacheStats {
        CacheStats {
            read_hits: self.hits.load(Ordering::Relaxed),
            read_misses: self.misses.load(Ordering::Relaxed),
            dirty_pages: self.dirty_len(),
            flushes: self.flushes.load(Ordering::Relaxed),
        }
    }
}

impl Default for SessionCache {
    fn default() -> Self {
        Self::new()
    }
}

pub fn page_offset(page: u64) -> u64 {
    page * PAGE_SIZE as u64
}
