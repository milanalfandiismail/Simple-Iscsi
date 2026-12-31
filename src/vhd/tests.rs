use super::*;
use std::io::Write;

    #[test]
    fn test_dynamic_overlay_raw_fallback() {
        let dir = std::env::temp_dir();
        let raw_path = dir.join(format!("raw_overlay_{}.bin", uuid::Uuid::new_v4()));
        let vhd_path = dir.join(format!("overlay_{}.vhd", uuid::Uuid::new_v4()));
        let block_size = 512u64;
        let total = 4 * 1024 * 1024u64;
        let raw = vec![0x11u8; total as usize];
        std::fs::write(&raw_path, &raw).unwrap();

        VhdBackend::create_dynamic(vhd_path.to_str().unwrap(), total, 2 * 1024 * 1024).unwrap();
        let f = std::fs::OpenOptions::new().read(true).write(true).open(&vhd_path).unwrap();
        let mut vhd = VhdBackend::open(f).unwrap();
        vhd.write_overlay_blocks(0, block_size, &vec![0xAAu8; 512]).unwrap();

        let mut buf = vec![0u8; 1024];
        vhd.read_overlay_blocks(0, block_size, &mut buf, |lba, slice| {
            let off = (lba * block_size) as usize;
            slice.copy_from_slice(&raw[off..off + slice.len()]);
            Ok(())
        }).unwrap();
        assert_eq!(&buf[0..4], &[0xAAu8; 4]);
        assert_eq!(&buf[512..516], &[0x11u8; 4]);

        let meta = std::fs::metadata(&vhd_path).unwrap().len();
        assert!(meta < total, "overlay harus lebih kecil dari virtual disk");
        let _ = std::fs::remove_file(&vhd_path);
        let _ = std::fs::remove_file(&raw_path);
    }

    #[test]
    fn test_fixed_vhd_detection_and_read() {
        let dir = std::env::temp_dir();
        let path = dir.join("test_fixed.vhd");
        let path_str = path.to_str().unwrap();

        // Create a mock fixed VHD: 1 MB data + 512-byte footer at EOF
        {
            let mut file = File::create(&path).unwrap();
            let data = vec![0xABu8; 1024 * 1024]; // 1MB payload
            file.write_all(&data).unwrap();

            let mut footer = vec![0u8; 512];
            footer[0..8].copy_from_slice(b"conectix");
            footer[16..24].copy_from_slice(&0xFFFFFFFFFFFFFFFFu64.to_be_bytes()); // data_offset for fixed
            footer[48..56].copy_from_slice(&(1024 * 1024u64).to_be_bytes());
            footer[60..64].copy_from_slice(&2u32.to_be_bytes()); // type 2 = Fixed
            file.write_all(&footer).unwrap();
        }

        // Open and read
        let file = File::open(&path).unwrap();
        let vhd = VhdBackend::open(file).unwrap();
        assert_eq!(vhd.disk_type, 2);
        assert_eq!(vhd.current_size, 1024 * 1024);

        let mut buf = vec![0u8; 1024];
        vhd.read_blocks(0, 512, &mut buf).unwrap();
        assert_eq!(buf[0], 0xAB);
        assert_eq!(buf[1023], 0xAB);

        let _ = std::fs::remove_file(path);
    }
