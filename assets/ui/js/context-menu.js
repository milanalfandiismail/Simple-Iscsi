function initContextMenus() {
    document.addEventListener('click', () => hideContextMenu());
    window.addEventListener('blur', () => hideContextMenu());
}

let superClientTarget = null;

function showContextMenu(e, clientData) {
    selectedContextClient = clientData;
    const menu = document.getElementById('context-menu');
    if (!menu) return;

    const isSuper = configObj && configObj.windows && configObj.windows.super_client_ip === clientData.ip;
    const superLabel = document.getElementById('ctx-super-client-label');
    if (superLabel) {
        superLabel.textContent = isSuper ? 'Disable Super Client' : 'Enable Super Client';
    }

    menu.style.display = 'block';
    menu.style.left = `${Math.min(e.pageX, window.innerWidth - 220)}px`;
    menu.style.top = `${Math.min(e.pageY, window.innerHeight - 160)}px`;
}

function hideContextMenu() {
    const menu = document.getElementById('context-menu');
    if (menu) menu.style.display = 'none';
}

async function ctxToggleSuperClient() {
    if (!selectedContextClient) return;
    const ip = selectedContextClient.ip;
    const isSuper = configObj && configObj.windows && configObj.windows.super_client_ip === ip;
    hideContextMenu();

    if (isSuper) {
        openSuperClientDisableModal(selectedContextClient);
    } else {
        // 1. Cek apakah client sedang online (active === true)
        const sessionInfo = activeSessionsMap.get(ip);
        const isOnline = (sessionInfo && sessionInfo.active === true) ||
                         (selectedContextClient && selectedContextClient.active === true);
        if (isOnline) {
            showToast(`Klien ${ip} sedang ONLINE! Matikan / shutdown PC klien terlebih dahulu sebelum mengaktifkan mode Super Client.`, 'error');
            return;
        }

        // 2. Cek apakah sudah ada PC lain yang sedang menjadi Super Client
        const activeSuperIp = configObj && configObj.windows && configObj.windows.super_client_ip;
        if (activeSuperIp && activeSuperIp !== ip && activeSuperIp !== '') {
            showToast(`Hanya 1 PC yang dapat menjadi Super Client. IP ${activeSuperIp} saat ini masih aktif sebagai Super Client!`, 'error');
            return;
        }

        const res = await apiPost('/api/superclient/set', { ip, action: 'enable' });
        if (res && res.status === 'ok') {
            if (!configObj) configObj = {};
            if (!configObj.windows) configObj.windows = {};
            configObj.windows.super_client_ip = ip;
            configObj.windows.super_client_action = 'enable';

            showToast(res.message || `Super Client diaktifkan untuk IP ${ip}`, 'success');
            await loadConfigJson();
            renderClientsManagerTable();
            renderDashboardClientsTable();
        } else {
            showToast((res && res.message) ? res.message : 'Gagal mengaktifkan Super Client', 'error');
        }
    }
}

function ctxEnableSuperClient() {
    ctxToggleSuperClient();
}

// Super Client Disable Modal Handlers
function openSuperClientDisableModal(clientData) {
    if (!clientData) return;

    // Validasi: klien harus dalam keadaan OFFLINE sebelum Commit / Discard
    // — Commit/Discard saat klien masih aktif dapat menyebabkan korupsi VHD differencing.
    const ip = clientData.ip;
    const sessionInfo = activeSessionsMap.get(ip);
    const isOnline = (sessionInfo && sessionInfo.active === true) ||
                     (clientData.active === true);
    if (isOnline) {
        const name = (clientData.clientObj && clientData.clientObj.hostname) || ip;
        showToast(
            `Klien ${name} (${ip}) sedang ONLINE! Matikan / shutdown PC klien terlebih dahulu sebelum melakukan Commit atau Discard. Operasi pada VHD yang sedang aktif dapat menyebabkan korupsi data.`,
            'error'
        );
        return;
    }

    superClientTarget = clientData;
    const modal = document.getElementById('superclient-disable-modal');
    const targetLabel = document.getElementById('superclient-modal-target');
    if (targetLabel) {
        const name = (clientData.clientObj && clientData.clientObj.hostname) || ip;
        targetLabel.textContent = `Klien: ${name} (${ip})`;
    }
    if (modal) {
        modal.style.display = 'flex';
        if (window.ModalTabs) window.ModalTabs.reset(modal);
    }
}

function closeSuperClientDisableModal() {
    const modal = document.getElementById('superclient-disable-modal');
    if (modal) modal.style.display = 'none';
    superClientTarget = null;
}

// VHD Merge Progress Widget Controller
