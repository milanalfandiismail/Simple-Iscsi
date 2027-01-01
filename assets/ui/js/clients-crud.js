async function openClientCrudModal(client = null) {
    const modal = document.getElementById('client-crud-modal');
    modal.style.display = 'flex';

    await populateClientImageDropdown();
    await loadTftpFolders();

    if (client) {
        document.getElementById('client-modal-title').textContent = 'Edit Data Klien';
        document.getElementById('client-old-mac').value = client.mac;
        document.getElementById('client-hostname').value = client.hostname || '';
        document.getElementById('client-mac').value = client.mac;
        document.getElementById('client-ip').value = client.ip;
        document.getElementById('client-gateway').value = client.gateway || '';
        document.getElementById('client-dns').value = client.dns || '';
        setSelectValueWithFallback(document.getElementById('client-next-server'), client.next_server || '');
        document.getElementById('client-pxe').value = client.pxe || '';
        document.getElementById('client-image-manager').value = client.image_manager || '';
        document.getElementById('client-driver').value = client.driver || 'native';
        document.getElementById('client-cache-enabled').checked = !!client.cache_enabled;
        document.getElementById('client-cache-size-mb').value = client.cache_size_mb || 0;
        document.getElementById('client-rename-boot').checked = !!client.rename_boot;
        document.getElementById('client-personal-disk-enabled').checked = !!client.personal_disk_enabled;
        onClientDriverChange();
        const delBtn = document.getElementById('btn-client-delete');
        delBtn.style.display = 'inline-flex';
        const statsInfo = activeSessionsMap.get(client.ip);
        const isOnline = statsInfo && statsInfo.active;
        if (isOnline) {
            delBtn.disabled = true;
            delBtn.classList.add('opacity-40', 'cursor-not-allowed', 'pointer-events-none');
            delBtn.title = 'Klien sedang ONLINE (tidak dapat dihapus)';
        } else {
            delBtn.disabled = false;
            delBtn.classList.remove('opacity-40', 'cursor-not-allowed', 'pointer-events-none');
            delBtn.title = 'Hapus data klien ini';
        }
    } else {
        document.getElementById('client-modal-title').textContent = 'Tambah Klien Baru';
        document.getElementById('client-old-mac').value = '';
        document.getElementById('client-crud-form').reset();
        document.getElementById('client-driver').value = 'native';
        document.getElementById('client-cache-enabled').checked = false;
        document.getElementById('client-cache-size-mb').value = '0';
        document.getElementById('client-rename-boot').checked = !!(configObj && configObj.dhcp && configObj.dhcp.rename_boot_default);
        document.getElementById('client-personal-disk-enabled').checked = false;
        onClientDriverChange();
        const delBtn = document.getElementById('btn-client-delete');
        delBtn.style.display = 'none';
        delBtn.disabled = false;
        delBtn.classList.remove('opacity-40', 'cursor-not-allowed', 'pointer-events-none');
    }
    if (typeof renderClientRuntimeDetails === 'function') renderClientRuntimeDetails(client);
}

function closeClientCrudModal() {
    closePxeCombo();
    document.getElementById('client-crud-modal').style.display = 'none';
}

async function populateClientImageDropdown() {
    const select = document.getElementById('client-image-manager');
    if (!select) return;
    select.innerHTML = '';
    select.add(new Option('None (Gamedisk Only)', ''));

    if (configObj && configObj.image_manager) {
        Object.keys(configObj.image_manager).forEach(alias => {
            select.add(new Option(` ${alias}`, alias));
        });
    }

    const vhdFiles = await apiGet('/api/system/vhds');
    if (vhdFiles && Array.isArray(vhdFiles)) {
        vhdFiles.forEach(file => {
            if (!configObj || !configObj.image_manager || !configObj.image_manager[file]) {
                select.add(new Option(` ${file}`, file));
            }
        });
    }
}

async function saveClientAction(e) {
    e.preventDefault();
    const oldMac = document.getElementById('client-old-mac').value.trim();
    const clientData = {
        hostname: document.getElementById('client-hostname').value.trim(),
        mac: document.getElementById('client-mac').value.trim(),
        ip: document.getElementById('client-ip').value.trim(),
        gateway: document.getElementById('client-gateway').value.trim(),
        dns: document.getElementById('client-dns').value.trim(),
        next_server: document.getElementById('client-next-server').value.trim(),
        pxe: document.getElementById('client-pxe').value.trim(),
        image_manager: document.getElementById('client-image-manager').value.trim(),
        rename_boot: document.getElementById('client-rename-boot')?.checked ?? false,
        personal_disk_enabled: document.getElementById('client-personal-disk-enabled')?.checked ?? false
    };

    const driver = document.getElementById('client-driver').value;
    let cacheEnabled = document.getElementById('client-cache-enabled').checked;
    let cacheSize = parseInt(document.getElementById('client-cache-size-mb').value || '0', 10);
    if (Number.isNaN(cacheSize)) cacheSize = 0;

    if (clientData.hostname.includes('(') || clientData.hostname.includes(')')) {
        showToast('Hostname tidak boleh mengandung karakter kurung', 'error');
        return;
    }
    if (driver !== 'ccboot') {
        cacheEnabled = false;
        cacheSize = 0;
    }
    if (!document.getElementById('global-ccachex-enabled')?.checked) {
        cacheEnabled = false;
        cacheSize = 0;
    }
    if (cacheEnabled && !(cacheSize === 0 || (cacheSize >= 32 && cacheSize <= 8192 && cacheSize % 16 === 0))) {
        showToast('Ukuran cache harus 0 atau 32-8192 MB, kelipatan 16 MB', 'error');
        return;
    }
    clientData.driver = driver;
    clientData.cache_enabled = cacheEnabled;
    clientData.cache_size_mb = cacheSize;

    const existing = oldMac ? (clientsObj.client || []).find(c => c.mac.toLowerCase() === oldMac.toLowerCase()) : null;
    clientData.bootfile_uefi = existing ? (existing.bootfile_uefi || '') : '';
    clientData.bootfile_legacy = existing ? (existing.bootfile_legacy || '') : '';
    clientData.bootfile_ipxe = existing ? (existing.bootfile_ipxe || '') : '';

    if (!clientsObj.client) clientsObj.client = [];

    if (oldMac) {
        const idx = clientsObj.client.findIndex(c => c.mac.toLowerCase() === oldMac.toLowerCase());
        if (idx !== -1) clientsObj.client[idx] = clientData;
        else clientsObj.client.push(clientData);
    } else {
        clientsObj.client.push(clientData);
    }

    const saved = await saveClientsJson();
    if (!saved) {
        showToast('Gagal menyimpan data klien. Periksa ukuran cache / hostname.', 'error', 'Gagal menyimpan klien');
        return;
    }
    closeClientCrudModal();
    renderClientsManagerTable();
    renderDashboardClientsTable();
    showToast('Data klien berhasil disimpan.', 'success', 'Klien disimpan');
}

async function deleteClientAction() {
    const oldMac = document.getElementById('client-old-mac').value.trim();
    if (!oldMac) return;

    const targetClient = (clientsObj.client || []).find(c => c.mac.toLowerCase() === oldMac.toLowerCase());
    if (targetClient) {
        const statsInfo = activeSessionsMap.get(targetClient.ip);
        if (statsInfo && statsInfo.active) {
            showToast(`Klien '${targetClient.hostname || targetClient.ip}' sedang ONLINE dan tidak dapat dihapus. Matikan PC terlebih dahulu.`, 'warning', 'Aksi Ditolak');
            return;
        }
    }

    const clientName = targetClient ? (targetClient.hostname || targetClient.ip) : oldMac;
    showConfirmModal('Hapus Klien', `Apakah Anda yakin ingin menghapus data klien '${clientName}' (${oldMac})?`, async () => {
        const original = clientsObj.client || [];
        clientsObj.client = original.filter(c => c.mac.toLowerCase() !== oldMac.toLowerCase());
        const saved = await saveClientsJson();
        if (!saved) {
            clientsObj.client = original;
            return;
        }
        closeClientCrudModal();
        renderClientsManagerTable();
        renderDashboardClientsTable();
        showToast('Klien berhasil dihapus', 'success', 'Klien dihapus');
    });
}

