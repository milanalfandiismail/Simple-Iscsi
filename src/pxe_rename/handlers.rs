use super::*;
use super::render::endpoint_script;

pub fn handle_pxe_get(query: &str, clients_path: &str, port: u16) -> String {
    let q = parse_query(query);
    let mac = normalize_mac(q.get("mac").map(String::as_str).unwrap_or(""));
    let mode = q.get("mode").map(String::as_str).unwrap_or("");
    let clients = load_clients(clients_path).unwrap_or_default();
    let client = clients.iter().find(|(k, _)| normalize_mac(k) == mac).map(|(_, c)| c);
    endpoint_script(client, mode, port)
}

pub fn handle_rename_get(query: &str, clients_path: &str, port: u16) -> String {
    let q = parse_query(query);
    let mac = normalize_mac(q.get("mac").map(String::as_str).unwrap_or(""));
    let name = q.get("name").map(String::as_str).unwrap_or("").trim();
    let ip = q.get("ip").map(String::as_str).unwrap_or("").trim();
    if let Err(e) = validate_hostname(name) {
        return render_error_script(&e, &mac, port);
    }
    if let Err(e) = validate_ipv4(ip) {
        return render_error_script(&e, &mac, port);
    }
    let mut clients = match load_clients(clients_path) {
        Ok(c) => c,
        Err(e) => return render_error_script(&format!("Gagal memuat klien: {}", e), &mac, port),
    };
    let key = match clients.keys().find(|k| normalize_mac(k) == mac).cloned() {
        Some(k) => k,
        None => return render_error_script("Klien tidak ditemukan", &mac, port),
    };
    for (other_mac, c) in &clients {
        if normalize_mac(other_mac) == mac {
            continue;
        }
        if c.hostname.as_deref().map(|h| h.eq_ignore_ascii_case(name)).unwrap_or(false) {
            return render_error_script("Hostname sudah dipakai klien lain", &mac, port);
        }
        if c.ip == ip {
            return render_error_script("IP sudah dipakai klien lain", &mac, port);
        }
    }
    let client = clients.get_mut(&key).unwrap();
    client.hostname = Some(name.to_string());
    client.ip = ip.to_string();
    client.rename_boot = false;
    if let Err(e) = save_clients(clients_path, &clients) {
        return render_error_script(&format!("Gagal menyimpan: {}", e), &mac, port);
    }
    render_rename_result(name, ip)
}

