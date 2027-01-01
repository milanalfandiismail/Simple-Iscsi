use crate::vhd::VhdBackend;

pub struct GptImage {
    pub mbr: [u8; 512],
    pub primary_header: [u8; 512],
    pub entries: Vec<u8>,
    pub backup_entries: Vec<u8>,
    pub backup_header: [u8; 512],
}

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn put_u32(buf: &mut [u8], off: usize, v: u32) { buf[off..off + 4].copy_from_slice(&v.to_le_bytes()); }
fn put_u64(buf: &mut [u8], off: usize, v: u64) { buf[off..off + 8].copy_from_slice(&v.to_le_bytes()); }
fn uuid_bytes() -> [u8; 16] { *uuid::Uuid::new_v4().as_bytes() }

fn header(current: u64, backup: u64, first: u64, last: u64, disk_guid: &[u8; 16], entries_lba: u64, entries_crc: u32) -> [u8; 512] {
    let mut h = [0u8; 512];
    h[0..8].copy_from_slice(b"EFI PART");
    put_u32(&mut h, 8, 0x0001_0000);
    put_u32(&mut h, 12, 92);
    put_u64(&mut h, 24, current);
    put_u64(&mut h, 32, backup);
    put_u64(&mut h, 40, first);
    put_u64(&mut h, 48, last);
    h[56..72].copy_from_slice(disk_guid);
    put_u64(&mut h, 72, entries_lba);
    put_u32(&mut h, 80, 128);
    put_u32(&mut h, 84, 128);
    put_u32(&mut h, 88, entries_crc);
    let c = crc32(&h[..92]);
    put_u32(&mut h, 16, c);
    h
}

pub fn build_gpt(disk_size: u64, label: &str) -> Result<GptImage, String> {
    if disk_size % 512 != 0 || disk_size < 1024 * 1024 {
        return Err("ukuran disk tidak valid untuk GPT".into());
    }
    let total = disk_size / 512;
    let first_usable = 2048u64;
    let last_usable = total - 34;
    if last_usable <= first_usable { return Err("disk terlalu kecil".into()); }
    let mut mbr = [0u8; 512];
    mbr[446] = 0x00;
    mbr[447..450].copy_from_slice(&[0x00, 0x02, 0x00]);
    mbr[450] = 0xEE;
    mbr[451..454].copy_from_slice(&[0xFF, 0xFF, 0xFF]);
    put_u32(&mut mbr, 454, 1);
    put_u32(&mut mbr, 458, (total - 1).min(0xFFFF_FFFF) as u32);
    mbr[510] = 0x55; mbr[511] = 0xAA;

    let disk_guid = uuid_bytes();
    let mut entries = vec![0u8; 128 * 128];
    let basic: [u8; 16] = [0xA2, 0xA0, 0xD0, 0xEB, 0xE5, 0xB9, 0x33, 0x44, 0x87, 0xC0, 0x68, 0xB6, 0xB7, 0x26, 0x99, 0xC7];
    entries[0..16].copy_from_slice(&basic);
    entries[16..32].copy_from_slice(&uuid_bytes());
    put_u64(&mut entries, 32, first_usable);
    put_u64(&mut entries, 40, last_usable);
    let mut name = [0u16; 36];
    for (i, ch) in label.chars().take(36).enumerate() { name[i] = ch as u16; }
    for (i, ch) in name.iter().enumerate() {
        entries[56 + i * 2..56 + i * 2 + 2].copy_from_slice(&ch.to_le_bytes());
    }
    let entries_crc = crc32(&entries);
    let primary_header = header(1, total - 1, first_usable, last_usable, &disk_guid, 2, entries_crc);
    let backup_header = header(total - 1, 1, first_usable, last_usable, &disk_guid, total - 33, entries_crc);
    Ok(GptImage { mbr, primary_header, entries: entries.clone(), backup_entries: entries, backup_header })
}

pub fn write_gpt_partition(vhd_path: &str, disk_size: u64, label: &str) -> Result<(), String> {
    let gpt = build_gpt(disk_size, label)?;
    let file = std::fs::OpenOptions::new().read(true).write(true).open(vhd_path).map_err(|e| e.to_string())?;
    let mut vhd = VhdBackend::open(file).map_err(|e| e.to_string())?;
    let total = disk_size / 512;
    vhd.write_blocks(0, 512, &gpt.mbr).map_err(|e| e.to_string())?;
    vhd.write_blocks(1, 512, &gpt.primary_header).map_err(|e| e.to_string())?;
    vhd.write_blocks(2, 512, &gpt.entries).map_err(|e| e.to_string())?;
    vhd.write_blocks(total - 33, 512, &gpt.backup_entries).map_err(|e| e.to_string())?;
    vhd.write_blocks(total - 1, 512, &gpt.backup_header).map_err(|e| e.to_string())?;
    Ok(())
}
