    use super::*;

    #[test]
    fn test_mark_sparse_physical_size_tracks_writes() {
        let path = std::env::temp_dir().join(format!("sparse_{}.bin", uuid::Uuid::new_v4()));
        let file = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&path).unwrap();
        mark_sparse(&file).unwrap();
        file.set_len(8 * 1024 * 1024).unwrap();
        file_write_all_at(&file, 0, &vec![0xABu8; 4096]).unwrap();
        file.sync_all().unwrap();
        let allocated = allocated_size(&path).unwrap();
        assert!(allocated >= 4096, "allocated={}", allocated);
        assert!(allocated < 256 * 1024, "allocated={}", allocated);
        let _ = std::fs::remove_file(&path);
    }
