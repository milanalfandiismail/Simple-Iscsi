use super::*;

impl VhdBackend {
    pub fn create_differencing(parent_path: &str, child_path: &str) -> io::Result<()> {
        info!("Membuat VHD differencing child: {} → parent: {}", child_path, parent_path);

        // 1. Buka parent VHD untuk baca metadata
        let mut parent_options = std::fs::OpenOptions::new();
        parent_options.read(true);

        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            parent_options.share_mode(1 | 2);
        }

        let mut parent_file = parent_options.open(parent_path)?;

        // Read parent's OWN UUID from footer (offset 68-84) BEFORE opening VhdBackend
        let parent_uuid: [u8; 16] = {
            let mut uuid_buf = [0u8; 16];
            parent_file.seek(SeekFrom::Start(68))?;
            parent_file.read_exact(&mut uuid_buf)?;
            uuid_buf
        };

        let parent = VhdBackend::open(parent_file)?;

        let child_block_size = parent.vhd_block_size.min(64 * 1024);
        let max_table_entries = ((parent.current_size + child_block_size as u64 - 1) / child_block_size as u64) as u32;
        let table_offset: u64 = 1536;
        let bat_size = max_table_entries as u64 * 4;
        let data_start = table_offset + bat_size;
        // Align data_start to 512-byte boundary
        let data_start = ((data_start + 511) / 512) * 512;

        // 2. Generate random UUID untuk child disk
        let child_uuid: [u8; 16] = {
            use std::time::{SystemTime, UNIX_EPOCH};
            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
            let nanos = now.as_nanos();
            [
                (nanos >> 56) as u8, (nanos >> 48) as u8, (nanos >> 40) as u8, (nanos >> 32) as u8,
                (nanos >> 24) as u8, (nanos >> 16) as u8, (nanos >> 8) as u8, nanos as u8,
                0, 0, 0, 0, 0, 0, 0, 0,
            ]
        };

        // 3. Encode parent path as UTF-16LE (padded to 512 bytes)
        let parent_utf16: Vec<u16> = parent_path.encode_utf16().chain(std::iter::once(0)).collect();
        let mut parent_name_bytes = vec![0u8; 512];
        for (i, &ch) in parent_utf16.iter().take(256).enumerate() {
            let bytes = ch.to_le_bytes();
            parent_name_bytes[i * 2] = bytes[0];
            parent_name_bytes[i * 2 + 1] = bytes[1];
        }

        // 4. Build dynamic header (1024 bytes)
        let mut header = vec![0u8; 1024];
        header[0..8].copy_from_slice(b"cxsparse");
        header[16..24].copy_from_slice(&table_offset.to_be_bytes());
        header[28..32].copy_from_slice(&max_table_entries.to_be_bytes());
        header[32..36].copy_from_slice(&child_block_size.to_be_bytes());
        // Parent UUID (own UUID, from footer)
        header[40..56].copy_from_slice(&parent_uuid);
        header[64..576].copy_from_slice(&parent_name_bytes);

        // Parent locator entry (24 bytes at header[576], per VHD spec):
        //   [576..580] platform_code (4)
        //   [580..584] platform_data_space (4)
        //   [584..588] platform_data_length (4)
        //   [588..592] reserved (4)
        //   [592..600] platform_data_offset (8)
        let parent_path_bytes = parent_path.as_bytes();
        let platform_code: [u8; 4] = [0x57, 0x32, 0x6B, 0x75]; // "W2ku"
        let locator_offset: u64 = data_start;
        let locator_len = parent_path_bytes.len() as u32;
        header[576..580].copy_from_slice(&platform_code);
        header[580..584].copy_from_slice(&0u32.to_be_bytes());       // platform_data_space
        header[584..588].copy_from_slice(&locator_len.to_be_bytes()); // platform_data_length
        header[588..592].copy_from_slice(&0u32.to_be_bytes());        // reserved
        header[592..600].copy_from_slice(&locator_offset.to_be_bytes()); // platform_data_offset (u64)

        // Compute header checksum (sum of all bytes with checksum field 12..16 = 0, then one's complement)
        let header_checksum = calculate_vhd_checksum(&header, 12);
        header[12..16].copy_from_slice(&header_checksum.to_be_bytes());

        // 5. Build footer (512 bytes)
        let mut footer = vec![0u8; 512];
        footer[0..8].copy_from_slice(b"conectix");               // cookie
        footer[8..12].copy_from_slice(&0x00000002u32.to_be_bytes()); // features
        footer[12..16].copy_from_slice(&0x01000000u32.to_be_bytes()); // file format version
        footer[16..24].copy_from_slice(&0xFFFFFFFFFFFFFFFFu64.to_be_bytes()); // data_offset (unused for diff)
        footer[24..28].copy_from_slice(&0u32.to_be_bytes());        // timestamp
        footer[28..32].copy_from_slice(&0u32.to_be_bytes());        // creator_app
        footer[32..36].copy_from_slice(&0u32.to_be_bytes());        // creator_version
        footer[36..40].copy_from_slice(&0u32.to_be_bytes());        // creator_host_os
        footer[40..48].copy_from_slice(&parent.current_size.to_be_bytes());   // original_size
        footer[48..56].copy_from_slice(&parent.current_size.to_be_bytes());   // current_size
        footer[56..60].copy_from_slice(&2u32.to_be_bytes()); // disk geometry: cylinders
        footer[60..64].copy_from_slice(&4u32.to_be_bytes()); // disk_type = 4 (differencing)
        footer[68..72].copy_from_slice(&child_uuid[0..4]);
        footer[72..76].copy_from_slice(&child_uuid[4..8]);
        footer[76..80].copy_from_slice(&child_uuid[8..12]);
        footer[80..84].copy_from_slice(&child_uuid[12..16]);

        // Compute footer checksum (sum of all bytes with checksum field 64..68 = 0, then one's complement)
        let footer_checksum = calculate_vhd_checksum(&footer, 64);
        footer[64..68].copy_from_slice(&footer_checksum.to_be_bytes());

        // 6. Write child VHD file
        let mut child_options = std::fs::OpenOptions::new();
        child_options.write(true).create(true).truncate(true);

        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            child_options.share_mode(1 | 2);
        }

        let mut child_file = child_options.open(child_path)?;
        mark_sparse(&child_file)?;
        use std::io::Write;

        // VHD structure:
        //   offset 0:      footer COPY
        //   offset 512:    header (1024 bytes)
        //   offset 1536:   BAT (max_table_entries * 4)
        //   data_start:    parent path bytes
        //   EOF - 512:     footer ORIGINAL

        // Write footer copy at start
        child_file.write_all(&footer)?;

        // Write header
        child_file.write_all(&header)?;

        // Sparse BAT: leave the BAT area as a hole (zero means unallocated).
        child_file.seek(SeekFrom::Start(data_start))?;

        // Write parent path after table (for parent locator)
        child_file.write_all(parent_path_bytes)?;

        // Pad to 512-byte boundary before footer — EOF MUST be sector-aligned
        // so that bat_entry = eof/512 maps exactly to the bitmap position.
        let current_pos = child_file.seek(SeekFrom::Current(0))?;
        let aligned = ((current_pos + 511) / 512) * 512;
        if aligned > current_pos {
            let footer_pad = vec![0u8; (aligned - current_pos) as usize];
            child_file.write_all(&footer_pad)?;
        }

        // Write original footer at EOF (required!)
        child_file.write_all(&footer)?;

        child_file.sync_all()?;

        info!("Child VHD dibuat: {} ({} bytes, {} blocks)",
            child_path, parent.current_size, max_table_entries);

        Ok(())
    }

}
