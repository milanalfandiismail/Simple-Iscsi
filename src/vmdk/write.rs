use super::*;
use crate::fs_utils::file_write_all_at;

fn alloc_end(file: &mut File) -> io::Result<u64> {
    file.flush()?;
    file.sync_all()?;
    Ok(file.metadata()?.len())
}

impl VmdkBackend {
    fn alloc_sector(&self, buf: &[u8], sector: u64) -> io::Result<()> {
        file_write_all_at(&self.file, sector * VMDK_SECTOR, buf)
    }

    fn ensure_gt_sector(&mut self, grain: u64, buf: &mut Vec<u8>) -> io::Result<u64> {
        let gd_slot = grain / self.gtes_per_gt.max(1);
        let gd_off = self.gd_offset + gd_slot * 4;
        let mut gd_buf = [0u8; 4];
        file_read_exact_at(&self.file, gd_off, &mut gd_buf)?;
        let gt_sector = u32::from_le_bytes(gd_buf) as u64;
        if gt_sector != 0 {
            return Ok(gt_sector);
        }
        let eof = alloc_end(&mut self.file)?;
        let new_gt = eof / VMDK_SECTOR;
        let gt_bytes = (self.gtes_per_gt.max(1) * 4) as usize;
        let zeros = vec![0u8; gt_bytes];
        file_write_all_at(&self.file, eof, &zeros)?;
        let gd_bytes = (new_gt as u32).to_le_bytes();
        file_write_all_at(&self.file, gd_off, &gd_bytes)?;
        buf.extend_from_slice(&zeros);
        Ok(new_gt)
    }

    #[allow(dead_code)]
    fn ensure_grain(&mut self, grain: u64, existing: Option<u64>) -> io::Result<(u64, bool)> {
        if let Some(phys) = existing {
            if phys != 0 {
                return Ok((phys, false));
            }
        }
        let eof = alloc_end(&mut self.file)?;
        let new_sector = eof / VMDK_SECTOR;
        let zeros = vec![0u8; self.grain_bytes() as usize];
        file_write_all_at(&self.file, eof, &zeros)?;
        let mut gt_sector = 0u64;
        let gd_slot = grain / self.gtes_per_gt.max(1);
        let gd_off = self.gd_offset + gd_slot * 4;
        let mut gd_buf = [0u8; 4];
        file_read_exact_at(&self.file, gd_off, &mut gd_buf)?;
        gt_sector = u32::from_le_bytes(gd_buf) as u64;
        if gt_sector == 0 {
            let mut dummy = Vec::new();
            gt_sector = self.ensure_gt_sector(grain, &mut dummy)?;
        }
        let gt_entry = grain % self.gtes_per_gt.max(1);
        let gte_off = gt_sector * VMDK_SECTOR + gt_entry * 4;
        let entry = (new_sector as u32).to_le_bytes();
        file_write_all_at(&self.file, gte_off, &entry)?;
        Ok((new_sector * VMDK_SECTOR, true))
    }

    fn grain_sector_of(&mut self, grain: u64, existing: Option<u64>) -> io::Result<u64> {
        if let Some(phys) = existing {
            if phys != 0 {
                return Ok(phys / VMDK_SECTOR);
            }
        }
        let eof = alloc_end(&mut self.file)?;
        let new_sector = eof / VMDK_SECTOR;
        let zeros = vec![0u8; self.grain_bytes() as usize];
        file_write_all_at(&self.file, eof, &zeros)?;
        let gd_slot = grain / self.gtes_per_gt.max(1);
        let gd_off = self.gd_offset + gd_slot * 4;
        let mut gd_buf = [0u8; 4];
        file_read_exact_at(&self.file, gd_off, &mut gd_buf)?;
        let mut gt_sector = u32::from_le_bytes(gd_buf) as u64;
        if gt_sector == 0 {
            let mut dummy = Vec::new();
            gt_sector = self.ensure_gt_sector(grain, &mut dummy)?;
        }
        let gt_entry = grain % self.gtes_per_gt.max(1);
        let gte_off = gt_sector * VMDK_SECTOR + gt_entry * 4;
        let entry = (new_sector as u32).to_le_bytes();
        file_write_all_at(&self.file, gte_off, &entry)?;
        Ok(new_sector)
    }

    pub fn write_at(&mut self, byte_offset: u64, src: &[u8]) -> io::Result<()> {
        if src.is_empty() {
            return Ok(());
        }
        if self.flat {
            return file_write_all_at(&self.file, self.flat_offset + byte_offset, src);
        }
        let grain_bytes = self.grain_bytes();
        let mut done = 0usize;
        let mut cur = byte_offset;
        while done < src.len() {
            let grain = cur / grain_bytes;
            let in_grain = (cur % grain_bytes) as usize;
            let n = std::cmp::min(src.len() - done, grain_bytes as usize - in_grain);
            let existing = self.grain_entry(grain)?;
            let sector = self.grain_sector_of(grain, existing)?;
            let phys = sector * VMDK_SECTOR;
            file_write_all_at(&self.file, phys + in_grain as u64, &src[done..done + n])?;
            self.file.flush()?;
            done += n;
            cur += n as u64;
        }
        Ok(())
    }

    pub fn write_grain_zero(&mut self, grain: u64) -> io::Result<()> {
        let existing = self.grain_entry(grain)?;
        if let Some(phys) = existing {
            if phys != 0 {
                let zeros = vec![0u8; self.grain_bytes() as usize];
                return file_write_all_at(&self.file, phys, &zeros);
            }
        }
        Ok(())
    }
}
