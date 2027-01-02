use super::*;

fn temp_raw(pattern: &[u8]) -> (String, Backend) {
    let path = format!("{}/partial_{}.tmp", std::env::temp_dir().display(), uuid::Uuid::new_v4());
    std::fs::write(&path, pattern).unwrap();
    let backend = Backend::new_raw(&path, 512, "v", "p", "r").unwrap();
    (path, backend)
}

#[test]
fn small_read_miss_reads_slice_without_filling_page_cache() {
    let pattern: Vec<u8> = (0..128 * 1024).map(|i| (i % 251) as u8).collect();
    let (path, backend) = temp_raw(&pattern);
    let cache = Arc::new(SessionCache::new());
    backend.attach_cache(cache.clone(), 0);
    let mut out = vec![0u8; 4096];
    backend.read_blocks(0, 8, &mut out).unwrap();
    assert_eq!(&out[..], &pattern[..4096]);
    assert!(cache.get_read(0, 0).is_none());
    assert_eq!(cache.stats().read_misses, 1);
    let _ = std::fs::remove_file(path);
}

#[test]
fn small_read_serves_dirty_write_cache_page() {
    let pattern = vec![0u8; 128 * 1024];
    let (path, backend) = temp_raw(&pattern);
    let cache = Arc::new(SessionCache::new());
    backend.attach_cache(cache.clone(), 0);
    cache.put_write(0, 0, Arc::new(vec![0xABu8; PAGE_SIZE]));
    let mut out = vec![0u8; 4096];
    backend.read_blocks(0, 8, &mut out).unwrap();
    assert!(out.iter().all(|&b| b == 0xAB));
    assert_eq!(cache.stats().read_hits, 1);
    let _ = std::fs::remove_file(path);
}

#[test]
fn large_read_still_uses_page_cache() {
    let pattern: Vec<u8> = (0..128 * 1024).map(|i| (i % 251) as u8).collect();
    let (path, backend) = temp_raw(&pattern);
    let cache = Arc::new(SessionCache::new());
    backend.attach_cache(cache.clone(), 0);
    let mut out = vec![0u8; PAGE_SIZE];
    backend.read_blocks(0, (PAGE_SIZE / 512) as u32, &mut out).unwrap();
    assert_eq!(&out[..], &pattern[..PAGE_SIZE]);
    assert!(cache.get_read(0, 0).is_some());
    let _ = std::fs::remove_file(path);
}

#[test]
fn all_pages_cached_checks_partial_cache() {
    let pattern = vec![0u8; 128 * 1024];
    let (path, backend) = temp_raw(&pattern);
    let cache = Arc::new(SessionCache::new());
    backend.attach_cache(cache.clone(), 0);
    assert!(!backend.all_pages_cached(0, 8));
    cache.put_read(0, 0, Arc::new(vec![0u8; PAGE_SIZE]));
    assert!(backend.all_pages_cached(0, 8));
    assert!(!backend.all_pages_cached(0, (PAGE_SIZE / 512 + 512) as u32));
    let _ = std::fs::remove_file(path);
}
