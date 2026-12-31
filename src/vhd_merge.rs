//! VHD Merge Engine — block-level merge dari differencing VHD ke parent
//! Iterasi BAT child, copy allocated blocks ke parent di EOF, batch update parent BAT.
//! 🔁 ASYNC via spawn_blocking — biar server gak ngeblock.
//!
//! Juga: backup sebelum commit, list/restore backup

use crate::vhd::VhdBackend;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use parking_lot::RwLock;

// Global Atomics & State for VHD Merge Progress Tracking
pub static IS_MERGING: AtomicBool = AtomicBool::new(false);
pub static MERGE_PROGRESS: AtomicU32 = AtomicU32::new(0);
pub static MERGE_CURRENT_BLOCK: AtomicU64 = AtomicU64::new(0);
pub static MERGE_TOTAL_BLOCKS: AtomicU64 = AtomicU64::new(0);
pub static MERGE_MESSAGE: RwLock<String> = RwLock::new(String::new());
pub static MERGE_IMAGE: RwLock<String> = RwLock::new(String::new());
pub static MERGE_ERROR: RwLock<Option<String>> = RwLock::new(None);

#[derive(Debug, Clone, serde::Serialize)]
pub struct MergeStatus {
    pub is_merging: bool,
    pub progress: u32,
    pub current_block: u64,
    pub total_blocks: u64,
    pub image_key: String,
    pub message: String,
    pub error: Option<String>,
}

pub fn get_merge_status() -> MergeStatus {
    MergeStatus {
        is_merging: IS_MERGING.load(Ordering::SeqCst),
        progress: MERGE_PROGRESS.load(Ordering::Relaxed),
        current_block: MERGE_CURRENT_BLOCK.load(Ordering::Relaxed),
        total_blocks: MERGE_TOTAL_BLOCKS.load(Ordering::Relaxed),
        image_key: MERGE_IMAGE.read().clone(),
        message: MERGE_MESSAGE.read().clone(),
        error: MERGE_ERROR.read().clone(),
    }
}

pub fn set_merge_image(key: &str) {
    *MERGE_IMAGE.write() = key.to_string();
}

pub fn start_merge_job(image_key: &str) {
    IS_MERGING.store(true, Ordering::SeqCst);
    MERGE_PROGRESS.store(0, Ordering::Relaxed);
    MERGE_CURRENT_BLOCK.store(0, Ordering::Relaxed);
    MERGE_TOTAL_BLOCKS.store(0, Ordering::Relaxed);
    *MERGE_ERROR.write() = None;
    *MERGE_IMAGE.write() = image_key.to_string();
    *MERGE_MESSAGE.write() = "Mempersiapkan snapshot & backup metadata...".to_string();
}

pub fn finish_merge_job(success: bool, msg: String, err: Option<String>) {
    if success {
        MERGE_PROGRESS.store(100, Ordering::Relaxed);
        *MERGE_MESSAGE.write() = msg;
        *MERGE_ERROR.write() = None;
    } else {
        *MERGE_MESSAGE.write() = msg;
        *MERGE_ERROR.write() = err;
    }
    IS_MERGING.store(false, Ordering::SeqCst);
}

fn append_parent_block(
    parent: &mut VhdBackend,
    parent_idx: usize,
    bitmap: &[u8],
    data: &[u8],
    next_write_pos: &mut u64,
) -> io::Result<()> {
    let new_bat_entry = (*next_write_pos / 512) as u32;
    parent.file.seek(SeekFrom::Start(*next_write_pos))?;
    parent.file.write_all(bitmap)?;
    parent.file.write_all(data)?;
    *next_write_pos += bitmap.len() as u64 + data.len() as u64;
    parent.bat[parent_idx] = new_bat_entry;
    Ok(())
}

mod merge;
mod backup;
mod restore;

pub use merge::*;
pub use backup::*;
pub use restore::*;

#[cfg(test)]
mod tests_merge;
#[cfg(test)]
mod tests_restore;

#[cfg(test)]
pub(super) fn create_test_vhd(
path: &str,
disk_type: u32,
block_size: u32,
bat_entries: &[u32],
blocks_data: &[(usize, u8)], // (bat_index, byte_fill)
) -> io::Result<u64> {
let mut file = std::fs::File::create(path)?;

let sectors_per_block = block_size / 512;
let mut bitmap_bytes = (sectors_per_block + 7) / 8;
if bitmap_bytes % 512 != 0 {
    bitmap_bytes = ((bitmap_bytes / 512) + 1) * 512;
}

// 1. Footer (512 bytes)
let mut footer = vec![0u8; 512];
footer[0..8].copy_from_slice(b"conectix");
let virtual_size = (bat_entries.len() as u64) * (block_size as u64);
footer[48..56].copy_from_slice(&virtual_size.to_be_bytes());
footer[60..64].copy_from_slice(&disk_type.to_be_bytes());
file.write_all(&footer)?;

// 2. Dynamic Header (1024 bytes)
let mut header = vec![0u8; 1024];
header[0..8].copy_from_slice(b"cxsparse");
header[16..24].copy_from_slice(&1536u64.to_be_bytes()); // table_offset = 1536
header[28..32].copy_from_slice(&(bat_entries.len() as u32).to_be_bytes());
header[32..36].copy_from_slice(&block_size.to_be_bytes());
file.write_all(&header)?;

// 3. BAT Table (table_offset = 1536)
let mut bat_bytes = vec![0u8; 512]; // at least 512 bytes
for (i, &entry) in bat_entries.iter().enumerate() {
    let off = i * 4;
    bat_bytes[off..off + 4].copy_from_slice(&entry.to_be_bytes());
}
file.write_all(&bat_bytes)?;

// 4. Data Blocks
for &(bat_idx, byte_fill) in blocks_data {
    let sector_offset = bat_entries[bat_idx];
    let byte_offset = (sector_offset as u64) * 512;
    file.seek(SeekFrom::Start(byte_offset))?;
    
    // Bitmap
    let bitmap = vec![0xFFu8; bitmap_bytes as usize];
    file.write_all(&bitmap)?;
    // Data
    let data = vec![byte_fill; block_size as usize];
    file.write_all(&data)?;
}

// 5. Trailing Footer
let final_pos = file.seek(SeekFrom::End(0))?;
file.write_all(&footer)?;
file.sync_all()?;
Ok(final_pos + 512)
}
