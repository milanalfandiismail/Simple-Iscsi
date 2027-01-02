use super::*;
use super::platform::get_windows_drive_size;
use crate::vmdk::format::{detect_format, ImageFormat};

impl Backend {
    pub fn with_serial(mut self, serial: Option<String>) -> Self {
        self.serial = serial;
        self
    }

    pub fn new_raw(path: &str, block_size: u64, vendor: &str, product: &str, rev: &str) -> io::Result<Self> {
        let fmt = detect_format(path);
        if fmt == ImageFormat::Vmdk {
            return Self::new_vmdk(path, block_size, vendor, product, rev).map(|b| b.with_base_path(path));
        }
        if fmt == ImageFormat::Iso {
            return Self::new_iso(path, vendor, product, rev);
        }
        info!("Membuka storage backend raw: {}", path);
        let mut options = std::fs::OpenOptions::new();
        options.read(true).write(true);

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
        ov_options.read(true).write(true);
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
            base_path: None,
        })
    }

    pub fn new_vhd(path: &str, block_size: u64, vendor: &str, product: &str, rev: &str) -> io::Result<Self> {
        info!("Membuka storage backend VHD: {}", path);
        let mut options = std::fs::OpenOptions::new();
        options.read(true).write(true);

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
        ov_options.read(true).write(true);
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
            base_path: None,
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
            base_path: None,
        })
    }

}
