use super::*;
use crate::vmdk::VmdkBackend;

impl Backend {
    pub fn new_vmdk(path: &str, block_size: u64, vendor: &str, product: &str, rev: &str) -> io::Result<Self> {
        Self::new_vmdk_with_cache(path, block_size, vendor, product, rev, None)
    }

    pub fn new_vmdk_with_cache(path: &str, block_size: u64, vendor: &str, product: &str, rev: &str, image_cache: Option<Arc<ImageCache>>) -> io::Result<Self> {
        info!("Membuka VMDK: {}", path);
        let vmdk = VmdkBackend::open(path)?;
        let total_size = vmdk.total_size();
        Ok(Backend {
            inner: Arc::new(RwLock::new(BackendInner { backend: BackendType::Vmdk(vmdk) })),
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

    pub fn new_vmdk_diff(child_path: &str, parent_path: &str, block_size: u64, vendor: &str, product: &str, rev: &str) -> io::Result<Self> {
        Self::new_vmdk_diff_with_image_cache(child_path, parent_path, block_size, vendor, product, rev, None)
    }

    pub fn new_vmdk_diff_with_image_cache(child_path: &str, parent_path: &str, block_size: u64, vendor: &str, product: &str, rev: &str, image_cache: Option<Arc<ImageCache>>) -> io::Result<Self> {
        info!("Membuka VMDK differencing child: {}, parent: {}", child_path, parent_path);
        let child = VmdkBackend::open(child_path)?;
        let parent = VmdkBackend::open_readonly(parent_path).ok();
        let total_size = child.total_size();
        Ok(Backend {
            inner: Arc::new(RwLock::new(BackendInner { backend: BackendType::VmdkDiff { child, parent } })),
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

    pub fn new_vmdk_overlay_with_base(path: &str, base: Arc<Backend>, block_size: u64, vendor: &str, product: &str, rev: &str) -> io::Result<Self> {
        info!("Membuka VMDK overlay: {}", path);
        let overlay = VmdkBackend::open(path)?;
        if overlay.total_size() != base.total_size() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "ukuran overlay VMDK tidak cocok dengan base"));
        }
        let total_size = overlay.total_size();
        Ok(Backend {
            inner: Arc::new(RwLock::new(BackendInner { backend: BackendType::VmdkOverlay { overlay, base } })),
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
