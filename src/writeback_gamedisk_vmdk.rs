use crate::backend::Backend;
use crate::vmdk;
use crate::writeback_gamedisk::GameDiskWriteback;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use tracing::info;

const VMDK_GRAIN_SECTORS: u32 = 128;

pub fn vmdk_filename(client_ip: &str, target_name: &str) -> String {
    crate::writeback_gamedisk::gamedisk_vhd_filename(client_ip, target_name).replace(".vhd", ".vmdk")
}

pub fn new_vmdk(
    writeback_dirs: &[String],
    client_ip: &str,
    target_name: &str,
    base: Arc<Backend>,
) -> io::Result<GameDiskWriteback> {
    let filename = vmdk_filename(client_ip, target_name);
    let dir = match crate::writeback_alloc::pick_gamedisk_dir(writeback_dirs, &filename) {
        Some(d) => PathBuf::from(d),
        None => return Err(io::Error::new(io::ErrorKind::NotFound, "writeback_dirs kosong")),
    };
    fs::create_dir_all(&dir)?;
    let file_path = dir.join(&filename);
    if !file_path.exists() {
        let path_str = file_path.to_str().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path tidak valid"))?;
        vmdk::create_sparse(path_str, base.total_size(), VMDK_GRAIN_SECTORS)?;
        info!("Membuat writeback GameDisk VMDK: {}", file_path.display());
    }
    let path_str = file_path.to_str().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path tidak valid"))?;
    let block_size = base.block_size();
    let vendor = base.vendor_id.clone();
    let product = base.product_id.clone();
    let rev = base.product_revision.clone();
    let overlay = Backend::new_vmdk_overlay_with_base(path_str, base, block_size, &vendor, &product, &rev)?;
    Ok(GameDiskWriteback { backend: Arc::new(overlay), file_path, dir })
}
