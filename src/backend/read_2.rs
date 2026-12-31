use super::*;

impl Backend {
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

}
