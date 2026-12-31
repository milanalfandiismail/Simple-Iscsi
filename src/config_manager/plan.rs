use crate::config::Config;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReloadAction {
    None,
    Start,
    Stop,
    Restart,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReloadPlan {
    pub dhcp: ReloadAction,
    pub tftp: ReloadAction,
    pub ccboot_cmd: ReloadAction,
}

pub fn plan_config_reload(old: &Config, new: &Config) -> ReloadPlan {
    let old_enabled = old.dhcp.as_ref().map(|d| d.enabled).unwrap_or(false);
    let new_enabled = new.dhcp.as_ref().map(|d| d.enabled).unwrap_or(false);

    let mut old_dhcp = serde_json::to_value(&old.dhcp).ok();
    let mut new_dhcp = serde_json::to_value(&new.dhcp).ok();
    if let Some(obj) = old_dhcp.as_mut().and_then(|v| v.as_object_mut()) {
        obj.remove("tftp_dir");
    }
    if let Some(obj) = new_dhcp.as_mut().and_then(|v| v.as_object_mut()) {
        obj.remove("tftp_dir");
    }
    let dhcp_changed = old_dhcp != new_dhcp;

    let old_tftp = old.dhcp.as_ref().map(|d| d.tftp_dir.clone());
    let new_tftp = new.dhcp.as_ref().map(|d| d.tftp_dir.clone());
    let old_addr = serde_json::to_string(&old.server.address).ok();
    let new_addr = serde_json::to_string(&new.server.address).ok();
    let tftp_changed = old_tftp != new_tftp || old_addr != new_addr;

    let (dhcp, tftp) = match (old_enabled, new_enabled) {
        (false, true) => (ReloadAction::Start, ReloadAction::Start),
        (true, false) => (ReloadAction::Stop, ReloadAction::Stop),
        (true, true) => (
            if dhcp_changed { ReloadAction::Restart } else { ReloadAction::None },
            if tftp_changed { ReloadAction::Restart } else { ReloadAction::None },
        ),
        _ => (ReloadAction::None, ReloadAction::None),
    };

    let ccboot_cmd = if !old.ccboot_cmd.enabled && new.ccboot_cmd.enabled {
        ReloadAction::Start
    } else if old.ccboot_cmd.enabled && !new.ccboot_cmd.enabled {
        ReloadAction::Stop
    } else if old.ccboot_cmd.enabled
        && new.ccboot_cmd.enabled
        && old.ccboot_cmd.port != new.ccboot_cmd.port
    {
        ReloadAction::Restart
    } else {
        ReloadAction::None
    };

    ReloadPlan { dhcp, tftp, ccboot_cmd }
}
