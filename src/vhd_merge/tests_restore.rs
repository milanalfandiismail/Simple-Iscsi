use super::*;
use std::fs::File;

    #[test]
    fn test_multilevel_snapshot_rollback() {
        let temp_dir = std::env::temp_dir().join(format!("vhd_multilevel_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let parent_path = temp_dir.join("master.vhd").to_string_lossy().to_string();
        let child_path = temp_dir.join("child.vhd").to_string_lossy().to_string();

        let block_size = 65536u32;
        let s0 = 4u32;
        let parent_bat = vec![s0, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF];

        // Base VHD: Block 0 = 0x10
        let s0_size = create_test_vhd(
            &parent_path,
            3,
            block_size,
            &parent_bat,
            &[(0, 0x10)],
        ).unwrap();

        // --- Commit 1 (Chrome update): modifies Block 0 to 0x20 ---
        create_test_vhd(&child_path, 4, block_size, &[s0, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF], &[(0, 0x20)]).unwrap();
        backup_before_merge(&parent_path, &child_path).unwrap(); // backup1
        merge_vhd_sync(&child_path, &parent_path).unwrap();
        let s1_size = std::fs::metadata(&parent_path).unwrap().len();

        // --- Commit 2 (Steam update): modifies Block 0 to 0x30 ---
        create_test_vhd(&child_path, 4, block_size, &[s0, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF], &[(0, 0x30)]).unwrap();
        backup_before_merge(&parent_path, &child_path).unwrap(); // backup2
        merge_vhd_sync(&child_path, &parent_path).unwrap();
        let s2_size = std::fs::metadata(&parent_path).unwrap().len();

        // --- Commit 3 (File A error): modifies Block 0 to 0x40 ---
        create_test_vhd(&child_path, 4, block_size, &[s0, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF], &[(0, 0x40)]).unwrap();
        backup_before_merge(&parent_path, &child_path).unwrap(); // backup3
        merge_vhd_sync(&child_path, &parent_path).unwrap();
        let s3_size = std::fs::metadata(&parent_path).unwrap().len();
        assert!(s3_size > s2_size, "Commit 3 must increase file size due to append-only CoW");

        // Check we have 3 backups available
        let backups = list_backups(&parent_path).unwrap();
        assert_eq!(backups.len(), 3);
        assert_eq!(backups[0].0, 1);
        assert_eq!(backups[1].0, 2);
        assert_eq!(backups[2].0, 3);

        // 1. Revert to Backup 3 (Rollback Commit 3 / File A -> Leaves disk at Commit 2 / Steam)
        restore_backup_by_index(&parent_path, 3).unwrap();
        assert_eq!(std::fs::metadata(&parent_path).unwrap().len(), s2_size);
        {
            let p_file = File::open(&parent_path).unwrap();
            let mut p_vhd = VhdBackend::open(p_file).unwrap();
            let bat0 = p_vhd.bat[0];
            let mut buf = vec![0u8; block_size as usize];
            p_vhd.file.seek(SeekFrom::Start((bat0 as u64 + 1) * 512)).unwrap();
            p_vhd.file.read_exact(&mut buf).unwrap();
            assert!(buf.iter().all(|&b| b == 0x30), "Disk is back at Commit 2 (0x30)");
        }
        let remaining_backups = list_backups(&parent_path).unwrap();
        assert_eq!(remaining_backups.len(), 2, "Backup 3 should be cleaned, 1 and 2 remain");

        // 2. Revert to Backup 2 (Rollback Commit 2 / Steam -> Leaves disk at Commit 1 / Chrome)
        restore_backup_by_index(&parent_path, 2).unwrap();
        assert_eq!(std::fs::metadata(&parent_path).unwrap().len(), s1_size);
        {
            let p_file = File::open(&parent_path).unwrap();
            let mut p_vhd = VhdBackend::open(p_file).unwrap();
            let bat0 = p_vhd.bat[0];
            let mut buf = vec![0u8; block_size as usize];
            p_vhd.file.seek(SeekFrom::Start((bat0 as u64 + 1) * 512)).unwrap();
            p_vhd.file.read_exact(&mut buf).unwrap();
            assert!(buf.iter().all(|&b| b == 0x20), "Disk is back at Commit 1 (0x20)");
        }

        // 3. Revert to Backup 1 (Rollback Commit 1 / Chrome -> Leaves disk at Base 0x10)
        restore_backup_by_index(&parent_path, 1).unwrap();
        assert_eq!(std::fs::metadata(&parent_path).unwrap().len(), s0_size);
        {
            let p_file = File::open(&parent_path).unwrap();
            let mut p_vhd = VhdBackend::open(p_file).unwrap();
            let bat0 = p_vhd.bat[0];
            let mut buf = vec![0u8; block_size as usize];
            p_vhd.file.seek(SeekFrom::Start((bat0 as u64 + 1) * 512)).unwrap();
            p_vhd.file.read_exact(&mut buf).unwrap();
            assert!(buf.iter().all(|&b| b == 0x10), "Disk is back at original Base (0x10)");
        }

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
    #[test]
    fn test_small_block_child_sparse_and_merge() {
        let temp_dir = std::env::temp_dir().join(format!("vhd_small_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let parent_path = temp_dir.join("parent.vhd").to_string_lossy().to_string();
        let child_path = temp_dir.join("child.vhd").to_string_lossy().to_string();
        let parent_block = 2 * 1024 * 1024u32;
        create_test_vhd(&parent_path, 3, parent_block, &[4], &[(0, 0x11)]).unwrap();
        VhdBackend::create_differencing(&parent_path, &child_path).unwrap();
        let initial_len = std::fs::metadata(&child_path).unwrap().len();
        let child_file = std::fs::OpenOptions::new().read(true).write(true).open(&child_path).unwrap();
        let mut child = VhdBackend::open(child_file).unwrap();
        assert_eq!(child.vhd_block_size, 64 * 1024);
        let parent_file = File::open(&parent_path).unwrap();
        let parent = VhdBackend::open(parent_file).unwrap();
        let parent_opt = Some(parent);
        child.diff_write_blocks(&parent_opt, 0, 512, &[0xAAu8; 512]).unwrap();
        child.diff_write_blocks(&parent_opt, 600, 512, &[0xBBu8; 512]).unwrap();
        let delta = std::fs::metadata(&child_path).unwrap().len() - initial_len;
        assert_eq!(delta, 2 * (512 + 64 * 1024), "child must allocate only 64KB blocks, not 2MB");
        let mut buf = vec![0u8; 512];
        child.diff_read_blocks(&parent_opt, 0, 512, &mut buf).unwrap();
        assert_eq!(buf, vec![0xAAu8; 512]);
        child.diff_read_blocks(&parent_opt, 1, 512, &mut buf).unwrap();
        assert_eq!(buf, vec![0x11u8; 512]);
        child.diff_read_blocks(&parent_opt, 600, 512, &mut buf).unwrap();
        assert_eq!(buf, vec![0xBBu8; 512]);
        child.diff_read_blocks(&parent_opt, 601, 512, &mut buf).unwrap();
        assert_eq!(buf, vec![0x11u8; 512]);
        drop(child);
        drop(parent_opt);
        merge_vhd_sync(&child_path, &parent_path).unwrap();
        let p_file = File::open(&parent_path).unwrap();
        let mut merged = VhdBackend::open(p_file).unwrap();
        let mut buf1 = vec![0u8; 512];
        merged.read_blocks(0, 512, &mut buf1).unwrap();
        assert_eq!(buf1, vec![0xAAu8; 512]);
        merged.read_blocks(1, 512, &mut buf1).unwrap();
        assert_eq!(buf1, vec![0x11u8; 512]);
        merged.read_blocks(600, 512, &mut buf1).unwrap();
        assert_eq!(buf1, vec![0xBBu8; 512]);
        merged.read_blocks(601, 512, &mut buf1).unwrap();
        assert_eq!(buf1, vec![0x11u8; 512]);
        merged.read_blocks(3000, 512, &mut buf1).unwrap();
        assert_eq!(buf1, vec![0x11u8; 512]);
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
