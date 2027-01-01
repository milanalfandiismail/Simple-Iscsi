async function loadConfigJson() {
    try {
        const data = await apiGet('/api/config/json');
        if (data) {
            configObj = data;
        } else if (!configObj) {
            configObj = {
                server: { address: '0.0.0.0', port: 3260 },
                dhcp: { enabled: true, start_ip: '10.10.10.100', end_ip: '10.10.10.200', router: '10.10.10.1', dns: '8.8.8.8', subnet_mask: '255.255.255.0', next_server: '10.10.10.1', nic_ips: [] },
                image_manager: {}
            };
        }

        const currentCfg = configObj || {};

        // Server
        if (currentCfg.server) {
            const addrEl = document.getElementById('set-server-address');
            if (addrEl) {
                const addr = Array.isArray(currentCfg.server.address) ? currentCfg.server.address[0] : currentCfg.server.address;
                addrEl.value = addr || '0.0.0.0';
            }
            const portEl = document.getElementById('set-server-port');
            if (portEl) portEl.value = currentCfg.server.port || 3260;
        }

        const globalCacheEl = document.getElementById('global-ccachex-enabled');
        if (globalCacheEl) globalCacheEl.checked = !!(currentCfg.windows && currentCfg.windows.client_cache_enabled);
        applyGlobalCacheState();
        const ccbootCmdEl = document.getElementById('global-ccboot-cmd-enabled');
        if (ccbootCmdEl) ccbootCmdEl.checked = !!(currentCfg.ccboot_cmd && currentCfg.ccboot_cmd.enabled);

        // Target IQN Prefix
        const iqnEl = document.getElementById('set-gamedisk-iqn');
        if (iqnEl) {
            if (currentCfg.gamedisk_target && currentCfg.gamedisk_target.target_iqn) {
                iqnEl.value = currentCfg.gamedisk_target.target_iqn;
            } else if (currentCfg.windows && currentCfg.windows.target_iqn_prefix) {
                iqnEl.value = currentCfg.windows.target_iqn_prefix;
            }
        }

        // DHCP
        if (currentCfg.dhcp) {
            const enabledEl = document.getElementById('set-dhcp-enabled');
            if (enabledEl) enabledEl.checked = !!currentCfg.dhcp.enabled;
            const autoAddEl = document.getElementById('set-dhcp-auto-add');
            if (autoAddEl) autoAddEl.checked = currentCfg.dhcp.auto_add_client !== false;
            const renameEl = document.getElementById('set-dhcp-rename-boot');
            if (renameEl) renameEl.checked = !!currentCfg.dhcp.rename_boot_default;
            const nextEl = document.getElementById('set-dhcp-next');
            if (nextEl) nextEl.value = currentCfg.dhcp.next_server || '';
            const startIpEl = document.getElementById('set-dhcp-start-ip');
            if (startIpEl) startIpEl.value = currentCfg.dhcp.start_ip || '';
            const endIpEl = document.getElementById('set-dhcp-end-ip');
            if (endIpEl) endIpEl.value = currentCfg.dhcp.end_ip || '';
            const maskEl = document.getElementById('set-dhcp-mask');
            if (maskEl) maskEl.value = currentCfg.dhcp.subnet_mask || currentCfg.dhcp.netmask || '255.255.255.0';
            const gwEl = document.getElementById('set-dhcp-gateway');
            if (gwEl) gwEl.value = currentCfg.dhcp.router || currentCfg.dhcp.gateway || '';
            const dnsEl = document.getElementById('set-dhcp-dns');
            if (dnsEl) dnsEl.value = currentCfg.dhcp.dns || '8.8.8.8';

            renderNicIpsList(currentCfg.dhcp.nic_ips || []);
        }

        // TFTP
        const dirEl = document.getElementById('set-tftp-dir');
        const pxeEl = document.getElementById('set-pxe-default');
        if (currentCfg.dhcp && currentCfg.dhcp.tftp_dir && dirEl) dirEl.value = currentCfg.dhcp.tftp_dir;
        else if (currentCfg.tftp && currentCfg.tftp.tftp_dir && dirEl) dirEl.value = currentCfg.tftp.tftp_dir;

        if (currentCfg.dhcp && currentCfg.dhcp.pxe_default && pxeEl) pxeEl.value = currentCfg.dhcp.pxe_default;
        else if (currentCfg.tftp && currentCfg.tftp.pxe_default && pxeEl) pxeEl.value = currentCfg.tftp.pxe_default;

        // Storage Parameters
        if (currentCfg.writeback) {
            const maxCacheEl = document.getElementById('disk-max-cache-gb');
            if (maxCacheEl) maxCacheEl.value = 0;
            const throttleEl = document.getElementById('disk-throttle-mb');
            if (throttleEl) throttleEl.value = currentCfg.writeback.max_write_speed_mbps || 100000;
            const wbWarningEl = document.getElementById('writeback-empty-warning');
            if (wbWarningEl) wbWarningEl.classList.toggle('hidden', !!(currentCfg.writeback.writeback_dirs && currentCfg.writeback.writeback_dirs.length));
        }
    } catch (err) {
        console.error('loadConfigJson error:', err);
    } finally {
        renderVhdTable();
        renderImageCacheSettings();
        loadDiskPartitions();
        loadDiskBrandingParams();
        loadTftpFolders();
        populateNetworkDropdowns();
    }
}

function renderNicIpsList(nicIps) {
    const container = document.getElementById('nic-ips-list-container');
    if (!container) return;

    if (!nicIps || nicIps.length === 0) {
        container.innerHTML = `<span class="text-zinc-500 dark:text-zinc-400 text-center text-[12px] py-1">Belum ada IP ditambahkan.</span>`;
        return;
    }

    container.innerHTML = '';
    nicIps.forEach(ip => {
        const tag = document.createElement('div');
        tag.className = "flex items-center justify-between px-2.5 py-1 rounded-md bg-white dark:bg-zinc-900 border border-zinc-200 dark:border-zinc-800";
        tag.innerHTML = `
            <span class="font-mono text-[12px] text-zinc-900 dark:text-zinc-100">${ip}</span>
            <button type="button" class="btn-danger px-1.5 py-0.5 text-[12px] font-medium cursor-pointer" onclick="removeNicIpAction('${ip}')" title="Hapus IP" aria-label="Hapus IP">✕</button>
        `;
        container.appendChild(tag);
    });
}

function addNicIpAction() {
    const input = document.getElementById('add-nic-ip-input');
    const val = input.value.trim();
    if (!val) return;

    if (!configObj) configObj = {};
    if (!configObj.dhcp) configObj.dhcp = {};
    if (!configObj.dhcp.nic_ips) configObj.dhcp.nic_ips = [];

    if (!configObj.dhcp.nic_ips.includes(val)) {
        configObj.dhcp.nic_ips.push(val);
        renderNicIpsList(configObj.dhcp.nic_ips);
        input.value = '';
        populateNetworkDropdowns();
    }
}

function removeNicIpAction(ip) {
    if (configObj && configObj.dhcp && configObj.dhcp.nic_ips) {
        configObj.dhcp.nic_ips = configObj.dhcp.nic_ips.filter(item => item !== ip);
        renderNicIpsList(configObj.dhcp.nic_ips);
    }
}

