use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};

#[derive(Clone, Debug, Default)]
pub struct Descriptor {
    pub lines: Vec<(String, String)>,
    pub extents: Vec<ExtentLine>,
}

#[derive(Clone, Debug)]
pub struct ExtentLine {
    pub access: String,
    pub sectors: u64,
    pub kind: String,
    pub file: String,
    pub offset: u64,
}

impl Descriptor {
    pub fn parse(text: &str) -> Self {
        let mut d = Self::default();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(e) = parse_extent(line) {
                d.extents.push(e);
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                d.lines.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
        d
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.lines
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }

    pub fn create_type(&self) -> &str {
        self.get("createType").map(|v| v.trim_matches('"')).unwrap_or("")
    }

    pub fn parent_hint(&self) -> Option<String> {
        self.get("parentFileNameHint")
            .map(|s| s.trim_matches('"').to_string())
            .filter(|s| !s.is_empty())
    }

    pub fn capacity_sectors(&self) -> Option<u64> {
        self.get("capacity").and_then(|v| v.parse::<u64>().ok())
    }

    pub fn total_extent_sectors(&self) -> u64 {
        self.extents.iter().map(|e| e.sectors).sum()
    }

    pub fn is_flat(&self) -> bool {
        let ct = self.create_type();
        ct.eq_ignore_ascii_case("monolithicFlat")
            || ct.eq_ignore_ascii_case("twoGbMaxExtentFlat")
            || ct.eq_ignore_ascii_case("vmfsFlat")
            || ct.eq_ignore_ascii_case("vmfsRaw")
    }

    pub fn is_sparse(&self) -> bool {
        let ct = self.create_type();
        ct.eq_ignore_ascii_case("monolithicSparse")
            || ct.eq_ignore_ascii_case("twoGbMaxExtentSparse")
            || ct.eq_ignore_ascii_case("vmfsSparse")
    }

    pub fn to_text(&self, cid: &str, parent: Option<&str>, extent_file: &str, capacity_sectors: u64, create_type: &str) -> String {
        let mut out = String::new();
        out.push_str("# Disk DescriptorFile\n");
        out.push_str("version=1\n");
        out.push_str(&format!("CID={}\n", cid));
        if let Some(p) = parent {
            out.push_str(&format!("parentCID=ffffffff\n"));
            out.push_str(&format!("parentFileNameHint=\"{}\"\n", p));
        }
        out.push_str(&format!("createType={}\n", create_type));
        out.push_str("\n# Extent description\n");
        let extent_kind = if create_type.to_ascii_lowercase().contains("sparse") { "SPARSE" } else { "FLAT" };
        out.push_str(&format!("RW {} {} \"{}\" 0\n", capacity_sectors, extent_kind, extent_file));
        out.push_str("\n# The Disk Data Base\n#DDB\n");
        out.push_str("ddb.adapterType = \"ide\"\n");
        out.push_str("ddb.geometry.sectors = \"63\"\n");
        out.push_str("ddb.geometry.heads = \"16\"\n");
        out.push_str("ddb.geometry.cylinders = \"1\"\n");
        out.push_str("ddb.virtualHWVersion = \"4\"\n");
        out
    }
}

fn parse_extent(line: &str) -> Option<ExtentLine> {
    let parts: Vec<&str> = line.split_whitespace().collect();
    if parts.len() < 5 {
        return None;
    }
    let access = parts[0].to_ascii_uppercase();
    if access != "RW" && access != "RDONLY" && access != "NOACCESS" {
        return None;
    }
    let sectors = parts[1].parse::<u64>().ok()?;
    let kind = parts[2].to_ascii_uppercase();
    let file = parts[3].trim_matches('"').to_string();
    let offset = parts[4].parse::<u64>().ok()?;
    Some(ExtentLine { access, sectors, kind, file, offset })
}

pub fn read_embedded(file: &mut File, offset: u64, size: u64) -> io::Result<String> {
    if size == 0 || size > 2 * 1024 * 1024 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "ukuran descriptor VMDK tidak valid"));
    }
    let mut buf = vec![0u8; size as usize];
    file.seek(SeekFrom::Start(offset))?;
    file.read_exact(&mut buf)?;
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    Ok(String::from_utf8_lossy(&buf[..end]).to_string())
}

pub fn write_text(file: &mut File, offset: u64, size: u64, text: &str) -> io::Result<()> {
    let mut buf = vec![0u8; size as usize];
    let bytes = text.as_bytes();
    let n = bytes.len().min(buf.len());
    buf[..n].copy_from_slice(&bytes[..n]);
    file.seek(SeekFrom::Start(offset))?;
    file.write_all(&buf)
}
