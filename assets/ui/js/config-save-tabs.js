const configTabLabels = {
    server: 'Konfigurasi Server & iSCSI',
    dhcp: 'Konfigurasi DHCP & Jaringan',
    ccboot: 'Konfigurasi CCBoot',
    tftp: 'Konfigurasi TFTP & Bootloader'
};

function applyServerConfigTab() {
    const serverAddrInput = document.getElementById('set-server-address');
    const serverPortInput = document.getElementById('set-server-port');
    const gamediskIqnInput = document.getElementById('set-gamedisk-iqn');
    configObj.server = {
        address: serverAddrInput ? serverAddrInput.value.trim() : (configObj.server?.address || '0.0.0.0'),
        port: serverPortInput ? (parseInt(serverPortInput.value, 10) || 3260) : (configObj.server?.port || 3260)
    };
    if (!configObj.gamedisk_target) {
        configObj.gamedisk_target = {
            target_iqn: gamediskIqnInput ? gamediskIqnInput.value.trim() : 'iqn.2024-01.com.tmdebug:gamedisks',
            discovery: true
        };
    } else if (gamediskIqnInput) {
        configObj.gamedisk_target.target_iqn = gamediskIqnInput.value.trim() || configObj.gamedisk_target.target_iqn;
    }
}

function applyDhcpConfigTab() {
    const oldDhcp = configObj.dhcp || {};
    configObj.dhcp = {
        ...oldDhcp,
        enabled: document.getElementById('set-dhcp-enabled')?.checked ?? true,
        auto_add_client: document.getElementById('set-dhcp-auto-add')?.checked ?? true,
        rename_boot_default: document.getElementById('set-dhcp-rename-boot')?.checked ?? false,
        pxe_http_port: (oldDhcp && Number(oldDhcp.pxe_http_port)) || 8081,
        next_server: document.getElementById('set-dhcp-next')?.value?.trim() || '',
        start_ip: document.getElementById('set-dhcp-start-ip')?.value?.trim() || '',
        end_ip: document.getElementById('set-dhcp-end-ip')?.value?.trim() || '',
        router: document.getElementById('set-dhcp-gateway')?.value?.trim() || '',
        dns: document.getElementById('set-dhcp-dns')?.value?.trim() || '8.8.8.8',
        subnet_mask: document.getElementById('set-dhcp-mask')?.value?.trim() || '255.255.255.0',
        tftp_dir: oldDhcp.tftp_dir || 'pxe',
        pxe_default: oldDhcp.pxe_default || 'sb-custom',
        nic_ips: Array.isArray(oldDhcp.nic_ips) ? oldDhcp.nic_ips : []
    };
}

function applyTftpConfigTab() {
    const oldDhcp = configObj.dhcp || {};
    configObj.dhcp = {
        ...oldDhcp,
        tftp_dir: document.getElementById('set-tftp-dir')?.value?.trim() || 'pxe',
        pxe_default: document.getElementById('set-pxe-default')?.value?.trim() || 'sb-custom'
    };
}

function applyCcbootConfigTab() {
    const oldCcboot = configObj.ccboot_cmd || {};
    configObj.windows = {
        ...(configObj.windows || {}),
        client_cache_enabled: document.getElementById('global-ccachex-enabled')?.checked ?? false
    };
    configObj.ccboot_cmd = {
        ...oldCcboot,
        enabled: document.getElementById('global-ccboot-cmd-enabled')?.checked ?? false,
        port: oldCcboot.port || 1000
    };
}

const configTabAppliers = {
    server: applyServerConfigTab,
    dhcp: applyDhcpConfigTab,
    ccboot: applyCcbootConfigTab,
    tftp: applyTftpConfigTab
};

async function saveConfigTab(tab, e) {
    if (e && typeof e.preventDefault === 'function') e.preventDefault();
    if (!configObj) configObj = {};
    const apply = configTabAppliers[tab];
    if (!apply) return false;
    apply();
    const success = await saveConfigJsonFull();
    return finishConfigSave(success, configTabLabels[tab]);
}

function saveActiveSettingsTab(e) {
    if (e && typeof e.preventDefault === 'function') e.preventDefault();
    const tab = window.SettingsTabs ? SettingsTabs.current() : 'server';
    if (tab === 'tftp-folders') return false;
    return saveConfigTab(tab, e);
}

function saveConfigJson(e) {
    return saveActiveSettingsTab(e);
}
