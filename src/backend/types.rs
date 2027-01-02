use super::*;

impl BackendType {
    pub(super) fn read_exact_at(&self, lba: u64, block_size: u64, buf: &mut [u8]) -> io::Result<()> {
        if let Some(res) = self.read_exact_at_vmdk(lba, block_size, buf) {
            return res;
        }
        match self {
            BackendType::RawDisk(ref file) => {
                let offset = lba * block_size;
                file_read_exact_at(file, offset, buf)
            }
            BackendType::Vhd(ref vhd) => {
                vhd.read_blocks( lba, block_size, buf)
            }
            BackendType::VhdDiff { ref child, ref parent } => {
                child.diff_read_blocks( parent, lba, block_size, buf)
            }
            BackendType::VhdOverlay { ref overlay, ref base } => {
                overlay.read_overlay_blocks(lba, block_size, buf, |base_lba, slice| {
                    let offset = base_lba * block_size;
                    base.read_bytes_uncached(offset, slice)
                })
            }
            BackendType::Vmdk(_) | BackendType::VmdkDiff { .. } | BackendType::VmdkOverlay { .. } | BackendType::IsoFile(_) => {
                unreachable!()
            }
        }
    }

    pub(super) fn needs_allocation(&self, lba: u64, block_size: u64, buf_len: usize) -> bool {
        if let Some(v) = self.needs_allocation_vmdk(lba, block_size, buf_len) {
            return v;
        }
        match self {
            BackendType::RawDisk(_) => false,
            BackendType::Vhd(ref vhd) => Self::vhd_needs_allocation(vhd, lba, block_size, buf_len),
            BackendType::VhdDiff { ref child, .. } => Self::vhd_needs_allocation(child, lba, block_size, buf_len),
            BackendType::VhdOverlay { .. } => true,
            BackendType::Vmdk(_) | BackendType::VmdkDiff { .. } | BackendType::VmdkOverlay { .. } | BackendType::IsoFile(_) => unreachable!(),
        }
    }

    pub(super) fn vhd_needs_allocation(vhd: &VhdBackend, lba: u64, block_size: u64, buf_len: usize) -> bool {
        if vhd.disk_type == 2 {
            return false;
        }
        let vhd_block_size = vhd.vhd_block_size as u64;
        let start_block = (lba * block_size) / vhd_block_size;
        let end_block = ((lba * block_size + buf_len as u64 - 1) / vhd_block_size) + 1;
        for block_idx in start_block..end_block.min(vhd.bat.len() as u64) {
            if vhd.bat[block_idx as usize] == 0xFFFFFFFF {
                return true;
            }
        }
        false
    }

    pub(super) fn range_unallocated(&self, lba: u64, block_size: u64, buf_len: usize) -> bool {
        if let Some(v) = self.range_unallocated_vmdk(lba, block_size, buf_len) {
            return v;
        }
        let vhd = match self {
            BackendType::VhdDiff { ref child, .. } => child,
            BackendType::Vmdk(_) | BackendType::VmdkDiff { .. } | BackendType::VmdkOverlay { .. } | BackendType::IsoFile(_) => unreachable!(),
            _ => return false,
        };
        if vhd.disk_type == 2 || buf_len == 0 {
            return false;
        }
        let vhd_block_size = vhd.vhd_block_size as u64;
        let start_block = (lba * block_size) / vhd_block_size;
        let end_block = ((lba * block_size + buf_len as u64 - 1) / vhd_block_size) + 1;
        if start_block >= vhd.bat.len() as u64 {
            return false;
        }
        for block_idx in start_block..end_block.min(vhd.bat.len() as u64) {
            if vhd.bat[block_idx as usize] != 0xFFFFFFFF {
                return false;
            }
        }
        true
    }

    pub(super) fn write_concurrently(&self, lba: u64, block_size: u64, buf: &[u8]) -> io::Result<()> {
        if let Some(res) = self.write_concurrently_vmdk(lba, block_size, buf) {
            return res;
        }
        match self {
            BackendType::RawDisk(ref file) => {
                let offset = lba * block_size;
                file_write_all_at(file, offset, buf)?;
                Ok(())
            }
            BackendType::Vhd(ref vhd) => {
                vhd.write_blocks_concurrent( lba, block_size, buf)
            }
            BackendType::VhdDiff { ref child, .. } => {
                child.write_blocks_concurrent( lba, block_size, buf)
            }
            BackendType::VhdOverlay { .. } => Err(io::Error::new(io::ErrorKind::InvalidInput, "overlay requires allocation path")),
            BackendType::Vmdk(_) | BackendType::VmdkDiff { .. } | BackendType::VmdkOverlay { .. } | BackendType::IsoFile(_) => unreachable!(),
        }
    }

    pub(super) fn write_at(&mut self, lba: u64, block_size: u64, buf: &[u8]) -> io::Result<()> {
        if let Some(res) = self.write_at_vmdk(lba, block_size, buf) {
            return res;
        }
        match self {
            BackendType::RawDisk(ref mut file) => {
                let offset = lba * block_size;
                file.seek(SeekFrom::Start(offset))?;
                file.write_all(buf)?;
                Ok(())
            }
            BackendType::Vhd(ref mut vhd) => {
                vhd.write_blocks( lba, block_size, buf)
            }
            BackendType::VhdDiff { ref mut child, ref mut parent } => {
                // Copy-on-write: read parent data for newly allocated blocks
                child.diff_write_blocks( parent, lba, block_size, buf)
            }
            BackendType::VhdOverlay { ref mut overlay, .. } => {
                overlay.write_overlay_blocks(lba, block_size, buf)
            }
            BackendType::Vmdk(_) | BackendType::VmdkDiff { .. } | BackendType::VmdkOverlay { .. } | BackendType::IsoFile(_) => unreachable!(),
        }
    }

    pub(super) fn sync(&mut self) -> io::Result<()> {
        if let Some(res) = self.sync_vmdk() {
            return res;
        }
        match self {
            BackendType::RawDisk(ref mut file) => file.sync_all(),
            BackendType::Vhd(ref mut vhd) => vhd.file.sync_all(),
            BackendType::VhdDiff { ref mut child, .. } => child.file.sync_all(),
            BackendType::VhdOverlay { ref mut overlay, .. } => overlay.file.sync_all(),
            BackendType::Vmdk(_) | BackendType::VmdkDiff { .. } | BackendType::VmdkOverlay { .. } | BackendType::IsoFile(_) => unreachable!(),
        }
    }
}
