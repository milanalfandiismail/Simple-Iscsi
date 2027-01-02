use super::*;

impl Backend {
    pub fn prefetch_after_read(&self, start_byte: u64, end_byte: u64) {
        let Some(attachment) = self.cache_attachment() else { return; };
        if self.block_size == 0 || PAGE_SIZE as u64 % self.block_size != 0 || end_byte == 0 {
            return;
        }
        let start_page = start_byte / PAGE_SIZE as u64;
        let end_page = end_byte.saturating_sub(1) / PAGE_SIZE as u64;
        let total_pages = (self.total_size + PAGE_SIZE as u64 - 1) / PAGE_SIZE as u64;
        let pages = attachment.cache.plan_prefetch(attachment.disk_id, start_page, end_page, total_pages);
        if pages.is_empty() {
            return;
        }
        let cache = attachment.cache;
        let disk_id = attachment.disk_id;
        let backend = self.clone();
        tokio::task::spawn_blocking(move || {
            for page in pages {
                if cache.get_read(disk_id, page).is_none() && cache.get_write(disk_id, page).is_none() {
                    match backend.load_page(page) {
                        Ok(data) => cache.put_read(disk_id, page, data),
                        Err(e) => warn!("Gagal prefetch halaman {}: {}", page, e),
                    }
                }
                cache.finish_prefetch(disk_id, page);
            }
        });
    }
}
