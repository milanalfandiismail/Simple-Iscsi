use tokio::net::UdpSocket;
use std::sync::Arc;
use tracing::{info, warn, error, debug};
use std::net::{Ipv4Addr, SocketAddrV4, SocketAddr};
use std::collections::{HashMap, BTreeMap, HashSet};
use tokio::sync::Mutex;
use std::str::FromStr;
use socket2::{Socket, Domain, Type, Protocol};

use crate::config::ClientConfig;
use crate::config_manager::SharedConfig;

use crate::netboot::dhcp_packet::*;


pub struct DhcpServer {
    config: SharedConfig,
    stats: Arc<crate::stats::ServerStats>,
    socket: Arc<UdpSocket>,
    sender: Arc<UdpSocket>,
    leases: Mutex<HashMap<[u8; 6], Ipv4Addr>>,
    next_ip: Mutex<u32>,
    clients: Arc<Mutex<HashMap<[u8; 6], ClientConfig>>>,
}

mod helpers;
mod lifecycle;
mod packet;
mod reply;

use helpers::*;
pub use helpers::resolve_boot_servers;

#[cfg(test)]
mod tests;
