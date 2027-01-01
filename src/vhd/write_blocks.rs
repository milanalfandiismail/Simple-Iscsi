use super::*;

impl VhdBackend {
        pub fn write_blocks(&mut self, lba: u64, block_size: u64, buf: &[u8]) -> io::Result<()> {
            if self.disk_type == 2 {
                let offset = lba * block_size;
                return file_write_all_at(&self.file, offset, buf);
            }
            let vhd_block_size = self.vhd_block_size as u64;
            let bitmap_size = self.sector_bitmap_size as u64;
            let start_block = (lba * block_size) / vhd_block_size;
            let end_block = ((lba * block_size + buf.len() as u64 - 1) / vhd_block_size) + 1;
    
            let full_bitmap = vec![0xFFu8; bitmap_size as usize];
            let zero_data = vec![0u8; vhd_block_size as usize];
            let mut bat_updates: Vec<(u64, u32)> = Vec::new();
    
            // Phase 1: Allocate new blocks — batch BAT updates
            for block_idx in start_block..end_block.min(self.bat.len() as u64) {
                if self.bat[block_idx as usize] == 0xFFFFFFFF {
                    let mut eof = self.file.metadata()?.len();
                    let bat_entry = (eof / 512) as u32;
    
                    // Write bitmap + zero data
                    file_write_all_at(&self.file, eof, &full_bitmap)?;
                    eof += full_bitmap.len() as u64;
                    
                    file_write_all_at(&self.file, eof, &zero_data)?;
    
                    self.bat[block_idx as usize] = bat_entry;
                    bat_updates.push((block_idx, bat_entry));
                }
            }
    
            // Batch write all BAT updates at exact table_offset
            for (blk_idx, entry) in &bat_updates {
                let off = self.table_offset + (*blk_idx * 4) as u64;
                file_write_all_at(&self.file, off, &entry.to_be_bytes())?;
            }
    
            // Phase 2: Write data — contiguous per VHD block = 1 seek per VHD block
            let mut buf_offset = 0;
            let mut current_byte_offset = lba * block_size;
            while buf_offset < buf.len() {
                let vhd_block_idx = current_byte_offset / vhd_block_size;
                let offset_in_vhd_block = current_byte_offset % vhd_block_size;
                let chunk = std::cmp::min(
                    buf.len() - buf_offset,
                    (vhd_block_size - offset_in_vhd_block) as usize
                );
                let bat_val = self.bat[vhd_block_idx as usize];
                let physical_offset = (bat_val as u64) * 512 + bitmap_size + offset_in_vhd_block;
                file_write_all_at(&self.file, physical_offset, &buf[buf_offset..buf_offset + chunk])?;
                buf_offset += chunk;
                current_byte_offset += chunk as u64;
            }
    
            if !bat_updates.is_empty() {
                let mut footer = [0u8; 512];
                file_read_exact_at(&self.file, 0, &mut footer)?;
                let eof = self.file.metadata()?.len();
                file_write_all_at(&self.file, eof, &footer)?;
            }
            Ok(())
        }

    pub fn write_blocks_concurrent(&self, lba: u64, block_size: u64, buf: &[u8]) -> io::Result<()> {
            if self.disk_type == 2 {
                let offset = lba * block_size;
                return file_write_all_at(&self.file, offset, buf);
            }
            let vhd_block_size = self.vhd_block_size as u64;
            let bitmap_size = self.sector_bitmap_size as usize;
            let mut buf_offset = 0usize;
            let mut current_byte_offset = lba * block_size;

            while buf_offset < buf.len() {
                let vhd_block_idx = (current_byte_offset / vhd_block_size) as usize;
                let offset_in_vhd_block = (current_byte_offset % vhd_block_size) as usize;
                let bytes = std::cmp::min(buf.len() - buf_offset, (vhd_block_size as usize) - offset_in_vhd_block);
                let bat_val = *self.bat.get(vhd_block_idx).unwrap_or(&0xFFFFFFFF);
                if bat_val == 0xFFFFFFFF {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, "concurrent write hit unallocated block"));
                }
                {
                    let _guard = VHD_BITMAP_LOCK.lock().unwrap_or_else(|e| e.into_inner());
                    let mut bitmap = vec![0u8; bitmap_size];
                    file_read_exact_at(&self.file, bat_val as u64 * 512, &mut bitmap)?;
                    let sec_start = offset_in_vhd_block / 512;
                    let sec_count = (bytes + 511) / 512;
                    for s in sec_start..(sec_start + sec_count) {
                        if s / 8 < bitmap.len() {
                            bitmap[s / 8] |= 0x80 >> (s % 8);
                        }
                    }
                    file_write_all_at(&self.file, bat_val as u64 * 512, &bitmap)?;
                }
                let physical_offset = (bat_val as u64) * 512 + bitmap_size as u64 + offset_in_vhd_block as u64;
                write_vhd_chunk(&self.file, physical_offset, &buf[buf_offset..buf_offset + bytes], false)?;
                buf_offset += bytes;
                current_byte_offset += bytes as u64;
            }
            Ok(())
        }

}
