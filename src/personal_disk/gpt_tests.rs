use super::gpt::*;
use crate::vhd::VhdBackend;

#[test]
fn gpt_valid_dan_tertulis_di_vhd() {
    let size = 1024 * 1024 * 1024u64;
    let g = build_gpt(size, "PERSONAL").unwrap();
    assert_eq!(&g.mbr[510..512], &[0x55, 0xAA]);
    assert_eq!(&g.primary_header[0..8], b"EFI PART");
    assert_eq!(u64::from_le_bytes(g.primary_header[24..32].try_into().unwrap()), 1);
    assert_eq!(u64::from_le_bytes(g.primary_header[32..40].try_into().unwrap()), size / 512 - 1);
    assert_eq!(u64::from_le_bytes(g.primary_header[40..48].try_into().unwrap()), 2048);
    assert_eq!(u64::from_le_bytes(g.primary_header[48..56].try_into().unwrap()), size / 512 - 34);
    let stored = u32::from_le_bytes(g.primary_header[16..20].try_into().unwrap());
    let mut copy = g.primary_header;
    copy[16..20].fill(0);
    assert_eq!(stored, crc32(&copy[..92]));
    let path = std::env::temp_dir().join(format!("gpt_{}.vhd", uuid::Uuid::new_v4()));
    VhdBackend::create_dynamic_mountable(path.to_str().unwrap(), size).unwrap();
    write_gpt_partition(path.to_str().unwrap(), size, "PERSONAL").unwrap();
    let f = std::fs::OpenOptions::new().read(true).write(true).open(&path).unwrap();
    let mut vhd = VhdBackend::open(f).unwrap();
    let mut buf = vec![0u8; 512];
    vhd.read_blocks(0, 512, &mut buf).unwrap();
    assert_eq!(&buf[510..512], &[0x55, 0xAA]);
    vhd.read_blocks(1, 512, &mut buf).unwrap();
    assert_eq!(&buf[0..8], b"EFI PART");
    let _ = std::fs::remove_file(path);
}




