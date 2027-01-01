use super::manager;
use super::rules::{client_vhd_path, sanitize_client_id};
use crate::config::PersonalDiskConfig;
use std::fs;

pub fn delete_client_vhd(cfg: &PersonalDiskConfig, client_id: &str) -> Result<bool, String> {
    let id = sanitize_client_id(client_id);
    let snap = manager::global().snapshot();
    if snap.active.contains_key(&id) || snap.mounted.contains(&id) {
        return Err(format!("Personal Disk '{}' sedang dipakai", client_id));
    }
    let path = client_vhd_path(cfg, client_id);
    match fs::remove_file(&path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("gagal menghapus Personal Disk '{}': {}", path.display(), e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delete_client_vhd_menghapus_file_dan_missing_aman() {
        let dir = std::env::temp_dir().join(format!("pd-cleanup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let cfg = PersonalDiskConfig { dir: dir.to_string_lossy().into_owned(), ..Default::default() };
        let path = client_vhd_path(&cfg, "PC-HAPUS");
        fs::write(&path, b"x").unwrap();
        assert_eq!(delete_client_vhd(&cfg, "PC-HAPUS").unwrap(), true);
        assert!(!path.exists());
        assert_eq!(delete_client_vhd(&cfg, "PC-HAPUS").unwrap(), false);
        let _ = fs::remove_dir_all(&dir);
    }
}
