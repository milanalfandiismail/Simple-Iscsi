use super::*;
use std::io::Write;

    #[test]
    fn test_sparse_dynamic_vhd_allocated_size_tracks_writes() {
        let path = std::env::temp_dir().join(format!("sparse_dyn_{}.vhd", uuid::Uuid::new_v4()));
        let path_str = path.to_str().unwrap();
        VhdBackend::create_dynamic(path_str, 8 * 1024 * 1024, 128 * 1024).unwrap();
        assert_eq!(vhd_bat_first_entry(path_str), 0);
        let f = std::fs::OpenOptions::new().read(true).write(true).open(&path).unwrap();
        let mut vhd = VhdBackend::open(f).unwrap();
        vhd.write_overlay_blocks(0, 512, &vec![0xCDu8; 512]).unwrap();
        drop(vhd);
        let allocated = crate::fs_utils::allocated_size(&path).unwrap();
        let logical = std::fs::metadata(&path).unwrap().len();
        assert!(allocated < 128 * 1024, "allocated={}", allocated);
        assert_ne!(vhd_bat_first_entry(path_str), 0);
        assert!(logical >= 128 * 1024, "logical={}", logical);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn test_sparse_differencing_vhd_allocated_size_tracks_writes() {
        let dir = std::env::temp_dir();
        let parent = dir.join(format!("sparse_parent_{}.vhd", uuid::Uuid::new_v4()));
        let child = dir.join(format!("sparse_child_{}.vhd", uuid::Uuid::new_v4()));
        VhdBackend::create_dynamic(parent.to_str().unwrap(), 8 * 1024 * 1024, 2 * 1024 * 1024).unwrap();
        VhdBackend::create_differencing(parent.to_str().unwrap(), child.to_str().unwrap()).unwrap();
        let f = std::fs::OpenOptions::new().read(true).write(true).open(&child).unwrap();
        let mut vhd = VhdBackend::open(f).unwrap();
        vhd.diff_write_blocks(&None, 0, 512, &vec![0xEEu8; 512]).unwrap();
        drop(vhd);
        let allocated = crate::fs_utils::allocated_size(&child).unwrap();
        assert!(allocated < 128 * 1024, "allocated={}", allocated);
        let _ = std::fs::remove_file(parent);
        let _ = std::fs::remove_file(child);
    }

    #[test]
    fn test_sparse_bat_zero_is_unallocated() {
        let path = std::env::temp_dir().join(format!("sparse_zero_bat_{}.vhd", uuid::Uuid::new_v4()));
        let path_str = path.to_str().unwrap();
        VhdBackend::create_dynamic(path_str, 8 * 1024 * 1024, 128 * 1024).unwrap();
        assert_eq!(vhd_bat_first_entry(path_str), 0);
        let f = std::fs::OpenOptions::new().read(true).write(true).open(&path).unwrap();
        let vhd = VhdBackend::open(f).unwrap();
        assert_eq!(vhd.bat[0], 0xFFFFFFFF);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn test_diff_zero_overwrite_parent_returns_zero() {
        let dir = std::env::temp_dir();
        let parent_path = dir.join(format!("zero_parent_{}.vhd", uuid::Uuid::new_v4()));
        let child_path = dir.join(format!("zero_child_{}.vhd", uuid::Uuid::new_v4()));
        VhdBackend::create_dynamic(parent_path.to_str().unwrap(), 8 * 1024 * 1024, 64 * 1024).unwrap();
        {
            let f = std::fs::OpenOptions::new().read(true).write(true).open(&parent_path).unwrap();
            let mut parent = VhdBackend::open(f).unwrap();
            parent.write_overlay_blocks(0, 512, &vec![0x11u8; 512]).unwrap();
            parent.file.sync_all().unwrap();
        }
        VhdBackend::create_differencing(parent_path.to_str().unwrap(), child_path.to_str().unwrap()).unwrap();
        let pf = File::open(&parent_path).unwrap();
        let parent_opt = Some(VhdBackend::open(pf).unwrap());
        let cf = std::fs::OpenOptions::new().read(true).write(true).open(&child_path).unwrap();
        let mut child = VhdBackend::open(cf).unwrap();
        let mut buf = vec![0u8; 512];
        child.diff_write_blocks(&parent_opt, 0, 512, &vec![0xAAu8; 512]).unwrap();
        child.diff_read_blocks(&parent_opt, 0, 512, &mut buf).unwrap();
        assert_eq!(buf[0], 0xAA);
        child.diff_write_blocks(&parent_opt, 0, 512, &vec![0u8; 512]).unwrap();
        child.diff_read_blocks(&parent_opt, 0, 512, &mut buf).unwrap();
        assert!(buf.iter().all(|&b| b == 0), "zero overwrite must not fall back to parent");
        let _ = std::fs::remove_file(&parent_path);
        let _ = std::fs::remove_file(&child_path);
    }

    #[test]
    fn test_overlay_zero_overwrite_and_sparse_new_block() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("zero_overlay_{}.vhd", uuid::Uuid::new_v4()));
        let raw = vec![0x11u8; 4 * 1024 * 1024];
        VhdBackend::create_dynamic(path.to_str().unwrap(), 4 * 1024 * 1024, 2 * 1024 * 1024).unwrap();
        let f = std::fs::OpenOptions::new().read(true).write(true).open(&path).unwrap();
        let mut vhd = VhdBackend::open(f).unwrap();
        let mut buf = vec![0u8; 512];
        let read_raw = |lba: u64, slice: &mut [u8]| {
            let off = (lba * 512) as usize;
            slice.copy_from_slice(&raw[off..off + slice.len()]);
            Ok(())
        };
        vhd.write_overlay_blocks(0, 512, &vec![0xAAu8; 512]).unwrap();
        vhd.write_overlay_blocks(0, 512, &vec![0u8; 512]).unwrap();
        vhd.read_overlay_blocks(0, 512, &mut buf, read_raw.clone()).unwrap();
        assert!(buf.iter().all(|&b| b == 0), "zero overwrite must not read raw base");
        let before = crate::fs_utils::allocated_size(&path).unwrap();
        vhd.write_overlay_blocks(4096, 512, &vec![0u8; 512]).unwrap();
        vhd.read_overlay_blocks(4096, 512, &mut buf, read_raw).unwrap();
        assert!(buf.iter().all(|&b| b == 0));
        let after = crate::fs_utils::allocated_size(&path).unwrap();
        assert!(after < 256 * 1024, "zero new block allocated too much: before={} after={}", before, after);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn test_sparse_bat_differencing_zero_is_unallocated() {
        let dir = std::env::temp_dir();
        let parent = dir.join(format!("sparse_zero_parent_{}.vhd", uuid::Uuid::new_v4()));
        let child = dir.join(format!("sparse_zero_child_{}.vhd", uuid::Uuid::new_v4()));
        VhdBackend::create_dynamic(parent.to_str().unwrap(), 8 * 1024 * 1024, 2 * 1024 * 1024).unwrap();
        VhdBackend::create_differencing(parent.to_str().unwrap(), child.to_str().unwrap()).unwrap();
        assert_eq!(vhd_bat_first_entry(child.to_str().unwrap()), 0);
        let f = std::fs::OpenOptions::new().read(true).write(true).open(&child).unwrap();
        let vhd = VhdBackend::open(f).unwrap();
        assert_eq!(vhd.bat[0], 0xFFFFFFFF);
        let _ = std::fs::remove_file(parent);
        let _ = std::fs::remove_file(child);
    }
