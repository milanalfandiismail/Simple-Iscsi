use super::*;
use crate::vmdk::VmdkBackend;

impl BackendType {
    pub(super) fn read_exact_at_vmdk(&self, lba: u64, block_size: u64, buf: &mut [u8]) -> Option<io::Result<()>> {
        match self {
            BackendType::Vmdk(vmdk) => Some(vmdk.read_exact_at(lba * block_size, buf)),
            BackendType::IsoFile(file) => Some(crate::fs_utils::file_read_exact_at(file, lba * block_size, buf)),
            BackendType::VmdkDiff { child, parent } => Some(read_vmdk_diff(child, parent, lba, block_size, buf)),
            BackendType::VmdkOverlay { overlay, base } => Some(read_vmdk_overlay(overlay, base, lba, block_size, buf)),
            _ => None,
        }
    }

    pub(super) fn needs_allocation_vmdk(&self, lba: u64, block_size: u64, buf_len: usize) -> Option<bool> {
        match self {
            BackendType::Vmdk(_) => Some(false),
            BackendType::IsoFile(_) => Some(false),
            BackendType::VmdkDiff { .. } => Some(true),
            BackendType::VmdkOverlay { .. } => Some(true),
            _ => None,
        }
    }

    pub(super) fn range_unallocated_vmdk(&self, lba: u64, block_size: u64, buf_len: usize) -> Option<bool> {
        match self {
            BackendType::VmdkDiff { child, .. } => {
                let gb = child.grain_bytes();
                let mut cur = lba * block_size;
                let end = cur + buf_len as u64;
                while cur < end {
                    let grain = cur / gb;
                    match child.grain_entry(grain) {
                        Ok(Some(p)) if p != 0 => return Some(false),
                        _ => {}
                    }
                    cur = (grain + 1) * gb;
                }
                Some(true)
            }
            _ => None,
        }
    }

    pub(super) fn write_concurrently_vmdk(&self, lba: u64, block_size: u64, buf: &[u8]) -> Option<io::Result<()>> {
        match self {
            BackendType::Vmdk(_) => Some(Err(io::Error::new(io::ErrorKind::InvalidInput, "VMDK base read-only"))),
            BackendType::IsoFile(_) => Some(Err(io::Error::new(io::ErrorKind::WriteZero, "media write-protected"))),
            BackendType::VmdkDiff { .. } => Some(Err(io::Error::new(io::ErrorKind::InvalidInput, "VMDK diff requires locked write"))),
            BackendType::VmdkOverlay { .. } => Some(Err(io::Error::new(io::ErrorKind::InvalidInput, "overlay requires allocation path"))),
            _ => None,
        }
    }

    pub(super) fn write_at_vmdk(&mut self, lba: u64, block_size: u64, buf: &[u8]) -> Option<io::Result<()>> {
        match self {
            BackendType::IsoFile(_) => Some(Err(io::Error::new(io::ErrorKind::WriteZero, "media write-protected"))),
            BackendType::Vmdk(vmdk) => Some(vmdk.write_at(lba * block_size, buf)),
            BackendType::VmdkDiff { child, .. } => Some(child.write_at(lba * block_size, buf)),
            BackendType::VmdkOverlay { overlay, base } => Some(write_vmdk_overlay(overlay, base, lba, block_size, buf)),
            _ => None,
        }
    }

    pub(super) fn sync_vmdk(&mut self) -> Option<io::Result<()>> {
        match self {
            BackendType::Vmdk(v) => Some(v.file.sync_all()),
            BackendType::VmdkDiff { child, .. } => Some(child.file.sync_all()),
            BackendType::VmdkOverlay { overlay, .. } => Some(overlay.file.sync_all()),
            _ => None,
        }
    }
}

fn read_vmdk_diff(child: &VmdkBackend, parent: &Option<VmdkBackend>, lba: u64, block_size: u64, buf: &mut [u8]) -> io::Result<()> {
    if let Some(ref p) = parent {
        return read_vmdk_chain(child, p, lba * block_size, buf);
    }
    child.read_exact_at(lba * block_size, buf)
}

fn read_vmdk_chain(child: &VmdkBackend, parent: &VmdkBackend, byte_off: u64, buf: &mut [u8]) -> io::Result<()> {
    let same_grain = parent.grain_bytes() == child.grain_bytes();
    let gb = child.grain_bytes();
    let mut done = 0usize;
    let mut cur = byte_off;
    while done < buf.len() {
        let grain = cur / gb;
        let in_grain = (cur % gb) as usize;
        let n = std::cmp::min(buf.len() - done, gb as usize - in_grain);
        match child.grain_entry(grain)? {
            Some(phys) if phys != 0 => {
                crate::fs_utils::file_read_exact_at(&child.file, phys + in_grain as u64, &mut buf[done..done + n])?;
            }
            _ if same_grain => {
                parent.read_exact_at(cur, &mut buf[done..done + n])?;
            }
            _ => {
                let pg = parent.grain_bytes();
                let poff = pg * (grain / gb) + in_grain as u64;
                parent.read_exact_at(poff, &mut buf[done..done + n])?;
            }
        }
        done += n;
        cur += n as u64;
    }
    Ok(())
}

fn write_vmdk_overlay(overlay: &mut VmdkBackend, base: &Arc<Backend>, lba: u64, block_size: u64, buf: &[u8]) -> io::Result<()> {
    let gb = overlay.grain_bytes();
    let mut done = 0usize;
    let mut cur = lba * block_size;
    while done < buf.len() {
        let grain = cur / gb;
        let in_grain = (cur % gb) as usize;
        let n = std::cmp::min(buf.len() - done, gb as usize - in_grain);
        let existed = matches!(overlay.grain_entry(grain)?, Some(p) if p != 0);
        if !existed && (in_grain > 0 || n < gb as usize) {
            let mut full = vec![0u8; gb as usize];
            base.read_bytes_uncached(grain * gb, &mut full)?;
            full[in_grain..in_grain + n].copy_from_slice(&buf[done..done + n]);
            overlay.write_at(grain * gb, &full)?;
        } else {
            overlay.write_at(cur, &buf[done..done + n])?;
        }
        done += n;
        cur += n as u64;
    }
    Ok(())
}

fn read_vmdk_overlay(overlay: &VmdkBackend, base: &Arc<Backend>, lba: u64, block_size: u64, buf: &mut [u8]) -> io::Result<()> {
    let mut done = 0usize;
    let mut cur = lba * block_size;
    let gb = overlay.grain_bytes();
    while done < buf.len() {
        let grain = cur / gb;
        let in_grain = (cur % gb) as usize;
        let n = std::cmp::min(buf.len() - done, gb as usize - in_grain);
        let entry = overlay.grain_entry(grain)?;
        match entry {
            Some(phys) if phys != 0 => {
                crate::fs_utils::file_read_exact_at(&overlay.file, phys + in_grain as u64, &mut buf[done..done + n])?;
            }
            _ => {
                base.read_bytes_uncached(cur, &mut buf[done..done + n])?;
            }
        }
        done += n;
        cur += n as u64;
    }
    Ok(())
}
