#[cfg(test)]
mod tests {
    use crate::backend::Backend;
    use crate::scsi_gamedisk::ScsiResult;
    use std::fs;

    fn temp_iso(len: usize) -> (String, Backend) {
        let path = format!("{}/iso_{}.iso", std::env::temp_dir().display(), uuid::Uuid::new_v4());
        let data: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
        fs::write(&path, &data).unwrap();
        let backend = Backend::new_raw(&path, 2048, "RUSTISCS", "Virtual CD", "1.00").unwrap();
        (path, backend)
    }

    #[test]
    fn iso_backend_detected_and_sized() {
        let (path, backend) = temp_iso(2048 * 40 + 300);
        assert!(backend.is_iso());
        assert_eq!(backend.block_size(), 2048);
        assert_eq!(backend.total_size(), 2048 * 40);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn iso_read_returns_sector_data() {
        let (path, backend) = temp_iso(2048 * 4);
        let mut cdb = [0u8; 16];
        cdb[0] = 0x88;
        cdb[9] = 1;
        cdb[13] = 1;
        let r = crate::scsi_imagedisk::handle_iso_scsi(&cdb, &backend, 2048, &[0], 0);
        match r {
            ScsiResult::Data { data, status } => {
                assert_eq!(status, 0);
                assert_eq!(data.len(), 2048);
                assert_eq!(data[0], (2048u32 % 251) as u8);
            }
            _ => panic!("harus Data"),
        }
        let _ = fs::remove_file(path);
    }

    #[test]
    fn iso_write_is_write_protected() {
        let (path, backend) = temp_iso(2048 * 4);
        let r = crate::scsi_imagedisk::handle_iso_scsi(&[0x2A, 0, 0, 0, 0, 0, 1, 0, 1, 0], &backend, 2048, &[0], 0);
        match r {
            ScsiResult::CheckCondition { key, asc, ascq } => {
                assert_eq!((key, asc, ascq), (0x07, 0x27, 0x00));
            }
            _ => panic!("harus CheckCondition write protected"),
        }
        let _ = fs::remove_file(path);
    }

    #[test]
    fn iso_inquiry_reports_cdrom() {
        let (path, backend) = temp_iso(2048 * 2);
        let mut cdb = [0u8; 6];
        cdb[0] = 0x12;
        cdb[4] = 36;
        match crate::scsi_imagedisk::handle_iso_scsi(&cdb, &backend, 2048, &[0], 0) {
            ScsiResult::Data { data, .. } => {
                assert_eq!(data[0], 0x05);
                assert_eq!(data[1] & 0x80, 0x80);
            }
            _ => panic!("harus Data"),
        }
        let _ = fs::remove_file(path);
    }
}
