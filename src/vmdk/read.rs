use super::*;

impl VmdkBackend {
    pub fn read_exact_at(&self, byte_offset: u64, buf: &mut [u8]) -> io::Result<()> {
        if buf.is_empty() {
            return Ok(());
        }
        let grain_bytes = self.grain_bytes();
        let mut done = 0usize;
        let mut cur = byte_offset;
        while done < buf.len() {
            let grain = cur / grain_bytes;
            let in_grain = (cur % grain_bytes) as usize;
            let n = std::cmp::min(buf.len() - done, (grain_bytes as usize) - in_grain);
            self.read_grain_part(grain, in_grain, &mut buf[done..done + n])?;
            done += n;
            cur += n as u64;
        }
        Ok(())
    }

    fn read_grain_part(&self, grain: u64, offset_in_grain: usize, dst: &mut [u8]) -> io::Result<()> {
        if self.flat {
            let phys = self.flat_offset + grain * self.grain_bytes() + offset_in_grain as u64;
            return file_read_exact_at(&self.file, phys, dst);
        }
        let entry = self.grain_entry(grain)?;
        match entry {
            Some(phys) if phys != 0 => {
                let r = file_read_exact_at(&self.file, phys + offset_in_grain as u64, dst);
                r
            }
            _ => self.read_parent(grain, offset_in_grain, dst),
        }
    }

    fn read_parent(&self, grain: u64, offset_in_grain: usize, dst: &mut [u8]) -> io::Result<()> {
        if let Some(ref parent) = self.parent {
            let parent_grain_bytes = parent.grain_bytes();
            let parent_off = parent_grain_bytes * (grain / self.grain_bytes()) + offset_in_grain as u64;
            if parent.grain_bytes() == self.grain_bytes() {
                return parent.read_grain_part(grain, offset_in_grain, dst);
            }
            return parent.read_exact_at(parent_off, dst);
        }
        dst.fill(0);
        Ok(())
    }

    pub fn grain_entry(&self, grain: u64) -> io::Result<Option<u64>> {
        let gd_slot = grain / self.gtes_per_gt.max(1);
        let gt_entry = grain % self.gtes_per_gt.max(1);
        let mut gd_buf = [0u8; 4];
        let gd_slot_off = self.gd_offset + gd_slot * 512;
        match file_read_exact_at(&self.file, gd_slot_off, &mut gd_buf) {
            Ok(()) => {}
            Err(_) => return Ok(None),
        }
        let gt_sector = u32::from_le_bytes(gd_buf) as u64;
        if gt_sector == 0 {
            return Ok(None);
        }
        let mut gte_buf = [0u8; 4];
        let gte_off = gt_sector * VMDK_SECTOR + gt_entry * 4;
        file_read_exact_at(&self.file, gte_off, &mut gte_buf)?;
        let sector = u32::from_le_bytes(gte_buf) as u64;
        if sector == 0 {
            return Ok(None);
        }
        Ok(Some(sector * VMDK_SECTOR))
    }

    pub fn read_bytes(&self, byte_offset: u64, buf: &mut [u8]) -> io::Result<()> {
        self.read_exact_at(byte_offset, buf)
    }
}
