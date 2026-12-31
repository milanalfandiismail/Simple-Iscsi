use std::collections::{BTreeMap, HashMap};
use std::io;
use std::sync::{Arc, OnceLock};

use parking_lot::{Mutex, RwLock};
use serde::Serialize;

use crate::config::{ImageCacheConfig, ImageCacheTargetConfig, validate_image_cache};

pub const IMAGE_CACHE_PAGE_SIZE: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct ImageCacheStats {
    pub capacity_bytes: u64,
    pub used_bytes: u64,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
    pub generation: u64,
}

struct Slot {
    page: Option<u64>,
    last_used: u64,
}

struct Inner {
    data: Vec<u8>,
    slots: Vec<Slot>,
    index: HashMap<u64, usize>,
    used_slots: usize,
    tick: u64,
    hits: u64,
    misses: u64,
    evictions: u64,
    generation: u64,
}

pub struct ImageCache {
    image_key: String,
    inner: Mutex<Inner>,
}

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

pub struct ImageCacheRegistry {
    caches: RwLock<HashMap<String, Arc<ImageCache>>>,
}

impl Default for ImageCacheRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl ImageCacheRegistry {
    pub fn new() -> Self {
        Self { caches: RwLock::new(HashMap::new()) }
    }

    pub fn apply_config(
        &self,
        cfg: &ImageCacheConfig,
        image_manager: Option<&HashMap<String, String>>,
    ) -> Result<(), String> {
        validate_image_cache(cfg, image_manager)?;
        let old = self.caches.read();
        let mut next: HashMap<String, Arc<ImageCache>> = HashMap::new();
        for t in &cfg.targets {
            if t.read_mb == 0 {
                continue;
            }
            let bytes = usize::try_from(t.read_mb.saturating_mul(1024 * 1024))
                .map_err(|_| format!("image_cache {} terlalu besar", t.image))?;
            let reused = old.get(&t.image).filter(|c| c.capacity_bytes() == bytes as u64).cloned();
            let cache = match reused {
                Some(c) => c,
                None => Arc::new(
                    ImageCache::new(t.image.clone(), bytes)
                        .map_err(|e| format!("gagal alokasi cache image {} ({} MB): {}", t.image, t.read_mb, e))?,
                ),
            };
            next.insert(t.image.clone(), cache);
        }
        drop(old);
        *self.caches.write() = next;
        Ok(())
    }

    pub fn get(&self, image_key: &str) -> Option<Arc<ImageCache>> {
        self.caches.read().get(image_key).cloned()
    }

    pub fn invalidate(&self, image_key: &str) {
        if let Some(c) = self.caches.read().get(image_key) {
            c.invalidate();
        }
    }

    pub fn stats(&self) -> BTreeMap<String, ImageCacheStats> {
        let guard = self.caches.read();
        let mut out = BTreeMap::new();
        for (k, v) in guard.iter() {
            out.insert(k.clone(), v.stats());
        }
        out
    }

    pub fn total_capacity_bytes(&self) -> u64 {
        self.caches.read().values().map(|c| c.capacity_bytes()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(image: &str, read_mb: u64) -> ImageCacheTargetConfig {
        ImageCacheTargetConfig { image: image.into(), read_mb }
    }

    #[test]
    fn preallocates_capacity_and_reads_pages() {
        let cache = ImageCache::new("11".into(), 128 * 1024).unwrap();
        assert_eq!(cache.capacity_bytes(), 128 * 1024);
        assert_eq!(cache.stats().used_bytes, 0);
        let page = vec![0xABu8; IMAGE_CACHE_PAGE_SIZE];
        cache.insert_page(7, &page);
        let mut out = vec![0u8; 1024];
        assert!(cache.get_page(7, &mut out));
        assert!(out.iter().all(|&b| b == 0xAB));
        let st = cache.stats();
        assert_eq!(st.hits, 1);
        assert_eq!(st.used_bytes, IMAGE_CACHE_PAGE_SIZE as u64);
        assert!(!cache.get_page(99, &mut out));
        assert_eq!(cache.stats().misses, 1);
    }

    #[test]
    fn evicts_lru_when_full() {
        let cache = ImageCache::new("11".into(), 2 * IMAGE_CACHE_PAGE_SIZE).unwrap();
        let data = vec![1u8; IMAGE_CACHE_PAGE_SIZE];
        cache.insert_page(1, &data);
        cache.insert_page(2, &data);
        let mut out = vec![0u8; IMAGE_CACHE_PAGE_SIZE];
        assert!(cache.get_page(1, &mut out));
        cache.insert_page(3, &data);
        assert_eq!(cache.stats().evictions, 1);
        assert!(!cache.get_page(2, &mut out));
        assert!(cache.get_page(1, &mut out));
        assert!(cache.get_page(3, &mut out));
        assert_eq!(cache.stats().misses, 1);
    }

    #[test]
    fn invalidate_clears_slots_keeps_capacity() {
        let cache = ImageCache::new("11".into(), 2 * IMAGE_CACHE_PAGE_SIZE).unwrap();
        cache.insert_page(1, &vec![9u8; IMAGE_CACHE_PAGE_SIZE]);
        cache.invalidate();
        let st = cache.stats();
        assert_eq!(st.used_bytes, 0);
        assert_eq!(st.capacity_bytes, (2 * IMAGE_CACHE_PAGE_SIZE) as u64);
        assert_eq!(st.generation, 1);
        let mut out = vec![0u8; IMAGE_CACHE_PAGE_SIZE];
        assert!(!cache.get_page(1, &mut out));
    }

    #[test]
    fn registry_apply_resize_remove_and_reject() {
        let reg = ImageCacheRegistry::new();
        let cfg = ImageCacheConfig {
            max_total_mb: 4,
            targets: vec![target("11", 1), target("12", 1)],
        };
        reg.apply_config(&cfg, None).unwrap();
        assert_eq!(reg.get("11").unwrap().capacity_bytes(), 1024 * 1024);
        assert_eq!(reg.total_capacity_bytes(), 2 * 1024 * 1024);
        let first = reg.get("11").unwrap();
        let same = ImageCacheConfig {
            max_total_mb: 4,
            targets: vec![target("11", 1)],
        };
        reg.apply_config(&same, None).unwrap();
        assert!(Arc::ptr_eq(&first, &reg.get("11").unwrap()));
        assert!(reg.get("12").is_none());
        let bad = ImageCacheConfig {
            max_total_mb: 1,
            targets: vec![target("11", 2)],
        };
        assert!(reg.apply_config(&bad, None).is_err());
        assert!(reg.get("11").is_some());
        let zero = ImageCacheConfig {
            max_total_mb: 4,
            targets: vec![target("11", 0)],
        };
        reg.apply_config(&zero, None).unwrap();
        assert_eq!(reg.total_capacity_bytes(), 0);
    }
}

static GLOBAL_REGISTRY: OnceLock<Arc<ImageCacheRegistry>> = OnceLock::new();

pub fn global_image_cache() -> &'static Arc<ImageCacheRegistry> {
    GLOBAL_REGISTRY.get_or_init(|| Arc::new(ImageCacheRegistry::new()))
}
