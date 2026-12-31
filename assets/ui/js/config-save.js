let lastConfigSaveResponse = null;

async function saveConfigJson(e) {
    if (e && typeof e.preventDefault === 'function') e.preventDefault();
    if (!configObj) configObj = {};

    const serverAddrInput = document.getElementById('set-server-address');
    const serverPortInput = document.getElementById('set-server-port');
    const gamediskIqnInput = document.getElementById('set-gamedisk-iqn');

    configObj.server = {
        address: serverAddrInput ? serverAddrInput.value.trim() : (configObj.server?.address || '0.0.0.0'),
        port: serverPortInput ? (parseInt(serverPortInput.value, 10) || 3260) : (configObj.server?.port || 3260)
    };

    if (configObj.windows) {
        configObj.windows.client_cache_enabled = document.getElementById('global-ccachex-enabled')?.checked ?? false;
    }

    if (!configObj.ccboot_cmd) configObj.ccboot_cmd = { enabled: false, port: 1000 };
    configObj.ccboot_cmd.enabled = document.getElementById('global-ccboot-cmd-enabled')?.checked ?? false;
    configObj.ccboot_cmd.port = configObj.ccboot_cmd.port || 1000;

    if (!configObj.gamedisk_target) {
        configObj.gamedisk_target = {
            target_iqn: gamediskIqnInput ? gamediskIqnInput.value.trim() : "iqn.2024-01.com.tmdebug:gamedisks",
            discovery: true
        };
    } else {
        configObj.gamedisk_target.target_iqn = gamediskIqnInput ? gamediskIqnInput.value.trim() : configObj.gamedisk_target.target_iqn;
    }

    const tftpDirVal = document.getElementById('set-tftp-dir')?.value?.trim() || 'pxe';
    const pxeDefaultVal = document.getElementById('set-pxe-default')?.value?.trim() || 'sb-custom';
    const dhcpEnabled = document.getElementById('set-dhcp-enabled')?.checked ?? true;
    const nextServerVal = document.getElementById('set-dhcp-next')?.value?.trim() || '';
    const startIpVal = document.getElementById('set-dhcp-start-ip')?.value?.trim() || '';
    const endIpVal = document.getElementById('set-dhcp-end-ip')?.value?.trim() || '';
    const routerVal = document.getElementById('set-dhcp-gateway')?.value?.trim() || '';
    const dnsVal = document.getElementById('set-dhcp-dns')?.value?.trim() || '8.8.8.8';
    const subnetMaskVal = document.getElementById('set-dhcp-mask')?.value?.trim() || '255.255.255.0';

    const existingPxePort = (configObj.dhcp && Number(configObj.dhcp.pxe_http_port)) || 8081;
    configObj.dhcp = {
        enabled: dhcpEnabled,
        auto_add_client: document.getElementById('set-dhcp-auto-add')?.checked ?? true,
        rename_boot_default: document.getElementById('set-dhcp-rename-boot')?.checked ?? false,
        pxe_http_port: existingPxePort,
        next_server: nextServerVal,
        start_ip: startIpVal,
        end_ip: endIpVal,
        router: routerVal,
        dns: dnsVal,
        subnet_mask: subnetMaskVal,
        tftp_dir: tftpDirVal,
        pxe_default: pxeDefaultVal,
        nic_ips: (configObj.dhcp && configObj.dhcp.nic_ips) ? configObj.dhcp.nic_ips : []
    };

    const success = await saveConfigJsonFull();
    if (success) {
        await refreshServiceStatus();
        const services = lastConfigSaveResponse?.services || {};
        const failed = ['dhcp', 'tftp', 'ccboot_cmd'].filter(s => services[s] === 'Error');
        if (failed.length) {
            showToast(`Konfigurasi tersimpan, tetapi layanan error: ${failed.join(', ').toUpperCase()}`, 'warning');
        } else {
            showToast('Konfigurasi sentral berhasil disimpan', 'success');
        }
        await loadConfigJson();
    } else {
        showToast('Gagal menyimpan konfigurasi sentral', 'error');
    }
}

async function saveConfigJsonFull() {
    if (configObj && configObj.writeback) {
        delete configObj.writeback.max_cache_per_client_gb;
    }
    const res = await apiPost('/api/config/json', configObj, 15000);
    lastConfigSaveResponse = res;
    return res && res.status === 'ok';
}

// TFTP Bootloader Folders
