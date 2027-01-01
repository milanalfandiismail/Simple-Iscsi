use super::*;

impl VhdBackend {
    pub fn create_dynamic(path: &str, current_size: u64, vhd_block_size: u32) -> io::Result<()> {
        info!("Membuat dynamic VHD writeback: {} ({} bytes)", path, current_size);

        let table_offset: u64 = 1536;
        let max_table_entries = ((current_size + vhd_block_size as u64 - 1) / vhd_block_size as u64) as u32;
        let bat_size = max_table_entries as u64 * 4;
        let data_start = ((table_offset + bat_size + 511) / 512) * 512;

        let uuid_bytes = *uuid::Uuid::new_v4().as_bytes();

        let mut header = vec![0u8; 1024];
        header[0..8].copy_from_slice(b"cxsparse");
        header[8..16].copy_from_slice(&0xFFFFFFFFFFFFFFFFu64.to_be_bytes());
        header[16..24].copy_from_slice(&table_offset.to_be_bytes());
        header[24..28].copy_from_slice(&0x00010000u32.to_be_bytes());
        header[28..32].copy_from_slice(&max_table_entries.to_be_bytes());
        header[32..36].copy_from_slice(&vhd_block_size.to_be_bytes());
        let header_checksum = calculate_vhd_checksum(&header, 36);
        header[36..40].copy_from_slice(&header_checksum.to_be_bytes());

        let mut footer = vec![0u8; 512];
        footer[0..8].copy_from_slice(b"conectix");
        footer[8..12].copy_from_slice(&0x00000002u32.to_be_bytes());
        footer[12..16].copy_from_slice(&0x00010000u32.to_be_bytes());
        footer[16..24].copy_from_slice(&512u64.to_be_bytes());
        footer[40..48].copy_from_slice(&current_size.to_be_bytes());
        footer[48..56].copy_from_slice(&current_size.to_be_bytes());
        footer[56..60].copy_from_slice(&2u32.to_be_bytes());
        footer[60..64].copy_from_slice(&3u32.to_be_bytes());
        footer[68..72].copy_from_slice(&uuid_bytes[0..4]);
        footer[72..76].copy_from_slice(&uuid_bytes[4..8]);
        footer[76..80].copy_from_slice(&uuid_bytes[8..12]);
        footer[80..84].copy_from_slice(&uuid_bytes[12..16]);
        let footer_checksum = calculate_vhd_checksum(&footer, 64);
        footer[64..68].copy_from_slice(&footer_checksum.to_be_bytes());

        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(1 | 2 | 4);
        }
        let mut file = options.open(path)?;
        mark_sparse(&file)?;
        use std::io::Write;
        file.write_all(&footer)?;
        file.write_all(&header)?;

        // Sparse BAT: leave the BAT area as a hole (zero means unallocated).
        file.seek(SeekFrom::Start(data_start))?;
        file.write_all(&footer)?;
        file.sync_all()?;
        Ok(())
    }

}
