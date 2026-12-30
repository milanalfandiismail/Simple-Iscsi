use std::collections::HashSet;

use tracing::warn;

use crate::config::WindowsConfig;

pub fn is_super_client(windows: Option<&WindowsConfig>, client_ip: &str) -> bool {
    windows.map_or(false, |w| {
        let ip = w.super_client_ip.trim();
        !ip.is_empty() && ip == client_ip
    })
}

pub fn is_super_vhd_path(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with("_super.vhd")
}

pub fn collect_cleanup_paths(
    is_super: bool,
    is_imagedisk: bool,
    image_writeback_path: Option<&str>,
    gamedisk_writeback_paths: &[String],
) -> Vec<String> {
    if is_super {
        return Vec::new();
    }
    let mut seen = HashSet::new();
    let mut paths = Vec::new();
    let mut push = |path: &str| {
        if !is_super_vhd_path(path) && seen.insert(path.to_string()) {
            paths.push(path.to_string());
        }
    };
    for path in gamedisk_writeback_paths {
        push(path);
    }
    if is_imagedisk {
        if let Some(path) = image_writeback_path {
            push(path);
        }
    }
    paths
}

pub fn remove_writeback_files(paths: &[String]) {
    for path in paths {
        if is_super_vhd_path(path) {
            continue;
        }
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => warn!("Gagal hapus writeback {}: {}", path, e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::WindowsConfig;

    fn windows(super_ip: &str) -> WindowsConfig {
        WindowsConfig {
            target_iqn_prefix: "iqn.win:".into(),
            vhd_dir: ".".into(),
            block_size: 512,
            vendor_id: "NATIVE".into(),
            product_id: "Disk".into(),
            product_revision: "1.00".into(),
            discovery: false,
            super_client_ip: super_ip.into(),
            super_client_action: if super_ip.is_empty() { "".into() } else { "enable".into() },
            client_cache_enabled: false,
        }
    }

    #[test]
    fn super_client_ip_matches_only_configured_ip() {
        let win = windows("10.0.0.5");
        assert!(is_super_client(Some(&win), "10.0.0.5"));
        assert!(!is_super_client(Some(&win), "10.0.0.6"));
        assert!(!is_super_client(Some(&windows("")), "10.0.0.5"));
        assert!(!is_super_client(None, "10.0.0.5"));
    }

    #[test]
    fn superclient_preserves_all_writeback_paths() {
        let game = vec!["C:\\wb\\10.0.0.5-G.vhd".to_string()];
        let paths = collect_cleanup_paths(true, true, Some("C:\\wb\\10.0.0.5-w11_super.vhd"), &game);
        assert!(paths.is_empty());
    }

    #[test]
    fn normal_client_collects_gamedisk_and_image_child_paths() {
        let game = vec![
            "C:\\wb\\10.0.0.6-G.vhd".to_string(),
            "C:\\wb\\10.0.0.6-G-lun1.vhd".to_string(),
        ];
        let paths = collect_cleanup_paths(false, true, Some("C:\\wb\\10.0.0.6-w11.vhd"), &game);
        assert_eq!(paths, vec![
            "C:\\wb\\10.0.0.6-G.vhd".to_string(),
            "C:\\wb\\10.0.0.6-G-lun1.vhd".to_string(),
            "C:\\wb\\10.0.0.6-w11.vhd".to_string(),
        ]);
    }

    #[test]
    fn super_vhd_path_is_never_collected() {
        assert!(is_super_vhd_path("C:\\wb\\Windows_super.vhd"));
        assert!(!is_super_vhd_path("C:\\wb\\10.0.0.6-G.vhd"));
        let paths = collect_cleanup_paths(false, true, Some("C:\\wb\\Windows_super.vhd"), &[]);
        assert!(paths.is_empty());
    }

    #[test]
    fn remove_writeback_files_deletes_existing_and_ignores_missing() {
        let dir = std::env::temp_dir().join(format!("wb_cleanup_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let existing = dir.join("10.0.0.7-G.vhd");
        std::fs::write(&existing, b"vhd").unwrap();
        let missing = dir.join("10.0.0.7-w11.vhd");
        remove_writeback_files(&[existing.to_string_lossy().to_string(), missing.to_string_lossy().to_string()]);
        assert!(!existing.exists());
        assert!(!missing.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
