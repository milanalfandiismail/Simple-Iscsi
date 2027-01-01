use std::collections::HashMap;
use std::sync::{OnceLock, Mutex};

pub struct ChildSessionGuard {
    image_key: String,
}

static ACTIVE: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();
static MUTATION_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn active_map() -> &'static Mutex<HashMap<String, usize>> {
    ACTIVE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn begin_child_session(image_key: &str) -> ChildSessionGuard {
    let mut map = active_map().lock().unwrap();
    *map.entry(image_key.to_string()).or_insert(0) += 1;
    ChildSessionGuard { image_key: image_key.to_string() }
}

pub fn active_count(image_key: &str) -> usize {
    active_map().lock().unwrap().get(image_key).copied().unwrap_or(0)
}

impl Drop for ChildSessionGuard {
    fn drop(&mut self) {
        let mut map = active_map().lock().unwrap();
        if let Some(count) = map.get_mut(&self.image_key) {
            if *count > 1 {
                *count -= 1;
            } else {
                map.remove(&self.image_key);
            }
        }
    }
}

pub fn with_mutation_lock<T>(f: impl FnOnce() -> T) -> T {
    let lock = MUTATION_LOCK.get_or_init(|| Mutex::new(()));
    let _guard = lock.lock().unwrap();
    f()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_menambah_dan_mengurangi_active_count() {
        let g = begin_child_session("img-test");
        assert_eq!(active_count("img-test"), 1);
        drop(g);
        assert_eq!(active_count("img-test"), 0);
    }
}
