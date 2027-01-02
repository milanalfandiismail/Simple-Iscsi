use super::*;
use parking_lot::Mutex;
use std::sync::mpsc;

#[test]
fn flush_manager_runs_jobs_in_order_and_barrier_waits() {
    let manager = Arc::new(FlushManager::new());
    let order = Arc::new(Mutex::new(Vec::new()));
    let (done_tx, done_rx) = mpsc::channel();
    let order1 = Arc::clone(&order);
    manager
        .schedule(move || {
            std::thread::sleep(std::time::Duration::from_millis(30));
            order1.lock().push(1);
            Ok(())
        })
        .unwrap();
    let order2 = Arc::clone(&order);
    manager
        .schedule(move || {
            order2.lock().push(2);
            Ok(())
        })
        .unwrap();
    manager.barrier().unwrap();
    done_tx.send(()).unwrap();
    done_rx.recv().unwrap();
    assert_eq!(*order.lock(), vec![1, 2]);
}

#[test]
fn flush_manager_reports_job_error_at_barrier() {
    let manager = FlushManager::new();
    manager
        .schedule(|| Err(io::Error::new(io::ErrorKind::Other, "boom")))
        .unwrap();
    let err = manager.barrier().unwrap_err();
    assert!(err.to_string().contains("boom"));
    manager.barrier().unwrap();
}

#[test]
fn flush_snapshot_keeps_newer_page() {
    let cache = Arc::new(SessionCache::new());
    cache.put_write(0, 0, Arc::new(vec![1u8; PAGE_SIZE]));
    let snapshot = cache.take_flush_snapshot(0);
    assert_eq!(snapshot.len(), 1);
    let (idx, _, gen) = snapshot[0];
    cache.put_write(0, 0, Arc::new(vec![2u8; PAGE_SIZE]));
    cache.flush_complete_snapshot(0, &[(idx, gen)]);
    let page = cache.get_write(0, 0).unwrap();
    assert_eq!(page[0], 2);
}

#[test]
fn failed_flush_snapshot_can_be_retried() {
    let cache = SessionCache::new();
    cache.put_write(0, 0, Arc::new(vec![1u8; PAGE_SIZE]));
    let snapshot = cache.take_flush_snapshot(0);
    assert!(cache.take_flush_snapshot(0).is_empty());
    let keys: Vec<(u64, u64)> = snapshot.iter().map(|(idx, _, gen)| (*idx, *gen)).collect();
    cache.flush_failed_snapshot(0, &keys);
    assert_eq!(cache.take_flush_snapshot(0).len(), 1);
}

#[test]
fn threshold_write_is_flushed_and_persisted_by_sync() {
    let path = format!("{}/flush_{}.tmp", std::env::temp_dir().display(), uuid::Uuid::new_v4());
    let size = PAGE_SIZE * 257;
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(size as u64).unwrap();
    drop(file);
    let backend = Backend::new_raw(&path, 512, "v", "p", "r").unwrap();
    let cache = Arc::new(SessionCache::new());
    backend.attach_cache(cache.clone(), 0);
    let data = vec![0x5Au8; size];
    backend.write_blocks(0, (size / 512) as u32, &data).unwrap();
    backend.sync().unwrap();
    let disk = std::fs::read(&path).unwrap();
    assert_eq!(&disk[..size], &data[..]);
    assert_eq!(cache.stats().dirty_pages, 0);
    let _ = std::fs::remove_file(path);
}
