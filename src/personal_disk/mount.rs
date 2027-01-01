use std::path::Path;
use std::process::Command;

pub trait VhdMounter: Send + Sync {
    fn attach(&self, vhd: &Path, mount_point: &Path) -> Result<(), String>;
    fn detach(&self, vhd: &Path) -> Result<(), String>;
    fn create_and_format(&self, vhd: &Path, size_gb: u64, mount_point: &Path) -> Result<(), String>;
}

pub fn attach_script(vhd: &Path) -> String {
    format!("select vdisk file=\"{}\"\nattach vdisk\n", vhd.display())
}

pub fn create_script(vhd: &Path, size_gb: u64) -> String {
    format!(
        "create vdisk file=\"{}\" maximum={} type=expandable\nselect vdisk file=\"{}\"\nattach vdisk\nconvert gpt\ncreate partition primary\nformat fs=ntfs quick label=PERSONAL\n",
        vhd.display(),
        size_gb * 1024,
        vhd.display()
    )
}

fn detach_script(vhd: &Path) -> String {
    format!("select vdisk file=\"{}\"\ndetach vdisk\n", vhd.display())
}

pub struct DiskpartMounter;

impl VhdMounter for DiskpartMounter {
    fn attach(&self, vhd: &Path, mount_point: &Path) -> Result<(), String> {
        std::fs::create_dir_all(mount_point).map_err(|e| format!("gagal membuat mount point: {}", e))?;
        run_diskpart(&attach_script(vhd))?;
        if let Err(e) = assign_mount(vhd, mount_point) {
            let _ = run_diskpart(&detach_script(vhd));
            return Err(e);
        }
        Ok(())
    }

    fn detach(&self, vhd: &Path) -> Result<(), String> {
        run_diskpart(&detach_script(vhd))
    }

    fn create_and_format(&self, vhd: &Path, size_gb: u64, mount_point: &Path) -> Result<(), String> {
        std::fs::create_dir_all(mount_point).map_err(|e| format!("gagal membuat mount point: {}", e))?;
        run_diskpart(&create_script(vhd, size_gb))?;
        if let Err(e) = assign_mount(vhd, mount_point) {
            let _ = run_diskpart(&detach_script(vhd));
            return Err(e);
        }
        Ok(())
    }
}

fn ps_quote(value: &str) -> String {
    value.replace('\'', "''")
}

fn assign_mount(vhd: &Path, mount_point: &Path) -> Result<(), String> {
    let script = format!(
        "$ErrorActionPreference='Stop'; $img = Get-DiskImage -ImagePath '{}' -ErrorAction Stop; $disk = $img | Get-Disk; $part = Get-Partition -DiskNumber $disk.Number | Sort-Object PartitionNumber | Select-Object -Last 1; Add-PartitionAccessPath -DiskNumber $disk.Number -PartitionNumber $part.PartitionNumber -AccessPath '{}'",
        ps_quote(&vhd.to_string_lossy()),
        ps_quote(&mount_point.to_string_lossy())
    );
    let output = Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script])
        .output()
        .map_err(|e| format!("gagal menjalankan powershell: {}", e))?;
    if output.status.success() {
        return Ok(());
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(format!("gagal assign mount: {}\n{}\n{}", output.status, stdout.trim(), stderr.trim()))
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
