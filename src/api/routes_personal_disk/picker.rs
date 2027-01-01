use std::path::{Path, PathBuf};
use serde_json::json;
use crate::config_manager::SharedConfig;
use crate::server_api::build_response;

fn response(body: String) -> String {
    build_response(200, "OK", "application/json", &body)
}

fn pick_dir_start(current: &str) -> PathBuf {
    let path = PathBuf::from(current);
    if path.is_absolute() && path.exists() {
        return path;
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn display_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{}", rest);
    }
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_string()
}

fn picked_dir_payload(status: &str, path: Option<&str>) -> String {
    match path {
        Some(path) => json!({"status": status, "path": path}).to_string(),
        None => json!({"status": status}).to_string(),
    }
}

pub(super) fn handle_pick_dir(config: &SharedConfig) -> String {
    let current = config.read().personal_disk.dir.clone();
    let start = pick_dir_start(&current);
    let picked = crate::native_picker::pick_folder("Pilih folder penyimpanan Personal Disk", &start);
    let Some(picked) = picked else {
        return response(picked_dir_payload("cancelled", None));
    };
    let resolved = std::fs::canonicalize(&picked).unwrap_or(picked);
    let shown = display_path(&resolved);
    response(picked_dir_payload("ok", Some(&shown)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_dir_start_memakai_folder_absolut_yang_ada_atau_cwd() {
        let cwd = std::env::current_dir().unwrap();
        assert_eq!(pick_dir_start(&cwd.to_string_lossy()), cwd);
        assert_eq!(pick_dir_start(""), std::env::current_dir().unwrap());
        assert_eq!(pick_dir_start("tidak_ada_folder_xyz"), std::env::current_dir().unwrap());
    }

    #[test]
    fn picked_dir_payload_ok_dan_cancelled() {
        let ok: serde_json::Value = serde_json::from_str(&picked_dir_payload("ok", Some(r"D:\Personal Disk"))).unwrap();
        assert_eq!(ok["status"], "ok");
        assert_eq!(ok["path"], r"D:\Personal Disk");
        let cancelled: serde_json::Value = serde_json::from_str(&picked_dir_payload("cancelled", None)).unwrap();
        assert_eq!(cancelled["status"], "cancelled");
        assert!(cancelled.get("path").is_none());
    }

    #[test]
    fn display_path_membuang_prefix_verbatim() {
        assert_eq!(display_path(Path::new(r"\\?\D:\Cache")), r"D:\Cache");
        assert_eq!(display_path(Path::new(r"\\?\UNC\server\share")), r"\\server\share");
    }
}
