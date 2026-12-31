    use super::*;

    fn target(image: &str, read_mb: u64) -> ImageCacheTargetConfig {
        ImageCacheTargetConfig { image: image.into(), read_mb }
    }

    #[test]
    fn preallocates_capacity_and_reads_pages() {
        let cache = ImageCache::new("11".into(), 128 * 1024).unwrap();
        assert_eq!(cache.capacity_bytes(), 128 * 1024);
        assert_eq!(cache.stats().used_bytes, 0);
        let page = vec![0xABu8; IMAGE_CACHE_PAGE_SIZE];
        cache.insert_page(7, &page);
        let mut out = vec![0u8; 1024];
        assert!(cache.get_page(7, &mut out));
        assert!(out.iter().all(|&b| b == 0xAB));
        let st = cache.stats();
        assert_eq!(st.hits, 1);
        assert_eq!(st.used_bytes, IMAGE_CACHE_PAGE_SIZE as u64);
        assert!(!cache.get_page(99, &mut out));
        assert_eq!(cache.stats().misses, 1);
    }

    #[test]
    fn evicts_lru_when_full() {
        let cache = ImageCache::new("11".into(), 2 * IMAGE_CACHE_PAGE_SIZE).unwrap();
        let data = vec![1u8; IMAGE_CACHE_PAGE_SIZE];
        cache.insert_page(1, &data);
        cache.insert_page(2, &data);
        let mut out = vec![0u8; IMAGE_CACHE_PAGE_SIZE];
        assert!(cache.get_page(1, &mut out));
        cache.insert_page(3, &data);
        assert_eq!(cache.stats().evictions, 1);
        assert!(!cache.get_page(2, &mut out));
        assert!(cache.get_page(1, &mut out));
        assert!(cache.get_page(3, &mut out));
        assert_eq!(cache.stats().misses, 1);
    }

    #[test]
    fn invalidate_clears_slots_keeps_capacity() {
        let cache = ImageCache::new("11".into(), 2 * IMAGE_CACHE_PAGE_SIZE).unwrap();
        cache.insert_page(1, &vec![9u8; IMAGE_CACHE_PAGE_SIZE]);
        cache.invalidate();
        let st = cache.stats();
        assert_eq!(st.used_bytes, 0);
        assert_eq!(st.capacity_bytes, (2 * IMAGE_CACHE_PAGE_SIZE) as u64);
        assert_eq!(st.generation, 1);
        let mut out = vec![0u8; IMAGE_CACHE_PAGE_SIZE];
        assert!(!cache.get_page(1, &mut out));
    }

    #[test]
    fn registry_apply_resize_remove_and_reject() {
        let reg = ImageCacheRegistry::new();
        let cfg = ImageCacheConfig {
            max_total_mb: 4,
            targets: vec![target("11", 1), target("12", 1)],
        };
        reg.apply_config(&cfg, None).unwrap();
        assert_eq!(reg.get("11").unwrap().capacity_bytes(), 1024 * 1024);
        assert_eq!(reg.total_capacity_bytes(), 2 * 1024 * 1024);
        let first = reg.get("11").unwrap();
        let same = ImageCacheConfig {
            max_total_mb: 4,
            targets: vec![target("11", 1)],
        };
        reg.apply_config(&same, None).unwrap();
        assert!(Arc::ptr_eq(&first, &reg.get("11").unwrap()));
        assert!(reg.get("12").is_none());
        let bad = ImageCacheConfig {
            max_total_mb: 1,
            targets: vec![target("11", 2)],
        };
        assert!(reg.apply_config(&bad, None).is_err());
        assert!(reg.get("11").is_some());
        let zero = ImageCacheConfig {
            max_total_mb: 4,
            targets: vec![target("11", 0)],
        };
        reg.apply_config(&zero, None).unwrap();
        assert_eq!(reg.total_capacity_bytes(), 0);
    }
