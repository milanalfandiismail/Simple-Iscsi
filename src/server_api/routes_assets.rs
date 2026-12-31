use super::*;

pub(super) fn handle_static(path: &str) -> String {
    crate::api::static_files::handle_static_files(path)
}
