function openVhdCrudModal(key = null) {
    const modal = document.getElementById('vhd-crud-modal');
    modal.style.display = 'flex';

    if (key && configObj && configObj.image_manager && configObj.image_manager[key] !== undefined) {
        const path = configObj.image_manager[key] || '';
        document.getElementById('vhd-modal-title').textContent = 'Edit VHD Mapping';
        document.getElementById('vhd-old-key').value = key;
        document.getElementById('vhd-key').value = key;
        document.getElementById('vhd-path').value = path;
        document.getElementById('btn-vhd-delete').style.display = 'inline-flex';
    } else {
        document.getElementById('vhd-modal-title').textContent = 'Tambah VHD Mapping';
        document.getElementById('vhd-old-key').value = '';
        document.getElementById('vhd-crud-form').reset();
        document.getElementById('btn-vhd-delete').style.display = 'none';
    }
}

function closeVhdCrudModal() {
    document.getElementById('vhd-crud-modal').style.display = 'none';
}

async function selectVhdFileViaExplorer() {
    showToast('Pilih file di dialog Windows yang terbuka', 'info');
    const res = await apiPost('/api/system/select_vhd', {}, 0);
    if (res && res.path) {
        document.getElementById('vhd-path').value = res.path;
    }
}

async function saveVhdAction(e) {
    e.preventDefault();
    const oldKey = document.getElementById('vhd-old-key').value.trim();
    const newKey = document.getElementById('vhd-key').value.trim();
    const path = document.getElementById('vhd-path').value.trim();

    if (!newKey) {
        showToast('Alias / Image Key wajib diisi!', 'error');
        return;
    }

    if (!path) {
        showToast('Path file image wajib diisi!', 'error');
        return;
    }

    // Validasi format path VHD
    const lowerPath = path.toLowerCase();
    const hasVhdExt = lowerPath.endsWith('.vhd') || lowerPath.endsWith('.vhdx') || lowerPath.endsWith('.vmdk') || lowerPath.endsWith('.iso');
    const hasPathSep = path.includes('\\') || path.includes('/');
    const hasDriveOrAbsolute = /^[a-zA-Z]:[\\\/]/.test(path) || path.startsWith('\\\\') || path.startsWith('/');

    if (!hasVhdExt) {
        showToast('File image harus berakhiran .vhd, .vhdx, .vmdk, atau .iso!', 'error');
        return;
    }

    if (!hasPathSep && !hasDriveOrAbsolute) {
        showToast('Format path tidak valid! Masukkan path lengkap file (contoh: D:\\Images\\Windows10.vmdk)', 'error');
        return;
    }

    if (!configObj) configObj = {};
    if (!configObj.image_manager) configObj.image_manager = {};

    if (oldKey && oldKey !== newKey) {
        delete configObj.image_manager[oldKey];
        const targets = (configObj.image_cache && configObj.image_cache.targets) || [];
        targets.forEach(t => { if (t && t.image === oldKey) t.image = newKey; });
    }
    configObj.image_manager[newKey] = path;

    await saveConfigJsonFull();
    closeVhdCrudModal();
    renderVhdTable();
    showToast('VHD Mapping berhasil disimpan', 'success');
}

async function clearClientImageReferences(key) {
    if (typeof clientsObj === 'undefined' || !clientsObj || !Array.isArray(clientsObj.client)) {
        try { await loadClientsJson(); } catch (e) { return 0; }
    }
    if (typeof clientsObj === 'undefined' || !clientsObj || !Array.isArray(clientsObj.client)) return 0;
    let count = 0;
    clientsObj.client.forEach(c => {
        if (c && String(c.image_manager || '') === String(key)) {
            c.image_manager = '';
            count++;
        }
    });
    if (count > 0) await saveClientsJson();
    return count;
}

function deleteVhdAction() {
    const oldKey = document.getElementById('vhd-old-key').value.trim();
    if (oldKey) deleteVhdMapping(oldKey);
}

function deleteVhdMapping(key) {
    if (!configObj || !configObj.image_manager || configObj.image_manager[key] === undefined) return;

    showConfirmModal('Hapus VHD Mapping', `Yakin ingin menghapus alias mapping ${key}?`, async () => {
        delete configObj.image_manager[key];
        if (configObj.image_cache && Array.isArray(configObj.image_cache.targets)) {
            configObj.image_cache.targets = configObj.image_cache.targets.filter(t => !t || t.image !== key);
        }
        const clearedClients = await clearClientImageReferences(key);
        await saveConfigJsonFull();
        closeVhdCrudModal();
        renderVhdTable();
        if (clearedClients > 0) {
            showToast(`${clearedClients} client yang memakai ${key} dialihkan ke Gamedisk`, 'info');
        }
        const listModal = document.getElementById('list-modal');
        if (listModal && listModal.style.display === 'flex') openVhdListModal();
        showToast('VHD Mapping berhasil dihapus', 'success');
    });
}

// Snapshots History Modal
async function showVhdSnapshots(imageKey) {
    const modal = document.getElementById('snapshots-modal');
    modal.style.display = 'flex';
    document.getElementById('snapshots-modal-title').textContent = `Riwayat Snapshot (${imageKey})`;

    const tbody = document.getElementById('snapshots-tbody');
    tbody.innerHTML = `<tr><td colspan="3" class="py-6 px-4 text-center text-zinc-500 dark:text-zinc-400">Memuat snapshot...</td></tr>`;

    const data = await apiGet(`/api/vhd/backups?image_key=${encodeURIComponent(imageKey)}`);
    if (!data || !Array.isArray(data) || data.length === 0) {
        tbody.innerHTML = `<tr><td colspan="3" class="py-6 px-4 text-center text-zinc-500 dark:text-zinc-400">Belum ada file snapshot backup untuk image ini.</td></tr>`;
        return;
    }

    tbody.innerHTML = '';
    data.forEach(snap => {
        const row = document.createElement('tr');
        row.className = "hover:bg-zinc-50/80 dark:hover:bg-zinc-900/50 border-b border-zinc-100 dark:border-zinc-800/80";
        const displayName = snap.name || (snap.path ? snap.path.split(/[\\/]/).pop() : `Snapshot #${snap.index}`);
        const displaySize = snap.size ? formatBytes(snap.size) : 'Auto Meta';
        const dateDisplay = snap.date ? `<span class="text-[10px] text-zinc-400 dark:text-zinc-500 block break-words">${escapeHtml(snap.date)}</span>` : '';
        const safeImgKey = imageKey.replace(/'/g, "\\'");
        const safeName = displayName.replace(/'/g, "\\'");

        row.innerHTML = `
            <td class="py-2.5 px-3.5">
                <div class="font-mono text-[12px] font-medium text-zinc-900 dark:text-zinc-100 flex items-center gap-1.5">

                    <span class="break-words">${escapeHtml(displayName)}</span>
                    <span class="text-[10px] text-zinc-400 dark:text-zinc-500 font-normal">#${snap.index}</span>
                </div>
                <div class="text-[10px] font-mono text-zinc-500 dark:text-zinc-400 mt-0.5 break-words">${escapeHtml(snap.path || '')}</div>
                ${dateDisplay}
            </td>
            <td class="py-2.5 px-3.5 font-mono text-[12px] text-zinc-600 dark:text-zinc-400">
                <span class="inline-flex items-center px-2 py-0.5 rounded bg-zinc-100 dark:bg-zinc-800 border border-zinc-200 dark:border-zinc-700 text-zinc-700 dark:text-zinc-300 text-[12px]">${displaySize}</span>
            </td>
            <td class="py-2.5 px-3 text-right">
                <button class="btn-secondary inline-flex items-center justify-center px-2.5 py-1.5 text-[12px] font-medium whitespace-nowrap hover:border-amber-400 dark:hover:border-amber-600 hover:text-amber-700 dark:hover:text-amber-400 transition-colors cursor-pointer" onclick="restoreSnapshotAction('${safeImgKey}', ${snap.index}, '${safeName}')">Restore</button>
            </td>
        `;
        tbody.appendChild(row);
    });
}

function closeSnapshotsModal() {
    document.getElementById('snapshots-modal').style.display = 'none';
}

async function restoreSnapshotAction(imageKey, index, displayName) {
    showConfirmModal('Restore Snapshot', `Apakah Anda yakin ingin me-restore master VHD (${imageKey}) ke snapshot "${displayName}"? Master VHD akan dikembalikan ke titik snapshot ini dan differencing snapshot terkait akan dibersihkan.`, async () => {
        showToast(`Memproses restore ${displayName}...`, 'info');
        const res = await apiPost('/api/vhd/restore', { image_key: imageKey, index: Number(index) });
        if (res && (res.status === 'ok' || res.status === 'success')) {
            showToast(res.message || 'Master VHD berhasil di-restore ke snapshot!', 'success');
            closeSnapshotsModal();
            if (configObj && configObj.windows) {
                configObj.windows.super_client_ip = '';
                configObj.windows.super_client_action = '';
            }
            await loadConfigJson();
            renderVhdTable();
            renderClientsManagerTable();
        } else {
            showToast((res && res.message) ? res.message : 'Gagal me-restore snapshot', 'error');
        }
    });
}

// Disk Management & Dynamic Storage Handlers
