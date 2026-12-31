use super::*;

pub fn load_clients(path: &str) -> Result<HashMap<String, ClientConfig>, Box<dyn std::error::Error>> {
    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return Ok(HashMap::new()),
    };
    let config: ClientsConfig = toml::from_str(&content)?;

    // Validasi duplicate MAC (strict — HashMap key conflict)
    let mut mac_set = HashSet::new();
    for client in &config.clients {
        let mac_lower = client.mac.to_lowercase();
        if !mac_set.insert(mac_lower) {
            return Err(format!("Duplicate MAC address: {} (client: {})",
                client.mac, client.hostname.as_deref().unwrap_or("?")).into());
        }
    }

    // Cek duplicate IP (warning only — valid untuk DHCP beda client)
    let mut ip_set = HashSet::new();
    for client in &config.clients {
        if !ip_set.insert(client.ip.clone()) {
            warn!("Duplicate IP address: {} (client: {}) — allowed jika di subnet berbeda",
                client.ip, client.hostname.as_deref().unwrap_or("?"));
        }
    }

    let map: HashMap<String, ClientConfig> = config
        .clients
        .into_iter()
        .map(|c| (c.mac.clone(), c))
        .collect();
    info!("Loaded {} client(s) from {}", map.len(), path);
    Ok(map)
}

fn client_toml_block(client: &ClientConfig) -> String {
    let mut buf = String::new();
    buf.push_str("[[client]]\n");
    buf.push_str(&format!("  hostname        = \"{}\"\n", client.hostname.as_deref().unwrap_or("")));
    buf.push_str(&format!("  mac             = \"{}\"\n", client.mac));
    buf.push_str(&format!("  ip              = \"{}\"\n", client.ip));
    buf.push_str(&format!("  gateway         = \"{}\"\n", client.gateway.as_deref().unwrap_or("")));
    buf.push_str(&format!("  dns             = \"{}\"\n", client.dns.as_deref().unwrap_or("")));
    buf.push_str(&format!("  pxe             = \"{}\"\n", client.pxe.as_deref().unwrap_or("")));
    buf.push_str(&format!("  bootfile_uefi   = \"{}\"\n", client.bootfile_uefi.as_deref().unwrap_or("")));
    buf.push_str(&format!("  bootfile_legacy = \"{}\"\n", client.bootfile_legacy.as_deref().unwrap_or("")));
    buf.push_str(&format!("  bootfile_ipxe   = \"{}\"\n", client.bootfile_ipxe.as_deref().unwrap_or("")));
    buf.push_str(&format!("  next_server     = \"{}\"\n", client.next_server.as_deref().unwrap_or("")));
    buf.push_str(&format!("  image_manager   = \"{}\"\n", client.image_manager.as_deref().unwrap_or("")));
    buf.push_str(&format!("  driver          = \"{}\"\n", boot_driver_str(&client.driver)));
    buf.push_str(&format!("  cache_enabled   = {}\n", client.cache_enabled));
    buf.push_str(&format!("  cache_size_mb   = {}\n", client.cache_size_mb));
    buf.push_str(&format!("  rename_boot     = {}\n", client.rename_boot));
    buf.push('\n');
    buf
}

pub fn save_clients(path: &str, clients: &HashMap<String, ClientConfig>) -> Result<(), Box<dyn std::error::Error>> {
    let mut list: Vec<&ClientConfig> = clients.values().collect();
    list.sort_by(|a, b| a.mac.cmp(&b.mac));
    let mut buf = String::new();
    for client in list {
        buf.push_str(&client_toml_block(client));
    }
    fs::write(path, buf)?;
    Ok(())
}

/// Auto-fix duplicate IPs di clients.toml
/// Kalo ada IP yang sama, assign IP baru dari range DHCP
pub fn auto_fix_duplicate_ips(clients_path: &str, start_ip: &str, end_ip: &str) -> Result<(), Box<dyn std::error::Error>> {
    let content = match fs::read_to_string(clients_path) {
        Ok(c) => c,
        Err(_) => return Ok(()), // File gak ada, skip
    };

    let config: ClientsConfig = toml::from_str(&content)?;
    if config.clients.is_empty() {
        return Ok(());
    }

    // Collect semua IP yang dipake
    let mut used_ips = HashSet::new();
    let mut has_duplicate = false;

    for client in &config.clients {
        if !used_ips.insert(client.ip.clone()) {
            has_duplicate = true;
        }
    }

    if !has_duplicate {
        return Ok(()); // Gak ada duplikat, skip
    }

    // Fix duplicate: assign ulang IP
    let start: Ipv4Addr = start_ip.parse()?;
    let end: Ipv4Addr = end_ip.parse()?;
    let start_u32 = u32::from(start);
    let end_u32 = u32::from(end);

    let mut fixed_clients: Vec<ClientConfig> = Vec::new();
    let mut seen_ips = HashSet::new();
    let mut next_ip_u32 = start_u32;

    for mut client in config.clients {
        if seen_ips.contains(&client.ip) {
            // Duplicate! Cari IP baru
            while next_ip_u32 <= end_u32 {
                let candidate = Ipv4Addr::from(next_ip_u32).to_string();
                if !seen_ips.contains(&candidate) {
                    let old_ip = client.ip.clone();
                    client.ip = candidate.clone();
                    seen_ips.insert(candidate);
                    warn!("⚠️ Duplicate IP: {} ({}). Auto-assigned → {}", old_ip, client.hostname.as_deref().unwrap_or("?"), client.ip);
                    break;
                }
                next_ip_u32 += 1;
            }
        } else {
            seen_ips.insert(client.ip.clone());
        }
        fixed_clients.push(client);
    }

    // Tulis ulang clients.toml
    let mut buf = String::new();
    for client in &fixed_clients {
        buf.push_str(&client_toml_block(client));
    }

    fs::write(clients_path, buf)?;
    info!("✅ Duplicate IPs auto-fixed. File clients.toml diperbarui.");
    Ok(())
}

pub fn append_client(path: &str, client: &ClientConfig) -> Result<(), Box<dyn std::error::Error>> {
    // Load existing dulu untuk validasi duplicate
    let existing = load_clients(path)?;

    // Validasi duplicate MAC (strict)
    if existing.contains_key(&client.mac) {
        return Err(format!("MAC already exists: {} (used by {})",
            client.mac, existing[&client.mac].hostname.as_deref().unwrap_or("?")).into());
    }

    // Cek duplicate IP (warning only)
    for (_, existing_client) in &existing {
        if existing_client.ip == client.ip {
            warn!("IP {} already used by {} — allowed jika di subnet berbeda",
                client.ip, existing_client.hostname.as_deref().unwrap_or("?"));
        }
    }

    // Append ke file
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;

    let buf = format!("\n{}", client_toml_block(client));
    file.write_all(buf.as_bytes())?;
    info!("Client '{}' ({}) appended to {}", 
        client.hostname.as_deref().unwrap_or("?"), client.mac, path);
    Ok(())
}

/// Mengonversi input ramah pengguna seperti "512M", "1G", "2GB", "4G", atau "2048" ke MB murni.
pub fn parse_human_cache_size(val: &str) -> u64 {
    let s = val.trim().to_uppercase();
    if s.ends_with("GB") {
        let num_str = s.trim_end_matches("GB").trim();
        num_str.parse::<u64>().unwrap_or(0) * 1024
    } else if s.ends_with('G') {
        let num_str = s.trim_end_matches('G').trim();
        num_str.parse::<u64>().unwrap_or(0) * 1024
    } else if s.ends_with("MB") {
        let num_str = s.trim_end_matches("MB").trim();
        num_str.parse::<u64>().unwrap_or(0)
    } else if s.ends_with('M') {
        let num_str = s.trim_end_matches('M').trim();
        num_str.parse::<u64>().unwrap_or(0)
    } else {
        s.parse::<u64>().unwrap_or(0)
    }
}

