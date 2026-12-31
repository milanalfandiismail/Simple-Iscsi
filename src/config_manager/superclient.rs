use super::*;

pub fn update_super_client_config_file(config_path: &str, ip: &str, action: &str) -> std::io::Result<()> {
    let content = std::fs::read_to_string(config_path)?;
    let mut new_lines = Vec::new();
    let mut ip_found = false;
    let mut action_found = false;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("super_client_ip") {
            new_lines.push(format!("super_client_ip = \"{}\"", ip));
            ip_found = true;
        } else if trimmed.starts_with("super_client_action") {
            new_lines.push(format!("super_client_action = \"{}\"", action));
            action_found = true;
        } else {
            new_lines.push(line.to_string());
        }
    }

    // Jika super_client_ip atau super_client_action belum ada di config.toml, sisipkan di bawah section [windows]
    if !ip_found || !action_found {
        let mut final_lines = Vec::new();
        for line in new_lines {
            let is_win = line.trim() == "[windows]";
            final_lines.push(line);
            if is_win {
                if !ip_found {
                    final_lines.push(format!("super_client_ip = \"{}\"", ip));
                }
                if !action_found {
                    final_lines.push(format!("super_client_action = \"{}\"", action));
                }
            }
        }
        std::fs::write(config_path, final_lines.join("\r\n"))?;
    } else {
        std::fs::write(config_path, new_lines.join("\r\n"))?;
    }

    Ok(())
}

pub fn clear_super_client_config(config_path: &str) -> std::io::Result<()> {
    update_super_client_config_file(config_path, "", "")
}
