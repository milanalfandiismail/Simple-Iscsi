use std::net::Ipv4Addr;
use crate::config::Config;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TftpBindPlan {
    pub ips: Vec<String>,
    pub wildcard: bool,
}

fn valid_ip(raw: &str) -> bool {
    raw.parse::<Ipv4Addr>().map(|ip| !ip.is_unspecified()).unwrap_or(false)
}

pub fn explicit_bind_ips(cfg: &Config) -> Vec<String> {
    let mut ips = Vec::new();
    let mut push = |raw: &str| {
        let ip = raw.trim();
        if valid_ip(ip) && !ips.iter().any(|x| x == ip) {
            ips.push(ip.to_string());
        }
    };
    if let Some(dhcp) = &cfg.dhcp {
        if let Some(nics) = &dhcp.nic_ips {
            for ip in nics { push(ip); }
        }
        push(&dhcp.next_server);
    }
    for ip in cfg.server.address.as_vec() { push(&ip); }
    ips
}

pub fn resolve_dhcp_sender_ip(cfg: &Config) -> Option<Ipv4Addr> {
    explicit_bind_ips(cfg).into_iter().find_map(|ip| ip.parse().ok())
}

pub fn plan_tftp_bind(cfg: &Config) -> TftpBindPlan {
    let ips = explicit_bind_ips(cfg);
    if ips.is_empty() {
        TftpBindPlan { ips: vec!["0.0.0.0".into()], wildcard: true }
    } else {
        TftpBindPlan { ips, wildcard: false }
    }
}

pub fn dhcp_bind_summary(cfg: &Config) -> String {
    let sender = resolve_dhcp_sender_ip(cfg)
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| "0.0.0.0".to_string());
    let suffix = if resolve_dhcp_sender_ip(cfg).is_some() { "" } else { " (fallback)" };
    format!("receiver udp://0.0.0.0:67 (broadcast), sender udp://{}:67{}", sender, suffix)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AddressConfig, DhcpConfig};

    fn cfg_with(nics: Option<Vec<&str>>, next: &str, addr: AddressConfig) -> Config {
        let mut cfg = Config::default();
        cfg.server.address = addr;
        let dhcp = DhcpConfig {
            enabled: false,
            start_ip: "192.168.180.30".into(),
            end_ip: None,
            router: "192.168.180.1".into(),
            dns: "8.8.8.8".into(),
            next_server: next.to_string(),
            subnet_mask: "255.255.255.0".into(),
            tftp_dir: "pxe".into(),
            pxe_default: None,
            nic_ips: nics.map(|v| v.into_iter().map(String::from).collect()),
            auto_add_client: true,
            rename_boot_default: false,
            pxe_http_port: 8081,
        };
        cfg.dhcp = Some(dhcp);
        cfg
    }

    #[test]
    fn dhcp_sender_prefers_nic_ips() {
        let c = cfg_with(Some(vec!["192.168.180.1"]), "10.0.0.1", AddressConfig::Single("10.0.0.2".into()));
        assert_eq!(resolve_dhcp_sender_ip(&c), Some("192.168.180.1".parse().unwrap()));
    }

    #[test]
    fn dhcp_sender_ignores_wildcard_server() {
        let c = cfg_with(None, "", AddressConfig::Single("0.0.0.0".into()));
        assert_eq!(resolve_dhcp_sender_ip(&c), None);
        assert!(dhcp_bind_summary(&c).contains("(fallback)"));
    }

    #[test]
    fn dhcp_sender_falls_back_to_next_server() {
        let c = cfg_with(None, "10.0.0.9", AddressConfig::Single("0.0.0.0".into()));
        assert_eq!(resolve_dhcp_sender_ip(&c), Some("10.0.0.9".parse().unwrap()));
    }

    #[test]
    fn tftp_plan_dedupes_and_skips_wildcard() {
        let c = cfg_with(Some(vec!["0.0.0.0", "192.168.180.1", "192.168.180.1"]), "192.168.180.1", AddressConfig::Multiple(vec!["10.0.0.2".into(), "bad".into()]));
        assert_eq!(plan_tftp_bind(&c), TftpBindPlan { ips: vec!["192.168.180.1".into(), "10.0.0.2".into()], wildcard: false });
    }

    #[test]
    fn tftp_plan_wildcard_only_when_no_explicit_ip() {
        let c = cfg_with(Some(vec!["0.0.0.0"]), "0.0.0.0", AddressConfig::Single("0.0.0.0".into()));
        assert_eq!(plan_tftp_bind(&c), TftpBindPlan { ips: vec!["0.0.0.0".into()], wildcard: true });
    }

    #[test]
    fn bind_summary_uses_explicit_sender() {
        let c = cfg_with(Some(vec!["192.168.180.1"]), "", AddressConfig::Single("0.0.0.0".into()));
        assert_eq!(dhcp_bind_summary(&c), "receiver udp://0.0.0.0:67 (broadcast), sender udp://192.168.180.1:67");
    }
}
