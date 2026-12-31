use super::*;

impl VhdBackend {
        pub fn read_blocks(&self, lba: u64, block_size: u64, buf: &mut [u8]) -> io::Result<()> {
            if self.disk_type == 2 {
                let offset = lba * block_size;
                return file_read_exact_at(&self.file, offset, buf);
            }
            let mut buf_offset = 0;
            let mut current_byte_offset = lba * block_size;
            let vhd_block_size = self.vhd_block_size as u64;
    
            while buf_offset < buf.len() {
                let vhd_block_idx = current_byte_offset / vhd_block_size;
                let offset_in_vhd_block = current_byte_offset % vhd_block_size;
    
                let bytes_to_read = std::cmp::min(
                    buf.len() - buf_offset,
                    (vhd_block_size - offset_in_vhd_block) as usize
                );
    
                let bat_val = *self.bat.get(vhd_block_idx as usize).unwrap_or(&0xFFFFFFFF);
                if bat_val == 0xFFFFFFFF {
                    for i in 0..bytes_to_read {
                        buf[buf_offset + i] = 0;
                    }
                } else {
                    let physical_offset = (bat_val as u64) * 512 + (self.sector_bitmap_size as u64) + offset_in_vhd_block;
                    file_read_exact_at(&self.file, physical_offset, &mut buf[buf_offset..buf_offset + bytes_to_read])?;
                }
                buf_offset += bytes_to_read;
                current_byte_offset += bytes_to_read as u64;
            }
            Ok(())
        }

    fn read_parent_range(parent: &Option<VhdBackend>, byte_offset: u64, buf: &mut [u8]) -> io::Result<()> {
        if let Some(p) = parent {
            let aligned = (byte_offset / 512) * 512;
            let skip = (byte_offset - aligned) as usize;
            let need = skip + buf.len();
            let aligned_len = ((need + 511) / 512) * 512;
            if skip == 0 && aligned_len == buf.len() {
                return p.read_blocks(aligned / 512, 512, buf);
            }
            let mut tmp = vec![0u8; aligned_len];
            p.read_blocks(aligned / 512, 512, &mut tmp)?;
            buf.copy_from_slice(&tmp[skip..skip + buf.len()]);
            Ok(())
        } else {
            buf.fill(0);
            Ok(())
        }
    }

        pub fn diff_read_blocks(&self, parent: &Option<VhdBackend>, lba: u64, block_size: u64, buf: &mut [u8]) -> io::Result<()> {
            if self.disk_type == 2 {
                let offset = lba * block_size;
                return file_read_exact_at(&self.file, offset, buf);
            }
            let mut buf_offset = 0usize;
            let mut current_byte_offset = lba * block_size;
            let vhd_block_size = self.vhd_block_size as u64;
            let bitmap_size = self.sector_bitmap_size as usize;

            while buf_offset < buf.len() {
                let vhd_block_idx = current_byte_offset / vhd_block_size;
                let offset_in_vhd_block = current_byte_offset % vhd_block_size;
                let bytes_to_read = std::cmp::min(
                    buf.len() - buf_offset,
                    (vhd_block_size - offset_in_vhd_block) as usize,
                );
                let child_bat = *self.bat.get(vhd_block_idx as usize).unwrap_or(&0xFFFFFFFF);

                if child_bat == 0xFFFFFFFF {
                    Self::read_parent_range(parent, current_byte_offset, &mut buf[buf_offset..buf_offset + bytes_to_read])?;
                } else {
                    let sec_start = (offset_in_vhd_block / 512) as usize;
                    let sec_count = (bytes_to_read + 511) / 512;
                    let mut bitmap = vec![0u8; bitmap_size];
                    let bitmap_phys = (child_bat as u64) * 512;
                    file_read_exact_at(&self.file, bitmap_phys, &mut bitmap)?;

                    let mut all_set = true;
                    let mut all_clear = true;
                    for s in sec_start..(sec_start + sec_count) {
                        let bit_set = (bitmap[s / 8] & (0x80 >> (s % 8))) != 0;
                        if bit_set { all_clear = false; } else { all_set = false; }
                    }

                    if all_set {
                        let physical_offset = (child_bat as u64) * 512 + bitmap_size as u64 + offset_in_vhd_block;
                        file_read_exact_at(&self.file, physical_offset, &mut buf[buf_offset..buf_offset + bytes_to_read])?;
                    } else if all_clear {
                        Self::read_parent_range(parent, current_byte_offset, &mut buf[buf_offset..buf_offset + bytes_to_read])?;
                    } else {
                        for s_idx in 0..sec_count {
                            let s = sec_start + s_idx;
                            let sec_off = s_idx * 512;
                            if sec_off >= bytes_to_read { break; }
                            let sec_len = 512.min(bytes_to_read - sec_off);
                            let dst_start = buf_offset + sec_off;
                            if (bitmap[s / 8] & (0x80 >> (s % 8))) != 0 {
                                let phys_sec = (child_bat as u64) * 512 + bitmap_size as u64 + (s as u64) * 512;
                                file_read_exact_at(&self.file, phys_sec, &mut buf[dst_start..dst_start + sec_len])?;
                            } else {
                                Self::read_parent_range(parent, current_byte_offset + sec_off as u64, &mut buf[dst_start..dst_start + sec_len])?;
                            }
                        }
                    }
                }
                buf_offset += bytes_to_read;
                current_byte_offset += bytes_to_read as u64;
            }
            Ok(())
        }

    pub fn read_overlay_blocks<F>(&self, lba: u64, block_size: u64, buf: &mut [u8], mut raw_read: F) -> io::Result<()>
    where
        F: FnMut(u64, &mut [u8]) -> io::Result<()>,
    {
        let mut buf_offset = 0usize;
        let mut current_byte_offset = lba * block_size;
        let vhd_block_size = self.vhd_block_size as u64;
        let bm_len = self.sector_bitmap_size as usize;

        while buf_offset < buf.len() {
            let block_idx = current_byte_offset / vhd_block_size;
            let offset_in = current_byte_offset % vhd_block_size;
            let bytes = std::cmp::min(buf.len() - buf_offset, (vhd_block_size - offset_in) as usize);
            let cur_lba = current_byte_offset / block_size;
            let bat_val = *self.bat.get(block_idx as usize).unwrap_or(&0xFFFFFFFF);

            if bat_val == 0xFFFFFFFF {
                raw_read(cur_lba, &mut buf[buf_offset..buf_offset + bytes])?;
            } else {
                let sec_start = (offset_in / 512) as usize;
                let sec_count = (bytes + 511) / 512;
                let mut bitmap = vec![0u8; bm_len];
                file_read_exact_at(&self.file, bat_val as u64 * 512, &mut bitmap)?;

                let mut all_set = true;
                let mut all_clear = true;
                for s in sec_start..(sec_start + sec_count) {
                    if (bitmap[s / 8] & (0x80 >> (s % 8))) != 0 {
                        all_clear = false;
                    } else {
                        all_set = false;
                    }
                }

                if all_set {
                    let phys = bat_val as u64 * 512 + self.sector_bitmap_size as u64 + offset_in;
                    file_read_exact_at(&self.file, phys, &mut buf[buf_offset..buf_offset + bytes])?;
                } else if all_clear {
                    raw_read(cur_lba, &mut buf[buf_offset..buf_offset + bytes])?;
                } else {
                    for s_idx in 0..sec_count {
                        let s = sec_start + s_idx;
                        let dst_start = buf_offset + s_idx * 512;
                        let dst_len = 512.min(buf.len() - dst_start);
                        if (bitmap[s / 8] & (0x80 >> (s % 8))) != 0 {
                            let phys = bat_val as u64 * 512 + self.sector_bitmap_size as u64 + (s as u64) * 512;
                            file_read_exact_at(&self.file, phys, &mut buf[dst_start..dst_start + dst_len])?;
                        } else {
                            let raw_lba = (current_byte_offset + s_idx as u64 * 512) / block_size;
                            raw_read(raw_lba, &mut buf[dst_start..dst_start + dst_len])?;
                        }
                    }
                }
            }

            buf_offset += bytes;
            current_byte_offset += bytes as u64;
        }
        Ok(())
    }

}
