use crate::backend::Backend;
use crate::config::Config;
use crate::vmdk;
use crate::writeback_imagedisk::ChildVhdResult;
use crate::writeback_super;
use std::path::Path;
use std::sync::Arc;
use tracing::{error, info, warn};

const VMDK_GRAIN_SECTORS: u32 = 128;

fn safe_name(value: &str) -> String {
    value.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' }).collect()
}

fn choose_dir(config: &Config, client_ip: &str, target_suffix: &str) -> String {
    let dirs = &config.writeback.writeback_dirs;
    if dirs.is_empty() {
        let d = config.windows.as_ref().map(|w| w.vhd_dir.clone()).unwrap_or_default();
        return if d.trim().is_empty() { std::env::temp_dir().to_string_lossy().to_string() } else { d };
    }
    let filename = format!("{}-{}.vmdk", safe_name(client_ip), safe_name(target_suffix));
    crate::writeback_alloc::pick_image_dir(dirs, &filename).unwrap_or_else(|| dirs[0].clone())
}

fn ensure_child(base_path: &str, child_path: &str, base_size: u64) -> Result<(), std::io::Error> {
    if Path::new(child_path).exists() {
        if let Ok(b) = vmdk::VmdkBackend::open(child_path) {
            if b.total_size() == base_size && b.parent_path.is_some() {
                return Ok(());
            }
        }
        warn!("Child VMDK tidak valid/ukuran beda, dibuat ulang: {}", child_path);
        let _ = std::fs::remove_file(child_path);
    }
    vmdk::create_differencing(child_path, base_size, VMDK_GRAIN_SECTORS, base_path, base_size)
}

pub fn init_child_vmdk(config: &Config, client_ip: &str, target_suffix: &str, is_super: bool) -> Result<ChildVhdResult, std::io::Error> {
    let base_path = writeback_super::resolve_base_path(config, target_suffix);
    let base = vmdk::VmdkBackend::open_readonly(&base_path)?;
    let base_size = base.total_size();
    drop(base);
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
        let super_path = writeback_super::get_super_path_vmdk(config, target_suffix);
        init_super_vmdk(&base_path, &super_path, base_size)?;
        let backend = Backend::new_vmdk_diff(&super_path, &base_path, block_size, &vendor, &product, &rev)?;
        info!("Super VMDK siap: {}", super_path);
        return Ok(ChildVhdResult { backend: Arc::new(backend), writeback_path: Some(super_path) });
    }
    let dir = choose_dir(config, client_ip, target_suffix);
    std::fs::create_dir_all(&dir)?;
    let child_path = Path::new(&dir).join(format!("{}-{}.vmdk", safe_name(client_ip), safe_name(target_suffix)));
    let child_str = child_path.to_string_lossy().to_string();
    ensure_child(&base_path, &child_str, base_size).map_err(|e| { error!("Gagal menyiapkan child VMDK {}: {}", child_str, e); e })?;
    let image_cache = crate::cache::image::global_image_cache().get(target_suffix);
    let backend = Backend::new_vmdk_diff_with_image_cache(&child_str, &base_path, block_size, &vendor, &product, &rev, image_cache)?;
    info!("ImageDisk writeback VMDK: {} (base: {})", child_str, base_path);
    Ok(ChildVhdResult { backend: Arc::new(backend), writeback_path: Some(child_str) })
}

pub fn init_super_vmdk(base_path: &str, super_path: &str, base_size: u64) -> Result<bool, std::io::Error> {
    if Path::new(super_path).exists() {
        info!("Super VMDK sudah ada: {}", super_path);
        return Ok(false);
    }
    if let Some(parent) = Path::new(super_path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    vmdk::create_differencing(super_path, base_size, VMDK_GRAIN_SECTORS, base_path, base_size)?;
    info!("Super VMDK dibuat: {} (differencing dari {})", super_path, base_path);
    Ok(true)
}
