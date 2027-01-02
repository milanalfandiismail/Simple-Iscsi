use super::*;

pub fn handle_iso_scsi(
    cdb: &[u8],
    backend: &Backend,
    block_size: u64,
    active_luns: &[u8],
    lun_id: u8,
) -> ScsiResult {
    let opcode = cdb[0];
    match opcode {
        0x12 => handle_iso_inquiry(cdb, backend, lun_id),
        0x25 | 0x9E => scsi_gamedisk::handle_scsi_command(cdb, backend, block_size, active_luns, lun_id),
        0x28 | 0x88 => handle_iso_read(cdb, backend, block_size),
        0x2A | 0x8A | 0x41 | 0x42 | 0x93 => {
            ScsiResult::CheckCondition { key: 0x07, asc: 0x27, ascq: 0x00 }
        }
        0x1A => {
            let page_code = cdb[2] & 0x3F;
            let alloc_len = cdb[4] as usize;
            let mut data = crate::pdu::imagedisk::build_mode_sense_6(page_code, block_size);
            if data.len() > alloc_len { data.truncate(alloc_len); }
            ScsiResult::Data { data, status: 0x00 }
        }
        0x5A => {
            let page_code = cdb[2] & 0x3F;
            let alloc_len = u16::from_be_bytes([cdb[7], cdb[8]]) as usize;
            let data = crate::pdu::imagedisk::build_mode_sense_10(page_code, block_size, alloc_len);
            ScsiResult::Data { data, status: 0x00 }
        }
        0xB7 => {
            let alloc_len = u16::from_be_bytes([cdb[7], cdb[8]]) as usize;
            let mut data = vec![0u8; 12];
            let last = backend.total_size() / block_size;
            data[0..4].copy_from_slice(&(last.min(u32::MAX as u64) as u32).to_be_bytes());
            data[4..8].copy_from_slice(&(block_size as u32).to_be_bytes());
            data[8] = 0x00;
            if data.len() > alloc_len { data.truncate(alloc_len); }
            ScsiResult::Data { data, status: 0x00 }
        }
        0xA0 => {
            let lun_list_len = (active_luns.len() * 8) as u32;
            let mut data = vec![0u8; 8 + active_luns.len() * 8];
            data[0..4].copy_from_slice(&lun_list_len.to_be_bytes());
            for (i, &id) in active_luns.iter().enumerate() {
                data[8 + i * 8 + 1] = id;
            }
            let alloc_len = u32::from_be_bytes(cdb[6..10].try_into().unwrap()) as usize;
            if data.len() > alloc_len { data.truncate(alloc_len); }
            ScsiResult::Data { data, status: 0x00 }
        }
        _ => scsi_gamedisk::handle_scsi_command(cdb, backend, block_size, active_luns, lun_id),
    }
}

fn handle_iso_read(cdb: &[u8], backend: &Backend, block_size: u64) -> ScsiResult {
    let (lba, num_blocks) = if cdb[0] == 0x88 {
        (u64::from_be_bytes(cdb[2..10].try_into().unwrap()), u32::from_be_bytes(cdb[10..14].try_into().unwrap()))
    } else {
        (u32::from_be_bytes(cdb[2..6].try_into().unwrap()) as u64, u16::from_be_bytes(cdb[7..9].try_into().unwrap()) as u32)
    };
    let total_bytes = (num_blocks as u64) * block_size;
    let mut data = vec![0u8; total_bytes as usize];
    if backend.read_blocks(lba, num_blocks, &mut data).is_err() {
        return ScsiResult::CheckCondition { key: 0x03, asc: 0x11, ascq: 0x00 };
    }
    ScsiResult::Data { data, status: 0x00 }
}

fn handle_iso_inquiry(cdb: &[u8], backend: &Backend, lun_id: u8) -> ScsiResult {
    let evpd = (cdb[1] & 0x01) != 0;
    let page_code = cdb[2];
    let alloc_len = cdb[4] as usize;
    let mut response_data = Vec::new();
    if evpd {
        match page_code {
            0x00 => response_data.extend_from_slice(&[0x00, 0x00, 0x00, 6, 0x00, 0x80, 0x83, 0xB0, 0xB1, 0xB2]),
            0x80 => {
                let serial = format!("ISO{:04}", lun_id);
                response_data.extend_from_slice(&[0x00, 0x80, 0x00, serial.len() as u8]);
                response_data.extend_from_slice(serial.as_bytes());
            }
            0x83 => {
                let name_str = format!("iqn.2024-01.com.imagedisk:lun{}", lun_id);
                let payload_len = 20 + 4 + name_str.len();
                response_data.extend_from_slice(&[0x00, 0x83, ((payload_len >> 8) & 0xFF) as u8, (payload_len & 0xFF) as u8]);
                let mut naa = vec![0u8; 20];
                naa[0] = 0x01; naa[1] = 0x03; naa[3] = 0x10; naa[4] = 0x60;
                naa[11] = lun_id;
                naa[12..20].copy_from_slice(&[0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88]);
                response_data.extend_from_slice(&naa);
                let mut desc_name = vec![0u8; 4 + name_str.len()];
                desc_name[0] = 0x02; desc_name[1] = 0x08; desc_name[3] = name_str.len() as u8;
                desc_name[4..].copy_from_slice(name_str.as_bytes());
                response_data.extend_from_slice(&desc_name);
            }
            0xB0 => {
                response_data.extend_from_slice(&[0x00, 0xB0, 0x00, 0x3C]);
                let mut page_b0 = [0u8; 60];
                page_b0[2..4].copy_from_slice(&(8u16).to_be_bytes());
                page_b0[4..8].copy_from_slice(&(8192u32).to_be_bytes());
                page_b0[8..12].copy_from_slice(&(4096u32).to_be_bytes());
                page_b0[12..16].copy_from_slice(&(8192u32).to_be_bytes());
                response_data.extend_from_slice(&page_b0);
            }
            0xB1 => {
                response_data.extend_from_slice(&[0x00, 0xB1, 0x00, 0x3C]);
                response_data.extend_from_slice(&[0x00; 60]);
            }
            0xB2 => response_data.extend_from_slice(&[0x00, 0xB2, 0x00, 0x04, 0x00, 0xE0, 0x00, 0x00]),
            _ => return ScsiResult::CheckCondition { key: 0x05, asc: 0x24, ascq: 0x00 },
        }
    } else {
        response_data.extend_from_slice(&[0x05, 0x80, 0x06, 0x02, 31, 0x00, 0x00, 0x02]);
        let mut vendor = vec![b' '; 8];
        let v_bytes = backend.vendor_id.as_bytes();
        vendor[..std::cmp::min(8, v_bytes.len())].copy_from_slice(&v_bytes[..std::cmp::min(8, v_bytes.len())]);
        response_data.extend_from_slice(&vendor);
        let mut product = vec![b' '; 16];
        let p_bytes = backend.product_id.as_bytes();
        product[..std::cmp::min(16, p_bytes.len())].copy_from_slice(&p_bytes[..std::cmp::min(16, p_bytes.len())]);
        response_data.extend_from_slice(&product);
        let mut rev = vec![b' '; 4];
        let r_bytes = backend.product_revision.as_bytes();
        rev[..std::cmp::min(4, r_bytes.len())].copy_from_slice(&r_bytes[..std::cmp::min(4, r_bytes.len())]);
        response_data.extend_from_slice(&rev);
    }
    if alloc_len > 0 && response_data.len() > alloc_len { response_data.truncate(alloc_len); }
    ScsiResult::Data { data: response_data, status: 0x00 }
}
