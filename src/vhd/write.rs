use super::*;

impl VhdBackend {
        pub fn diff_write_blocks(&mut self, _parent: &Option<VhdBackend>, lba: u64, block_size: u64, buf: &[u8]) -> io::Result<()> {
            if buf.is_empty() { return Ok(()); }
            if self.disk_type == 2 {
                return file_write_all_at(&self.file, lba * block_size, buf);
            }
            let vhd_block_size = self.vhd_block_size as u64;
            let bitmap_size = self.sector_bitmap_size as usize;
            let mut buf_offset = 0usize;
            let mut current_byte_offset = lba * block_size;

            while buf_offset < buf.len() {
                let vhd_block_idx = (current_byte_offset / vhd_block_size) as usize;
                let offset_in_vhd_block = (current_byte_offset % vhd_block_size) as usize;
                if vhd_block_idx >= self.bat.len() {
                    return Err(io::Error::new(io::ErrorKind::InvalidInput, "LBA write melebihi ukuran disk"));
                }
                let bytes = std::cmp::min(buf.len() - buf_offset, (vhd_block_size as usize) - offset_in_vhd_block);
                let mut bitmap = vec![0u8; bitmap_size];
                let (bat_val, is_new) = if self.bat[vhd_block_idx] == 0xFFFFFFFF {
                    let eof = self.file.metadata()?.len();
                    let new_bat = (eof / 512) as u32;
                    self.bat[vhd_block_idx] = new_bat;
                    file_write_all_at(&self.file, self.table_offset + (vhd_block_idx as u64) * 4, &new_bat.to_be_bytes())?;
                    self.file.set_len(eof + bitmap_size as u64 + vhd_block_size)?;
                    (new_bat, true)
                } else {
                    let existing = self.bat[vhd_block_idx];
                    file_read_exact_at(&self.file, existing as u64 * 512, &mut bitmap)?;
                    (existing, false)
                };

                let sec_start = offset_in_vhd_block / 512;
                let sec_count = (bytes + 511) / 512;
                for s in sec_start..(sec_start + sec_count) {
                    if s / 8 < bitmap.len() {
                        bitmap[s / 8] |= 0x80 >> (s % 8);
                    }
                }
                file_write_all_at(&self.file, bat_val as u64 * 512, &bitmap)?;
                let physical_offset = (bat_val as u64) * 512 + bitmap_size as u64 + offset_in_vhd_block as u64;
                write_vhd_chunk(&self.file, physical_offset, &buf[buf_offset..buf_offset + bytes], is_new)?;
                buf_offset += bytes;
                current_byte_offset += bytes as u64;
            }
            Ok(())
        }

    pub fn write_overlay_blocks(&mut self, lba: u64, block_size: u64, buf: &[u8]) -> io::Result<()> {
        if buf.is_empty() || buf.len() % 512 != 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Data overlay harus kelipatan 512"));
        }
        let mut buf_offset = 0usize;
        let mut current_byte_offset = lba * block_size;
        let vhd_block_size = self.vhd_block_size as u64;
        let bm_len = self.sector_bitmap_size as usize;

        while buf_offset < buf.len() {
            let block_idx = current_byte_offset / vhd_block_size;
            let offset_in = current_byte_offset % vhd_block_size;
            let bytes = std::cmp::min(buf.len() - buf_offset, (vhd_block_size - offset_in) as usize);
            if block_idx as usize >= self.bat.len() {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "LBA writeback melebihi ukuran disk"));
            }

            let bat_val = *self.bat.get(block_idx as usize).unwrap_or(&0xFFFFFFFF);
            let mut bitmap = vec![0u8; bm_len];
            let (bat_val, is_new) = if bat_val == 0xFFFFFFFF {
                let eof = self.file.metadata()?.len();
                let new_bat = (eof / 512) as u32;
                self.bat[block_idx as usize] = new_bat;
                file_write_all_at(&self.file, self.table_offset + block_idx * 4, &new_bat.to_be_bytes())?;
                self.file.set_len(eof + self.sector_bitmap_size as u64 + vhd_block_size)?;
                (new_bat, true)
            } else {
                file_read_exact_at(&self.file, bat_val as u64 * 512, &mut bitmap)?;
                (bat_val, false)
            };

            let sec_start = (offset_in / 512) as usize;
            let sec_count = (bytes + 511) / 512;
            for s in sec_start..(sec_start + sec_count) {
                bitmap[s / 8] |= 0x80 >> (s % 8);
            }
            file_write_all_at(&self.file, bat_val as u64 * 512, &bitmap)?;
            let phys = bat_val as u64 * 512 + self.sector_bitmap_size as u64 + offset_in;
            write_vhd_chunk(&self.file, phys, &buf[buf_offset..buf_offset + bytes], is_new)?;

            buf_offset += bytes;
            current_byte_offset += bytes as u64;
        }
        Ok(())
    }

}
