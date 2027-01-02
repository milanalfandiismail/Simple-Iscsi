use super::*;
use crate::vmdk::VmdkBackend;

impl Backend {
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
            base_path: None,
        })
    }

}
