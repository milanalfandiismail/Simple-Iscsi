//! Overlay RAM untuk \EFI\Boot\BOOTX64.EFI: saat firmware membaca ESP image,
//! biner lokal yang disajikan, VHD tidak disentuh.

use std::fs;
use std::io;
use std::path::PathBuf;

use tracing::info;

use crate::backend::Backend;

const SECTOR: u64 = 512;
const ESP_TYPE: [u8; 16] = [
    0x28, 0x73, 0x2A, 0xC1, 0x1F, 0xF8, 0xD2, 0x11, 0xBA, 0x4B, 0x00, 0xA0, 0xC9, 0x3E, 0xC9, 0x3B,
];
const BOOT_83: &[u8; 11] = b"BOOTX64 EFI";

pub struct Span {
    pub lba: u64,
    pub data: Vec<u8>,
}

pub struct EspOverlay {
    spans: Vec<Span>,
}

impl EspOverlay {
    pub fn write_into(&self, base: &crate::backend::Backend) -> std::io::Result<u64> {
        let mut written = 0u64;
        for span in &self.spans {
            let span_start = span.lba * SECTOR;
            let span_end = span_start + span.data.len() as u64;
            let mut block = span_start / 4096;
            while block * 4096 < span_end {
                let block_start = block * 4096;
                let mut buf = vec![0u8; 4096];
                base.read_blocks(block * 8, 8, &mut buf)?;
                let before = buf.clone();
                let from = span_start.max(block_start);
                let to = span_end.min(block_start + 4096);
                let dst = (from - block_start) as usize;
                let src = (from - span_start) as usize;
                let len = (to - from) as usize;
                buf[dst..dst + len].copy_from_slice(&span.data[src..src + len]);
                if buf != before {
                    base.write_blocks(block * 8, 8, &buf)?;
                    written += len as u64;
                }
                block += 1;
            }
        }
        Ok(written)
    }
    pub fn seed_into(
        &self,
        base: &crate::backend::Backend,
        cache: &crate::writeback_gamedisk::ClientCache,
    ) -> std::io::Result<u64> {
        let mut written = 0u64;
        for span in &self.spans {
            let span_start = span.lba * SECTOR;
            let span_end = span_start + span.data.len() as u64;
            let mut block = span_start / 4096;
            while block * 4096 < span_end {
                let block_start = block * 4096;
                let mut buf = vec![0u8; 4096];
                base.read_blocks(block * 8, 8, &mut buf)?;
                let from = span_start.max(block_start);
                let to = span_end.min(block_start + 4096);
                let dst = (from - block_start) as usize;
                let src = (from - span_start) as usize;
                let len = (to - from) as usize;
                buf[dst..dst + len].copy_from_slice(&span.data[src..src + len]);
                cache.write_stream(block * 8, 0, &buf)?;
                written += len as u64;
                block += 1;
            }
        }
        Ok(written)
    }
    pub fn apply(&self, lba: u64, buf: &mut [u8]) {
        let req_start = lba * SECTOR;
        let req_end = req_start + buf.len() as u64;
        for span in &self.spans {
            let start = span.lba * SECTOR;
            let end = start + span.data.len() as u64;
            if req_end <= start || req_start >= end {
                continue;
            }
            let from = req_start.max(start);
            let to = req_end.min(end);
            let dst = (from - req_start) as usize;
            let src = (from - start) as usize;
            let len = (to - from) as usize;
            buf[dst..dst + len].copy_from_slice(&span.data[src..src + len]);
        }
    }
}

pub fn load(base: &Backend, spec: &str) -> io::Result<Option<EspOverlay>> {
    if spec.trim().is_empty() {
        tracing::warn!("ESP overlay nonaktif: [windows] esp_overlay kosong");
        return Ok(None);
    }
    if base.block_size() != SECTOR {
        return Err(inv("block size backend bukan 512"));
    }

    let mut dir = PathBuf::from(spec.trim());
    if dir.is_relative() {
        let exe = std::env::current_exe()?;
        if let Some(parent) = exe.parent() {
            dir = parent.join(&dir);
        }
    }
    let src = dir.join("bootx64.efi");
    let data = fs::read(&src)
        .map_err(|e| io::Error::new(e.kind(), format!("baca {}: {}", src.display(), e)))?;

    let overlay = build(base, &data)?;
    info!(
        "ESP overlay aktif: \\EFI\\Boot\\BOOTX64.EFI {} byte dari {}",
        data.len(),
        src.display()
    );
    Ok(Some(overlay))
}

fn build(base: &Backend, data: &[u8]) -> io::Result<EspOverlay> {
    let mbr = read(base, 0, 1)?;
    if mbr[510] != 0x55 || mbr[511] != 0xAA {
        return Err(inv("MBR tidak valid"));
    }
    let hdr = read(base, 1, 1)?;
    if &hdr[0..8] != b"EFI PART" {
        return Err(inv("GPT header tidak ditemukan"));
    }
    let table_lba = le64(&hdr, 72);
    let entries = le32(&hdr, 80) as u64;
    let entry_size = le32(&hdr, 84) as u64;
    if entry_size < 128 || entries == 0 || entries > 1024 {
        return Err(inv("GPT partition entry tidak valid"));
    }

    let table_bytes = entries * entry_size;
    let table = read(base, table_lba, ((table_bytes + SECTOR - 1) / SECTOR) as u32)?;
    let mut esp: Option<u64> = None;
    for i in 0..entries as usize {
        let off = i * entry_size as usize;
        if off + 128 > table.len() {
            break;
        }
        let e = &table[off..];
        if e[0..16] == ESP_TYPE {
            let first = le64(e, 32);
            let last = le64(e, 40);
            if first > 0 && last >= first {
                esp = Some(first);
                break;
            }
        }
    }
    let esp_start = match esp {
        Some(v) => v,
        None => {
            let mut h = String::new();
            for i in 0..entries.min(4) as usize {
                let off = i * entry_size as usize;
                for b in &table[off..off + 16] {
                    h.push_str(&format!("{:02x}", b));
                }
                h.push(' ');
            }
            return Err(inv(&format!(
                "partisi ESP tidak ditemukan (table_lba={} entries={} entry_size={} tipe={})",
                table_lba, entries, entry_size, h
            )));
        }
    };

    let bpb = read(base, esp_start, 1)?;
    if bpb[510] != 0x55 || bpb[511] != 0xAA {
        return Err(inv("ESP bukan FAT"));
    }
    let bps = le16(&bpb, 11) as u64;
    let spc = bpb[13] as u64;
    let reserved = le16(&bpb, 14) as u64;
    let nfats = bpb[16] as u64;
    let fat_sectors = le32(&bpb, 36) as u64;
    let root = le32(&bpb, 44) as u64;
    if bps != SECTOR || spc == 0 || reserved == 0 || nfats == 0 || fat_sectors == 0 || root < 2 {
        return Err(inv("ESP bukan FAT32 standar"));
    }

    let cluster_bytes = bps * spc;
    let data_start = esp_start + reserved + nfats * fat_sectors;
    let fat = read(base, esp_start + reserved, fat_sectors as u32)?;

    let (start_cluster, file_size, entry_off) = lookup(
        base,
        &fat,
        data_start,
        spc,
        root,
        &[b"EFI".as_ref(), b"BOOT".as_ref(), BOOT_83.as_ref()],
    )?
    .ok_or_else(|| inv("\\EFI\\Boot\\BOOTX64.EFI tidak ada"))?;

    if data.len() as u64 > file_size {
        return Err(inv("bootx64.efi lokal lebih besar dari yang ada di image"));
    }

    let need_clusters = (file_size + cluster_bytes - 1) / cluster_bytes;
    let chain = cluster_chain(&fat, start_cluster, need_clusters);
    if chain.len() as u64 * cluster_bytes < file_size {
        return Err(inv("rantai cluster BOOTX64.EFI terpotong"));
    }

    let mut spans: Vec<Span> = Vec::new();
    let mut cursor = 0usize;
    let mut i = 0usize;
    while i < chain.len() && cursor < data.len() {
        let mut j = i + 1;
        while j < chain.len() && chain[j] == chain[j - 1] + 1 {
            j += 1;
        }
        let run_bytes = ((j - i) as u64 * cluster_bytes).min((data.len() - cursor) as u64);
        spans.push(Span {
            lba: data_start + (chain[i] - 2) * spc,
            data: data[cursor..cursor + run_bytes as usize].to_vec(),
        });
        cursor += run_bytes as usize;
        i = j;
    }

    if cursor != data.len() {
        return Err(inv("rantai cluster BOOTX64.EFI tidak mencukupi"));
    }

    if file_size != data.len() as u64 {
        let sector_lba = entry_off / SECTOR;
        let pos = (entry_off % SECTOR) as usize + 28;
        let mut sec = read(base, sector_lba, 1)?;
        sec[pos..pos + 4].copy_from_slice(&(data.len() as u32).to_le_bytes());
        spans.push(Span { lba: sector_lba, data: sec });
    }

    Ok(EspOverlay { spans })
}

fn lookup(
    base: &Backend,
    fat: &[u8],
    data_start: u64,
    spc: u64,
    root: u64,
    parts: &[&[u8]],
) -> io::Result<Option<(u64, u64, u64)>> {
    let mut dir = root;
    for (idx, want) in parts.iter().enumerate() {
        let chain = cluster_chain(fat, dir, 1 << 20);
        let mut found: Option<(u64, u64, u64)> = None;
        'dirs: for &c in &chain {
            let block_lba = data_start + (c - 2) * spc;

            let bytes = read(base, block_lba, spc as u32)?;
            let mut off = 0usize;
            while off + 32 <= bytes.len() {
                let e = &bytes[off..off + 32];

                if e[0] == 0x00 {
                    break 'dirs;
                }
                let w: &[u8] = *want;
                let mut name = [b' '; 11];
                let n = w.len().min(11);
                name[..n].copy_from_slice(&w[..n]);
                if e[0] != 0xE5 && e[11] != 0x0F && e[0..11] == name {
                    let start = le16(e, 26) as u64 | ((le16(e, 20) as u64) << 16);
                    let size = le32(e, 28) as u64;
                    found = Some((start, size, block_lba * SECTOR + off as u64));
                    break 'dirs;
                }
                off += 32;
            }
        }
        let (start, size, entry_off) = found.ok_or_else(|| inv("entri FAT tidak ditemukan"))?;
        if idx + 1 == parts.len() {
            return Ok(Some((start, size, entry_off)));
        }
        if start < 2 {
            return Err(inv("direktori FAT tidak valid"));
        }
        dir = start;
    }
    Ok(None)
}

fn cluster_chain(fat: &[u8], mut c: u64, limit: u64) -> Vec<u64> {
    let mut out = Vec::new();
    while c >= 2 && c < 0x0FFF_FFF7 && out.len() as u64 <= limit {
        out.push(c);
        let off = (c * 4) as usize;
        if off + 4 > fat.len() {
            break;
        }
        c = u32::from_le_bytes([fat[off], fat[off + 1], fat[off + 2], fat[off + 3]]) as u64
            & 0x0FFF_FFFF;
    }
    out
}

fn read(base: &Backend, lba: u64, sectors: u32) -> io::Result<Vec<u8>> {
    let mut buf = vec![0u8; sectors as usize * SECTOR as usize];
    base.read_blocks(lba, sectors, &mut buf)?;
    Ok(buf)
}

fn le16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

fn le32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn le64(b: &[u8], o: usize) -> u64 {
    let mut v = [0u8; 8];
    v.copy_from_slice(&b[o..o + 8]);
    u64::from_le_bytes(v)
}

fn inv(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}


