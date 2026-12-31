use super::*;

/// Execute restore dari metadata file.
fn restore_from_meta(base_path: &str, meta_path: &str) -> io::Result<String> {
    let mut meta_file = std::fs::File::open(meta_path)?;
    let meta_len = meta_file.metadata()?.len();
    
    let mut eof_bytes = [0u8; 8];
    meta_file.read_exact(&mut eof_bytes)?;
    let eof = u64::from_le_bytes(eof_bytes);

    // Deteksi apakah format baru (ada table_offset u64 di bytes 8..16) atau format lama
    let (table_offset, bat_len) = if meta_len >= 20 {
        let mut second_8 = [0u8; 8];
        meta_file.read_exact(&mut second_8)?;
        let val_8 = u64::from_le_bytes(second_8);
        
        let mut len_bytes = [0u8; 4];
        meta_file.read_exact(&mut len_bytes)?;
        let len = u32::from_le_bytes(len_bytes);

        if meta_len == 20 + (len as u64) * 4 {
            (val_8, len)
        } else {
            let len = (val_8 & 0xFFFFFFFF) as u32;
            meta_file.seek(SeekFrom::Start(12))?;
            (1536u64, len)
        }
    } else {
        let mut len_bytes = [0u8; 4];
        meta_file.read_exact(&mut len_bytes)?;
        let len = u32::from_le_bytes(len_bytes);
        (1536u64, len)
    };

    let mut bat = Vec::with_capacity(bat_len as usize);
    for _ in 0..bat_len {
        let mut entry_bytes = [0u8; 4];
        meta_file.read_exact(&mut entry_bytes)?;
        bat.push(u32::from_le_bytes(entry_bytes));
    }

    tracing::info!("🔄 Memulai restore {} ke ukuran {} bytes (Truncate)...", base_path, eof);

    let mut base_file = std::fs::OpenOptions::new().read(true).write(true).open(base_path)?;
    
    // Truncate ke EOF awal
    base_file.set_len(eof)?;

    // Restore BAT ke table_offset yang benar
    base_file.seek(SeekFrom::Start(table_offset))?;
    for &entry in &bat {
        base_file.write_all(&entry.to_be_bytes())?;
    }

    // Tulis ulang footer di posisi EOF - 512 jika file valid
    let mut footer = [0u8; 512];
    base_file.seek(SeekFrom::Start(0))?;
    base_file.read_exact(&mut footer)?;
    if &footer[0..8] == b"conectix" && eof >= 512 {
        base_file.seek(SeekFrom::Start(eof - 512))?;
        base_file.write_all(&footer)?;
    }
    
    base_file.sync_all()?;
    
    tracing::info!("✅ Base image restored successfully (Metadata based restore).");
    Ok(meta_path.to_string())
}

/// Restore base image dari backup TERAKHIR.
pub fn restore_latest_backup(base_path: &str) -> io::Result<String> {
    let backups = list_backups(base_path)?;
    if backups.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("Tidak ada backup untuk {}", base_path),
        ));
    }

    let (latest_idx, latest_path) = backups.last().unwrap().clone();
    let res = restore_from_meta(base_path, &latest_path);
    if res.is_ok() {
        cleanup_backup_files(base_path, latest_idx);
    }
    res
}

/// Restore base image dari backup spesifik (by index).
pub fn restore_backup_by_index(base_path: &str, idx: usize) -> io::Result<String> {
    let backups = list_backups(base_path)?;
    if backups.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("Tidak ada backup untuk {}", base_path),
        ));
    }

    let backup = backups.iter().find(|(i, _)| *i == idx);
    let (_, backup_path) = match backup {
        Some(b) => b,
        None => {
            let available: Vec<String> = backups.iter().map(|(i, _)| i.to_string()).collect();
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("Backup index {} tidak ditemukan. Tersedia: {}", idx, available.join(", ")),
            ));
        }
    };

    let path_clone = backup_path.clone();
    let res = restore_from_meta(base_path, &path_clone);
    if res.is_ok() {
        cleanup_backup_files(base_path, idx);
    }
    res
}
