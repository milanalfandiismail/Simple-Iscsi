use super::*;

const SOCKET_BUF_SIZE: usize = 1024 * 1024;

pub(super) fn apply_socket_buffers(sock: &Socket) {
    let _ = sock.set_recv_buffer_size(SOCKET_BUF_SIZE);
    let _ = sock.set_send_buffer_size(SOCKET_BUF_SIZE);
}

pub(super) fn find_free_ip(start: Ipv4Addr, end: Ipv4Addr, used: &HashSet<Ipv4Addr>) -> Option<Ipv4Addr> {
    let start_u32 = u32::from_be_bytes(start.octets());
    let end_u32 = u32::from_be_bytes(end.octets());
    if start_u32 > end_u32 {
        return None;
    }
    let mut current = start_u32;
    loop {
        let candidate = Ipv4Addr::from(current);
        if !used.contains(&candidate) {
            return Some(candidate);
        }
        if current == end_u32 {
            return None;
        }
        current += 1;
    }
}

pub(super) fn pick_next_server(
    nic_ips: &[String],
    clients: &HashMap<[u8; 6], ClientConfig>,
    fallback: &str,
) -> String {
    let candidates: Vec<String> = nic_ips
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| Ipv4Addr::from_str(s).is_ok())
        .collect();
    if candidates.is_empty() {
        return fallback.trim().to_string();
    }
    candidates
        .iter()
        .min_by_key(|ip| {
            clients
                .values()
                .filter(|c| c.next_server.as_deref().map(|s| s.trim()) == Some(ip.as_str()))
                .count()
        })
        .cloned()
        .unwrap_or_else(|| fallback.trim().to_string())
}


pub(super) fn parse_mac(mac: &str) -> Option<[u8; 6]> {
    let parts: Vec<&str> = mac.split(':').collect();
    if parts.len() != 6 { return None; }
    let mut bytes = [0u8; 6];
    for (i, p) in parts.iter().enumerate() {
        bytes[i] = u8::from_str_radix(p, 16).ok()?;
    }
    Some(bytes)
}

/// Ambil angka desimal di akhir hostname, mis. "PC-07" -> 7.
pub(super) fn trailing_number(s: &str) -> Option<u32> {
    let digits: String = s
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    if digits.is_empty() { None } else { digits.parse().ok() }
}

/// Hash FNV-1a 32-bit untuk kode client yang stabil dari MAC.
pub(super) fn fnv1a(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for b in bytes {
        h ^= *b as u32;
        h = h.wrapping_mul(0x01000193);
    }
    h
}

/// Suffix yang divalidasi CCBootPNPX.sys: ':' di len-4 dan '0' di len-3.
pub(super) fn ccboot_iqn_suffix(client: Option<&ClientConfig>) -> String {
    let code = client
        .and_then(|c| c.hostname.as_deref())
        .and_then(trailing_number)
        .or_else(|| client.map(|c| fnv1a(c.mac.as_bytes())))
        .unwrap_or(0);
    format!(":0{:02X}", (code & 0xFF) as u8)
}

pub(super) fn with_ccboot_suffix(iqn: &str, client: Option<&ClientConfig>) -> String {
    let b = iqn.as_bytes();
    if b.len() >= 4 && b[b.len() - 4] == b':' && b[b.len() - 3] == b'0' {
        return iqn.to_string();
    }
    format!("{}{}", iqn, ccboot_iqn_suffix(client))
}

/// Hostname DHCP yang aman (maks 15 char, alfanumerik + '-').
pub(super) fn sanitize_hostname(raw: &str) -> String {
    let out: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(15)
        .collect();
    if out.is_empty() { "PC-01".to_string() } else { out }
}

/// Hostname iBFT: suffix CCacheX hanya untuk driver CCBoot.
/// CCBootPNPX memotong di '(' untuk ComputerName; CCacheX butuh suffix utuh.
pub(super) fn format_ccachex_hostname(raw: &str, client: &ClientConfig, is_super_client: bool, global_enabled: bool) -> String {
    // shortcut: manual suffix replaced; API rejects '(' in hostname.
    let base = sanitize_hostname(raw.split('(').next().unwrap_or(raw));
    if global_enabled && !is_super_client && client.driver == crate::config::BootDriver::Ccboot && client.cache_enabled {
        match crate::config::normalize_cache_size_mb(client.cache_size_mb) {
            Ok(size) => return format!("{}(1-{}-0)", base, size),
            Err(e) => warn!("CCacheX cache diabaikan untuk {}: {}", base, e),
        }
    }
    base
}

/// Memisahkan resolusi IP TFTP server (source of truth dari config.toml)
/// dan IP iSCSI target server (mendukung alokasi per-klien untuk multi-NIC / auto-balance).
pub fn resolve_boot_servers(global_next_server: &str, client: Option<&ClientConfig>) -> (String, String) {
    let tftp_server_ip_str = if global_next_server.trim().is_empty() {
        "127.0.0.1".to_string()
    } else {
        global_next_server.trim().to_string()
    };
    let iscsi_server_str = client
        .and_then(|c| c.next_server.as_ref())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| tftp_server_ip_str.clone());

    (tftp_server_ip_str, iscsi_server_str)
}

