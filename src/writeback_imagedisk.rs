//! Writeback ImageDisk: child VHD persisten per client (base VHD tetap read-only).
use crate::backend::Backend;
use crate::config::Config;
use crate::read_ahead::ReadAheadCache;
use crate::writeback_super;
use crate::vhd::VhdBackend;
use dashmap::DashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Arc, OnceLock};
use tracing::{error, info, warn};

pub static IMAGE_CACHE_REGISTRY: OnceLock<DashMap<String, Arc<ReadAheadCache>>> = OnceLock::new();

pub fn get_image_cache_registry() -> &'static DashMap<String, Arc<ReadAheadCache>> {
    IMAGE_CACHE_REGISTRY.get_or_init(DashMap::new)
}

pub fn get_or_create_image_cache(base_path: &str, ram_cache_mb: u64) -> Option<Arc<ReadAheadCache>> {
    if ram_cache_mb == 0 { return None; }
    let key = Path::new(base_path).canonicalize()
        .map(|p| p.to_string_lossy().to_lowercase())
        .unwrap_or_else(|_| base_path.to_lowercase());
    let registry = get_image_cache_registry();
    if let Some(existing) = registry.get(&key) { return Some(Arc::clone(&existing)); }
    let new_cache = ReadAheadCache::new_mb(ram_cache_mb, 256 * 1024)?;
    let arc_cache = Arc::new(new_cache);
    registry.insert(key, Arc::clone(&arc_cache));
    Some(arc_cache)
}

pub struct ChildVhdResult {
    pub backend: Arc<Backend>,
    pub writeback_path: Option<String>,
}

fn safe_name(value: &str) -> String {
    value.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' }).collect()
}

fn choose_dir(config: &Config, client_ip: &str) -> String {
    let dirs = &config.writeback.writeback_dirs;
    if dirs.is_empty() {
        let d = config.windows.as_ref().map(|w| w.vhd_dir.clone()).unwrap_or_default();
        return if d.trim().is_empty() { std::env::temp_dir().to_string_lossy().to_string() } else { d };
    }
    let last = client_ip.rsplit('.').next().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    dirs[last % dirs.len()].clone()
}

fn footer_info(path: &str) -> Result<(u32, u64), std::io::Error> {
    let mut file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    if len < 512 { return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "VHD terlalu kecil")); }
    file.seek(SeekFrom::End(-512))?;
    let mut footer = [0u8; 512];
    file.read_exact(&mut footer)?;
    if &footer[0..8] != b"conectix" {
        file.seek(SeekFrom::Start(0))?;
        file.read_exact(&mut footer)?;
    }
    if &footer[0..8] != b"conectix" { return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "footer VHD tidak valid")); }
    let disk_type = u32::from_be_bytes(footer[60..64].try_into().unwrap());
    let size = u64::from_be_bytes(footer[48..56].try_into().unwrap());
    Ok((disk_type, size))
}

fn ensure_child(base_path: &str, child_path: &str) -> Result<(), std::io::Error> {
    let (_, base_size) = footer_info(base_path)?;
    if Path::new(child_path).exists() {
        let valid = footer_info(child_path).map(|(t, s)| t == 4 && s == base_size).unwrap_or(false);
        if valid { return Ok(()); }
        warn!("Child VHD tidak valid/ukuran beda, dibuat ulang: {}", child_path);
        let _ = std::fs::remove_file(child_path);
    }
    VhdBackend::create_differencing(base_path, child_path)
}

pub fn init_child_vhd(config: &Config, client_ip: &str, target_suffix: &str, is_super: bool) -> Result<ChildVhdResult, std::io::Error> {
    let base_path = writeback_super::resolve_base_path(config, target_suffix);
    let is_ccboot = crate::config::load_clients("clients.toml")
        .map(|c| c.values().any(|x| x.ip == client_ip && x.driver == crate::config::BootDriver::Ccboot))
        .unwrap_or(false);
    let (vendor, product, rev) = if is_ccboot {
        ("CCBoot".to_string(), "Modified".to_string(), "1.00".to_string())
    } else {
        let win = config.windows.as_ref();
        (
            win.map(|w| w.vendor_id.clone()).unwrap_or_else(|| "RUSTISCS".to_string()),
            win.map(|w| w.product_id.clone()).unwrap_or_else(|| "Virtual Disk".to_string()),
            win.map(|w| w.product_revision.clone()).unwrap_or_else(|| "1.00".to_string()),
        )
    };
    let block_size = config.windows.as_ref().unwrap().block_size;
    if is_super {
        let super_path = writeback_super::get_super_path(config, target_suffix);
        writeback_super::init_super_vhd(&base_path, &super_path)?;
        let backend = Backend::new_vhd_diff_with_shared_cache(&super_path, &base_path, block_size, &vendor, &product, &rev, None)?;
        info!("Super VHD siap: {}", super_path);
        return Ok(ChildVhdResult { backend: Arc::new(backend), writeback_path: Some(super_path) });
    }
    let dir = choose_dir(config, client_ip);
    std::fs::create_dir_all(&dir)?;
    let child_path = Path::new(&dir).join(format!("{}-{}.vhd", safe_name(client_ip), safe_name(target_suffix)));
    let child_str = child_path.to_string_lossy().to_string();
    ensure_child(&base_path, &child_str).map_err(|e| { error!("Gagal menyiapkan child VHD {}: {}", child_str, e); e })?;
    let backend = Backend::new_vhd_diff_with_shared_cache(&child_str, &base_path, block_size, &vendor, &product, &rev, None)?;
    info!("ImageDisk writeback VHD: {} (base: {})", child_str, base_path);
    Ok(ChildVhdResult { backend: Arc::new(backend), writeback_path: Some(child_str) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_base(path: &Path) {
        VhdBackend::create_dynamic(path.to_str().unwrap(), 8 * 1024 * 1024, 2 * 1024 * 1024).unwrap();
    }

    #[test]
    fn child_vhd_persistent_dan_identitas_ccboot() {
        let dir = std::env::temp_dir().join(format!("img_vhd_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let base = dir.join("base.vhd");
        make_base(&base);
        let mut config = Config::default();
        config.writeback.writeback_dirs = vec![dir.to_string_lossy().to_string()];
        config.windows = Some(crate::config::WindowsConfig {
            target_iqn_prefix: "iqn.win:".into(), vhd_dir: dir.to_string_lossy().to_string(), block_size: 512,
            vendor_id: "NATIVE".into(), product_id: "NativeDisk".into(), product_revision: "1.00".into(),
            discovery: false, super_client_ip: "".into(), super_client_action: "".into(), ram_cache_mb: Some(0), client_cache_enabled: false,
        });
        let mut map = std::collections::HashMap::new();
        map.insert("w11".to_string(), base.to_string_lossy().to_string());
        config.image_manager = Some(map);
        let res = init_child_vhd(&config, "192.168.180.16", "w11", false).unwrap();
        let path = res.writeback_path.clone().unwrap();
        let mut data = vec![0u8; 512];
        data[0] = 0xAB;
        res.backend.write_blocks(0, 1, &data).unwrap();
        res.backend.sync().unwrap();
        drop(res);
        let res2 = init_child_vhd(&config, "192.168.180.16", "w11", false).unwrap();
        assert_eq!(res2.writeback_path.as_deref(), Some(path.as_str()));
        let mut got = vec![0u8; 512];
        res2.backend.read_blocks(0, 1, &mut got).unwrap();
        assert_eq!(got[0], 0xAB);
        let res3 = init_child_vhd(&config, "192.168.180.17", "w11", false).unwrap();
        assert_ne!(res3.writeback_path, res2.writeback_path);
        assert!(res3.writeback_path.unwrap().ends_with("192.168.180.17-w11.vhd"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
