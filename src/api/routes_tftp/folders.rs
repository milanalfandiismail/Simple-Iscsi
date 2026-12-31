use super::*;

pub fn get_tftp_folders(config: &SharedConfig) -> String {
    let tftp_dir = config.read().dhcp.as_ref().map(|d| d.tftp_dir.clone()).unwrap_or_default();
    let mut folders = Vec::new();
    if !tftp_dir.is_empty() {
        if let Ok(entries) = fs::read_dir(&tftp_dir) {
            for entry in entries.flatten() {
                if let Ok(file_type) = entry.file_type() {
                    if file_type.is_dir() {
                        if let Some(name) = entry.file_name().to_str() {
                            folders.push(name.to_string());
                        }
                    }
                }
            }
        }
    }
    build_response(200, "OK", "application/json", &json!(folders).to_string())
}

pub fn post_tftp_folders_create(config: &SharedConfig, body: &str) -> String {
    let Ok(json_val) = serde_json::from_str::<serde_json::Value>(body) else {
        return build_response(400, "Error", "application/json", r#"{"error":"Invalid JSON"}"#);
    };
    let Some(name) = json_val["name"]
        .as_str()
        .or_else(|| json_val["folder_name"].as_str())
    else {
        return build_response(400, "Error", "application/json", r#"{"error":"Missing name"}"#);
    };
    if name.trim().is_empty() || Path::new(name).is_absolute() || name.contains("..") {
        return build_response(400, "Error", "application/json", r#"{"error":"Invalid folder name"}"#);
    }
    let Some(root) = tftp_root(config) else {
        return build_response(400, "Error", "application/json", r#"{"error":"TFTP Dir not configured"}"#);
    };
    let path = root.join(name);
    if let Err(e) = fs::create_dir_all(&path) {
        build_response(500, "Error", "application/json", &json!({"error": e.to_string()}).to_string())
    } else {
        build_response(200, "OK", "application/json", r#"{"success":true}"#)
    }
}

pub fn post_tftp_folders_delete(config: &SharedConfig, body: &str) -> String {
    let Ok(json_val) = serde_json::from_str::<serde_json::Value>(body) else {
        return build_response(400, "Error", "application/json", r#"{"error":"Invalid JSON"}"#);
    };
    let Some(name) = json_val["name"]
        .as_str()
        .or_else(|| json_val["folder_name"].as_str())
    else {
        return build_response(400, "Error", "application/json", r#"{"error":"Missing name"}"#);
    };
    if name.trim().is_empty() || Path::new(name).is_absolute() || name.contains("..") {
        return build_response(400, "Error", "application/json", r#"{"error":"Invalid folder name"}"#);
    }
    let Some(root) = tftp_root(config) else {
        return build_response(400, "Error", "application/json", r#"{"error":"TFTP Dir not configured"}"#);
    };
    let path = root.join(name);
    let Ok(path) = path.canonicalize() else {
        return build_response(404, "Not Found", "application/json", r#"{"error":"Folder not found"}"#);
    };
    if !path.starts_with(&root) || path == root {
        return build_response(400, "Error", "application/json", r#"{"error":"Folder harus di dalam TFTP root"}"#);
    }
    if let Err(e) = fs::remove_dir_all(&path) {
        build_response(500, "Error", "application/json", &json!({"error": e.to_string()}).to_string())
    } else {
        build_response(200, "OK", "application/json", r#"{"success":true}"#)
    }
}

