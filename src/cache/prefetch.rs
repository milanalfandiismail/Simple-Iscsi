use std::collections::HashSet;
use parking_lot::Mutex;

use super::session::CacheKey;

const MAX_PREFETCH_AHEAD: u64 = 8;

struct PrefetchState {
    last_disk: Option<u64>,
    last_end: u64,
    run: u32,
    inflight: HashSet<CacheKey>,
}

pub struct PrefetchTracker {
    state: Mutex<PrefetchState>,
}

impl PrefetchTracker {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(PrefetchState {
                last_disk: None,
                last_end: 0,
                run: 0,
                inflight: HashSet::new(),
            }),
        }
    }

    pub fn plan(&self, disk_id: u64, start_page: u64, end_page: u64, total_pages: u64) -> Vec<u64> {
        let mut st = self.state.lock();
        let sequential = st.last_disk == Some(disk_id)
            && start_page <= st.last_end.saturating_add(1)
            && end_page > st.last_end;
        st.run = if sequential { st.run.saturating_add(1) } else { 1 };
        st.last_disk = Some(disk_id);
        st.last_end = end_page;
        let window = match st.run {
            0..=1 => 1,
            2..=3 => 2,
            4..=7 => 4,
            _ => MAX_PREFETCH_AHEAD,
        };
        let first = end_page.saturating_add(1);
        if first >= total_pages {
            return Vec::new();
        }
        let last = first.saturating_add(window).min(total_pages);
        let mut pages = Vec::new();
        for page in first..last {
            if st.inflight.insert((disk_id, page)) {
                pages.push(page);
            }
        }
        pages
    }

    pub fn finish(&self, disk_id: u64, page: u64) {
        self.state.lock().inflight.remove(&(disk_id, page));
    }
}

impl Default for PrefetchTracker {
    fn default() -> Self {
        Self::new()
    }
}
