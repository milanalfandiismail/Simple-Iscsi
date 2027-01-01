use super::*;
use std::io::Write;

pub(crate) fn vhd_geometry(size_bytes: u64) -> [u8; 4] {
    let sectors = size_bytes / 512;
    let heads = 16u64;
    let sectors_per_track = 63u64;
    let cylinders = sectors / (heads * sectors_per_track);
    let cyl = cylinders.clamp(1, 65535) as u16;
    let [hi, lo] = cyl.to_be_bytes();
    [hi, lo, heads as u8, sectors_per_track as u8]
}

impl VhdBackend {
    pub fn create_dynamic_mountable(path: &str, current_size: u64) -> io::Result<()> {
        info!("Membuat dynamic VHD mountable: {} ({} bytes)", path, current_size);
        if current_size < 512 * 1024 || current_size % 512 != 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "ukuran VHD tidak valid"));
        }
        let vhd_block_size: u32 = 2 * 1024 * 1024;
        let table_offset: u64 = 1536;
        let max_table_entries = ((current_size + vhd_block_size as u64 - 1) / vhd_block_size as u64) as u32;
        let bat_size = max_table_entries as u64 * 4;
        let data_start = ((table_offset + bat_size + 511) / 512) * 512;
        let uuid_bytes = *uuid::Uuid::new_v4().as_bytes();

        let mut header = vec![0u8; 1024];
        header[0..8].copy_from_slice(b"cxsparse");
        header[8..16].copy_from_slice(&0xFFFFFFFFFFFFFFFFu64.to_be_bytes());
        header[16..24].copy_from_slice(&table_offset.to_be_bytes());
        header[24..28].copy_from_slice(&0x00010000u32.to_be_bytes());
        header[28..32].copy_from_slice(&max_table_entries.to_be_bytes());
        header[32..36].copy_from_slice(&vhd_block_size.to_be_bytes());
        let header_checksum = calculate_vhd_checksum(&header, 36);
        header[36..40].copy_from_slice(&header_checksum.to_be_bytes());

        let mut footer = vec![0u8; 512];
        footer[0..8].copy_from_slice(b"conectix");
        footer[8..12].copy_from_slice(&0x00000002u32.to_be_bytes());
        footer[12..16].copy_from_slice(&0x00010000u32.to_be_bytes());
        footer[16..24].copy_from_slice(&512u64.to_be_bytes());
        footer[24..28].copy_from_slice(&0u32.to_be_bytes());
        footer[28..32].copy_from_slice(b"win ");
        footer[32..36].copy_from_slice(&0x00050003u32.to_be_bytes());
        footer[36..40].copy_from_slice(b"Wi2k");
        footer[40..48].copy_from_slice(&current_size.to_be_bytes());
        footer[48..56].copy_from_slice(&current_size.to_be_bytes());
        footer[56..60].copy_from_slice(&vhd_geometry(current_size));
        footer[60..64].copy_from_slice(&3u32.to_be_bytes());
        footer[68..84].copy_from_slice(&uuid_bytes);
        let footer_checksum = calculate_vhd_checksum(&footer, 64);
        footer[64..68].copy_from_slice(&footer_checksum.to_be_bytes());

        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(1 | 2 | 4);
        }
        let mut file = options.open(path)?;
        file.write_all(&footer)?;
        file.write_all(&header)?;
        file.seek(SeekFrom::Start(table_offset))?;
        let bat = vec![0xFFu8; bat_size as usize];
        file.write_all(&bat)?;
        let pos = 512 + 1024 + bat_size;
        if data_start > pos {
            file.write_all(&vec![0u8; (data_start - pos) as usize])?;
        }
        file.seek(SeekFrom::Start(data_start))?;
        file.write_all(&footer)?;
        file.sync_all()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_dynamic_mountable_standar() {
        let path = std::env::temp_dir().join(format!("mountable_{}.vhd", uuid::Uuid::new_v4()));
        let size = 20 * 1024 * 1024u64;
        VhdBackend::create_dynamic_mountable(path.to_str().unwrap(), size).unwrap();
        let data = std::fs::read(&path).unwrap();
        assert_eq!(&data[0..8], b"conectix");
        assert_eq!(&data[512..520], b"cxsparse");
        assert_eq!(u64::from_be_bytes(data[16..24].try_into().unwrap()), 512);
        assert_eq!(u32::from_be_bytes(data[12..16].try_into().unwrap()), 0x00010000);
        assert_eq!(u32::from_be_bytes(data[32..36].try_into().unwrap()), 0x00050003);
        assert_eq!(u32::from_be_bytes(data[60..64].try_into().unwrap()), 3);
        assert_eq!(&data[data.len() - 512..data.len() - 504], b"conectix");
        let footer_checksum = u32::from_be_bytes(data[data.len() - 512 + 64..data.len() - 512 + 68].try_into().unwrap());
        assert_eq!(footer_checksum, calculate_vhd_checksum(&data[data.len() - 512..], 64));
        let bat = 1536usize;
        assert_eq!(u32::from_be_bytes(data[bat..bat + 4].try_into().unwrap()), 0xFFFFFFFF);
        let geo = &data[data.len() - 512 + 56..data.len() - 512 + 60];
        assert_eq!(geo[2], 16);
        assert_eq!(geo[3], 63);
        let _ = std::fs::remove_file(path);
    }
}
