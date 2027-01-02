//! SCSI handler khusus ImageDisk (Windows iSCSI sanboot)
//! Menangani MODE SENSE, VERIFY, START STOP UNIT, dll yang dibutuhkan Windows Boot Manager

use crate::backend::Backend;
use crate::pdu::imagedisk;
use crate::scsi_gamedisk::{self, ScsiResult};

/// ImageDisk SCSI command handler — intercepts Windows-specific commands
/// before delegating to scsi_gamedisk for shared SCSI commands
pub fn handle_imagedisk_scsi(
    cdb: &[u8],
    backend: &Backend,
    block_size: u64,
    active_luns: &[u8],
    lun_id: u8,
) -> ScsiResult {
    let opcode = cdb[0];

    match opcode {
        // INQUIRY (0x12) — Windows Boot Manager & Storport SAN Boot requirements
        0x12 => handle_imagedisk_inquiry(cdb, backend, lun_id),

        // MODE SENSE (6) / (10) — Windows Boot Manager requirements
        0x1A | 0x5A => {
            let page_code = cdb[2] & 0x3F;
            if opcode == 0x1A {
                let alloc_len = cdb[4] as usize;
                let mut data = imagedisk::build_mode_sense_6(page_code, block_size);
                if data.len() > alloc_len {
                    data.truncate(alloc_len);
                }
                return ScsiResult::Data { data, status: 0x00 };
            } else {
                let alloc_len = u16::from_be_bytes([cdb[7], cdb[8]]) as usize;
                let data = imagedisk::build_mode_sense_10(page_code, block_size, alloc_len);
                return ScsiResult::Data { data, status: 0x00 };
            }
        }
        // VERIFY (10) — Windows sends this, no-op for VHD
        0x2F => {
            return ScsiResult::Status { status: 0x00 };
        }
        // START STOP UNIT
        0x1B => {
            return ScsiResult::Status { status: 0x00 };
        }
        // REPORT LUNS — agar Windows lihat semua LUN di target ini
        0xA0 => {
            let lun_list_len = (active_luns.len() * 8) as u32;
            let mut data = vec![0u8; 8 + active_luns.len() * 8];
            data[0..4].copy_from_slice(&lun_list_len.to_be_bytes());
            for (i, &lun_id) in active_luns.iter().enumerate() {
                let offset = 8 + i * 8;
                data[offset] = 0;
                data[offset + 1] = lun_id;
            }
            let alloc_len = u32::from_be_bytes(cdb[6..10].try_into().unwrap()) as usize;
            if data.len() > alloc_len {
                data.truncate(alloc_len);
            }
            return ScsiResult::Data { data, status: 0x00 };
        }
        // READ (16)
        0x88 => {
            return scsi_gamedisk::handle_scsi_command(cdb, backend, block_size, active_luns, lun_id);
        }
        // WRITE (16) — handled by handle_scsi_cmd dispatch (line 144 of scsi_handler)
        0x8A => {
            return ScsiResult::Status { status: 0x00 };
        }
        // SERVICE ACTION IN (16)
        0x9E => {
            return scsi_gamedisk::handle_scsi_command(cdb, backend, block_size, active_luns, lun_id);
        }
        // All other commands → delegate to scsi_gamedisk
        _ => scsi_gamedisk::handle_scsi_command(cdb, backend, block_size, active_luns, lun_id),
    }
}

mod inquiry;
mod iso;

pub use iso::handle_iso_scsi;
use inquiry::handle_imagedisk_inquiry;
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_imagedisk_inquiry_standard_and_vpd() {
        let backend = Backend::new_dummy("CCBoot", "ImageDisk", "1.00");

        // 1. Standard INQUIRY
        let cdb_std = [0x12, 0x00, 0x00, 0x00, 36, 0x00];
        let res_std = handle_imagedisk_scsi(&cdb_std, &backend, 512, &[0], 0);
        match res_std {
            ScsiResult::Data { data, status } => {
                assert_eq!(status, 0x00);
                assert_eq!(data.len(), 36);
                assert_eq!(data[2], 0x06); // SPC-4
                assert_eq!(data[7] & 0x02, 0x02); // CmdQue = 1
                assert_eq!(&data[8..16], b"CCBoot  ");
                assert_eq!(&data[16..32], b"ImageDisk       ");
            }
            _ => panic!("Expected ScsiResult::Data for Standard INQUIRY"),
        }

        // 2. VPD 0x83 (Device Identification)
        let cdb_83 = [0x12, 0x01, 0x83, 0x00, 64, 0x00];
        let res_83 = handle_imagedisk_scsi(&cdb_83, &backend, 512, &[0], 0);
        match res_83 {
            ScsiResult::Data { data, status } => {
                assert_eq!(status, 0x00);
                assert_eq!(data[1], 0x83);
                // Must contain imagedisk target identifier, not gamedisk
                let s = String::from_utf8_lossy(&data);
                assert!(s.contains("imagedisk:lun0"), "VPD 0x83 must contain imagedisk identifier: {}", s);
                // Must contain NAA descriptor (Type 3)
                assert_eq!(data[5] & 0x0F, 0x03, "VPD 0x83 first descriptor must be NAA type 3");
            }
            _ => panic!("Expected ScsiResult::Data for VPD 0x83"),
        }

        // 3. VPD 0xB0 (Block Limits)
        let cdb_b0 = [0x12, 0x01, 0xB0, 0x00, 64, 0x00];
        let res_b0 = handle_imagedisk_scsi(&cdb_b0, &backend, 512, &[0], 0);
        match res_b0 {
            ScsiResult::Data { data, status } => {
                assert_eq!(status, 0x00);
                assert_eq!(data[1], 0xB0);
                let opt_gran = u16::from_be_bytes([data[6], data[7]]);
                assert_eq!(opt_gran, 8, "Optimal transfer length granularity must be 8 blocks (4K)");
                let max_xfer = u32::from_be_bytes([data[8], data[9], data[10], data[11]]);
                assert_eq!(max_xfer, 8192, "Max transfer length must be 8192 blocks (4MB)");
            }
            _ => panic!("Expected ScsiResult::Data for VPD 0xB0"),
        }
    }
}
