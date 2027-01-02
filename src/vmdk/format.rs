#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    Vhd,
    Vmdk,
    Iso,
    Raw,
}

impl ImageFormat {
    pub fn is_vmdk(self) -> bool {
        matches!(self, ImageFormat::Vmdk)
    }
}

pub fn detect_format(path: &str) -> ImageFormat {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".vhd") || lower.ends_with(".vhdx") {
        return ImageFormat::Vhd;
    }
    if lower.ends_with(".vmdk") {
        return ImageFormat::Vmdk;
    }
    if lower.ends_with(".iso") {
        return ImageFormat::Iso;
    }
    match std::fs::read(path) {
        Ok(bytes) => detect_bytes(&bytes),
        Err(_) => ImageFormat::Raw,
    }
}

pub fn detect_bytes(bytes: &[u8]) -> ImageFormat {
    if bytes.len() >= 4 && &bytes[0..4] == b"KDMV" {
        return ImageFormat::Vmdk;
    }
    if bytes.len() >= 512 && &bytes[0..8] == b"conectix" {
        return ImageFormat::Vhd;
    }
    if bytes.len() >= 0x8001 + 5 && &bytes[0x8001..0x8006] == b"CD001" {
        return ImageFormat::Iso;
    }
    ImageFormat::Raw
}
