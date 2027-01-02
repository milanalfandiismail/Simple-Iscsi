use crate::vmdk::{VmdkBackend, VMDK_SECTOR};
use crate::vhd_merge::{IS_MERGING, MERGE_ERROR, MERGE_MESSAGE, MERGE_PROGRESS, MERGE_CURRENT_BLOCK, MERGE_TOTAL_BLOCKS};
use std::fs::File;
use std::io::{self, Seek, SeekFrom, Write};
use std::sync::atomic::Ordering;

fn write_zeros_at(f: &mut File, offset: u64, len: u64) -> io::Result<()> {
    if len == 0 { return Ok(()); }
    let cur = f.metadata()?.len();
    if offset < cur {
        return Ok(());
    }
    if offset > cur {
        f.set_len(offset)?;
    }
    f.set_len(offset + len)?;
    Ok(())
}

fn alloc_grain(f: &mut File, gd_offset: u64, gtes_per_gt: u64, grain: u64) -> io::Result<u64> {
    let gd_slot = grain / gtes_per_gt.max(1);
    let gd_off = gd_offset + gd_slot * 4;
    let mut gd_buf = [0u8; 4];
    crate::fs_utils::file_read_exact_at(f, gd_off, &mut gd_buf)?;
    let mut gt_sector = u32::from_le_bytes(gd_buf) as u64;
    if gt_sector == 0 {
        let eof = f.metadata()?.len();
        gt_sector = eof / VMDK_SECTOR;
        f.set_len(eof + gtes_per_gt * 4)?;
        crate::fs_utils::file_write_all_at(f, gd_off, &(gt_sector as u32).to_le_bytes())?;
    }
    let gte_off = gt_sector * VMDK_SECTOR + (grain % gtes_per_gt.max(1)) * 4;
    let mut gte_buf = [0u8; 4];
    crate::fs_utils::file_read_exact_at(f, gte_off, &mut gte_buf)?;
    let mut entry = u32::from_le_bytes(gte_buf) as u64;
    if entry == 0 {
        let eof = f.metadata()?.len();
        let sector = eof / VMDK_SECTOR;
        let grain_bytes = 128u64 * VMDK_SECTOR;
        f.set_len(eof + grain_bytes)?;
        crate::fs_utils::file_write_all_at(f, gte_off, &(sector as u32).to_le_bytes())?;
        entry = sector;
    }
    Ok(entry * VMDK_SECTOR)
}

fn copy_grain(reader: &File, writer: &mut File, src: u64, dst_phys: u64, len: u64) -> io::Result<()> {
    let mut remaining = len;
    let mut s = src;
    let mut d = dst_phys;
    let mut buf = vec![0u8; 1024 * 1024];
    while remaining > 0 {
        let n = remaining.min(buf.len() as u64) as usize;
        crate::fs_utils::file_read_exact_at(reader, s, &mut buf[..n])?;
        crate::fs_utils::file_write_all_at(writer, d, &buf[..n])?;
        s += n as u64;
        d += n as u64;
        remaining -= n as u64;
    }
    Ok(())
}

pub fn merge_vmdk_sync(child_path: &str, parent_path: &str) -> io::Result<()> {
    IS_MERGING.store(true, Ordering::SeqCst);
    MERGE_PROGRESS.store(0, Ordering::Relaxed);
    MERGE_CURRENT_BLOCK.store(0, Ordering::Relaxed);
    *MERGE_ERROR.write() = None;
    *MERGE_MESSAGE.write() = "Membuka file VMDK differencing dan parent...".to_string();

    let res = (|| -> io::Result<u64> {
        let child = VmdkBackend::open_readonly(child_path)?;
        let parent_backend = VmdkBackend::open_readonly(parent_path)?;
        let parent_backend_grains = parent_backend.num_grain_slots();
        drop(parent_backend);
        let _ = parent_backend_grains;
        let mut parent = VmdkBackend::open_file(crate::vmdk::open_rw(parent_path, true)?, Some(parent_path))?;
        if parent.total_size() < child.total_size() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "kapasitas parent VMDK lebih kecil dari child"));
        }
        let total_grains = child.num_grain_slots();
        MERGE_TOTAL_BLOCKS.store(total_grains, Ordering::Relaxed);
        let mut merged = 0u64;
        let mut current = 0u64;
        while current < total_grains {
            let mut batch_end = current + 32_000;
            if batch_end > total_grains { batch_end = total_grains; }
            let mut pending: Vec<(u64, u64)> = Vec::new();
            for grain in current..batch_end {
                if let Ok(Some(phys)) = child.grain_entry(grain) {
                    if phys != 0 { pending.push((grain, phys)); }
                }
            }
            let parent_grains = parent.grain_bytes();
            let child_grains = child.grain_bytes();
            if parent_grains < child_grains || parent_grains % child_grains != 0 {
                return Err(io::Error::new(io::ErrorKind::InvalidData, format!("grain VMDK incompatible: child={} parent={}", child_grains, parent_grains)));
            }
            let per_parent = parent_grains / child_grains;
            let parent_gd = parent.gd_offset;
            let parent_gtes = parent.gtes_per_gt;
            for (grain, phys) in pending {
                let parent_grain = grain / per_parent;
                let sub = grain % per_parent;
                let existing = parent.grain_entry(parent_grain)?;
                let dst_phys = match existing {
                    Some(p) if p != 0 => p,
                    _ => alloc_grain(&mut parent.file, parent_gd, parent_gtes, parent_grain)?,
                };
                copy_grain(&child.file, &mut parent.file, phys, dst_phys + sub * child_grains, child_grains)?;
                merged += 1;
                MERGE_CURRENT_BLOCK.store(merged, Ordering::Relaxed);
                let pct = ((merged * 100) / total_grains.max(1)).min(99) as u32;
                MERGE_PROGRESS.store(pct, Ordering::Relaxed);
                if merged % 10 == 0 || merged == total_grains {
                    *MERGE_MESSAGE.write() = format!("Menggabungkan grain {}/{} ({}%)...", merged, total_grains, pct);
                }
            }
            current = batch_end;
        }
        let _ = write_zeros_at(&mut parent.file, 0, 0);
        parent.file.sync_all()?;
        Ok(merged)
    })();

    match res {
        Ok(n) => {
            MERGE_PROGRESS.store(100, Ordering::Relaxed);
            *MERGE_MESSAGE.write() = format!("Merge VMDK selesai: {} grain berhasil digabungkan", n);
            IS_MERGING.store(false, Ordering::SeqCst);
            tracing::info!("Merge VMDK selesai: {} grain dari {} ke {}", n, child_path, parent_path);
            Ok(())
        }
        Err(err) => {
            *MERGE_ERROR.write() = Some(err.to_string());
            *MERGE_MESSAGE.write() = format!("Merge gagal: {}", err);
            IS_MERGING.store(false, Ordering::SeqCst);
            tracing::error!("Merge VMDK gagal: {}", err);
            Err(err)
        }
    }
}

pub async fn merge_vmdk(child_path: String, parent_path: String) -> io::Result<()> {
    tokio::task::spawn_blocking(move || merge_vmdk_sync(&child_path, &parent_path))
        .await
        .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("merge_vmdk panicked: {}", e)))?
}
