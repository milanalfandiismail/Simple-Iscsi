use super::*;

impl Backend {
    pub(super) fn write_blocks_direct(&self, lba: u64, num_blocks: u32, buf: &[u8]) -> io::Result<()> {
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

    pub(super) fn write_blocks_cached(&self, cache: &Arc<SessionCache>, disk_id: u64, lba: u64, write_len: usize, buf: &[u8]) -> io::Result<()> {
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

    pub(super) fn flush_cache_with(&self, cache: &Arc<SessionCache>, disk_id: u64) -> io::Result<()> {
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
