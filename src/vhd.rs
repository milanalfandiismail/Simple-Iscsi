use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use tracing::info;
use crate::fs_utils::{file_read_exact_at, file_write_all_at, mark_sparse};

static VHD_BITMAP_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[allow(dead_code)]
pub struct VhdBackend {
    pub file: File,
    pub bat: Vec<u32>,
    pub vhd_block_size: u32,
    pub sector_bitmap_size: u32,
    pub current_size: u64,
    pub disk_type: u32,
    pub table_offset: u64,
    pub max_table_entries: u32,
    pub parent_path: Option<String>,
    pub parent_uuid: Option<[u8; 16]>,
}

/// Menghitung VHD checksum sesuai spesifikasi resmi Microsoft VHD:
/// One's complement dari penjumlahan seluruh byte (u8 sebagai u32) dalam struktur header/footer,
/// dengan field checksum (4 byte) dianggap 0.
pub fn calculate_vhd_checksum(data: &[u8], checksum_offset: usize) -> u32 {
    let mut sum: u32 = 0;
    for (i, &b) in data.iter().enumerate() {
        if i >= checksum_offset && i < checksum_offset + 4 {
            continue;
        }
        sum = sum.wrapping_add(b as u32);
    }
    !sum
}


mod open;
mod create_diff;
mod create_diff_mountable;
mod create_dynamic;
mod create_dynamic_mountable;
mod read;
mod write;
mod write_blocks;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_diff;
#[cfg(test)]
mod tests_sparse;

#[cfg(test)]
fn vhd_bat_first_entry(path: &str) -> u32 {
    use std::os::windows::fs::FileExt;
    let f = File::open(path).unwrap();
    let mut b = [0u8; 4];
    f.seek_read(&mut b, 1536).unwrap();
    u32::from_be_bytes(b)
}

fn write_vhd_chunk(file: &File, offset: u64, data: &[u8], is_new: bool) -> io::Result<()> {
    if data.iter().all(|&b| b == 0) {
        if !is_new && crate::fs_utils::zero_range(file, offset, data.len() as u64).is_err() {
            let zeros = vec![0u8; data.len()];
            file_write_all_at(file, offset, &zeros)?;
        }
        Ok(())
    } else {
        file_write_all_at(file, offset, data)
    }
}
