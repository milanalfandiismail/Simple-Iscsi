use super::*;

impl VhdBackend {
    pub fn open(mut file: File) -> io::Result<Self> {
        let file_len = file.metadata()?.len();
        if file_len < 512 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "File VHD terlalu kecil (< 512 bytes)"));
        }

        // 1. Coba baca footer kanonikal dari EOF - 512 (spesifikasi resmi Microsoft VHD)
        let mut footer = [0u8; 512];
        file.seek(SeekFrom::Start(file_len - 512))?;
        file.read_exact(&mut footer)?;

        // 2. Jika di EOF bukan "conectix", coba fallback ke offset 0 (copy footer pada dynamic/diff VHD)
        if &footer[0..8] != b"conectix" {
            file.seek(SeekFrom::Start(0))?;
            file.read_exact(&mut footer)?;
        }

        let cookie = &footer[0..8];
        if cookie != b"conectix" {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Invalid VHD signature"));
        }

        let disk_type = u32::from_be_bytes(footer[60..64].try_into().unwrap());
        if disk_type != 2 && disk_type != 3 && disk_type != 4 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Only Fixed (2), Dynamic (3), and Differencing (4) VHD supported, got type {}", disk_type),
            ));
        }

        let current_size = u64::from_be_bytes(footer[48..56].try_into().unwrap());
        let data_offset = u64::from_be_bytes(footer[16..24].try_into().unwrap());

        // Handle Fixed VHD (type 2) — raw flat sectors, no BAT, no dynamic header
        if disk_type == 2 {
            info!("VHD Info (Fixed VHD): size={} bytes", current_size);
            return Ok(Self {
                file,
                bat: Vec::new(),
                vhd_block_size: 512,
                sector_bitmap_size: 0,
                current_size,
                disk_type,
                table_offset: 0,
                max_table_entries: 0,
                parent_path: None,
                parent_uuid: None,
            });
        }

        // Read dynamic header (mengikuti data_offset dari footer, default 512)
        let header_offset = if data_offset >= 512 && data_offset < file_len && data_offset != 0xFFFFFFFFFFFFFFFF {
            data_offset
        } else {
            512
        };
        let mut header = [0u8; 1024];
        file.seek(SeekFrom::Start(header_offset))?;
        file.read_exact(&mut header)?;

        let header_cookie = &header[0..8];
        if header_cookie != b"cxsparse" {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Invalid VHD dynamic header signature"));
        }

        let table_offset = u64::from_be_bytes(header[16..24].try_into().unwrap());
        let max_table_entries = u32::from_be_bytes(header[28..32].try_into().unwrap());
        let vhd_block_size = u32::from_be_bytes(header[32..36].try_into().unwrap());

        // Parse parent info for differencing disk (type 4)
        let (parent_path, parent_uuid) = if disk_type == 4 {
            let uuid: [u8; 16] = header[40..56].try_into().unwrap();
            // Parent unicode name at header offset 64, 512 bytes UTF-16LE, null-terminated
            let parent_raw = &header[64..576];
            let mut name = String::new();
            for chunk in parent_raw.chunks(2) {
                if chunk.len() < 2 { break; }
                let ch = u16::from_le_bytes([chunk[0], chunk[1]]);
                if ch == 0 { break; } // null terminator
                if let Some(c) = char::from_u32(ch as u32) {
                    name.push(c);
                }
            }
            info!("VHD differencing: parent={}", name);
            (Some(name), Some(uuid))
        } else {
            (None, None)
        };

        // Sector bitmap size in sectors (512 bytes each)
        let sectors_per_block = vhd_block_size / 512;
        let mut bitmap_bytes = (sectors_per_block + 7) / 8;
        if bitmap_bytes % 512 != 0 {
            bitmap_bytes = ((bitmap_bytes / 512) + 1) * 512;
        }
        let sector_bitmap_size = bitmap_bytes;

        info!("VHD Info: size={} block_size={} table_entries={} table_offset={} type={}",
            current_size, vhd_block_size, max_table_entries, table_offset, disk_type);

        // Read BAT
        file.seek(SeekFrom::Start(table_offset))?;
        let mut bat_bytes = vec![0u8; (max_table_entries * 4) as usize];
        file.read_exact(&mut bat_bytes)?;

        let mut bat = Vec::with_capacity(max_table_entries as usize);
        for chunk in bat_bytes.chunks_exact(4) {
            let value = u32::from_be_bytes(chunk.try_into().unwrap());
            bat.push(if value == 0 { 0xFFFFFFFF } else { value });
        }

        Ok(VhdBackend {
            file,
            bat,
            vhd_block_size,
            sector_bitmap_size,
            current_size,
            disk_type,
            table_offset,
            max_table_entries,
            parent_path,
            parent_uuid,
        })
    }

}
