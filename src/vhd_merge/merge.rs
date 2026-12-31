use super::*;
pub fn merge_vhd_sync(child_path: &str, parent_path: &str) -> io::Result<()> {
    IS_MERGING.store(true, Ordering::SeqCst);
    MERGE_PROGRESS.store(0, Ordering::Relaxed);
    MERGE_CURRENT_BLOCK.store(0, Ordering::Relaxed);
    *MERGE_ERROR.write() = None;
    *MERGE_MESSAGE.write() = "Membuka file VHD differencing dan parent...".to_string();

    let res = (|| -> io::Result<u64> {
        let child_file = std::fs::File::open(child_path)?;
        let mut child = VhdBackend::open(child_file)?;
        let parent_file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(parent_path)?;
        let mut parent = VhdBackend::open(parent_file)?;

        let child_block_size = child.vhd_block_size as u64;
        let parent_block_size = parent.vhd_block_size as u64;
        if parent_block_size < child_block_size || parent_block_size % child_block_size != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "VHD block size incompatible: child={} parent={}",
                    child.vhd_block_size, parent.vhd_block_size
                ),
            ));
        }
        let blocks_per_parent = (parent_block_size / child_block_size) as usize;
        let child_bitmap_size = child.sector_bitmap_size as usize;
        let parent_bitmap_size = parent.sector_bitmap_size as usize;

        // Hitung total block yang teralokasi di differencing VHD
        let allocated_blocks = child.bat.iter().filter(|&&e| e != 0xFFFFFFFF).count() as u64;
        MERGE_TOTAL_BLOCKS.store(allocated_blocks, Ordering::Relaxed);

        if allocated_blocks == 0 {
            MERGE_PROGRESS.store(100, Ordering::Relaxed);
            *MERGE_MESSAGE.write() = "Tidak ada block baru pada differencing VHD".to_string();
            return Ok(0);
        }

        *MERGE_MESSAGE.write() = format!("Memulai penggabungan {} block data...", allocated_blocks);

        let mut child_bitmap = vec![0u8; child_bitmap_size];
        let mut child_data = vec![0u8; child_block_size as usize];
        let mut parent_bitmap = vec![0u8; parent_bitmap_size];
        let mut parent_data = vec![0u8; parent_block_size as usize];

        // Baca footer parent dari posisi (EOF - 512)
        let parent_file_size = parent.file.seek(SeekFrom::End(0))?;
        if parent_file_size < 512 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Parent VHD terlalu kecil, bukan file VHD yang valid",
            ));
        }

        let mut parent_footer = vec![0u8; 512];
        parent.file.seek(SeekFrom::Start(parent_file_size - 512))?;
        parent.file.read_exact(&mut parent_footer)?;

        if &parent_footer[0..8] != b"conectix" {
            parent.file.seek(SeekFrom::Start(0))?;
            parent.file.read_exact(&mut parent_footer)?;
            if &parent_footer[0..8] != b"conectix" {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Invalid VHD footer signature pada parent VHD",
                ));
            }
        }

        let mut next_write_pos: u64 = parent_file_size - 512;
        let mut total_merged = 0u64;
        let mut current_parent_idx: Option<usize> = None;

        for (child_idx, &child_bat_entry) in child.bat.iter().enumerate() {
            if child_bat_entry == 0xFFFFFFFF {
                continue;
            }
            let parent_idx = child_idx / blocks_per_parent;
            let sub_idx = child_idx % blocks_per_parent;

            if current_parent_idx != Some(parent_idx) {
                if let Some(prev_idx) = current_parent_idx {
                    append_parent_block(&mut parent, prev_idx, &parent_bitmap, &parent_data, &mut next_write_pos)?;
                }
                if parent_idx >= parent.bat.len() {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("Parent BAT terlalu kecil untuk block {}", parent_idx),
                    ));
                }
                let existing = parent.bat[parent_idx];
                if existing != 0xFFFFFFFF {
                    let off = existing as u64 * 512;
                    parent.file.seek(SeekFrom::Start(off))?;
                    parent.file.read_exact(&mut parent_bitmap)?;
                    parent.file.read_exact(&mut parent_data)?;
                } else {
                    parent_bitmap.fill(0);
                    parent_data.fill(0);
                }
                current_parent_idx = Some(parent_idx);
            }

            let child_offset = (child_bat_entry as u64) * 512;
            child.file.seek(SeekFrom::Start(child_offset))?;
            child.file.read_exact(&mut child_bitmap)?;
            child.file.read_exact(&mut child_data)?;

            let all_zero = child_bitmap.iter().all(|&b| b == 0);
            let sectors_per_child = (child_block_size / 512) as usize;
            for sec in 0..sectors_per_child {
                let byte_idx = sec / 8;
                if byte_idx >= child_bitmap.len() {
                    break;
                }
                let valid = all_zero || (child_bitmap[byte_idx] & (0x80 >> (sec % 8))) != 0;
                if !valid {
                    continue;
                }
                let src = sec * 512;
                let dst = sub_idx * (child_block_size as usize) + src;
                if src + 512 > child_data.len() || dst + 512 > parent_data.len() {
                    break;
                }
                parent_data[dst..dst + 512].copy_from_slice(&child_data[src..src + 512]);
                let global_sec = dst / 512;
                if global_sec / 8 < parent_bitmap.len() {
                    parent_bitmap[global_sec / 8] |= 0x80 >> (global_sec % 8);
                }
            }

            total_merged += 1;
            MERGE_CURRENT_BLOCK.store(total_merged, Ordering::Relaxed);
            let pct = ((total_merged * 100) / allocated_blocks).min(99) as u32;
            MERGE_PROGRESS.store(pct, Ordering::Relaxed);
            if total_merged % 10 == 0 || total_merged == allocated_blocks {
                *MERGE_MESSAGE.write() = format!("Menggabungkan block {}/{} ({}%)...", total_merged, allocated_blocks, pct);
            }
        }

        if let Some(prev_idx) = current_parent_idx {
            append_parent_block(&mut parent, prev_idx, &parent_bitmap, &parent_data, &mut next_write_pos)?;
        }

        // Sequential write seluruh BAT parent ke table_offset yang benar
        *MERGE_MESSAGE.write() = "Menulis pembaruan BAT tabel parent VHD...".to_string();
        parent.file.seek(SeekFrom::Start(parent.table_offset))?;
        for &entry in &parent.bat {
            parent.file.write_all(&entry.to_be_bytes())?;
        }

        // Tulis ulang footer di posisi akhir file yang baru
        parent.file.seek(SeekFrom::Start(next_write_pos))?;
        parent.file.write_all(&parent_footer)?;

        // Pastikan ukuran file tepat di posisi footer baru (next_write_pos + 512)
        parent.file.set_len(next_write_pos + 512)?;

        // Update juga footer copy di offset 0
        parent.file.seek(SeekFrom::Start(0))?;
        parent.file.write_all(&parent_footer)?;

        parent.file.sync_all()?;
        Ok(total_merged)

    })();

    match res {
        Ok(total_blocks) => {
            MERGE_PROGRESS.store(100, Ordering::Relaxed);
            *MERGE_MESSAGE.write() = format!("Merge selesai: {} blocks berhasil digabungkan", total_blocks);
            IS_MERGING.store(false, Ordering::SeqCst);
            tracing::info!(
                "Merge selesai: {} blocks di-merge dari {} ke {}",
                total_blocks,
                child_path,
                parent_path
            );
            Ok(())
        }
        Err(err) => {
            *MERGE_ERROR.write() = Some(err.to_string());
            *MERGE_MESSAGE.write() = format!("Merge gagal: {}", err);
            IS_MERGING.store(false, Ordering::SeqCst);
            tracing::error!("Merge VHD gagal: {}", err);
            Err(err)
        }
    }
}

/// Async wrapper untuk merge_vhd_sync
pub async fn merge_vhd(child_path: String, parent_path: String) -> io::Result<()> {
    tokio::task::spawn_blocking(move || merge_vhd_sync(&child_path, &parent_path))
        .await
        .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("merge_vhd panicked: {}", e)))?
}
