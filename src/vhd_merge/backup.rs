use super::*;

/// Backup base image sebelum merge.
/// Alih-alih mengkopi 21GB base image, kita simpan:
/// 1. Copy dari super VHD (sebagai backup dari perubahan).
/// 2. File .meta yang berisi original EOF size, table_offset, dan original BAT dari base image.
pub fn backup_before_merge(base_path: &str, super_path: &str) -> io::Result<String> {
    let path = Path::new(base_path);
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("backup");

    // Cari nomor backup yang available
    let mut idx = 1;
    let (backup_vhd, backup_meta) = loop {
        let vhd_name = format!("{}_backup{}.vhd", stem, idx);
        let meta_name = format!("{}_backup{}.meta", stem, idx);
        let vhd_path = dir.join(&vhd_name);
        let meta_path = dir.join(&meta_name);
        
        if !vhd_path.exists() && !meta_path.exists() {
            break (vhd_path, meta_path);
        }
        idx += 1;
    };

    // 1. Dapatkan metadata base image
    let mut base_file = std::fs::OpenOptions::new().read(true).open(base_path)?;
    let eof = base_file.seek(SeekFrom::End(0))?;
    
    // Baca BAT dan table_offset dari base image
    let base_vhd = VhdBackend::open(base_file)?;
    let table_offset = base_vhd.table_offset;
    let bat = &base_vhd.bat;

    // 2. Simpan ke file .meta
    let mut meta_file = std::fs::File::create(&backup_meta)?;
    // Format meta:
    // [8 bytes: EOF u64 le]
    // [8 bytes: Table Offset u64 le]
    // [4 bytes: BAT len u32 le]
    // [N*4 bytes: BAT entries u32 le]
    meta_file.write_all(&eof.to_le_bytes())?;
    meta_file.write_all(&table_offset.to_le_bytes())?;
    meta_file.write_all(&(bat.len() as u32).to_le_bytes())?;
    for &entry in bat {
        meta_file.write_all(&entry.to_le_bytes())?;
    }
    meta_file.sync_all()?;

    // 3. Copy super VHD sebagai referensi backup (1-2GB)
    if Path::new(super_path).exists() {
        std::fs::copy(super_path, &backup_vhd)?;
    }

    let path_str = backup_meta.to_string_lossy().to_string();
    tracing::info!("📦 Metadata Backup created: {} (Restore point ke EOF {})", path_str, eof);
    if backup_vhd.exists() {
        tracing::info!("📦 Super VHD Backup copied: {} ({} bytes)", backup_vhd.display(), std::fs::metadata(&backup_vhd).map(|m| m.len()).unwrap_or(0));
    }

    Ok(path_str)
}

/// List semua backup yang tersedia untuk base path.
/// Return: Vec<(index, full_path)>
pub fn list_backups(base_path: &str) -> io::Result<Vec<(usize, String)>> {
    let path = Path::new(base_path);
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("backup");

    let mut backups = Vec::new();

    if !dir.exists() {
        return Ok(backups);
    }

    for entry in std::fs::read_dir(dir).map_err(|e| io::Error::new(io::ErrorKind::Other, e))? {
        let entry = entry.map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
        let name = entry.file_name().to_string_lossy().to_string();

        // Cek pattern: {stem}_backup{N}.meta (bukan .vhd karena restore menggunakan .meta)
        let prefix = format!("{}_backup", stem);
        if name.starts_with(&prefix) && name.ends_with(".meta") {
            let num_part = &name[prefix.len()..name.len() - 5]; // hapus "_backup" dan ".meta"
            if let Ok(idx) = num_part.parse::<usize>() {
                backups.push((idx, entry.path().to_string_lossy().to_string()));
            }
        }
    }

    // Sort by index
    backups.sort_by_key(|(idx, _)| *idx);

    Ok(backups)
}

/// Hapus file snapshot (.meta dan .vhd) untuk index tertentu dan index di atasnya
pub fn cleanup_backup_files(base_path: &str, from_idx: usize) {
    let path = Path::new(base_path);
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("backup");

    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let file_name = entry.file_name().to_string_lossy().to_string();
            let prefix = format!("{}_backup", stem);
            if file_name.starts_with(&prefix) && (file_name.ends_with(".meta") || file_name.ends_with(".vhd")) {
                let without_ext = if file_name.ends_with(".meta") {
                    &file_name[prefix.len()..file_name.len() - 5]
                } else {
                    &file_name[prefix.len()..file_name.len() - 4]
                };
                if let Ok(i) = without_ext.parse::<usize>() {
                    if i >= from_idx {
                        let _ = std::fs::remove_file(entry.path());
                        tracing::info!("🗑️ Snapshot backup file dibersihkan setelah revert: {}", entry.path().display());
                    }
                }
            }
        }
    }
}
