use crate::config::{load_clients, save_clients, ClientConfig};
use std::collections::HashMap;
use std::net::Ipv4Addr;

pub const DEFAULT_RENAME_BOOT_PORT: u16 = 8081;

mod query;
mod render;
mod handlers;
pub use query::*;
pub use render::*;
pub use handlers::*;
#[cfg(test)]
mod tests;
