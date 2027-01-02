use super::*;
use super::header::{SparseHeader, FLAG_VALID_NEWLINE, FLAG_USE_REDUCED_GD, FLAG_MARKERS};
use std::time::{SystemTime, UNIX_EPOCH};

fn make_cid() -> String {
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let v = (t as u32) ^ ((t >> 32) as u32);
    format!("{:08x}", v)
}

pub fn create_sparse(path: &str, total_bytes: u64, grain_sectors: u32) -> io::Result<()> {
    create_inner(path, total_bytes, grain_sectors, None)
}

pub fn create_differencing(
    path: &str,
    total_bytes: u64,
    grain_sectors: u32,
    parent_path: &str,
    parent_capacity: u64,
) -> io::Result<()> {
    if parent_capacity != 0 && total_bytes < parent_capacity {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "kapasitas child VMDK tidak cocok dengan parent",
        ));
    }
    create_inner(path, total_bytes, grain_sectors, Some(parent_path.to_string()))
}

fn align512(v: u64) -> u64 {
    ((v + 511) / 512) * 512
}

fn build_header(capacity_sectors: u64, grain_sectors: u32, gtes_per_gt: u32) -> SparseHeader {
    let num_gtes = (capacity_sectors + grain_sectors as u64 - 1) / grain_sectors as u64;
    let num_gts = (num_gtes + gtes_per_gt as u64 - 1) / gtes_per_gt as u64;
    let descriptor_offset = 1u64;
    let descriptor_size = 20u64 * 512;
    let flags = FLAG_VALID_NEWLINE | FLAG_USE_REDUCED_GD | FLAG_MARKERS;
    let overhead = align512(descriptor_offset * 512 + descriptor_size);
    let rgd_offset = overhead / 512;
    let gd_offset = (overhead + 2 * 512 + num_gts * 512) / 512;
    SparseHeader {
        magic: *VMDK_MAGIC,
        version: 1,
        flags,
        capacity: capacity_sectors,
        grain_size: grain_sectors as u64,
        descriptor_offset,
        descriptor_size,
        num_gtes_per_gt: gtes_per_gt,
        rgd_offset,
        gd_offset,
        overhead,
        uncompressed_grain_size: 0,
    }
}

fn create_inner(
    path: &str,
    total_bytes: u64,
    grain_sectors: u32,
    parent: Option<String>,
) -> io::Result<()> {
    let capacity_sectors = (total_bytes + VMDK_SECTOR - 1) / VMDK_SECTOR;
    let gtes_per_gt: u32 = 512;
    let header = build_header(capacity_sectors, grain_sectors, gtes_per_gt);
    let num_gts = (header.num_gtes() + gtes_per_gt as u64 - 1) / gtes_per_gt as u64;
    let gd_size = num_gts * gtes_per_gt as u64 * 4;
    let data_start = align512(header.gd_offset * 512 + gd_size);

    let mut f = open_rw(path, true)
        .or_else(|_| File::create(path).or_else(|_| open_rw(path, true)))?;
    f.set_len(data_start)?;

    let file_name = Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("disk.vmdk")
        .to_string();
    let text = build_descriptor_text(
        &make_cid(),
        parent.as_deref(),
        &file_name,
        capacity_sectors,
    );
    let mut desc_bytes = text.into_bytes();
    desc_bytes.truncate(header.descriptor_size as usize);
    f.seek(SeekFrom::Start(header.descriptor_offset * 512))?;
    f.write_all(&desc_bytes)?;

    let hdr_bytes = header.to_bytes();
    f.seek(SeekFrom::Start(0))?;
    f.write_all(&hdr_bytes)?;
    f.flush()?;
    Ok(())
}

pub fn build_descriptor_text(cid: &str, parent: Option<&str>, extent_file: &str, capacity_sectors: u64) -> String {
    let mut out = String::new();
    out.push_str("# Disk DescriptorFile\n");
    out.push_str("version=1\n");
    out.push_str(&format!("CID={}\n", cid));
    if let Some(p) = parent {
        out.push_str("parentCID=ffffffff\n");
        out.push_str(&format!("parentFileNameHint=\"{}\"\n", p));
    }
    out.push_str("createType=monolithicSparse\n");
    out.push_str("\n# Extent description\n");
    out.push_str(&format!("RW {} SPARSE \"{}\"\n", capacity_sectors, extent_file));
    out.push_str("\n# The Disk Data Base\n#DDB\n");
    out.push_str("ddb.adapterType = \"ide\"\n");
    out.push_str("ddb.geometry.sectors = \"63\"\n");
    out.push_str("ddb.geometry.heads = \"16\"\n");
    out.push_str("ddb.geometry.cylinders = \"1\"\n");
    out.push_str("ddb.virtualHWVersion = \"4\"\n");
    out
}

pub fn open_created(path: &str) -> io::Result<VmdkBackend> {
    VmdkBackend::open(path)
}
