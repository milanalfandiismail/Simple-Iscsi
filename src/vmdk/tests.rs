use super::*;
use super::create::{create_sparse, create_differencing};
use super::format::{detect_format, ImageFormat};
use std::fs;

fn tmp(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("vmdk_t_{}_{}", name, uuid::Uuid::new_v4()));
    fs::create_dir_all(&dir).unwrap();
    dir.join("disk.vmdk").to_string_lossy().to_string()
}

#[test]
fn detect_format_by_extension_and_magic() {
    assert_eq!(detect_format("C:/x/base.vhd"), ImageFormat::Vhd);
    assert_eq!(detect_format("C:/x/base.vmdk"), ImageFormat::Vmdk);
    assert_eq!(detect_format("C:/x/pe.iso"), ImageFormat::Iso);
    assert_eq!(detect_format("C:/x/raw.bin"), ImageFormat::Raw);
    let mut m = vec![0u8; 512];
    m[0..4].copy_from_slice(b"KDMV");
    assert_eq!(format::detect_bytes(&m), ImageFormat::Vmdk);
}

#[test]
fn sparse_create_read_write_roundtrip() {
    let p = tmp("rw");
    let size = 8 * 1024 * 1024u64;
    create_sparse(&p, size, 128).unwrap();
    let mut b = VmdkBackend::open(&p).unwrap();
    assert_eq!(b.total_size(), size);
    let mut zero = vec![0u8; 4096];
    b.read_exact_at(0, &mut zero).unwrap();
    assert!(zero.iter().all(|&x| x == 0));
    let mut data = vec![0u8; 4096];
    data[0] = 0xAB;
    b.write_at(0, &data).unwrap();
    let mut got = vec![0u8; 4096];
    b.read_exact_at(0, &mut got).unwrap();
    assert_eq!(got[0], 0xAB);
    let off = 64 * 1024 + 123;
    let mut w = vec![0x55u8; 512];
    b.write_at(off, &w).unwrap();
    w[0] = 0;
    let mut r = vec![0u8; 512];
    b.read_exact_at(off, &mut r).unwrap();
    assert_eq!(r[0], 0x55);
    drop(b);
    let b2 = VmdkBackend::open(&p).unwrap();
    let mut r2 = vec![0u8; 4096];
    b2.read_exact_at(0, &mut r2).unwrap();
    assert_eq!(r2[0], 0xAB);
    let mut r4 = vec![0u8; 4096];
    b2.read_exact_at(4096, &mut r4).unwrap();
    let mut r3 = vec![0u8; 4096];
    b2.read_exact_at(4096, &mut r3).unwrap();
    assert_eq!(b2.total_size(), size);
}

#[test]
fn differencing_reads_parent_until_written() {
    let parent_p = tmp("parent");
    let child_p = parent_p.replace("disk.vmdk", "child.vmdk");
    let size = 8 * 1024 * 1024u64;
    create_sparse(&parent_p, size, 128).unwrap();
    let mut parent = VmdkBackend::open(&parent_p).unwrap();
    let mut pdata = vec![0u8; 4096];
    pdata[0] = 0x77;
    parent.write_at(0, &pdata).unwrap();
    drop(parent);
    create_differencing(&child_p, size, 128, &parent_p, size).unwrap();
    let mut child = VmdkBackend::open(&child_p).unwrap();
    let mut got = vec![0u8; 4096];
    child.read_exact_at(0, &mut got).unwrap();
    assert_eq!(got[0], 0x77);
    let mut cdata = vec![0u8; 4096];
    cdata[0] = 0x99;
    child.write_at(0, &cdata).unwrap();
    let mut after = vec![0u8; 4096];
    child.read_exact_at(0, &mut after).unwrap();
    assert_eq!(after[0], 0x99);
    let _ = fs::remove_file(&parent_p);
    let _ = fs::remove_file(&child_p);
}

#[test]
fn sparse_header_matches_vmware_spec_layout() {
    let p = tmp("spec");
    let size = 8 * 1024 * 1024u64;
    create_sparse(&p, size, 128).unwrap();
    let data = fs::read(&p).unwrap();
    let h = super::header::SparseHeader::parse(&data[..512]).unwrap();
    let num_gts = h.num_gts(h.num_gtes_per_gt as u64);
    let gd_byte = h.gd_offset * 512;
    assert!(gd_byte + num_gts * 4 <= data.len() as u64, "GD must fit in file");
    let gt0 = u32::from_le_bytes(data[gd_byte as usize..gd_byte as usize + 4].try_into().unwrap());
    assert_eq!(gt0, 0);
    let mut b = VmdkBackend::open(&p).unwrap();
    b.write_at(0, &vec![0x42u8; 512]).unwrap();
    drop(b);
    let data = fs::read(&p).unwrap();
    let gt_sector = u32::from_le_bytes(data[gd_byte as usize..gd_byte as usize + 4].try_into().unwrap());
    assert!(gt_sector > 0);
    let gte = u32::from_le_bytes(data[(gt_sector * 512) as usize..(gt_sector * 512 + 4) as usize].try_into().unwrap());
    assert!(gte > 0);
    assert_eq!(data[(gte * 512) as usize], 0x42);
    let _ = fs::remove_file(&p);
}
