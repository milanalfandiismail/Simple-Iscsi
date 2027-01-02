#[cfg(test)]
mod tests {
    use crate::backend::Backend;
    use crate::vmdk::{self, VmdkBackend};
    use crate::vmdk_merge::merge_vmdk_sync;
    use std::fs;

    fn setup(tag: &str) -> (std::path::PathBuf, std::path::PathBuf, u64) {
        let dir = std::env::temp_dir().join(format!("vmdk_m_{}_{}", tag, uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let parent = dir.join("base.vmdk");
        let child = dir.join("child.vmdk");
        let size = 8 * 1024 * 1024u64;
        vmdk::create_sparse(parent.to_str().unwrap(), size, 128).unwrap();
        vmdk::create_differencing(child.to_str().unwrap(), size, 128, parent.to_str().unwrap(), size).unwrap();
        (parent, child, size)
    }

    #[test]
    fn merge_vmdk_diff_applies_allocated_grains_to_parent() {
        let (parent, child, size) = setup("diff");
        let mut p = VmdkBackend::open(parent.to_str().unwrap()).unwrap();
        let mut init = vec![0u8; 512];
        init[0] = 0x11;
        p.write_at(0, &init).unwrap();
        drop(p);
        let mut c = VmdkBackend::open(child.to_str().unwrap()).unwrap();
        let mut w = vec![0x22u8; 512];
        c.write_at(128 * 512, &w).unwrap();
        let mut off = 300 * 1024u64;
        let mut big = vec![0x33u8; 1024];
        big[100] = 0x44;
        c.write_at(off, &big).unwrap();
        drop(c);
        merge_vmdk_sync(child.to_str().unwrap(), parent.to_str().unwrap()).unwrap();
        let p2 = VmdkBackend::open(parent.to_str().unwrap()).unwrap();
        let mut got = vec![0u8; 512];
        p2.read_exact_at(0, &mut got).unwrap();
        assert_eq!(got[0], 0x11);
        p2.read_exact_at(128 * 512, &mut got).unwrap();
        assert_eq!(got[0], 0x22);
        let mut got2 = vec![0u8; 1024];
        p2.read_exact_at(300 * 1024, &mut got2).unwrap();
        assert_eq!(got2[100], 0x44);
        assert_eq!(p2.total_size(), size);
        let _ = fs::remove_dir_all(parent.parent().unwrap());
    }

    #[test]
    fn gamedisk_vmdk_overlay_reads_base_and_writes_grain() {
        let (parent, child, size) = setup("overlay");
        let mut p = VmdkBackend::open(parent.to_str().unwrap()).unwrap();
        let mut init = vec![0xAAu8; 128 * 512];
        init[7] = 0x55;
        p.write_at(0, &init).unwrap();
        drop(p);
        let _ = fs::remove_file(&child);
        let overlay_path = child.parent().unwrap().join("wb.vmdk");
        vmdk::create_sparse(overlay_path.to_str().unwrap(), size, 128).unwrap();
        let base = std::sync::Arc::new(Backend::new_vmdk(parent.to_str().unwrap(), 512, "V", "P", "1").unwrap());
        let wb = Backend::new_vmdk_overlay_with_base(overlay_path.to_str().unwrap(), base, 512, "V", "P", "1").unwrap();
        let mut buf = vec![0u8; 4096];
        wb.read_blocks(0, 8, &mut buf).unwrap();
        assert_eq!(buf[0], 0xAA);
        assert_eq!(buf[7], 0x55);
        let mut w = vec![0u8; 512];
        w[0] = 0x77;
        wb.write_blocks(4, 1, &w).unwrap();
        let mut got = vec![0u8; 512];
        wb.read_blocks(4, 1, &mut got).unwrap();
        assert_eq!(got[0], 0x77);
        let mut g0 = vec![0u8; 512];
        wb.read_blocks(0, 1, &mut g0).unwrap();
        assert_eq!(g0[0], 0xAA);
        let _ = fs::remove_dir_all(parent.parent().unwrap());
    }

    #[test]
    fn monolithic_flat_descriptor_plus_extent_reads() {
        let dir = std::env::temp_dir().join(format!("vmdk_flat_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let flat = dir.join("base-flat.vmdk");
        let desc = dir.join("base.vmdk");
        let sectors = 4096u64;
        let mut data = vec![0u8; (sectors * 512) as usize];
        data[0] = 0x5A;
        data[512 * 10 + 3] = 0x77;
        fs::write(&flat, &data).unwrap();
        fs::write(&desc, "# Disk DescriptorFile\nversion=1\nCID=fffffffe\ncreateType=\"monolithicFlat\"\nRW 4096 FLAT \"base-flat.vmdk\" 0\n\n#DDB\nddb.adapterType = \"ide\"\n").unwrap();
        let b = crate::vmdk::VmdkBackend::open(desc.to_str().unwrap()).unwrap();
        assert_eq!(b.total_size(), sectors * 512);
        let mut buf = vec![0u8; 512];
        b.read_exact_at(0, &mut buf).unwrap();
        assert_eq!(buf[0], 0x5A);
        b.read_exact_at(512 * 10, &mut buf).unwrap();
        assert_eq!(buf[3], 0x77);
        b.read_exact_at(128 * 512, &mut buf).unwrap();
        assert!(buf.iter().all(|&x| x == 0));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn vmdk_diff_first_read_at_lba0_works() {
        let (parent, child, _size) = setup("firstread");
        let mut p = VmdkBackend::open(parent.to_str().unwrap()).unwrap();
        p.write_at(0, &vec![0xAAu8; 4096]).unwrap();
        drop(p);
        let be = crate::backend::Backend::new_vmdk_diff(child.to_str().unwrap(), parent.to_str().unwrap(), 512, "V", "P", "1").unwrap();
        let mut buf = vec![0u8; 4096];
        be.read_blocks(0, 8, &mut buf).unwrap();
        assert_eq!(buf[0], 0xAA);
        assert_eq!(buf[4095], 0xAA);
    }

    #[test]
    fn vmdk_diff_read_with_cache_first_read_lba0() {
        let (parent, child, _size) = setup("cachedread");
        let mut p = VmdkBackend::open(parent.to_str().unwrap()).unwrap();
        p.write_at(0, &vec![0xBBu8; 4096]).unwrap();
        drop(p);
        let be = crate::backend::Backend::new_vmdk_diff(child.to_str().unwrap(), parent.to_str().unwrap(), 512, "V", "P", "1").unwrap();
        let mut buf = vec![0u8; 4096];
        be.read_blocks(0, 8, &mut buf).unwrap();
        assert_eq!(buf[0], 0xBB);
    }

    #[test]
    fn vmdk_diff_read_at_zero_after_children_created_like_real() {
        let dir = std::env::temp_dir().join(format!("vmdk_real_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let parent = dir.join("base.vmdk");
        let child = dir.join("child.vmdk");
        let size = 64 * 1024 * 1024u64;
        vmdk::create_sparse(parent.to_str().unwrap(), size, 128).unwrap();
        let mut p = VmdkBackend::open(parent.to_str().unwrap()).unwrap();
        let mut blk = vec![0u8; 65536];
        for i in 0..16u64 { p.write_at(i * 65536, &blk).unwrap(); }
        blk[0] = 0x5A; blk[65535] = 0xA5;
        p.write_at(0, &blk).unwrap();
        blk = vec![0u8; 65536]; blk[0] = 0x99;
        p.write_at(65536 * 5, &blk).unwrap();
        drop(p);
        vmdk::create_differencing(child.to_str().unwrap(), size, 128, parent.to_str().unwrap(), size).unwrap();
        let be = crate::backend::Backend::new_vmdk_diff(child.to_str().unwrap(), parent.to_str().unwrap(), 512, "V", "P", "1").unwrap();
        let mut buf = vec![0u8; 65536];
        be.read_blocks(0, 128, &mut buf).unwrap();
        assert_eq!(buf[0], 0x5A);
        assert_eq!(buf[65535], 0xA5);
        let mut b2 = vec![0u8; 512];
        be.read_blocks(65536 * 5 / 512, 1, &mut b2).unwrap();
        assert_eq!(b2[0], 0x99);
        let mut b3 = vec![0u8; 4096];
        be.read_blocks(65536 * 3 / 512, 8, &mut b3).unwrap();
        assert_eq!(b3[0], 0, "grain yang tidak ditulis parent harus nol");
    }
}
