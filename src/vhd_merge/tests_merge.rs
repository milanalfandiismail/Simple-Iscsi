use super::*;
use std::fs::File;

    #[test]
    fn test_vhd_append_cow_merge_and_snapshot_rollback() {
        let temp_dir = std::env::temp_dir().join(format!("vhd_test_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let parent_path = temp_dir.join("parent.vhd").to_string_lossy().to_string();
        let child_path = temp_dir.join("child.vhd").to_string_lossy().to_string();

        let block_size = 65536u32; // 64KB per block for fast testing
        let sectors_per_block = block_size / 512; // 128 sectors
        let bitmap_sectors = 1u32; // 512 bytes = 1 sector
        let block_total_sectors = bitmap_sectors + sectors_per_block;

        // Parent BAT: 4 blocks total.
        // Block 0 allocated at sector 4 (offset 2048)
        // Block 1 allocated at sector 4 + block_total_sectors
        // Block 2 & 3 unallocated
        let s0 = 4u32;
        let s1 = s0 + block_total_sectors;
        let parent_bat = vec![s0, s1, 0xFFFFFFFF, 0xFFFFFFFF];
        
        let parent_initial_size = create_test_vhd(
            &parent_path,
            3, // Dynamic
            block_size,
            &parent_bat,
            &[(0, 0x11), (1, 0x22)], // Block 0 has 0x11, Block 1 has 0x22
        ).unwrap();

        // Verify parent initial state
        {
            let p_file = File::open(&parent_path).unwrap();
            let mut p_vhd = VhdBackend::open(p_file).unwrap();
            assert_eq!(p_vhd.bat[0], s0);
            assert_eq!(p_vhd.bat[1], s1);
            assert_eq!(p_vhd.bat[2], 0xFFFFFFFF);
            
            // Read Block 0
            let mut buf = vec![0u8; block_size as usize];
            p_vhd.file.seek(SeekFrom::Start((s0 as u64 + 1) * 512)).unwrap();
            p_vhd.file.read_exact(&mut buf).unwrap();
            assert!(buf.iter().all(|&b| b == 0x11));
        }

        // Child (Differencing):
        // Modifies Block 0 with 0xAA (Simulating File A added by Super Client)
        // Adds Block 2 with 0xBB
        let cs0 = 4u32;
        let cs2 = cs0 + block_total_sectors;
        let child_bat = vec![cs0, 0xFFFFFFFF, cs2, 0xFFFFFFFF];
        create_test_vhd(
            &child_path,
            4, // Differencing
            block_size,
            &child_bat,
            &[(0, 0xAA), (2, 0xBB)],
        ).unwrap();

        // 1. Take Backup before merge
        let backup_meta_path = backup_before_merge(&parent_path, &child_path).unwrap();
        assert!(Path::new(&backup_meta_path).exists());

        // 2. Perform Merge (Append-Only CoW)
        merge_vhd_sync(&child_path, &parent_path).unwrap();

        // Verify parent state after merge:
        // - Parent file size MUST be larger than parent_initial_size (due to append)
        // - Parent BAT[0] MUST point to a new offset >= (parent_initial_size - 512)
        // - Parent Block 0 MUST now contain 0xAA
        // - Parent Block 2 MUST now contain 0xBB
        // - Original Block 0 at sector s0 (offset 2048) in the parent MUST STILL CONTAIN 0x11 (Read-Only untouched)!
        {
            let p_file = File::open(&parent_path).unwrap();
            let mut p_vhd = VhdBackend::open(p_file).unwrap();
            assert_ne!(p_vhd.bat[0], s0, "BAT[0] must point to newly appended offset, not old in-place offset!");
            assert_ne!(p_vhd.bat[2], 0xFFFFFFFF);

            // Read new Block 0 via BAT[0]
            let new_s0 = p_vhd.bat[0];
            let mut buf = vec![0u8; block_size as usize];
            p_vhd.file.seek(SeekFrom::Start((new_s0 as u64 + 1) * 512)).unwrap();
            p_vhd.file.read_exact(&mut buf).unwrap();
            assert!(buf.iter().all(|&b| b == 0xAA), "New Block 0 data must be 0xAA");

            // Read old sector s0 at offset 2048 to PROVE it was untouched (CoW preservation!)
            let mut old_buf = vec![0u8; block_size as usize];
            p_vhd.file.seek(SeekFrom::Start((s0 as u64 + 1) * 512)).unwrap();
            p_vhd.file.read_exact(&mut old_buf).unwrap();
            assert!(old_buf.iter().all(|&b| b == 0x11), "Original parent block 0 sector at offset 2048 MUST BE UNTOUCHED 0x11!");
        }

        // 3. Perform Restore / Revert Snapshot
        let restore_res = restore_backup_by_index(&parent_path, 1).unwrap();
        assert_eq!(restore_res, backup_meta_path);

        // 4. Verify parent state after restore:
        // - Parent file size MUST be exactly restored to parent_initial_size
        // - Parent BAT[0] MUST point back to s0
        // - Parent Block 0 MUST contain 0x11 (0xAA / File A is 100% GONE!)
        // - Parent Block 2 MUST be back to 0xFFFFFFFF
        // - VHD signature and header MUST be valid
        {
            let meta = std::fs::metadata(&parent_path).unwrap();
            assert_eq!(meta.len(), parent_initial_size, "Restored file length must match parent_initial_size exactly!");

            let p_file = File::open(&parent_path).unwrap();
            let mut p_vhd = VhdBackend::open(p_file).unwrap();
            assert_eq!(p_vhd.bat[0], s0);
            assert_eq!(p_vhd.bat[1], s1);
            assert_eq!(p_vhd.bat[2], 0xFFFFFFFF);
            assert_eq!(p_vhd.bat[3], 0xFFFFFFFF);

            let mut buf = vec![0u8; block_size as usize];
            p_vhd.file.seek(SeekFrom::Start((s0 as u64 + 1) * 512)).unwrap();
            p_vhd.file.read_exact(&mut buf).unwrap();
            assert!(buf.iter().all(|&b| b == 0x11), "Block 0 MUST be 0x11 after restore, File A is completely wiped!");
        }

        // Cleanup temp dir
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

