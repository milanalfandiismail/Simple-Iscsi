use std::fs::File;
use std::io::{self, Seek, SeekFrom, Write};
use std::sync::Arc;
use parking_lot::RwLock;
use tracing::{info, warn, error};

use crate::fs_utils::{file_read_exact_at, file_write_all_at};
use crate::cache::{CacheStats, ImageCache, Page, SessionCache, PAGE_SIZE};

#[derive(Clone)]
pub struct CacheAttachment {
    pub cache: Arc<SessionCache>,
    pub disk_id: u64,
    pub flusher: Arc<FlushManager>,
}

use crate::vhd::VhdBackend;
use crate::vmdk::VmdkBackend;

/// 8MB read-ahead buffer
const RA_SIZE: usize = 8 * 1024 * 1024;

#[allow(dead_code)]
enum BackendType {
    RawDisk(File),
    Vhd(VhdBackend),
    VhdDiff {
        child: VhdBackend,
        parent: Option<VhdBackend>,
    },
    VhdOverlay {
        overlay: VhdBackend,
        base: Arc<Backend>,
    },
    Vmdk(VmdkBackend),
    VmdkDiff {
        child: VmdkBackend,
        parent: Option<VmdkBackend>,
    },
    VmdkOverlay {
        overlay: VmdkBackend,
        base: Arc<Backend>,
    },
    IsoFile(File),
}


struct BackendInner {
    backend: BackendType,
}

pub struct Backend {
    inner: Arc<RwLock<BackendInner>>,
    block_size: u64,
    total_size: u64,
    total_blocks: u64,
    pub vendor_id: String,
    pub product_id: String,
    pub product_revision: String,
    pub serial: Option<String>,
    pub cache: RwLock<Option<CacheAttachment>>,
    pub image_cache: Option<Arc<ImageCache>>,
    pub io_semaphore: Arc<tokio::sync::Semaphore>,
    pub base_path: Option<String>,
}

impl Clone for Backend {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
            block_size: self.block_size,
            total_size: self.total_size,
            total_blocks: self.total_blocks,
            vendor_id: self.vendor_id.clone(),
            product_id: self.product_id.clone(),
            product_revision: self.product_revision.clone(),
            serial: self.serial.clone(),
            cache: RwLock::new(self.cache.read().clone()),
            image_cache: self.image_cache.clone(),
            io_semaphore: Arc::clone(&self.io_semaphore),
            base_path: self.base_path.clone(),
        }
    }
}

impl Backend {
    pub fn base_path(&self) -> &str {
        self.base_path.as_deref().unwrap_or("")
    }

    pub fn with_base_path(mut self, path: &str) -> Self {
        self.base_path = Some(path.to_string());
        self
    }
}


mod types;
mod construct;
mod diff;
mod vmdk;
mod iso;
#[cfg(test)]
mod iso_tests;
mod read;
mod read_2;
mod partial;
mod flush;
mod prefetch;
mod write;
mod types_vmdk;
mod platform;
pub use platform::resolve_volume_physical_path;
pub use flush::FlushManager;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod partial_tests;
#[cfg(test)]
mod flush_tests;
