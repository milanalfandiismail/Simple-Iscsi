use super::*;
use std::io::Write;

impl VhdBackend {
    pub fn create_differencing_mountable(parent_path: &str, child_path: &str) -> io::Result<()> {
        info!("Membuat VHD differencing child mountable: {} → parent: {}", child_path, parent_path);
        let mut parent_options = std::fs::OpenOptions::new();
        parent_options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            parent_options.share_mode(1 | 2);
        }
        let mut parent_file = parent_options.open(parent_path)?;
        let parent_len = parent_file.metadata()?.len();
        let mut parent_footer = [0u8; 512];
        parent_file.seek(SeekFrom::Start(parent_len.saturating_sub(512)))?;
        parent_file.read_exact(&mut parent_footer)?;
        parent_file.seek(SeekFrom::Start(0))?;
        let mut parent_uuid = [0u8; 16];
        parent_file.seek(SeekFrom::Start(68))?;
        parent_file.read_exact(&mut parent_uuid)?;
        parent_file.seek(SeekFrom::Start(0))?;
        let parent = VhdBackend::open(parent_file)?;
        let child_block_size = if parent.vhd_block_size == 512 * 1024 || parent.vhd_block_size == 2 * 1024 * 1024 {
            parent.vhd_block_size
        } else {
            2 * 1024 * 1024
        };
        let max_table_entries = ((parent.current_size + child_block_size as u64 - 1) / child_block_size as u64) as u32;
        let table_offset: u64 = 1536;
        let bat_size = max_table_entries as u64 * 4;
        let data_start = ((table_offset + bat_size + 511) / 512) * 512;
        let child_uuid: [u8; 16] = *uuid::Uuid::new_v4().as_bytes();
        let parent_utf16: Vec<u16> = parent_path.encode_utf16().chain(std::iter::once(0)).collect();
        let mut parent_name_bytes = vec![0u8; 512];
        for (i, &ch) in parent_utf16.iter().take(256).enumerate() {
            let bytes = ch.to_le_bytes();
            parent_name_bytes[i * 2] = bytes[0];
            parent_name_bytes[i * 2 + 1] = bytes[1];
        }
        let parent_path_utf16: Vec<u8> = parent_path.encode_utf16().flat_map(|u| u.to_le_bytes()).chain([0u8, 0u8]).collect();
        let mut header = vec![0u8; 1024];
        header[0..8].copy_from_slice(b"cxsparse");
        header[8..16].copy_from_slice(&0xFFFFFFFFFFFFFFFFu64.to_be_bytes());
        header[16..24].copy_from_slice(&table_offset.to_be_bytes());
        header[24..28].copy_from_slice(&0x00010000u32.to_be_bytes());
        header[28..32].copy_from_slice(&max_table_entries.to_be_bytes());
        header[32..36].copy_from_slice(&child_block_size.to_be_bytes());
        header[40..56].copy_from_slice(&parent_uuid);
        header[64..576].copy_from_slice(&parent_name_bytes);
        header[576..580].copy_from_slice(b"W2ku");
        header[580..584].copy_from_slice(&512u32.to_be_bytes());
        header[584..588].copy_from_slice(&(parent_path_utf16.len() as u32).to_be_bytes());
        header[588..592].copy_from_slice(&0u32.to_be_bytes());
        header[592..600].copy_from_slice(&data_start.to_be_bytes());
        let header_checksum = calculate_vhd_checksum(&header, 36);
        header[36..40].copy_from_slice(&header_checksum.to_be_bytes());
        let mut footer = [0u8; 512];
        footer[0..8].copy_from_slice(b"conectix");
        footer[8..12].copy_from_slice(&2u32.to_be_bytes());
        footer[12..16].copy_from_slice(&0x00010000u32.to_be_bytes());
        footer[16..24].copy_from_slice(&512u64.to_be_bytes());
        footer[28..40].copy_from_slice(&parent_footer[28..40]);
        footer[40..48].copy_from_slice(&parent.current_size.to_be_bytes());
        footer[48..56].copy_from_slice(&parent.current_size.to_be_bytes());
        footer[56..60].copy_from_slice(&parent_footer[56..60]);
        footer[60..64].copy_from_slice(&4u32.to_be_bytes());
        footer[68..84].copy_from_slice(&child_uuid);
        let footer_checksum = calculate_vhd_checksum(&footer, 64);
        footer[64..68].copy_from_slice(&footer_checksum.to_be_bytes());
        let mut child_options = std::fs::OpenOptions::new();
        child_options.write(true).create(true).truncate(true).read(true);
        let mut child_file = child_options.open(child_path)?;
        child_file.write_all(&footer)?;
        child_file.write_all(&header)?;
        child_file.seek(SeekFrom::Start(table_offset))?;
        child_file.write_all(&vec![0xFFu8; bat_size as usize])?;
        child_file.seek(SeekFrom::Start(data_start))?;
        child_file.write_all(&parent_path_utf16)?;
        let current_pos = child_file.seek(SeekFrom::Current(0))?;
        let aligned = ((current_pos + 511) / 512) * 512;
        if aligned > current_pos {
            child_file.write_all(&vec![0u8; (aligned - current_pos) as usize])?;
        }
        child_file.write_all(&footer)?;
        child_file.sync_all()?;
        info!("Child VHD mountable dibuat: {} ({} bytes, {} blocks)", child_path, parent.current_size, max_table_entries);
        Ok(())
    }
}
