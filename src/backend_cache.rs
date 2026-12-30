use std::collections::HashMap;
use std::io;
use std::sync::Arc;

use crate::backend::Backend;
use crate::cache::SessionCache;

pub fn attach_session_cache(backends: &HashMap<u8, Arc<Backend>>, cache: &Arc<SessionCache>, is_super: bool) {
    if is_super {
        return;
    }
    for (lun_id, backend) in backends {
        backend.attach_cache(Arc::clone(cache), *lun_id as u64);
    }
}

pub fn flush_backends(backends: &HashMap<u8, Arc<Backend>>) -> io::Result<()> {
    for backend in backends.values() {
        backend.flush_cache()?;
    }
    Ok(())
}
