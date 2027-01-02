use super::*;

#[cfg(test)]
impl Backend {
    pub fn new_dummy(vendor: &str, product: &str, rev: &str) -> Self {
        let tmp_path = format!("{}/dummy_test_{}.tmp", std::env::temp_dir().display(), uuid::Uuid::new_v4());
        let file = std::fs::File::options().read(true).write(true).create(true).open(&tmp_path).expect("failed to create temp file");
        let inner = BackendInner {
            backend: BackendType::RawDisk(file),
        };
        Backend {
            inner: Arc::new(RwLock::new(inner)),
            block_size: 512,
            total_size: 1024 * 1024,
            total_blocks: 2048,
            vendor_id: vendor.to_string(),
            product_id: product.to_string(),
            product_revision: rev.to_string(),
            serial: None,
            cache: RwLock::new(None),
            image_cache: None,
            io_semaphore: Arc::new(tokio::sync::Semaphore::new(32)),
            base_path: None,
        }
    }
}



#[cfg(test)]
mod image_cache_tests {
    use super::*;
    use crate::vhd::VhdBackend;

    #[test]
    fn image_cache_serves_parent_page_across_sessions_and_bypasses_allocated_child() {
        let dir = std::env::temp_dir().join(format!("imgcache_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let parent = dir.join("base.vhd");
        let child = dir.join("child.vhd");
        VhdBackend::create_dynamic(parent.to_str().unwrap(), 256 * 1024, 64 * 1024).unwrap();
        let data = vec![0x5Au8; 4096];
        {
            let mut opts = std::fs::OpenOptions::new();
            opts.read(true).write(true);
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                opts.share_mode(1 | 2 | 4);
            }
            let mut v = VhdBackend::open(opts.open(&parent).unwrap()).unwrap();
            v.write_blocks(0, 512, &data).unwrap();
        }
        VhdBackend::create_differencing(parent.to_str().unwrap(), child.to_str().unwrap()).unwrap();
        let ic = Arc::new(ImageCache::new("w11".into(), 128 * 1024).unwrap());
        let b = Backend::new_vhd_diff_with_image_cache(child.to_str().unwrap(), parent.to_str().unwrap(), 512, "v", "p", "r", Some(ic.clone())).unwrap();
        let s1 = Arc::new(SessionCache::new());
        b.attach_cache(s1, 0);
        let mut out = vec![0u8; 4096];
        b.read_blocks(0, 8, &mut out).unwrap();
        assert!(out.iter().all(|&x| x == 0x5A));
        b.detach_cache();
        assert_eq!(ic.stats().misses, 1);
        let s2 = Arc::new(SessionCache::new());
        b.attach_cache(s2, 0);
        let mut out2 = vec![0u8; 4096];
        b.read_blocks(0, 8, &mut out2).unwrap();
        assert!(out2.iter().all(|&x| x == 0x5A));
        assert_eq!(ic.stats().hits, 1);
        b.detach_cache();
        let mut w = vec![0xCCu8; 512];
        b.write_blocks(0, 1, &mut w).unwrap();
        b.sync().unwrap();
        drop(b);
        let b2 = Backend::new_vhd_diff_with_image_cache(child.to_str().unwrap(), parent.to_str().unwrap(), 512, "v", "p", "r", Some(ic.clone())).unwrap();
        let s3 = Arc::new(SessionCache::new());
        b2.attach_cache(s3, 0);
        let mut out3 = vec![0u8; 512];
        b2.read_blocks(0, 1, &mut out3).unwrap();
        assert!(out3.iter().all(|&x| x == 0xCC));
        assert_eq!(ic.stats().hits, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn image_cache_handles_unaligned_read_crossing_page_boundary() {
        let dir = std::env::temp_dir().join(format!("imgcache_cross_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let parent = dir.join("base.vhd");
        let child = dir.join("child.vhd");
        VhdBackend::create_dynamic(parent.to_str().unwrap(), 256 * 1024, 64 * 1024).unwrap();
        let mut pattern = vec![0u8; 128 * 1024];
        for (i, b) in pattern.iter_mut().enumerate() { *b = (i % 251) as u8; }
        {
            let mut opts = std::fs::OpenOptions::new();
            opts.read(true).write(true);
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                opts.share_mode(1 | 2 | 4);
            }
            let mut v = VhdBackend::open(opts.open(&parent).unwrap()).unwrap();
            v.write_blocks(0, 512, &pattern).unwrap();
        }
        VhdBackend::create_differencing(parent.to_str().unwrap(), child.to_str().unwrap()).unwrap();
        let ic = Arc::new(ImageCache::new("cross".into(), 128 * 1024).unwrap());
        let b = Backend::new_vhd_diff_with_image_cache(child.to_str().unwrap(), parent.to_str().unwrap(), 512, "v", "p", "r", Some(ic.clone())).unwrap();
        let offset = 60 * 1024u64;
        let len = 10 * 1024usize;
        let lba = offset / 512;
        let blocks = (len / 512) as u32;
        let mut out = vec![0u8; len];
        b.attach_cache(Arc::new(SessionCache::new()), 0);
        b.read_blocks(lba, blocks, &mut out).unwrap();
        assert_eq!(&out[..], &pattern[offset as usize..offset as usize + len]);
        assert_eq!(ic.stats().misses, 2);
        b.detach_cache();
        let mut out2 = vec![0u8; len];
        b.attach_cache(Arc::new(SessionCache::new()), 0);
        b.read_blocks(lba, blocks, &mut out2).unwrap();
        assert_eq!(&out2[..], &pattern[offset as usize..offset as usize + len]);
        assert_eq!(ic.stats().hits, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
