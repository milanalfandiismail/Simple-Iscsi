use std::collections::{BTreeMap, HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, Mutex};
use tracing::{info, warn};

use super::{
    build_change_letter_line, build_config_payload, build_setdiskletter_line,
    config_lines_for_client, parse_client_command, ClientCommand,
};
use crate::config::{load_clients, ClientConfig};
use crate::config_manager::SharedConfig;

type Pending = Arc<Mutex<HashMap<String, VecDeque<String>>>>;

fn snapshot(config: &SharedConfig, clients_path: &str) -> HashMap<String, BTreeMap<String, char>> {
    let cfg = config.read();
    let clients = match load_clients(clients_path) {
        Ok(c) => c,
        Err(_) => return HashMap::new(),
    };
    let mut map = HashMap::new();
    for client in clients.values() {
        let lines = super::mapping_for_client(client, &cfg.gamedisk);
        if lines.is_empty() {
            continue;
        }
        map.insert(client.ip.clone(), lines.into_iter().collect());
    }
    map
}

async fn refresh_pending(
    config: &SharedConfig,
    clients_path: &str,
    pending: &Pending,
    last: &mut HashMap<String, BTreeMap<String, char>>,
) {
    let now = snapshot(config, clients_path);
    for (ip, new_map) in &now {
        match last.get(ip) {
            Some(old_map) => {
                for (serial, letter) in new_map {
                    if old_map.get(serial) != Some(letter) {
                        pending
                            .lock()
                            .await
                            .entry(ip.clone())
                            .or_default()
                            .push_back(build_change_letter_line(serial, *letter));
                    }
                }
            }
            None => {
                let mut q = pending.lock().await;
                let entry = q.entry(ip.clone()).or_default();
                for (serial, letter) in new_map {
                    entry.push_back(build_setdiskletter_line(serial, *letter));
                }
            }
        }
    }
    *last = now;
}

pub async fn run(
    listener: TcpListener,
    config: SharedConfig,
    clients_path: String,
    mut shutdown: broadcast::Receiver<()>,
) {
    let mut last = snapshot(&config, &clients_path);
    let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
    {
        let mut q = pending.lock().await;
        for (ip, map) in &last {
            let entry = q.entry(ip.clone()).or_default();
            for (serial, letter) in map {
                entry.push_back(build_setdiskletter_line(serial, *letter));
            }
        }
    }
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    info!("CCBoot command service mendengarkan TCP port {}", port);
    loop {
        tokio::select! {
            _ = shutdown.recv() => break,
            _ = tick.tick() => refresh_pending(&config, &clients_path, &pending, &mut last).await,
            accepted = listener.accept() => match accepted {
                Ok((stream, addr)) => {
                    let cfg = config.clone();
                    let cp = clients_path.clone();
                    let p = pending.clone();
                    tokio::spawn(async move {
                        if let Err(e) = handle_client(stream, addr, cfg, cp, p).await {
                            warn!("CCBoot command client {} error: {}", addr, e);
                        }
                    });
                }
                Err(e) => warn!("CCBoot command accept error: {}", e),
            }
        }
    }
}

fn find_client_by_ip(clients: &HashMap<String, ClientConfig>, ip: &str) -> Option<ClientConfig> {
    clients.values().find(|c| c.ip == ip).cloned()
}

async fn handle_client(
    mut stream: TcpStream,
    addr: SocketAddr,
    config: SharedConfig,
    clients_path: String,
    pending: Pending,
) -> std::io::Result<()> {
    let mut buf = vec![0u8; 4096];
    let n = match tokio::time::timeout(Duration::from_secs(2), stream.read(&mut buf)).await {
        Ok(Ok(n)) if n > 0 => n,
        _ => return Ok(()),
    };
    let Some(command) = parse_client_command(&buf[..n]) else {
        return Ok(());
    };
    match command {
        ClientCommand::Online => info!("CCBoot client online: {}", addr.ip()),
        ClientCommand::GetConfigs => {
            let cfg = config.read();
            let clients = load_clients(&clients_path).unwrap_or_default();
            if let Some(client) = find_client_by_ip(&clients, &addr.ip().to_string()) {
                let lines = config_lines_for_client(&client, &cfg.gamedisk);
                let payload = build_config_payload(&lines);
                info!("CCBoot get_configs {} -> {} line(s)", addr.ip(), lines.len());
                stream.write_all(payload.as_bytes()).await?;
            }
        }
        ClientCommand::WaitServerCommand(client_name) => {
            let ip = addr.ip().to_string();
            if let Some(cmd) = pending.lock().await.get_mut(&ip).and_then(|q| q.pop_front()) {
                info!("CCBoot kirim perintah ke {} ({}): {}", ip, client_name, cmd.trim());
                stream.write_all(cmd.as_bytes()).await?;
                stream.flush().await?;
            }
        }
        ClientCommand::SetPnpid => {
            stream.write_all(b"+OK\r\n").await?;
        }
        ClientCommand::Other(cmd) => info!("CCBoot command {}: {}", addr.ip(), cmd),
    }
    Ok(())
}
