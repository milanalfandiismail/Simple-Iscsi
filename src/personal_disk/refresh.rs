use super::junctions::write_rules_file;
use super::mount::VhdMounter;
use super::rules::{folder_rel_path, template_vhd_path};
use crate::config::PersonalDiskConfig;
use std::path::Path;

pub fn write_to_mount(cfg: &PersonalDiskConfig, mount: &Path) -> Result<(), String> {
    for rule in &cfg.rules {
        let rel = folder_rel_path(rule)?;
        std::fs::create_dir_all(mount.join(rel))
            .map_err(|e| format!("gagal membuat folder {}: {}", rule.name, e))?;
    }
    write_rules_file(cfg, mount)
}

pub fn refresh_vhd(cfg: &PersonalDiskConfig, vhd: &Path, mounter: &dyn VhdMounter) -> Result<(), String> {
    let mount = std::env::temp_dir().join(format!("pd_refresh_{}", uuid::Uuid::new_v4()));
    mounter.attach(vhd, &mount)?;
    let result = write_to_mount(cfg, &mount);
    let detach = mounter.detach(vhd);
    let _ = std::fs::remove_dir_all(&mount);
    result.and(detach)
}

pub fn refresh_template(cfg: &PersonalDiskConfig, mounter: &dyn VhdMounter) {
    let template = template_vhd_path(cfg);
    if template.exists() {
        if let Err(e) = refresh_vhd(cfg, &template, mounter) {
            tracing::warn!("Gagal refresh rule template Personal Disk: {}", e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ShaderCacheRule;
    use crate::personal_disk::mount::VhdMounter;
    use std::path::PathBuf;

    struct Noop;
    impl VhdMounter for Noop {
        fn attach(&self, _vhd: &Path, mount: &Path) -> Result<(), String> {
            std::fs::create_dir_all(mount).map_err(|e| e.to_string())
        }
        fn detach(&self, _vhd: &Path) -> Result<(), String> { Ok(()) }
        fn create_and_format(&self, _vhd: &Path, _size: u64, _mount: &Path) -> Result<(), String> { Ok(()) }
    }

    #[test]
    fn refresh_menulis_folder_dan_json() {
        let dir = std::env::temp_dir().join(format!("pd_ref_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let vhd: PathBuf = dir.join("x.vhd");
        std::fs::write(&vhd, b"x").unwrap();
        let mut cfg = PersonalDiskConfig::default();
        cfg.rules = vec![ShaderCacheRule {
            name: "DX".into(),
            source_path: "%LOCALAPPDATA%\\AMD\\DxCache".into(),
            destination: "ShaderCache\\AMD\\DxCache".into(),
        }];
        refresh_vhd(&cfg, &vhd, &Noop).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
