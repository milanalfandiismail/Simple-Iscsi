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


mod cache;
#[cfg(test)]
mod tests;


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


static GLOBAL_REGISTRY: OnceLock<Arc<ImageCacheRegistry>> = OnceLock::new();

pub fn global_image_cache() -> &'static Arc<ImageCacheRegistry> {
    GLOBAL_REGISTRY.get_or_init(|| Arc::new(ImageCacheRegistry::new()))
}
