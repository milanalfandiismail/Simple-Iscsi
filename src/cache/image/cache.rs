use super::*;

impl ImageCache {
    pub fn new(image_key: String, size_bytes: usize) -> io::Result<Self> {
        let num_pages = (size_bytes + IMAGE_CACHE_PAGE_SIZE - 1) / IMAGE_CACHE_PAGE_SIZE;
        let total = num_pages.saturating_mul(IMAGE_CACHE_PAGE_SIZE);
        let mut data = vec![0u8; total];
        if total > 0 {
            let ptr = data.as_mut_ptr();
            let mut off = 0usize;
            while off < total {
                unsafe { std::ptr::write_volatile(ptr.add(off), 0) };
                off += 4096;
            }
            unsafe { std::ptr::write_volatile(ptr.add(total - 1), 0) };
        }
        let slots = (0..num_pages).map(|_| Slot { page: None, last_used: 0 }).collect();
        Ok(Self {
            image_key,
            inner: Mutex::new(Inner {
                data,
                slots,
                index: HashMap::new(),
                used_slots: 0,
                tick: 0,
                hits: 0,
                misses: 0,
                evictions: 0,
                generation: 0,
            }),
        })
    }

    pub fn image_key(&self) -> &str {
        &self.image_key
    }

    pub fn capacity_bytes(&self) -> u64 {
        self.inner.lock().data.len() as u64
    }

    pub fn get_page(&self, page_index: u64, out: &mut [u8]) -> bool {
        let mut st = self.inner.lock();
        let Some(&slot) = st.index.get(&page_index) else {
            st.misses += 1;
            return false;
        };
        if out.len() > IMAGE_CACHE_PAGE_SIZE {
            return false;
        }
        let start = slot * IMAGE_CACHE_PAGE_SIZE;
        out.copy_from_slice(&st.data[start..start + out.len()]);
        st.tick = st.tick.wrapping_add(1);
        let tick = st.tick;
        st.slots[slot].last_used = tick;
        st.hits += 1;
        true
    }

    pub fn insert_page(&self, page_index: u64, data: &[u8]) {
        if data.len() > IMAGE_CACHE_PAGE_SIZE {
            return;
        }
        let mut st = self.inner.lock();
        if st.slots.is_empty() {
            return;
        }
        if let Some(&slot) = st.index.get(&page_index) {
            let start = slot * IMAGE_CACHE_PAGE_SIZE;
            st.data[start..start + data.len()].copy_from_slice(data);
            st.tick = st.tick.wrapping_add(1);
            let tick = st.tick;
            st.slots[slot].last_used = tick;
            return;
        }
        let slot = if st.used_slots < st.slots.len() {
            let s = st.used_slots;
            st.used_slots += 1;
            s
        } else {
            let (idx, _) = st
                .slots
                .iter()
                .enumerate()
                .min_by_key(|(_, s)| s.last_used)
                .map(|(i, s)| (i, s.last_used))
                .unwrap();
            if let Some(old_page) = st.slots[idx].page.take() {
                st.index.remove(&old_page);
            }
            st.evictions += 1;
            idx
        };
        let start = slot * IMAGE_CACHE_PAGE_SIZE;
        st.data[start..start + data.len()].copy_from_slice(data);
        st.slots[slot].page = Some(page_index);
        st.index.insert(page_index, slot);
        st.tick = st.tick.wrapping_add(1);
        let tick = st.tick;
        st.slots[slot].last_used = tick;
    }

    pub fn invalidate(&self) {
        let mut st = self.inner.lock();
        st.index.clear();
        for s in st.slots.iter_mut() {
            s.page = None;
            s.last_used = 0;
        }
        st.used_slots = 0;
        st.generation = st.generation.wrapping_add(1);
    }

    pub fn stats(&self) -> ImageCacheStats {
        let st = self.inner.lock();
        ImageCacheStats {
            capacity_bytes: (st.slots.len() * IMAGE_CACHE_PAGE_SIZE) as u64,
            used_bytes: (st.used_slots * IMAGE_CACHE_PAGE_SIZE) as u64,
            hits: st.hits,
            misses: st.misses,
            evictions: st.evictions,
            generation: st.generation,
        }
    }
}
