use std::mem::size_of;

pub const FLAG_VALID_NEWLINE: u32 = 0x1;
pub const FLAG_USE_REDUCED_GD: u32 = 0x2;
pub const FLAG_USE_ZEROED_GRAIN: u32 = 0x4;
pub const FLAG_COMPD_OPT: u32 = 0x10000;
pub const FLAG_MARKERS: u32 = 0x20000;

#[derive(Clone, Debug)]
pub struct SparseHeader {
    pub magic: [u8; 4],
    pub version: u32,
    pub flags: u32,
    pub capacity: u64,
    pub grain_size: u64,
    pub descriptor_offset: u64,
    pub descriptor_size: u64,
    pub num_gtes_per_gt: u32,
    pub rgd_offset: u64,
    pub gd_offset: u64,
    pub overhead: u64,
    pub uncompressed_grain_size: u64,
}

impl SparseHeader {
    pub fn parse(buf: &[u8]) -> Option<Self> {
        if buf.len() < 80 || &buf[0..4] != b"KDMV" {
            return None;
        }
        Some(Self {
            magic: [buf[0], buf[1], buf[2], buf[3]],
            version: u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]),
            flags: u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]),
            capacity: u64::from_le_bytes(buf[12..20].try_into().ok()?),
            grain_size: u64::from_le_bytes(buf[20..28].try_into().ok()?),
            descriptor_offset: u64::from_le_bytes(buf[28..36].try_into().ok()?),
            descriptor_size: u64::from_le_bytes(buf[36..44].try_into().ok()?),
            num_gtes_per_gt: u32::from_le_bytes(buf[44..48].try_into().ok()?),
            rgd_offset: u64::from_le_bytes(buf[48..56].try_into().ok()?),
            gd_offset: u64::from_le_bytes(buf[56..64].try_into().ok()?),
            overhead: u64::from_le_bytes(buf[64..72].try_into().ok()?),
            uncompressed_grain_size: u64::from_le_bytes(buf[72..80].try_into().ok()?),
        })
    }

    pub fn to_bytes(&self) -> [u8; 512] {
        let mut out = [0u8; 512];
        out[0..4].copy_from_slice(&self.magic);
        out[4..8].copy_from_slice(&self.version.to_le_bytes());
        out[8..12].copy_from_slice(&self.flags.to_le_bytes());
        out[12..20].copy_from_slice(&self.capacity.to_le_bytes());
        out[20..28].copy_from_slice(&self.grain_size.to_le_bytes());
        out[28..36].copy_from_slice(&self.descriptor_offset.to_le_bytes());
        out[36..44].copy_from_slice(&self.descriptor_size.to_le_bytes());
        out[44..48].copy_from_slice(&self.num_gtes_per_gt.to_le_bytes());
        out[48..56].copy_from_slice(&self.rgd_offset.to_le_bytes());
        out[56..64].copy_from_slice(&self.gd_offset.to_le_bytes());
        out[64..72].copy_from_slice(&self.overhead.to_le_bytes());
        out[72..80].copy_from_slice(&self.uncompressed_grain_size.to_le_bytes());
        out
    }

    pub fn grain_bytes(&self) -> Option<u64> {
        Some(self.grain_size.checked_mul(512)?)
    }

    pub fn compressed(&self) -> bool {
        self.flags & FLAG_COMPD_OPT != 0
    }

    pub fn num_gtes(&self) -> u64 {
        let g = self.grain_bytes().unwrap_or(1).max(1);
        (self.capacity + g - 1) / g
    }

    pub fn num_gts(&self, gtes_per_gt: u64) -> u64 {
        let g = gtes_per_gt.max(1);
        (self.num_gtes() + g - 1) / g
    }

    pub fn aligned_overhead(&self, gtes_per_gt: u64) -> u64 {
        let mut o = self.descriptor_offset + ((self.descriptor_size + 511) / 512) * 512;
        let gts = self.num_gts(gtes_per_gt);
        if self.flags & FLAG_USE_REDUCED_GD == 0 {
            o += (2 + gts) * 512;
        }
        ((o + 511) / 512) * 512
    }
}

pub fn gd_size_bytes(header: &SparseHeader, gtes_per_gt: u64) -> u64 {
    header.num_gts(gtes_per_gt) * size_of::<u32>() as u64
}
