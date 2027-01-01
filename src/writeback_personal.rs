use crate::backend::Backend;
use crate::config::Config;
use crate::vhd::VhdBackend;
use crate::writeback_imagedisk::ChildVhdResult;
use std::path::Path;
use std::sync::Arc;

fn safe_name(value: &str) -> String {
    value.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' }).collect()
}

fn choose_dir(config: &Config, client_ip: &str, target_suffix: &str) -> String {
    let dirs = &config.writeback.writeback_dirs;
    if dirs.is_empty() {
        let d = config.windows.as_ref().map(|w| w.vhd_dir.clone()).unwrap_or_default();
        return if d.trim().is_empty() { std::env::temp_dir().to_string_lossy().to_string() } else { d };
    }
    let filename = format!("{}-{}.vhd", safe_name(client_ip), safe_name(target_suffix));
    crate::writeback_alloc::pick_image_dir(dirs, &filename).unwrap_or_else(|| dirs[0].clone())
}

fn identity(config: &Config, client_ip: &str) -> (String, String, String) {
    let is_ccboot = crate::config::load_clients("clients.toml")
        .map(|c| c.values().any(|x| x.ip == client_ip && x.driver == crate::config::BootDriver::Ccboot))
        .unwrap_or(false);
    if is_ccboot {
        ("CCBoot".into(), "Modified".into(), "1.00".into())
    } else {
        let win = config.windows.as_ref();
        (
            win.map(|w| w.vendor_id.clone()).unwrap_or_else(|| "RUSTISCS".into()),
            win.map(|w| w.product_id.clone()).unwrap_or_else(|| "Virtual Disk".into()),
            win.map(|w| w.product_revision.clone()).unwrap_or_else(|| "1.00".into()),
        )
    }
}

pub(crate) fn open_child_overlay(
    child_path: &str,
    parent_path: &str,
    writeback_path: &str,
    block_size: u64,
    vendor: &str,
    product: &str,
    rev: &str,
) -> std::io::Result<Arc<Backend>> {
    let child = Arc::new(Backend::new_vhd_diff(child_path, parent_path, block_size, vendor, product, rev)?);
    if let Some(parent) = Path::new(writeback_path).parent() {
        std::fs::create_dir_all(parent)?;
    }
    let _ = std::fs::remove_file(writeback_path);
    VhdBackend::create_dynamic(writeback_path, child.total_size(), 2 * 1024 * 1024)?;
    let overlay = Backend::new_vhd_overlay_with_base(writeback_path, child, block_size, vendor, product, rev)?;
    Ok(Arc::new(overlay))
}

pub fn init_personal_child_vhd(
    config: &Config,
    client_ip: &str,
    target_suffix: &str,
    child_path: &str,
) -> Result<ChildVhdResult, std::io::Error> {
    let parent_path = crate::writeback_super::resolve_base_path(config, target_suffix);
    let block_size = config.windows.as_ref().map(|w| w.block_size).unwrap_or(512);
    let (vendor, product, rev) = identity(config, client_ip);
    let dir = choose_dir(config, client_ip, target_suffix);
    std::fs::create_dir_all(&dir)?;
    let writeback_path = Path::new(&dir)
        .join(format!("{}-{}.vhd", safe_name(client_ip), safe_name(target_suffix)))
        .to_string_lossy().to_string();
    let backend = open_child_overlay(child_path, &parent_path, &writeback_path, block_size, &vendor, &product, &rev)?;
    Ok(ChildVhdResult { backend, writeback_path: Some(writeback_path) })
}

#[cfg(test)]
#[path = "writeback_personal_tests.rs"]
mod tests;
