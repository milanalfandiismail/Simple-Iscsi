async function autoAllocateNextServerIpsAction() {
    if (!configObj || !configObj.dhcp || !configObj.dhcp.nic_ips || configObj.dhcp.nic_ips.length === 0) {
        showToast('Tambahkan IP NIC di Pengaturan Sentral > DHCP terlebih dahulu', 'warning');
        return;
    }

    const nics = configObj.dhcp.nic_ips;
    clientsObj.client.forEach((c, idx) => {
        c.next_server = nics[idx % nics.length];
    });

    await saveClientsJson();
    renderClientsManagerTable();
    renderDashboardClientsTable();
    showToast(`Next Server IP berhasil dialokasikan merata (${nics.length} NICs)`, 'success');
}

async function loadClientsJson() {
    try {
        const data = await apiGet('/api/clients/json');
        if (data && data.client) {
            clientsObj = data;
        } else {
            clientsObj = { client: [] };
        }
    } catch (err) {
        console.error('loadClientsJson error:', err);
        clientsObj = { client: [] };
    } finally {
        renderClientsManagerTable();
        renderDashboardClientsTable();
    }
}

async function saveClientsJson() {
    const res = await apiPost('/api/clients/json', clientsObj);
    if (!res || res.status !== 'ok') {
        const msg = (res && res.message) ? res.message : 'Gagal menyimpan konfigurasi klien';
        showToast(msg, 'error', 'Penyimpanan Gagal');
        return false;
    }
    return true;
}

// VHD Manager CRUD Handlers
