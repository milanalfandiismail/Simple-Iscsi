use std::path::Path;
use std::process::Command;

pub trait VhdMounter: Send + Sync {
    fn attach(&self, vhd: &Path, mount_point: &Path) -> Result<(), String>;
    fn detach(&self, vhd: &Path) -> Result<(), String>;
    fn create_and_format(&self, vhd: &Path, size_gb: u64, mount_point: &Path) -> Result<(), String>;
}

pub fn attach_script(vhd: &Path, mount_point: &Path) -> String {
    format!(
        "select vdisk file=\"{}\"\nattach vdisk\nselect partition 1\nassign mount=\"{}\"\n",
        vhd.display(),
        mount_point.display()
    )
}

pub fn create_script(vhd: &Path, size_gb: u64, mount_point: &Path) -> String {
    format!(
        "create vdisk file=\"{}\" maximum={} type=expandable\nselect vdisk file=\"{}\"\nattach vdisk\nconvert gpt\ncreate partition primary\nformat fs=ntfs quick label=PERSONAL\nselect volume 1\nassign mount=\"{}\"\n",
        vhd.display(),
        size_gb * 1024,
        vhd.display(),
        mount_point.display()
    )
}

fn detach_script(vhd: &Path) -> String {
    format!("select vdisk file=\"{}\"\ndetach vdisk\n", vhd.display())
}

pub struct DiskpartMounter;

impl VhdMounter for DiskpartMounter {
    fn attach(&self, vhd: &Path, mount_point: &Path) -> Result<(), String> {
        std::fs::create_dir_all(mount_point).map_err(|e| format!("gagal membuat mount point: {}", e))?;
        run_diskpart(&attach_script(vhd, mount_point))
    }

    fn detach(&self, vhd: &Path) -> Result<(), String> {
        run_diskpart(&detach_script(vhd))
    }

    fn create_and_format(&self, vhd: &Path, size_gb: u64, mount_point: &Path) -> Result<(), String> {
        std::fs::create_dir_all(mount_point).map_err(|e| format!("gagal membuat mount point: {}", e))?;
        run_diskpart(&create_script(vhd, size_gb, mount_point))
    }
}

fn run_diskpart(script: &str) -> Result<(), String> {
    let path = std::env::temp_dir().join(format!("pd_diskpart_{}.txt", uuid::Uuid::new_v4()));
    std::fs::write(&path, script).map_err(|e| format!("gagal menulis script diskpart: {}", e))?;
    let output = Command::new("diskpart").arg("/s").arg(&path).output();
    let _ = std::fs::remove_file(&path);
    let output = output.map_err(|e| format!("gagal menjalankan diskpart: {}", e))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let report = format!("{}\n{}", stdout.trim(), stderr.trim());
    let lower = report.to_ascii_lowercase();
    let failed = !output.status.success() || lower.contains("error") || lower.contains("not valid") || lower.contains("failed");
    if !failed {
        return Ok(());
    }
    Err(format!("diskpart gagal: {}\n{}", output.status, report))
}
