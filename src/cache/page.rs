use std::sync::Arc;

pub const PAGE_SIZE: usize = 64 * 1024;
pub type Page = Arc<Vec<u8>>;

pub fn empty_page() -> Page {
    Arc::new(vec![0u8; PAGE_SIZE])
}
