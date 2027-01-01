use std::path::Path;

pub trait VhdMounter: Send + Sync {
    fn attach(&self, vhd: &Path, mount_point: &Path) -> Result<(), String>;
    fn detach(&self, vhd: &Path) -> Result<(), String>;
    fn create_and_format(&self, vhd: &Path, size_gb: u64, mount_point: &Path) -> Result<(), String>;
}

pub use super::native_disk::NativeMounter;
