use super::*;

pub fn get_writeback_files(config: &SharedConfig) -> String {
    let writeback_dirs = &config.read().writeback.writeback_dirs;
    let mut list = Vec::new();
    for dir in writeback_dirs {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let filename = path.file_name().and_then(|f| f.to_str()).unwrap_or_default().to_string();
                if filename.ends_with(".vhd") {
                    let logical_size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    let size = crate::fs_utils::allocated_size(&path).unwrap_or(logical_size);
                    list.push(json!({
                        "name": filename,
                        "size": size,
                        "logical_size": logical_size,
                        "path": path.to_str().unwrap_or_default(),
                    }));
                }
            }
        }
    }
    build_response(200, "OK", "application/json", &json!(list).to_string())
}

pub fn post_writeback_clear(config: &SharedConfig, body: &str) -> String {
    let parsed: Result<serde_json::Value, _> = serde_json::from_str(body);
    match parsed {
        Ok(json_body) => {
            let ip = json_body["ip"].as_str().unwrap_or("");
            if !ip.is_empty() {
                let safe_ip: String = ip.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-' || *c == '_').collect();
                let prefix = format!("{}-", safe_ip);
                let mut removed = 0usize;
                let dirs = config.read().writeback.writeback_dirs.clone();
                for dir in &dirs {
                    if let Ok(entries) = fs::read_dir(dir) {
                        for entry in entries.flatten() {
                            let path = entry.path();
                            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
                            if name.starts_with(&prefix) && name.ends_with(".vhd") {
                                if fs::remove_file(&path).is_ok() { removed += 1; }
                            }
                        }
                    }
                }
                return build_response(200, "OK", "text/plain", &format!("Writeback {} dihapus", removed));
            }
            let file_path_str = json_body["file_path"].as_str().unwrap_or("");
            if file_path_str.is_empty() || file_path_str.contains("..") {
                return build_response(400, "Bad Request", "text/plain", "Invalid file path");
            }
            
            let path = Path::new(file_path_str);
            let is_safe = config.read().writeback.writeback_dirs.iter().any(|dir| {
                path.starts_with(dir)
            });

            if is_safe && path.exists() {
                if let Err(e) = fs::remove_file(path) {
                    build_response(500, "Internal Server Error", "text/plain", &e.to_string())
                } else {
                    build_response(200, "OK", "text/plain", "Writeback cache cleared successfully")
                }
            } else {
                build_response(403, "Forbidden", "text/plain", "Unauthorized cache cleanup path")
            }
        }
        Err(_) => build_response(400, "Bad Request", "text/plain", "Invalid JSON body"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, WritebackConfig};

    #[test]
    fn test_get_writeback_files_reports_allocated_size() {
        let dir = std::env::temp_dir().join(format!("wb_api_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("client.vhd");
        let file = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&path).unwrap();
        crate::fs_utils::mark_sparse(&file).unwrap();
        file.set_len(8 * 1024 * 1024).unwrap();
        crate::fs_utils::file_write_all_at(&file, 0, &vec![0x11u8; 4096]).unwrap();
        file.sync_all().unwrap();
        drop(file);

        let config = Config {
            server: Default::default(),
            gamedisk_target: Default::default(),
            gamedisk: Vec::new(),
            windows: None,
            writeback: WritebackConfig {
                writeback_dirs: vec![dir.to_str().unwrap().to_string()],
                ..Default::default()
            },
            image_manager: None,
            dhcp: None,
            ccboot_cmd: Default::default(),
            image_cache: Default::default(),
            personal_disk: Default::default(),
        };
        let shared = SharedConfig::new(config);
        let response = get_writeback_files(&shared);
        let body = response.split("\r\n\r\n").nth(1).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(body).unwrap();
        let item = &parsed[0];
        let size = item["size"].as_u64().unwrap();
        let logical = item["logical_size"].as_u64().unwrap();
        assert!(size < 256 * 1024, "size={}", size);
        assert!(size >= 4096, "size={}", size);
        assert!(logical >= 8 * 1024 * 1024, "logical={}", logical);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
