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
}

use crate::vhd::VhdBackend;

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
}

impl BackendType {
    fn read_exact_at(&self, lba: u64, block_size: u64, buf: &mut [u8]) -> io::Result<()> {
        match self {
            BackendType::RawDisk(ref file) => {
                let offset = lba * block_size;
                file_read_exact_at(file, offset, buf)
            }
            BackendType::Vhd(ref vhd) => {
                vhd.read_blocks( lba, block_size, buf)
            }
            BackendType::VhdDiff { ref child, ref parent } => {
                child.diff_read_blocks( parent, lba, block_size, buf)
            }
            BackendType::VhdOverlay { ref overlay, ref base } => {
                overlay.read_overlay_blocks(lba, block_size, buf, |base_lba, slice| {
                    let offset = base_lba * block_size;
                    base.read_bytes_uncached(offset, slice)
                })
            }
        }
    }

    fn needs_allocation(&self, lba: u64, block_size: u64, buf_len: usize) -> bool {
        match self {
            BackendType::RawDisk(_) => false,
            BackendType::Vhd(ref vhd) => Self::vhd_needs_allocation(vhd, lba, block_size, buf_len),
            BackendType::VhdDiff { ref child, .. } => Self::vhd_needs_allocation(child, lba, block_size, buf_len),
            BackendType::VhdOverlay { .. } => true,
        }
    }

    fn vhd_needs_allocation(vhd: &VhdBackend, lba: u64, block_size: u64, buf_len: usize) -> bool {
        if vhd.disk_type == 2 {
            return false;
        }
        let vhd_block_size = vhd.vhd_block_size as u64;
        let start_block = (lba * block_size) / vhd_block_size;
        let end_block = ((lba * block_size + buf_len as u64 - 1) / vhd_block_size) + 1;
        for block_idx in start_block..end_block.min(vhd.bat.len() as u64) {
            if vhd.bat[block_idx as usize] == 0xFFFFFFFF {
                return true;
            }
        }
        false
    }

    fn range_unallocated(&self, lba: u64, block_size: u64, buf_len: usize) -> bool {
        let vhd = match self {
            BackendType::VhdDiff { ref child, .. } => child,
            _ => return false,
        };
        if vhd.disk_type == 2 || buf_len == 0 {
            return false;
        }
        let vhd_block_size = vhd.vhd_block_size as u64;
        let start_block = (lba * block_size) / vhd_block_size;
        let end_block = ((lba * block_size + buf_len as u64 - 1) / vhd_block_size) + 1;
        if start_block >= vhd.bat.len() as u64 {
            return false;
        }
        for block_idx in start_block..end_block.min(vhd.bat.len() as u64) {
            if vhd.bat[block_idx as usize] != 0xFFFFFFFF {
                return false;
            }
        }
        true
    }

    fn write_concurrently(&self, lba: u64, block_size: u64, buf: &[u8]) -> io::Result<()> {
        match self {
            BackendType::RawDisk(ref file) => {
                let offset = lba * block_size;
                file_write_all_at(file, offset, buf)?;
                Ok(())
            }
            BackendType::Vhd(ref vhd) => {
                vhd.write_blocks_concurrent( lba, block_size, buf)
            }
            BackendType::VhdDiff { ref child, .. } => {
                child.write_blocks_concurrent( lba, block_size, buf)
            }
            BackendType::VhdOverlay { .. } => Err(io::Error::new(io::ErrorKind::InvalidInput, "overlay requires allocation path")),
        }
    }

    

    fn write_at(&mut self, lba: u64, block_size: u64, buf: &[u8]) -> io::Result<()> {
        match self {
            BackendType::RawDisk(ref mut file) => {
                let offset = lba * block_size;
                file.seek(SeekFrom::Start(offset))?;
                file.write_all(buf)?;
                Ok(())
            }
            BackendType::Vhd(ref mut vhd) => {
                vhd.write_blocks( lba, block_size, buf)
            }
            BackendType::VhdDiff { ref mut child, ref mut parent } => {
                // Copy-on-write: read parent data for newly allocated blocks
                child.diff_write_blocks( parent, lba, block_size, buf)
            }
            BackendType::VhdOverlay { ref mut overlay, .. } => {
                overlay.write_overlay_blocks(lba, block_size, buf)
            }
        }
    }

    fn sync(&mut self) -> io::Result<()> {
        match self {
            BackendType::RawDisk(ref mut file) => file.sync_all(),
            BackendType::Vhd(ref mut vhd) => vhd.file.sync_all(),
            BackendType::VhdDiff { ref mut child, .. } => child.file.sync_all(),
            BackendType::VhdOverlay { ref mut overlay, .. } => overlay.file.sync_all(),
        }
    }

    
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
        }
    }
}

impl Backend {
    pub fn with_serial(mut self, serial: Option<String>) -> Self {
        self.serial = serial;
        self
    }

    pub fn new_raw(path: &str, block_size: u64, vendor: &str, product: &str, rev: &str) -> io::Result<Self> {
        info!("Membuka storage backend raw: {}", path);
        let mut options = std::fs::OpenOptions::new();
        options.read(true);

        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(1 | 2);
        }

        let file = match options.open(path) {
            Ok(f) => f,
            Err(e) => {
                error!("Gagal membuka storage backend di {:?}: {}", path, e);
                return Err(e);
            }
        };

        let total_size = match file.metadata().map(|m| m.len()) {
            Ok(len) if len > 0 => len,
            _ => {
                #[cfg(windows)]
                {
                    match get_windows_drive_size(&file) {
                        Ok(len) => len,
                        Err(e) => {
                            error!("Gagal menentukan ukuran drive: {}", e);
                            return Err(e);
                        }
                    }
                }
                #[cfg(not(windows))]
                {
                    // Fallback using seek
                    let mut f = file.try_clone()?;
                    let pos = f.seek(SeekFrom::End(0))?;
                    f.seek(SeekFrom::Start(0))?;
                    pos
                }
            }
        };

        info!("Storage raw dibuka. Ukuran: {} byte", total_size);

        // Re-open without FILE_FLAG_OVERLAPPED to support synchronous seek_read/seek_write
        let mut ov_options = std::fs::OpenOptions::new();
        ov_options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            ov_options.share_mode(1 | 2); // FILE_SHARE_READ | FILE_SHARE_WRITE
        }
        let ov_file = ov_options.open(path)?;

        let inner = BackendInner {
            backend: BackendType::RawDisk(ov_file),
        };

        Ok(Backend {
            inner: Arc::new(RwLock::new(inner)),
            block_size,
            total_size,
            total_blocks: total_size / block_size,
            vendor_id: vendor.to_string(),
            product_id: product.to_string(),
            product_revision: rev.to_string(),
            serial: None,
            cache: RwLock::new(None),
            image_cache: None,
            io_semaphore: Arc::new(tokio::sync::Semaphore::new(32)),
        })
    }

    pub fn new_vhd(path: &str, block_size: u64, vendor: &str, product: &str, rev: &str) -> io::Result<Self> {
        info!("Membuka storage backend VHD: {}", path);
        let mut options = std::fs::OpenOptions::new();
        options.read(true);

        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(1 | 2);
        }

        let file = match options.open(path) {
            Ok(f) => f,
            Err(e) => {
                error!("Gagal membuka VHD di {:?}: {}", path, e);
                return Err(e);
            }
        };

        let mut vhd = VhdBackend::open(file)?;
        let total_size = vhd.current_size;

        // Re-open VHD file without FILE_FLAG_OVERLAPPED to support synchronous seek_read
        let mut ov_options = std::fs::OpenOptions::new();
        ov_options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            ov_options.share_mode(1 | 2); // FILE_SHARE_READ | FILE_SHARE_WRITE
        }
        let ov_file = ov_options.open(path)?;
        vhd.file = ov_file;

        info!("VHD backend dibuka. Ukuran: {} byte", total_size);

        let inner = BackendInner {
            backend: BackendType::Vhd(vhd),
        };

        Ok(Backend {
            inner: Arc::new(RwLock::new(inner)),
            block_size,
            total_size,
            total_blocks: total_size / block_size,
            vendor_id: vendor.to_string(),
            product_id: product.to_string(),
            product_revision: rev.to_string(),
            serial: None,
            cache: RwLock::new(None),
            image_cache: None,
            io_semaphore: Arc::new(tokio::sync::Semaphore::new(32)),
        })
    }

    pub fn new_vhd_overlay_with_base(path: &str, base: Arc<Backend>, block_size: u64, vendor: &str, product: &str, rev: &str) -> io::Result<Self> {
        info!("Membuka storage backend VHD overlay: {}", path);
        let mut options = std::fs::OpenOptions::new();
        options.read(true).write(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(1 | 2 | 4);
        }
        let file = options.open(path)?;
        let mut overlay = VhdBackend::open(file)?;
        if overlay.disk_type != 3 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "overlay harus dynamic VHD"));
        }
        if overlay.current_size != base.total_size() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "ukuran overlay tidak cocok dengan base"));
        }
        let total_size = overlay.current_size;
        let mut ov_options = std::fs::OpenOptions::new();
        ov_options.read(true).write(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            ov_options.share_mode(1 | 2 | 4);
        }
        overlay.file = ov_options.open(path)?;
        let inner = BackendInner {
            backend: BackendType::VhdOverlay { overlay, base },
        };
        Ok(Backend {
            inner: Arc::new(RwLock::new(inner)),
            block_size,
            total_size,
            total_blocks: total_size / block_size,
            vendor_id: vendor.to_string(),
            product_id: product.to_string(),
            product_revision: rev.to_string(),
            serial: None,
            cache: RwLock::new(None),
            image_cache: None,
            io_semaphore: Arc::new(tokio::sync::Semaphore::new(32)),
        })
    }

    pub fn read_bytes_uncached(&self, byte_offset: u64, buf: &mut [u8]) -> io::Result<()> {
        let inner = self.inner.read();
        match &inner.backend {
            BackendType::RawDisk(file) => file_read_exact_at(file, byte_offset, buf),
            _ => {
                if byte_offset % self.block_size != 0 || buf.len() as u64 % self.block_size != 0 {
                    return Err(io::Error::new(io::ErrorKind::InvalidInput, "unaligned fallback read"));
                }
                inner.backend.read_exact_at(byte_offset / self.block_size, self.block_size, buf)
            }
        }
    }

    pub fn new_vhd_diff(child_path: &str, parent_path: &str, block_size: u64, vendor: &str, product: &str, rev: &str) -> io::Result<Self> {
        Self::new_vhd_diff_with_image_cache(child_path, parent_path, block_size, vendor, product, rev, None)
    }

    pub fn new_vhd_diff_with_image_cache(child_path: &str, parent_path: &str, block_size: u64, vendor: &str, product: &str, rev: &str, image_cache: Option<Arc<ImageCache>>) -> io::Result<Self> {
        info!("Membuka VHD differencing child: {}, parent: {}", child_path, parent_path);

        let mut child_options = std::fs::OpenOptions::new();
        child_options.read(true).write(true);

        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            child_options.share_mode(1 | 2 | 4); // READ|WRITE|DELETE — biar bisa dihapus pas cleanup
        }

        let child_file = child_options.open(child_path)
            .map_err(|e| { error!("Gagal membuka child VHD: {}", e); e })?;
        let mut child = VhdBackend::open(child_file)?;
        let total_size = child.current_size;

        // Re-open child VHD without FILE_FLAG_OVERLAPPED to support synchronous seek_read/seek_write
        let mut ov_child_options = std::fs::OpenOptions::new();
        ov_child_options.read(true).write(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            ov_child_options.share_mode(1 | 2 | 4); // READ|WRITE|DELETE
        }
        let ov_child_file = ov_child_options.open(child_path)?;
        child.file = ov_child_file;

        // Buka parent (read-only)
        let parent = if let Some(ref parent_path_str) = child.parent_path {
            let mut parent_options = std::fs::OpenOptions::new();
            parent_options.read(true);

            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                parent_options.share_mode(1 | 2);
            }

            let mut opened_path = None;
            let parent_file_opt = match parent_options.open(parent_path_str) {
                Ok(f) => {
                    opened_path = Some(parent_path_str.clone());
                    Some(f)
                }
                Err(_) => match parent_options.open(parent_path) {
                    Ok(f) => {
                        opened_path = Some(parent_path.to_string());
                        Some(f)
                    }
                    Err(_) => None,
                }
            };

            if let Some(parent_file) = parent_file_opt {
                let mut parent_vhd = VhdBackend::open(parent_file)?;
                let path_str = opened_path.unwrap();

                // Re-open parent VHD without FILE_FLAG_OVERLAPPED to support synchronous seek_read
                let mut ov_parent_options = std::fs::OpenOptions::new();
                ov_parent_options.read(true);
                #[cfg(windows)]
                {
                    use std::os::windows::fs::OpenOptionsExt;
                    ov_parent_options.share_mode(1 | 2);
                }
                let ov_parent_file = ov_parent_options.open(&path_str)?;
                parent_vhd.file = ov_parent_file;

                info!("Parent VHD dibuka: {} (size={})", path_str, parent_vhd.current_size);
                Some(parent_vhd)
            } else {
                warn!("Parent VHD tidak ditemukan: {} (child parent_path: {}), running without parent fallback", parent_path, parent_path_str);
                None
            }
        } else {
            warn!("Child VHD tidak memiliki parent_path!");
            None
        };

        info!("VHD differencing backend dibuka. Child size: {} byte", total_size);

        let inner = BackendInner {
            backend: BackendType::VhdDiff { child, parent },
        };

        Ok(Backend {
            inner: Arc::new(RwLock::new(inner)),
            block_size,
            total_size,
            total_blocks: total_size / block_size,
            vendor_id: vendor.to_string(),
            product_id: product.to_string(),
            product_revision: rev.to_string(),
            serial: None,
            cache: RwLock::new(None),
            image_cache,
            io_semaphore: Arc::new(tokio::sync::Semaphore::new(32)),
        })
    }

    pub fn block_size(&self) -> u64 {
        self.block_size
    }

    pub fn total_size(&self) -> u64 {
        self.total_size
    }

    pub fn attach_cache(&self, cache: Arc<SessionCache>, disk_id: u64) {
        *self.cache.write() = Some(CacheAttachment { cache, disk_id });
    }

    fn cache_attachment(&self) -> Option<CacheAttachment> {
        self.cache.read().clone()
    }

    pub fn cache_stats(&self) -> Option<CacheStats> {
        let att = self.cache_attachment()?;
        Some(att.cache.stats())
    }

    pub fn detach_cache(&self) -> Option<CacheStats> {
        self.cache.write().take().map(|a| a.cache.stats())
    }

    fn load_page(&self, page_idx: u64) -> io::Result<Page> {
        let page_start = page_idx * PAGE_SIZE as u64;
        if page_start >= self.total_size {
            return Ok(Arc::new(vec![0u8; PAGE_SIZE]));
        }
        let valid = (self.total_size - page_start).min(PAGE_SIZE as u64) as usize;
        let blocks = (valid as u64 / self.block_size) as u32;
        let mut data = vec![0u8; PAGE_SIZE];
        let inner = self.inner.read();
        let cache_ok = self.image_cache.is_some()
            && matches!(inner.backend, BackendType::VhdDiff { parent: Some(_), .. })
            && inner.backend.range_unallocated(page_start / self.block_size, self.block_size, valid);
        if cache_ok {
            if let Some(cache) = &self.image_cache {
                if cache.get_page(page_idx, &mut data[..valid]) {
                    return Ok(Arc::new(data));
                }
            }
        }
        inner.backend.read_exact_at(page_start / self.block_size, self.block_size, &mut data[..blocks as usize * self.block_size as usize])?;
        if cache_ok {
            if let Some(cache) = &self.image_cache {
                cache.insert_page(page_idx, &data);
            }
        }
        Ok(Arc::new(data))
    }

    pub fn read_blocks(&self, lba: u64, num_blocks: u32, buf: &mut [u8]) -> io::Result<()> {
        let bs = self.block_size;
        let read_len = (num_blocks as u64) * bs;
        if buf.len() < read_len as usize {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Buffer terlalu kecil"));
        }
        if lba >= self.total_blocks {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "LBA melebihi batas"));
        }
        let num = num_blocks.min((self.total_blocks - lba) as u32);
        let actual_len = (num as u64) * bs;
        let attachment = match self.cache_attachment() {
            Some(a) if PAGE_SIZE as u64 % bs == 0 => a,
            _ => {
                let inner = self.inner.read();
                return inner.backend.read_exact_at(lba, bs, &mut buf[..actual_len as usize]);
            }
        };
        let cache = attachment.cache;
        let disk_id = attachment.disk_id;
        let start_byte = lba * bs;
        let end_byte = start_byte + actual_len;
        let start_page = start_byte / PAGE_SIZE as u64;
        let end_page = (end_byte - 1) / PAGE_SIZE as u64;
        let mut out_off = 0usize;
        for page_idx in start_page..=end_page {
            let page_start = page_idx * PAGE_SIZE as u64;
            let slice_start = start_byte.max(page_start);
            let slice_end = end_byte.min(page_start + PAGE_SIZE as u64);
            let len = (slice_end - slice_start) as usize;
            let in_page = (slice_start - page_start) as usize;
            let data = if let Some(p) = cache.get_write(disk_id, page_idx) {
                cache.record_hit();
                p
            } else if let Some(p) = cache.get_read(disk_id, page_idx) {
                cache.record_hit();
                p
            } else {
                cache.record_miss();
                let p = self.load_page(page_idx)?;
                cache.put_read(disk_id, page_idx, p.clone());
                p
            };
            buf[out_off..out_off + len].copy_from_slice(&data[in_page..in_page + len]);
            out_off += len;
        }
        Ok(())
    }

    pub fn prefetch_next_page(&self, end_byte: u64) {
        let Some(attachment) = self.cache.read().clone() else { return; };
        if self.block_size == 0 || PAGE_SIZE as u64 % self.block_size != 0 {
            return;
        }
        let end_page = end_byte.saturating_sub(1) / PAGE_SIZE as u64;
        let next_page = end_page + 1;
        if next_page * PAGE_SIZE as u64 >= self.total_size {
            return;
        }
        let disk_id = attachment.disk_id;
        if attachment.cache.get_read(disk_id, next_page).is_some()
            || attachment.cache.get_write(disk_id, next_page).is_some()
            || !attachment.cache.begin_prefetch(disk_id, next_page)
        {
            return;
        }
        let cache = attachment.cache;
        let backend = self.clone();
        tokio::task::spawn_blocking(move || {
            if cache.get_read(disk_id, next_page).is_none() && cache.get_write(disk_id, next_page).is_none() {
                match backend.load_page(next_page) {
                    Ok(page) => cache.put_read(disk_id, next_page, page),
                    Err(e) => warn!("Gagal prefetch halaman {}: {}", next_page, e),
                }
            }
            cache.finish_prefetch(disk_id, next_page);
        });
    }

    pub fn read_blocks_cached(&self, lba: u64, num_blocks: u32, buf: &mut [u8]) -> io::Result<bool> {
        let bs = self.block_size;
        let read_len = (num_blocks as u64) * bs;
        if buf.len() < read_len as usize {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Buffer terlalu kecil"));
        }
        if lba >= self.total_blocks {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "LBA melebihi batas"));
        }
        let num = num_blocks.min((self.total_blocks - lba) as u32);
        let actual_len = (num as u64) * bs;
        let attachment = match self.cache_attachment() {
            Some(a) if PAGE_SIZE as u64 % bs == 0 => a,
            _ => return Ok(false),
        };
        let cache = attachment.cache;
        let disk_id = attachment.disk_id;
        let start_byte = lba * bs;
        let end_byte = start_byte + actual_len;
        let start_page = start_byte / PAGE_SIZE as u64;
        let end_page = (end_byte - 1) / PAGE_SIZE as u64;
        let mut out_off = 0usize;
        for page_idx in start_page..=end_page {
            let page_start = page_idx * PAGE_SIZE as u64;
            let slice_start = start_byte.max(page_start);
            let slice_end = end_byte.min(page_start + PAGE_SIZE as u64);
            let len = (slice_end - slice_start) as usize;
            let in_page = (slice_start - page_start) as usize;
            let data = if let Some(p) = cache.get_write(disk_id, page_idx) {
                cache.record_hit();
                p
            } else if let Some(p) = cache.get_read(disk_id, page_idx) {
                cache.record_hit();
                p
            } else {
                return Ok(false);
            };
            buf[out_off..out_off + len].copy_from_slice(&data[in_page..in_page + len]);
            out_off += len;
        }
        Ok(true)
    }

    fn write_blocks_direct(&self, lba: u64, num_blocks: u32, buf: &[u8]) -> io::Result<()> {
        let bs = self.block_size;
        let write_len = (num_blocks as u64) * bs;
        let needs_alloc = {
            let inner = self.inner.read();
            inner.backend.needs_allocation(lba, bs, write_len as usize)
        };
        if !needs_alloc {
            let inner = self.inner.read();
            inner.backend.write_concurrently(lba, bs, &buf[..write_len as usize])?;
        } else {
            let mut inner = self.inner.write();
            inner.backend.write_at(lba, bs, &buf[..write_len as usize])?;
        }
        Ok(())
    }

    fn write_blocks_cached(&self, cache: &Arc<SessionCache>, disk_id: u64, lba: u64, write_len: usize, buf: &[u8]) -> io::Result<()> {
        let bs = self.block_size;
        let start_byte = lba * bs;
        let end_byte = start_byte + write_len as u64;
        let start_page = start_byte / PAGE_SIZE as u64;
        let end_page = (end_byte - 1) / PAGE_SIZE as u64;
        let mut in_off = 0usize;
        for page_idx in start_page..=end_page {
            let page_start = page_idx * PAGE_SIZE as u64;
            let slice_start = start_byte.max(page_start);
            let slice_end = end_byte.min(page_start + PAGE_SIZE as u64);
            let len = (slice_end - slice_start) as usize;
            let in_page = (slice_start - page_start) as usize;
            let full_page = in_page == 0 && len == PAGE_SIZE;
            let mut data = if full_page {
                vec![0u8; PAGE_SIZE]
            } else if let Some(p) = cache.get_write(disk_id, page_idx) {
                (*p).clone()
            } else if let Some(p) = cache.get_read(disk_id, page_idx) {
                (*p).clone()
            } else {
                (*self.load_page(page_idx)?).clone()
            };
            data[in_page..in_page + len].copy_from_slice(&buf[in_off..in_off + len]);
            cache.remove_read(disk_id, page_idx);
            cache.put_write(disk_id, page_idx, Arc::new(data));
            in_off += len;
            if cache.should_flush() {
                self.flush_cache_with(cache, disk_id)?;
            }
        }
        Ok(())
    }

    fn flush_cache_with(&self, cache: &Arc<SessionCache>, disk_id: u64) -> io::Result<()> {
        let pages = cache.dirty_pages(disk_id);
        if pages.is_empty() {
            return Ok(());
        }
        let bs = self.block_size;
        let mut flushed = Vec::with_capacity(pages.len());
        let mut i = 0usize;
        while i < pages.len() {
            let (page_idx, ref data) = pages[i];
            let page_start = page_idx * PAGE_SIZE as u64;
            if page_start >= self.total_size {
                flushed.push(page_idx);
                i += 1;
                continue;
            }
            let first_len = (self.total_size - page_start).min(PAGE_SIZE as u64) as usize;
            let mut run_pages = vec![page_idx];
            let mut run_data = data[..first_len].to_vec();
            let mut next_page = page_idx + 1;
            let mut j = i + 1;
            while j < pages.len() && run_data.len() < 4 * 1024 * 1024 {
                let (idx, ref page) = pages[j];
                if idx != next_page {
                    break;
                }
                let start = idx * PAGE_SIZE as u64;
                if start >= self.total_size {
                    break;
                }
                let len = (self.total_size - start).min(PAGE_SIZE as u64) as usize;
                run_data.extend_from_slice(&page[..len]);
                run_pages.push(idx);
                next_page = idx + 1;
                j += 1;
            }
            let blocks = (run_data.len() as u64 / bs) as u32;
            if blocks > 0 {
                self.write_blocks_direct(page_start / bs, blocks, &run_data[..blocks as usize * bs as usize])?;
            }
            flushed.extend(run_pages);
            i = j;
        }
        cache.flush_complete(disk_id, &flushed);
        Ok(())
    }

    pub fn flush_cache(&self) -> io::Result<()> {
        match self.cache_attachment() {
            Some(att) => self.flush_cache_with(&att.cache, att.disk_id),
            None => Ok(()),
        }
    }

    pub fn write_blocks(&self, lba: u64, num_blocks: u32, buf: &[u8]) -> io::Result<()> {
        let bs = self.block_size;
        let write_len = (num_blocks as u64) * bs;
        if buf.len() < write_len as usize {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Buffer terlalu kecil untuk write"));
        }
        if lba * bs + write_len > self.total_size {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Write melebihi ukuran disk"));
        }
        if let Some(att) = self.cache_attachment() {
            if PAGE_SIZE as u64 % bs == 0 && write_len as usize >= PAGE_SIZE {
                return self.write_blocks_cached(&att.cache, att.disk_id, lba, write_len as usize, &buf[..write_len as usize]);
            }
        }
        self.write_blocks_direct(lba, num_blocks, &buf[..write_len as usize])
    }

    pub fn sync(&self) -> io::Result<()> {
        self.flush_cache()?;
        let mut inner = self.inner.write();
        inner.backend.sync()
    }
}

#[cfg(windows)]
fn get_windows_drive_size(file: &std::fs::File) -> std::io::Result<u64> {
    use std::os::windows::io::AsRawHandle;

    type HANDLE = *mut std::ffi::c_void;
    type BOOL = std::ffi::c_int;
    type DWORD = std::ffi::c_ulong;
    type LPOVERLAPPED = *mut std::ffi::c_void;
    type LPVOID = *mut std::ffi::c_void;

    extern "system" {
        fn DeviceIoControl(
            hDevice: HANDLE,
            dwIoControlCode: DWORD,
            lpInBuffer: LPVOID,
            nInBufferSize: DWORD,
            lpOutBuffer: LPVOID,
            nOutBufferSize: DWORD,
            lpBytesReturned: *mut DWORD,
            lpOverlapped: LPOVERLAPPED,
        ) -> BOOL;
    }

    const IOCTL_DISK_GET_LENGTH_INFO: DWORD = 0x0007405C;

    let handle = file.as_raw_handle() as HANDLE;
    let mut length: u64 = 0;
    let mut bytes_returned: DWORD = 0;

    let success = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_DISK_GET_LENGTH_INFO,
            std::ptr::null_mut(),
            0,
            &mut length as *mut u64 as LPVOID,
            std::mem::size_of::<u64>() as DWORD,
            &mut bytes_returned,
            std::ptr::null_mut(),
        )
    };

    if success != 0 {
        Ok(length)
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(windows)]
pub fn resolve_volume_physical_path(volume_path: &str) -> Option<String> {
    use std::os::windows::io::AsRawHandle;
    type HANDLE = *mut std::ffi::c_void;
    type BOOL = std::ffi::c_int;
    type DWORD = std::ffi::c_ulong;
    type LPOVERLAPPED = *mut std::ffi::c_void;
    type LPVOID = *mut std::ffi::c_void;
    extern "system" {
        fn DeviceIoControl(hDevice: HANDLE, dwIoControlCode: DWORD, lpInBuffer: LPVOID, nInBufferSize: DWORD, lpOutBuffer: LPVOID, nOutBufferSize: DWORD, lpBytesReturned: *mut DWORD, lpOverlapped: LPOVERLAPPED) -> BOOL;
    }
    const IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS: DWORD = 0x00560000;
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    use std::os::windows::fs::OpenOptionsExt;
    options.share_mode(1 | 2);
    let file = options.open(volume_path).ok()?;
    let mut buf = [0u64; 128];
    let mut returned: DWORD = 0;
    let ok = unsafe {
        DeviceIoControl(file.as_raw_handle() as HANDLE, IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS, std::ptr::null_mut(), 0, buf.as_mut_ptr() as LPVOID, (buf.len() * 8) as DWORD, &mut returned, std::ptr::null_mut())
    };
    if ok == 0 || returned < 32 { return None; }
    let disk_number = u32::from_ne_bytes(buf[1].to_ne_bytes()[..4].try_into().ok()?);
    Some(format!("\\\\.\\PhysicalDrive{}", disk_number))
}

#[cfg(not(windows))]
pub fn resolve_volume_physical_path(_volume_path: &str) -> Option<String> { None }

#[cfg(test)]
impl Backend {
    pub fn new_dummy(vendor: &str, product: &str, rev: &str) -> Self {
        let tmp_path = format!("{}/dummy_test_{}.tmp", std::env::temp_dir().display(), uuid::Uuid::new_v4());
        let file = std::fs::File::options().read(true).write(true).create(true).open(&tmp_path).expect("failed to create temp file");
        let inner = BackendInner {
            backend: BackendType::RawDisk(file),
        };
        Backend {
            inner: Arc::new(RwLock::new(inner)),
            block_size: 512,
            total_size: 1024 * 1024,
            total_blocks: 2048,
            vendor_id: vendor.to_string(),
            product_id: product.to_string(),
            product_revision: rev.to_string(),
            serial: None,
            cache: RwLock::new(None),
            image_cache: None,
            io_semaphore: Arc::new(tokio::sync::Semaphore::new(32)),
        }
    }
}



#[cfg(test)]
mod image_cache_tests {
    use super::*;
    use crate::vhd::VhdBackend;

    #[test]
    fn image_cache_serves_parent_page_across_sessions_and_bypasses_allocated_child() {
        let dir = std::env::temp_dir().join(format!("imgcache_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let parent = dir.join("base.vhd");
        let child = dir.join("child.vhd");
        VhdBackend::create_dynamic(parent.to_str().unwrap(), 256 * 1024, 64 * 1024).unwrap();
        let data = vec![0x5Au8; 4096];
        {
            let mut opts = std::fs::OpenOptions::new();
            opts.read(true).write(true);
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                opts.share_mode(1 | 2 | 4);
            }
            let mut v = VhdBackend::open(opts.open(&parent).unwrap()).unwrap();
            v.write_blocks(0, 512, &data).unwrap();
        }
        VhdBackend::create_differencing(parent.to_str().unwrap(), child.to_str().unwrap()).unwrap();
        let ic = Arc::new(ImageCache::new("w11".into(), 128 * 1024).unwrap());
        let b = Backend::new_vhd_diff_with_image_cache(child.to_str().unwrap(), parent.to_str().unwrap(), 512, "v", "p", "r", Some(ic.clone())).unwrap();
        let s1 = Arc::new(SessionCache::new());
        b.attach_cache(s1, 0);
        let mut out = vec![0u8; 4096];
        b.read_blocks(0, 8, &mut out).unwrap();
        assert!(out.iter().all(|&x| x == 0x5A));
        b.detach_cache();
        assert_eq!(ic.stats().misses, 1);
        let s2 = Arc::new(SessionCache::new());
        b.attach_cache(s2, 0);
        let mut out2 = vec![0u8; 4096];
        b.read_blocks(0, 8, &mut out2).unwrap();
        assert!(out2.iter().all(|&x| x == 0x5A));
        assert_eq!(ic.stats().hits, 1);
        b.detach_cache();
        let mut w = vec![0xCCu8; 512];
        b.write_blocks(0, 1, &mut w).unwrap();
        b.sync().unwrap();
        drop(b);
        let b2 = Backend::new_vhd_diff_with_image_cache(child.to_str().unwrap(), parent.to_str().unwrap(), 512, "v", "p", "r", Some(ic.clone())).unwrap();
        let s3 = Arc::new(SessionCache::new());
        b2.attach_cache(s3, 0);
        let mut out3 = vec![0u8; 512];
        b2.read_blocks(0, 1, &mut out3).unwrap();
        assert!(out3.iter().all(|&x| x == 0xCC));
        assert_eq!(ic.stats().hits, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn image_cache_handles_unaligned_read_crossing_page_boundary() {
        let dir = std::env::temp_dir().join(format!("imgcache_cross_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let parent = dir.join("base.vhd");
        let child = dir.join("child.vhd");
        VhdBackend::create_dynamic(parent.to_str().unwrap(), 256 * 1024, 64 * 1024).unwrap();
        let mut pattern = vec![0u8; 128 * 1024];
        for (i, b) in pattern.iter_mut().enumerate() { *b = (i % 251) as u8; }
        {
            let mut opts = std::fs::OpenOptions::new();
            opts.read(true).write(true);
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                opts.share_mode(1 | 2 | 4);
            }
            let mut v = VhdBackend::open(opts.open(&parent).unwrap()).unwrap();
            v.write_blocks(0, 512, &pattern).unwrap();
        }
        VhdBackend::create_differencing(parent.to_str().unwrap(), child.to_str().unwrap()).unwrap();
        let ic = Arc::new(ImageCache::new("cross".into(), 128 * 1024).unwrap());
        let b = Backend::new_vhd_diff_with_image_cache(child.to_str().unwrap(), parent.to_str().unwrap(), 512, "v", "p", "r", Some(ic.clone())).unwrap();
        let offset = 60 * 1024u64;
        let len = 10 * 1024usize;
        let lba = offset / 512;
        let blocks = (len / 512) as u32;
        let mut out = vec![0u8; len];
        b.attach_cache(Arc::new(SessionCache::new()), 0);
        b.read_blocks(lba, blocks, &mut out).unwrap();
        assert_eq!(&out[..], &pattern[offset as usize..offset as usize + len]);
        assert_eq!(ic.stats().misses, 2);
        b.detach_cache();
        let mut out2 = vec![0u8; len];
        b.attach_cache(Arc::new(SessionCache::new()), 0);
        b.read_blocks(lba, blocks, &mut out2).unwrap();
        assert_eq!(&out2[..], &pattern[offset as usize..offset as usize + len]);
        assert_eq!(ic.stats().hits, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
