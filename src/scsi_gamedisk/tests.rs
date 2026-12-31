    use super::*;

    #[test]
    fn test_inquiry_standard_and_vpd_b0() {
        let backend = Backend::new_dummy("RUSTISCS", "WindowsBoot", "1.00");

        // Standard Inquiry test
        let cdb_std = [0x12, 0x00, 0x00, 0x00, 36, 0x00];
        let res_std = handle_inquiry(&cdb_std, &backend, 0);
        match res_std {
            ScsiResult::Data { data, status } => {
                assert_eq!(status, 0x00);
                assert_eq!(data.len(), 36);
                assert_eq!(data[2], 0x06); // SPC-4
                assert_eq!(data[7] & 0x02, 0x02); // CmdQue = 1
                assert_eq!(&data[8..16], b"RUSTISCS");
                assert_eq!(&data[16..32], b"WindowsBoot     ");
                assert_eq!(&data[32..36], b"1.00");
            }
            _ => panic!("Expected ScsiResult::Data"),
        }

        // EVPD Page 0xB0 test (Block Limits)
        let cdb_b0 = [0x12, 0x01, 0xB0, 0x00, 64, 0x00];
        let res_b0 = handle_inquiry(&cdb_b0, &backend, 0);
        match res_b0 {
            ScsiResult::Data { data, status } => {
                assert_eq!(status, 0x00);
                assert_eq!(data[1], 0xB0);
            }
            _ => panic!("Expected ScsiResult::Data for VPD 0xB0"),
        }
    }

    #[test]
    fn test_unsupported_write_same_unmap_and_unknown_return_check_condition() {
        let backend = Backend::new_dummy("RUSTISCS", "WindowsBoot", "1.00");
        for cdb in [
            vec![0x41u8, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            vec![0x93u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            vec![0x42u8, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            vec![0xFEu8, 0, 0, 0, 0, 0],
        ] {
            match handle_scsi_command(&cdb, &backend, 512, &[0], 0) {
                ScsiResult::CheckCondition { key, asc, ascq } => {
                    assert_eq!((key, asc, ascq), (0x05, 0x20, 0x00));
                }
                _ => panic!("opcode 0x{:02X} harus CheckCondition", cdb[0]),
            }
        }
        let cdb_b0 = [0x12, 0x01, 0xB0, 0x00, 64, 0x00];
        if let ScsiResult::Data { data, .. } = handle_inquiry(&cdb_b0, &backend, 0) {
            assert_eq!(&data[20..24], &[0, 0, 0, 0]);
            assert_eq!(&data[28..32], &[0, 0, 0, 0]);
            assert_eq!(&data[36..40], &[0, 0, 0, 0]);
        } else {
            panic!("VPD B0 harus Data");
        }
    }

    #[test]
    fn test_inquiry_custom_vendor_and_product_branding() {
        let backend = Backend::new_dummy("SAMSUNG", "980 PRO NVMe", "2.00");

        let cdb_std = [0x12, 0x00, 0x00, 0x00, 36, 0x00];
        let res = handle_inquiry(&cdb_std, &backend, 0);
        match res {
            ScsiResult::Data { data, status } => {
                assert_eq!(status, 0x00);
                assert_eq!(data.len(), 36);
                // Vendor bytes 8..16 (8 bytes, padded with spaces)
                assert_eq!(&data[8..16], b"SAMSUNG ");
                // Product bytes 16..32 (16 bytes, padded with spaces)
                assert_eq!(&data[16..32], b"980 PRO NVMe    ");
                // Revision bytes 32..36 (4 bytes)
                assert_eq!(&data[32..36], b"2.00");
            }
            _ => panic!("Expected ScsiResult::Data"),
        }
    }
