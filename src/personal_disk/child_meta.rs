use crate::config::{Config, ShaderCacheRule};
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct ChildMeta {
    pub version: u32,
    pub parent_path: String,
    pub parent_size: u64,
    pub parent_mtime_ms: u64,
    pub rules: Vec<ShaderCacheRule>,
}

pub fn child_vhd_path(config: &Config, image_key: &str) -> String {
    let base = crate::writeback_super::resolve_base_path(config, image_key);
    let p = Path::new(&base);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or(image_key);
    p.with_file_name(format!("{}_personal.vhd", stem)).to_string_lossy().to_string()
}

pub fn child_meta_path(child_path: &str) -> String {
    format!("{}.json", child_path)
}

fn footer_info(path: &str) -> Result<(u32, u64), String> {
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let len = file.metadata().map_err(|e| e.to_string())?.len();
    if len < 512 { return Err("VHD terlalu kecil".into()); }
    file.seek(SeekFrom::Start(len - 512)).map_err(|e| e.to_string())?;
    let mut footer = [0u8; 512];
    file.read_exact(&mut footer).map_err(|e| e.to_string())?;
    if &footer[0..8] != b"conectix" { return Err("footer VHD tidak valid".into()); }
    let disk_type = u32::from_be_bytes(footer[60..64].try_into().unwrap());
    let size = u64::from_be_bytes(footer[48..56].try_into().unwrap());
    Ok((disk_type, size))
}

fn parent_meta(path: &str) -> Result<(u64, u64), String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    let mtime = meta.modified().map_err(|e| e.to_string())?
        .duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let size = footer_info(path)?.1;
    Ok((size, mtime))
}

pub fn desired_meta(config: &Config, image_key: &str) -> Result<ChildMeta, String> {
    let parent_path = crate::writeback_super::resolve_base_path(config, image_key);
    let (parent_size, parent_mtime_ms) = parent_meta(&parent_path)?;
    Ok(ChildMeta { version: 1, parent_path, parent_size, parent_mtime_ms, rules: config.personal_disk.rules.clone() })
}

pub fn child_valid(config: &Config, image_key: &str, child: &str) -> bool {
    let Ok(meta) = desired_meta(config, image_key) else { return false; };
    let Ok(raw) = std::fs::read_to_string(child_meta_path(child)) else { return false; };
    let Ok(old) = serde_json::from_str::<ChildMeta>(&raw) else { return false; };
    if old != meta || !Path::new(child).exists() { return false; }
    footer_info(child).map(|(t, s)| t == 4 && s == meta.parent_size).unwrap_or(false)
}

