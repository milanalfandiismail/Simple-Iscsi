use super::*;

impl Backend {
    pub(super) fn small_read_uses_image_cache(&self, lba: u64, actual_len: u64) -> bool {
        if self.image_cache.is_none() {
            return false;
        }
        let inner = self.inner.read();
        if !matches!(inner.backend, BackendType::VhdDiff { parent: Some(_), .. } | BackendType::VmdkDiff { parent: Some(_), .. }) {
            return false;
        }
        let start_byte = lba * self.block_size;
        let end_byte = start_byte + actual_len;
        let start_page = start_byte / PAGE_SIZE as u64;
        let end_page = (end_byte - 1) / PAGE_SIZE as u64;
        for page_idx in start_page..=end_page {
            let page_start = page_idx * PAGE_SIZE as u64;
            if page_start >= self.total_size {
                continue;
            }
            let valid = (self.total_size - page_start).min(PAGE_SIZE as u64) as usize;
            if !inner.backend.range_unallocated(page_start / self.block_size, self.block_size, valid) {
                return false;
            }
        }
        true
    }

    pub fn all_pages_cached(&self, lba: u64, num_blocks: u32) -> bool {
        let bs = self.block_size;
        if bs == 0 || PAGE_SIZE as u64 % bs != 0 || lba >= self.total_blocks {
            return false;
        }
        let Some(attachment) = self.cache_attachment() else { return false; };
        let num = num_blocks.min((self.total_blocks - lba) as u32);
        if num == 0 {
            return true;
        }
        let start_byte = lba * bs;
        let end_byte = start_byte + num as u64 * bs;
        let start_page = start_byte / PAGE_SIZE as u64;
        let end_page = (end_byte - 1) / PAGE_SIZE as u64;
        let cache = &attachment.cache;
        let disk_id = attachment.disk_id;
        (start_page..=end_page).all(|page| {
            cache.get_write(disk_id, page).is_some() || cache.get_read(disk_id, page).is_some()
        })
    }

    pub(super) fn read_small_slices(&self, lba: u64, num_blocks: u32, buf: &mut [u8]) -> io::Result<()> {
        let bs = self.block_size;
        let actual_len = num_blocks as u64 * bs;
        if actual_len == 0 {
            return Ok(());
        }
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
            if let Some(p) = cache.get_write(disk_id, page_idx) {
                cache.record_hit();
                buf[out_off..out_off + len].copy_from_slice(&p[in_page..in_page + len]);
            } else if let Some(p) = cache.get_read(disk_id, page_idx) {
                cache.record_hit();
                buf[out_off..out_off + len].copy_from_slice(&p[in_page..in_page + len]);
            } else {
                cache.record_miss();
                self.read_bytes_uncached(slice_start, &mut buf[out_off..out_off + len])?;
            }
            out_off += len;
        }
        Ok(())
    }
}
