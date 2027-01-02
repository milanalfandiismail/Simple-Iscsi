use super::*;
use super::descriptor::Descriptor;
use super::header::SparseHeader;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub enum OpenKind {
    Sparse,
    Flat { offset: u64, sectors: u64 },
}

#[derive(Clone)]
pub struct ParsedOpen {
    pub kind: OpenKind,
    pub header: Option<SparseHeader>,
    pub descriptor: Option<Descriptor>,
    pub capacity: u64,
    pub parent_hint: Option<String>,
    pub data_name: Option<String>,
}

pub fn detect(head: &[u8], _len: u64) -> io::Result<ParsedOpen> {
    let hdr = SparseHeader::parse(head)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "bukan sparse VMDK"))?;
    if hdr.compressed() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "VMDK streamOptimized (terkompresi) belum didukung"));
    }
    Ok(ParsedOpen { kind: OpenKind::Sparse, capacity: hdr.capacity * VMDK_SECTOR, header: Some(hdr), descriptor: None, parent_hint: None, data_name: None })
}

pub fn try_descriptor(file: &mut File, len: u64, _path: Option<&str>) -> io::Result<Option<ParsedOpen>> {
    let read_len = len.min(2 * 1024 * 1024);
    let mut buf = vec![0u8; read_len as usize];
    file.seek(SeekFrom::Start(0))?;
    file.read_exact(&mut buf)?;
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let text = String::from_utf8_lossy(&buf[..end]).to_string();
    if !text.contains("createType") && !text.contains("extentDescription") && !text.contains('=') {
        return Ok(None);
    }
    let desc = Descriptor::parse(&text);
    if !desc.is_flat() && !desc.is_sparse() {
        return Ok(None);
    }
    if desc.is_sparse() {
        if let Some(ext) = desc.extents.first() {
            if ext.kind == "SPARSE" {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "VMDK sparse multi-extent (descriptor terpisah) belum didukung",
                ));
            }
        }
    }
    let (offset, sectors, ext_file, ext_kind) = {
        let ext = desc
            .extents
            .first()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "descriptor VMDK tanpa extent"))?;
        (ext.offset, ext.sectors, ext.file.clone(), ext.kind.clone())
    };
    if ext_kind != "FLAT" && ext_kind != "VMFS" && ext_kind != "ZERO" {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("extent VMDK {} belum didukung", ext_kind),
        ));
    }
    let capacity = desc.total_extent_sectors() * VMDK_SECTOR;
    let parent = desc.parent_hint();
    Ok(Some(ParsedOpen {
        kind: OpenKind::Flat { offset: offset * 512, sectors },
        header: None,
        descriptor: Some(desc),
        capacity,
        parent_hint: parent,
        data_name: Some(ext_file),
    }))
}

pub fn find_flat_extent(base: &Path, name: Option<&str>) -> io::Result<PathBuf> {
    let dir = base.parent().unwrap_or_else(|| Path::new("."));
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Some(n) = name {
        cands.push(resolve_sibling(base.to_str(), n));
        let stem = n.trim_end_matches(".vmdk").trim_end_matches(".VMDK");
        cands.push(dir.join(format!("{}-flat.vmdk", stem)));
    }
    if let Some(stem) = base.file_stem().and_then(|s| s.to_str()) {
        cands.push(dir.join(format!("{}-flat.vmdk", stem)));
    }
    cands.into_iter().find(|p| p.exists())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("flat extent VMDK untuk {} tidak ditemukan", base.display())))
}

pub fn parse_flat_only(path: &Path) -> io::Result<ParsedOpen> {
    let len = std::fs::metadata(path)?.len();
    Ok(ParsedOpen { kind: OpenKind::Flat { offset: 0, sectors: len / VMDK_SECTOR }, header: None, descriptor: None, capacity: len, parent_hint: None, data_name: None })
}

fn read_embedded_parent(file: &File, header: Option<&SparseHeader>) -> Option<String> {
    let h = header?;
    let mut f = file.try_clone().ok()?;
    let mut buf = vec![0u8; h.descriptor_size.min(2 * 1024 * 1024) as usize];
    f.seek(SeekFrom::Start(h.descriptor_offset * 512)).ok()?;
    f.read_exact(&mut buf).ok()?;
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let text = String::from_utf8_lossy(&buf[..end]).to_string();
    Descriptor::parse(&text).parent_hint()
}

pub fn resolve_sibling(base: Option<&str>, name: &str) -> PathBuf {
    if Path::new(name).is_absolute() {
        return PathBuf::from(name);
    }
    if let Some(dir) = base.and_then(|s| Path::new(s).parent()) {
        return dir.join(name);
    }
    PathBuf::from(name)
}

pub fn build(file: File, parsed: ParsedOpen, this_path: Option<&str>) -> io::Result<VmdkBackend> {
    let mut flat = false;
    let header_opt = parsed.header;
    let descriptor_opt = parsed.descriptor;

    let (grain_size, capacity, gd_offset, gtes_per_gt, num_gtes, flat_offset) = match parsed.kind {
        OpenKind::Sparse => {
            let h = header_opt.as_ref().unwrap();
            let g = h.grain_size;
            let n = h.num_gtes_per_gt.max(1) as u64;
            let cap = h.capacity * VMDK_SECTOR;
            let gd = if h.gd_offset != 0 { h.gd_offset } else { h.rgd_offset + 1024 };
            let gd = gd * VMDK_SECTOR;
            (g, cap, gd, n, h.num_gtes(), 0u64)
        }
        OpenKind::Flat { offset, sectors } => {
            let cap = sectors * VMDK_SECTOR;
            flat = true;
            (VMDK_GRAIN_SIZE as u64, cap, 0, 1, 0, offset)
        }
    };

    let mut parent_path = None;
    let mut parent = None;
    let hint = parsed
        .parent_hint
        .clone()
        .or_else(|| descriptor_opt.as_ref().and_then(|d| d.parent_hint()))
        .or_else(|| read_embedded_parent(&file, header_opt.as_ref()));
    if let Some(hint) = hint {
        let ppath = resolve_sibling(this_path, &hint);
        if let Ok(pf) = open_rw_path(&ppath, false) {
            let p = VmdkBackend::open_file(pf, ppath.to_str())?;
            parent_path = Some(ppath.to_string_lossy().to_string());
            parent = Some(Box::new(p));
        }
    }

    Ok(VmdkBackend {
        file,
        grain_size,
        capacity,
        gd_offset,
        gtes_per_gt,
        num_gtes,
        flat_offset,
        flat,
        parent_path,
        parent,
    })
}

pub fn build_extent(file: File, parsed: ParsedOpen, _path: &Path) -> io::Result<VmdkBackend> {
    let (offset, sectors) = match parsed.kind {
        OpenKind::Flat { offset, sectors } => (offset, sectors),
        OpenKind::Sparse => return Err(io::Error::new(io::ErrorKind::InvalidData, "extent bukan flat")),
    };
    Ok(VmdkBackend {
        file,
        grain_size: VMDK_GRAIN_SIZE as u64,
        capacity: sectors * VMDK_SECTOR,
        gd_offset: 0,
        gtes_per_gt: 1,
        num_gtes: sectors * VMDK_SECTOR / (VMDK_GRAIN_SIZE as u64 * VMDK_SECTOR),
        flat_offset: offset,
        flat: true,
        parent_path: None,
        parent: None,
    })
}
