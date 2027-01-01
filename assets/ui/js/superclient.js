async function handleSuperClientDisableChoice(choice) {
    if (!superClientTarget) {
        closeSuperClientDisableModal();
        return;
    }

    const ip = superClientTarget.ip;
    const hostname = (superClientTarget.clientObj && superClientTarget.clientObj.hostname) || ip;
    closeSuperClientDisableModal();

    if (choice === 'commit') {
        showToast(`Memproses Commit Super Client (${hostname})...`, 'info');
        const res = await apiPost('/api/superclient/commit', { ip, hostname }, 15000);
        if (res && res.status === 'ok') {
            if (res.requires_merge === false) {
                showToast(res.message || 'Mode Super Client berhasil dinonaktifkan.', 'success');
                if (!configObj) configObj = {};
                if (!configObj.windows) configObj.windows = {};
                configObj.windows.super_client_ip = '';
                configObj.windows.super_client_action = '';
                renderedDashboardIps = [];
                await loadConfigJson();
                await loadClientsJson();
                renderClientsManagerTable();
                renderDashboardClientsTable();
            } else {
                startMergeProgressPolling(hostname || ip);
            }
        } else {
            showToast((res && res.message) ? res.message : 'Gagal memproses commit Super Client', 'error');
        }
    } else if (choice === 'discard') {
        showToast(`Membatalkan perubahan Super Client (${hostname})...`, 'info');
        const res = await apiPost('/api/superclient/discard', { ip, hostname });
        if (res && res.status === 'ok') {
            if (!configObj) configObj = {};
            if (!configObj.windows) configObj.windows = {};
            configObj.windows.super_client_ip = '';
            configObj.windows.super_client_action = '';
            renderedDashboardIps = [];
            showToast(res.message || 'Perubahan Super Client berhasil dibatalkan (differencing dihapus)', 'success');
            await loadConfigJson();
            await loadClientsJson();
            renderClientsManagerTable();
            renderDashboardClientsTable();
        } else {
            showToast((res && res.message) ? res.message : 'Gagal membatalkan perubahan Super Client', 'error');
        }
    }
}

async function ctxClearWriteback() {
    if (!selectedContextClient) return;
    const ip = selectedContextClient.ip;
    showConfirmModal('Clear Writeback', `Hapus writeback VHD klien ${ip}?`, async () => {
        const res = await apiPost('/api/writeback/clear', { ip });
        if (res && res.status === 'error') {
            showToast(res.message || `Gagal menghapus writeback ${ip}`, 'error');
        } else {
            showToast(`Writeback ${ip} berhasil dibersihkan`, 'success');
        }
    });
}

function ctxEditClient() {
    if (selectedContextClient && selectedContextClient.clientObj) {
        openClientCrudModal(selectedContextClient.clientObj);
    }
}

// Confirmation Dialog Modal
function showConfirmModal(title, msg, callback) {
    const modal = document.getElementById('confirm-modal');
    if (!modal) return;
    document.getElementById('confirm-title').textContent = title;
    document.getElementById('confirm-message').textContent = msg;
    confirmCallback = callback;
    modal.style.display = 'flex';
    if (window.ModalTabs) window.ModalTabs.reset(modal);
}

function closeConfirmModal(confirmed = false) {
    const modal = document.getElementById('confirm-modal');
    if (modal) modal.style.display = 'none';
    if (confirmed && typeof confirmCallback === 'function') {
        confirmCallback();
    }
    confirmCallback = null;
}

// Service Management Quick Actions
