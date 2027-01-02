use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use crate::fs_utils::file_read_exact_at;

pub const VMDK_MAGIC: &[u8; 4] = b"KDMV";
pub const VMDK_SECTOR: u64 = 512;
pub const VMDK_GRAIN_SIZE: u32 = 128;

pub struct VmdkBackend {
    pub file: File,
    pub grain_size: u64,
    pub capacity: u64,
    pub gd_offset: u64,
    pub gtes_per_gt: u64,
    pub num_gtes: u64,
    pub flat_offset: u64,
    pub flat: bool,
    pub parent_path: Option<String>,
    pub parent: Option<Box<VmdkBackend>>,
}

impl VmdkBackend {
    pub fn total_size(&self) -> u64 {
        self.capacity
    }

    pub fn grain_bytes(&self) -> u64 {
        self.grain_size * VMDK_SECTOR
    }

    pub fn num_grain_slots(&self) -> u64 {
        if self.grain_size == 0 { return 0; }
        (self.capacity / self.grain_bytes()).max(1)
    }

    pub fn open_rw(path: &str) -> io::Result<Self> {
        let f = open_rw(path, true)?;
        Self::open_file(f, Some(path))
    }

    pub fn open_rw_path(&self, path: &str) -> io::Result<Self> {
        Self::open_rw(path)
    }

    pub fn open(path: &str) -> io::Result<Self> {
        let f = open_rw(path, true)?;
        Self::open_file(f, Some(path))
    }

    pub fn open_readonly(path: &str) -> io::Result<Self> {
        let f = open_rw(path, false)?;
        Self::open_file(f, Some(path))
    }

    pub fn open_file(mut file: File, path: Option<&str>) -> io::Result<Self> {
        let len = file.metadata()?.len();
        if len < 512 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "VMDK terlalu kecil"));
        }
        let mut head = [0u8; 512];
        file.seek(SeekFrom::Start(0))?;
        file.read_exact(&mut head)?;
        if header::SparseHeader::parse(&head).is_some() {
            let parsed = open::detect(&head, len)?;
            return open::build(file, parsed, path);
        }
        if let Some(parsed) = open::try_descriptor(&mut file, len, path)? {
            return open::build(file, parsed, path);
        }
        Err(io::Error::new(io::ErrorKind::InvalidData, "format VMDK tidak dikenali"))
    }

    pub fn open_extent(path: &Path) -> io::Result<Self> {
        let f = open_rw_path(path, true)?;
        let parsed = open::parse_flat_only(path)?;
        open::build_extent(f, parsed, path)
    }
}

pub fn open_rw(path: &str, write: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(write);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1 | 2 | 4);
    }
    options.open(path)
}

pub fn open_rw_path(path: &Path, write: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(write);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1 | 2 | 4);
    }
    options.open(path)
}

pub fn parse_u32(buf: &[u8]) -> u32 {
    u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]])
}

pub fn parse_u64(buf: &[u8]) -> u64 {
    u64::from_le_bytes([buf[0], buf[1], buf[2], buf[3], buf[4], buf[5], buf[6], buf[7]])
}

pub mod header;
pub mod descriptor;
pub mod open;
pub mod format;
pub use create::{create_sparse, create_differencing};
pub mod read;
pub mod write;
pub mod create;

#[cfg(test)]
mod tests;
