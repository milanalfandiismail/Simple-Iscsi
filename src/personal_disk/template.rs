use super::mount::VhdMounter;
use super::rules::{client_vhd_path, folder_rel_path, template_vhd_path};
use crate::config::PersonalDiskConfig;
use std::path::{Path, PathBuf};

pub fn ensure_template(cfg: &PersonalDiskConfig, mounter: &dyn VhdMounter) -> Result<bool, String> {
    let template = template_vhd_path(cfg);
    if template.exists() {
        return Ok(false);
    }
    std::fs::create_dir_all(&cfg.dir).map_err(|e| format!("gagal membuat folder personal disk: {}", e))?;
    let mount = std::env::temp_dir().join(format!("pd_mount_template_{}", uuid::Uuid::new_v4()));
    let result = build_template(cfg, &template, &mount, mounter);
    let _ = std::fs::remove_dir_all(&mount);
    if result.is_err() {
        let _ = std::fs::remove_file(&template);
    }
    result.map(|_| true)
}

fn build_template(
    cfg: &PersonalDiskConfig,
    template: &Path,
    mount: &Path,
    mounter: &dyn VhdMounter,
) -> Result<(), String> {
    let created = mounter.create_and_format(template, cfg.size_gb, mount);
    if let Err(e) = created {
        let _ = mounter.detach(template);
        return Err(e);
    }
    let mut build = Ok(());
    for rule in &cfg.rules {
        let rel = match folder_rel_path(rule) {
            Ok(v) => v,
            Err(e) => {
                build = Err(e);
                break;
            }
        };
        if let Err(e) = std::fs::create_dir_all(mount.join(rel)) {
            build = Err(format!("gagal membuat folder rule: {}", e));
            break;
        }
    }
    let detached = mounter.detach(template);
    build.and(detached)
}

pub fn ensure_client_vhd(
    cfg: &PersonalDiskConfig,
    client_id: &str,
    _mounter: &dyn VhdMounter,
) -> Result<PathBuf, String> {
    let template = template_vhd_path(cfg);
    if !template.exists() {
        return Err("Template Personal Disk belum dibuat".into());
    }
    let path = client_vhd_path(cfg, client_id);
    if path.exists() {
        return Ok(path);
    }
    std::fs::create_dir_all(&cfg.dir).map_err(|e| format!("gagal membuat folder personal disk: {}", e))?;
    std::fs::copy(&template, &path).map_err(|e| format!("gagal clone template personal disk: {}", e))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ShaderCacheRule;
    use std::sync::Mutex;

    #[derive(Default)]
    struct FakeMounter {
        created: Mutex<Vec<PathBuf>>,
        attached: Mutex<Vec<PathBuf>>,
        detached: Mutex<Vec<PathBuf>>,
    }

    impl VhdMounter for FakeMounter {
        fn attach(&self, vhd: &Path, mount: &Path) -> Result<(), String> {
            std::fs::create_dir_all(mount).unwrap();
            self.attached.lock().unwrap().push(vhd.to_path_buf());
            Ok(())
        }

        fn detach(&self, vhd: &Path) -> Result<(), String> {
            self.detached.lock().unwrap().push(vhd.to_path_buf());
            Ok(())
        }

        fn create_and_format(&self, vhd: &Path, _size: u64, mount: &Path) -> Result<(), String> {
            std::fs::write(vhd, b"template-bytes").unwrap();
            self.attach(vhd, mount)?;
            self.created.lock().unwrap().push(vhd.to_path_buf());
            Ok(())
        }
    }

    #[test]
    fn template_dibuat_sekali_dan_folder_rule_ikut_dibuat() {
        let dir = std::env::temp_dir().join(format!("pd_{}", uuid::Uuid::new_v4()));
        let mut cfg = PersonalDiskConfig::default();
        cfg.enabled = true;
        cfg.dir = dir.to_string_lossy().to_string();
        cfg.rules = vec![ShaderCacheRule {
            name: "A".into(),
            source_path: "%LOCALAPPDATA%\\AMD\\DxCache".into(),
            destination: "ShaderCache\\AMD\\DxCache".into(),
        }];
        let m = FakeMounter::default();
        assert!(ensure_template(&cfg, &m).unwrap());
        assert!(!ensure_template(&cfg, &m).unwrap());
        assert_eq!(m.attached.lock().unwrap().len(), 1);
        assert_eq!(m.detached.lock().unwrap().len(), 1);
        assert!(dir.join("_template.vhd").exists());
        assert!(dir.join("_template.vhd").metadata().unwrap().len() > 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn client_clone_menyalin_byte_template() {
        let dir = std::env::temp_dir().join(format!("pd_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = PersonalDiskConfig::default();
        cfg.dir = dir.to_string_lossy().to_string();
        std::fs::write(dir.join("_template.vhd"), b"signature-bytes").unwrap();
        let m = FakeMounter::default();
        let p = ensure_client_vhd(&cfg, "PC Lab 1", &m).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"signature-bytes");
        assert_eq!(p, dir.join("PC_Lab_1.vhd"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
