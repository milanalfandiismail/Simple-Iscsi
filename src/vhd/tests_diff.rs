use super::*;
use std::io::Write;

    #[test]
    fn test_diff_vhd_sector_bitmap_resolution() {
        let dir = std::env::temp_dir();
        let parent_path = dir.join("test_parent.vhd");
        let child_path = dir.join("test_child.vhd");

        let block_size: u32 = 2 * 1024 * 1024; // 2MB
        let sectors_per_block = block_size / 512; // 4096
        let _bitmap_bytes: u32 = 512;

        // 1. Create Parent VHD with block 0 filled with 0x11
        {
            let mut f = File::create(&parent_path).unwrap();
            // Footer at start
            let mut footer = vec![0u8; 512];
            footer[0..8].copy_from_slice(b"conectix");
            footer[16..24].copy_from_slice(&512u64.to_be_bytes());
            footer[48..56].copy_from_slice(&(block_size as u64).to_be_bytes());
            footer[60..64].copy_from_slice(&3u32.to_be_bytes()); // dynamic
            f.write_all(&footer).unwrap();

            // Dynamic header
            let mut header = vec![0u8; 1024];
            header[0..8].copy_from_slice(b"cxsparse");
            header[16..24].copy_from_slice(&1536u64.to_be_bytes()); // table_offset
            header[28..32].copy_from_slice(&1u32.to_be_bytes());   // max_entries
            header[32..36].copy_from_slice(&block_size.to_be_bytes());
            f.write_all(&header).unwrap();

            // BAT: entry 0 points to sector 4 (byte 2048)
            f.write_all(&4u32.to_be_bytes()).unwrap();
            // Pad BAT to 512 boundary
            f.write_all(&vec![0u8; 508]).unwrap();

            // Data block at byte 2048:
            // Sector bitmap (all 1s)
            f.write_all(&vec![0xFFu8; 512]).unwrap();
            // 2MB data filled with 0x11
            f.write_all(&vec![0x11u8; block_size as usize]).unwrap();

            // Footer at EOF
            f.write_all(&footer).unwrap();
        }

        // 2. Create Child Differencing VHD:
        // Sector bitmap has bit 1 set (sector 1 modified with 0x22), but bit 0 is CLEAR (must read from parent 0x11)
        {
            let mut f = File::create(&child_path).unwrap();
            // Footer at start
            let mut footer = vec![0u8; 512];
            footer[0..8].copy_from_slice(b"conectix");
            footer[16..24].copy_from_slice(&512u64.to_be_bytes());
            footer[48..56].copy_from_slice(&(block_size as u64).to_be_bytes());
            footer[60..64].copy_from_slice(&4u32.to_be_bytes()); // diff
            f.write_all(&footer).unwrap();

            // Dynamic header
            let mut header = vec![0u8; 1024];
            header[0..8].copy_from_slice(b"cxsparse");
            header[16..24].copy_from_slice(&1536u64.to_be_bytes());
            header[28..32].copy_from_slice(&1u32.to_be_bytes());
            header[32..36].copy_from_slice(&block_size.to_be_bytes());
            f.write_all(&header).unwrap();

            // BAT: entry 0 points to sector 4
            f.write_all(&4u32.to_be_bytes()).unwrap();
            f.write_all(&vec![0u8; 508]).unwrap();

            // Data block at byte 2048:
            // Sector bitmap: byte 0 = 0b01000000 (0x40 -> bit 1 is set for sector 1, bit 0 is clear for sector 0)
            let mut bitmap = vec![0u8; 512];
            bitmap[0] = 0x40; // Sector 1 is modified, sector 0 is not!
            f.write_all(&bitmap).unwrap();

            // Block data: Sector 0 = 0x00, Sector 1 = 0x22
            let mut block_data = vec![0u8; block_size as usize];
            for i in 512..1024 {
                block_data[i] = 0x22;
            }
            f.write_all(&block_data).unwrap();

            // Footer at EOF
            f.write_all(&footer).unwrap();
        }

        // Test reading through diff_read_blocks
        let parent_file = File::open(&parent_path).unwrap();
        let parent_backend = VhdBackend::open(parent_file).unwrap();

        let child_file = File::open(&child_path).unwrap();
        let child_backend = VhdBackend::open(child_file).unwrap();

        let mut read_buf = vec![0u8; 1024]; // 2 sectors: sector 0 and sector 1
        child_backend.diff_read_blocks(&Some(parent_backend), 0, 512, &mut read_buf).unwrap();

        // Sector 0 (first 512 bytes) must have come from parent (0x11)!
        assert_eq!(read_buf[0], 0x11, "Sector 0 must be read from parent disk (0x11)");
        assert_eq!(read_buf[511], 0x11, "Sector 0 end must be read from parent disk (0x11)");

        // Sector 1 (next 512 bytes) must have come from child (0x22)!
        assert_eq!(read_buf[512], 0x22, "Sector 1 must be read from child disk (0x22)");
        assert_eq!(read_buf[1023], 0x22, "Sector 1 end must be read from child disk (0x22)");

        let _ = std::fs::remove_file(parent_path);
        let _ = std::fs::remove_file(child_path);
    }
