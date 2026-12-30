use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tracing::info;

use crate::backend::Backend;
use crate::vhd::VhdBackend;

const VHD_BLOCK_SIZE: u32 = 2 * 1024 * 1024;

pub struct GameDiskWriteback {
    pub backend: Arc<Backend>,
    pub file_path: PathBuf,
    pub dir: PathBuf,
}

fn safe_name(value: &str) -> String {
    value
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' })
        .collect()
}

pub fn pick_writeback_dir(writeback_dirs: &[String], client_ip: &str) -> io::Result<PathBuf> {
    if writeback_dirs.is_empty() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "writeback_dirs kosong"));
    }
    let last = client_ip.rsplit('.').next().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let idx = last % writeback_dirs.len();
    Ok(PathBuf::from(&writeback_dirs[idx]))
}

pub fn gamedisk_vhd_filename(client_ip: &str, target_name: &str) -> String {
    let suffix = if target_name.ends_with("lun0") {
        String::new()
    } else {
        format!("-{}", safe_name(target_name))
    };
    format!("{}-G{}.vhd", safe_name(client_ip), suffix)
}

impl GameDiskWriteback {
    pub fn new(
        writeback_dirs: &[String],
        client_ip: &str,
        target_name: &str,
        base: Arc<Backend>,
        _writeback_cache_gb: u64,
        _is_super: bool,
        _max_write_speed_mbps: u64,
    ) -> io::Result<Self> {
        let dir = pick_writeback_dir(writeback_dirs, client_ip)?;
        fs::create_dir_all(&dir)?;
        let file_path = dir.join(gamedisk_vhd_filename(client_ip, target_name));
        if !file_path.exists() {
            let path_str = file_path.to_str().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path tidak valid"))?;
            VhdBackend::create_dynamic(path_str, base.total_size(), VHD_BLOCK_SIZE)?;
            info!("Membuat writeback GameDisk VHD: {}", file_path.display());
        }
        let path_str = file_path.to_str().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path tidak valid"))?;
        let block_size = base.block_size();
        let vendor = base.vendor_id.clone();
        let product = base.product_id.clone();
        let rev = base.product_revision.clone();
        let overlay = Backend::new_vhd_overlay_with_base(
            path_str,
            base,
            block_size,
            &vendor,
            &product,
            &rev,
            None,
        )?;
        Ok(Self {
            backend: Arc::new(overlay),
            file_path,
            dir,
        })
    }

    pub fn backend(&self) -> Arc<Backend> {
        self.backend.clone()
    }

    pub fn file_path(&self) -> &Path {
        &self.file_path
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gamedisk_filename_matches_ccboot_style() {
        assert_eq!(gamedisk_vhd_filename("192.168.180.16", "gamedisk_lun0"), "192.168.180.16-G.vhd");
        assert_eq!(gamedisk_vhd_filename("192.168.180.16", "gamedisk_lun1"), "192.168.180.16-G-gamedisk_lun1.vhd");
    }

    #[test]
    fn gamedisk_overlay_persists_without_bin() {
        let dir = std::env::temp_dir().join(format!("gd_vhd_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let base_path = dir.join("base.vhd");
        VhdBackend::create_dynamic(base_path.to_str().unwrap(), 8 * 1024 * 1024, VHD_BLOCK_SIZE).unwrap();
        let base = Arc::new(Backend::new_vhd_with_shared_cache(base_path.to_str().unwrap(), 512, "Base", "Disk", "1.0", None).unwrap());
        let dirs = vec![dir.to_str().unwrap().to_string()];
        let wb = GameDiskWriteback::new(&dirs, "192.168.180.16", "gamedisk_lun0", base, 0, false, 0).unwrap();
        let mut written = vec![0u8; 512];
        written[0] = 0xBB;
        wb.backend().write_blocks(8, 1, &written).unwrap();
        drop(wb);
        assert!(!dir.join("x.bin").exists());
        assert!(!fs::read_dir(&dir).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().ends_with(".bin")));
        let base2 = Arc::new(Backend::new_vhd_with_shared_cache(base_path.to_str().unwrap(), 512, "Base", "Disk", "1.0", None).unwrap());
        let wb2 = GameDiskWriteback::new(&dirs, "192.168.180.16", "gamedisk_lun0", base2, 0, false, 0).unwrap();
        let mut got = vec![0u8; 512];
        wb2.backend().read_blocks(0, 1, &mut got).unwrap();
        assert_eq!(got[0], 0x00);
        wb2.backend().read_blocks(8, 1, &mut got).unwrap();
        assert_eq!(got[0], 0xBB);
        let _ = fs::remove_dir_all(&dir);
    }
}
