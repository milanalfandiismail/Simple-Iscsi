use super::*;

impl Backend {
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

    pub fn block_size(&self) -> u64 {
        self.block_size
    }

    pub fn total_size(&self) -> u64 {
        self.total_size
    }

    pub fn attach_cache(&self, cache: Arc<SessionCache>, disk_id: u64) {
        *self.cache.write() = Some(CacheAttachment { cache, disk_id, flusher: Arc::new(FlushManager::new()) });
    }

    pub(super) fn cache_attachment(&self) -> Option<CacheAttachment> {
        self.cache.read().clone()
    }

    pub fn cache_stats(&self) -> Option<CacheStats> {
        let att = self.cache_attachment()?;
        Some(att.cache.stats())
    }

    pub fn detach_cache(&self) -> Option<CacheStats> {
        self.cache.write().take().map(|a| a.cache.stats())
    }

    pub(super) fn load_page(&self, page_idx: u64) -> io::Result<Page> {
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
        if actual_len == 0 {
            return Ok(());
        }
        if actual_len < PAGE_SIZE as u64 && !self.small_read_uses_image_cache(lba, actual_len) {
            return self.read_small_slices(lba, num, &mut buf[..actual_len as usize]);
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

}
