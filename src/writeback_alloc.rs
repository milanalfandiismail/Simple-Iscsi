use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

static IMAGE_DIR_NEXT: AtomicUsize = AtomicUsize::new(0);
static GAMEDISK_DIR_NEXT: AtomicUsize = AtomicUsize::new(0);

fn pick(dirs: &[String], filename: &str, counter: &AtomicUsize) -> Option<String> {
    if dirs.is_empty() {
        return None;
    }
    for dir in dirs {
        if Path::new(dir).join(filename).exists() {
            return Some(dir.clone());
        }
    }
    let idx = counter.fetch_add(1, Ordering::Relaxed) % dirs.len();
    Some(dirs[idx].clone())
}

pub fn pick_image_dir(dirs: &[String], filename: &str) -> Option<String> {
    pick(dirs, filename, &IMAGE_DIR_NEXT)
}

pub fn pick_gamedisk_dir(dirs: &[String], filename: &str) -> Option<String> {
    pick(dirs, filename, &GAMEDISK_DIR_NEXT)
}
