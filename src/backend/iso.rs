use super::*;

impl Backend {
    pub fn is_iso(&self) -> bool {
        matches!(self.inner.read().backend, BackendType::IsoFile(_))
    }

    pub fn new_iso(path: &str, vendor: &str, product: &str, rev: &str) -> io::Result<Self> {
        info!("Membuka image ISO: {}", path);
        let file = crate::vmdk::open_rw(path, false)?;
        let total_size = file.metadata()?.len() & !2047u64;
        let block_size = 2048u64;
        Ok(Backend {
            inner: Arc::new(RwLock::new(BackendInner { backend: BackendType::IsoFile(file) })),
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
