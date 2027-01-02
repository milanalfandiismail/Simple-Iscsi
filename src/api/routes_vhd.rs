use std::fs;
use std::path::Path;
use serde_json::json;
use crate::config_manager::SharedConfig;
use crate::server_api::build_response;
use std::collections::HashMap;
use crate::writeback_super;
use crate::vhd_merge;

fn is_image_ext(ext: &str) -> bool {
    ext.eq_ignore_ascii_case("vhd") || ext.eq_ignore_ascii_case("vhdx") || ext.eq_ignore_ascii_case("vmdk") || ext.eq_ignore_ascii_case("iso")
}

pub fn get_system_vhds(config: &SharedConfig) -> String {
    let vhd_dir = config.read().windows.as_ref().map(|w| w.vhd_dir.clone()).unwrap_or_default();
    let mut vhds = Vec::new();
    if let Ok(entries) = fs::read_dir(&vhd_dir) {
        for entry in entries.flatten() {
            if let Some(ext) = entry.path().extension().and_then(|e| e.to_str()) {
                if is_image_ext(ext) {
                    if let Some(name) = entry.file_name().to_str() {
                        vhds.push(name.to_string());
                    }
                }
            }
        }
    }
    build_response(200, "OK", "application/json", &json!(vhds).to_string())
}

pub fn post_system_select_vhd() -> String {
    let path = crate::native_picker::pick_file("Pilih File Image (VHD/VMDK/ISO)", &["vhd", "vhdx", "vmdk", "iso"])
        .map(|p| p.to_string_lossy().to_string());

    build_response(
        200,
        "OK",
        "application/json",
        &json!({ "path": path }).to_string(),
    )
}

pub fn get_vhd(config: &SharedConfig) -> String {
    let vhd_dir = config.read().windows.as_ref().map(|w| w.vhd_dir.clone()).unwrap_or_default();
    let mut list = Vec::new();
    if let Ok(entries) = fs::read_dir(&vhd_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()).map_or(false, is_image_ext) {
                let filename = path.file_name().and_then(|f| f.to_str()).unwrap_or_default().to_string();
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                list.push(json!({
                    "name": filename,
                    "size": size,
                }));
            }
        }
    }
    build_response(200, "OK", "application/json", &json!(list).to_string())
}


mod backups;
pub use backups::{get_vhd_backups, post_vhd_restore, post_vhd_merge, get_merge_status};
