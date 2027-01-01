async function fetchSnapshotsCount(key) {
    const el = document.getElementById(`snapshots-count-${key}`);
    const data = await apiGet(`/api/vhd/backups?image_key=${encodeURIComponent(key)}`);
    if (data && Array.isArray(data) && el) {
        el.textContent = `${data.length} snapshots`;
    } else if (el) {
        el.textContent = '0 snapshots';
    }
}

function openVhdCrudModal(key = null) {
    const modal = document.getElementById('vhd-crud-modal');
    modal.style.display = 'flex';
    if (window.ModalTabs) window.ModalTabs.reset(modal);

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
        showToast('Path file VHD wajib diisi!', 'error');
        return;
    }

    // Validasi format path VHD
    const lowerPath = path.toLowerCase();
    const hasVhdExt = lowerPath.endsWith('.vhd') || lowerPath.endsWith('.vhdx');
    const hasPathSep = path.includes('\\') || path.includes('/');
    const hasDriveOrAbsolute = /^[a-zA-Z]:[\\\/]/.test(path) || path.startsWith('\\\\') || path.startsWith('/');

    if (!hasVhdExt) {
        showToast('File VHD harus berakhiran .vhd atau .vhdx!', 'error');
        return;
    }

    if (!hasPathSep && !hasDriveOrAbsolute) {
        showToast('Format path tidak valid! Masukkan path lengkap file VHD (contoh: D:\\Images\\Windows10.vhd)', 'error');
        return;
    }

    if (!configObj) configObj = {};
    if (!configObj.image_manager) configObj.image_manager = {};

    if (oldKey && oldKey !== newKey) {
        delete configObj.image_manager[oldKey];
    }
    configObj.image_manager[newKey] = path;

    await saveConfigJsonFull();
    closeVhdCrudModal();
    renderVhdTable();
    showToast('VHD Mapping berhasil disimpan', 'success');
}

function deleteVhdAction() {
    const oldKey = document.getElementById('vhd-old-key').value.trim();
    if (oldKey) deleteVhdMapping(oldKey);
}

function deleteVhdMapping(key) {
    if (!configObj || !configObj.image_manager || configObj.image_manager[key] === undefined) return;

    showConfirmModal('Hapus VHD Mapping', `Yakin ingin menghapus alias mapping ${key}?`, async () => {
        delete configObj.image_manager[key];
        await saveConfigJsonFull();
        closeVhdCrudModal();
        renderVhdTable();
        const listModal = document.getElementById('list-modal');
        if (listModal && listModal.style.display === 'flex') openVhdListModal();
        showToast('VHD Mapping berhasil dihapus', 'success');
    });
}

// Snapshots History Modal
async function showVhdSnapshots(imageKey) {
    const modal = document.getElementById('snapshots-modal');
    modal.style.display = 'flex';
    if (window.ModalTabs) window.ModalTabs.reset(modal);
    document.getElementById('snapshots-modal-title').textContent = `Riwayat Snapshot (${imageKey})`;

    const tbody = document.getElementById('snapshots-tbody');
    const list = document.getElementById('snapshots-list');
    const pager = document.getElementById('snapshots-pager');
    tbody.innerHTML = '<tr><td colspan="3" class="py-6 px-4 text-center text-zinc-500 dark:text-zinc-400">Memuat snapshot...</td></tr>';

    const data = await apiGet(`/api/vhd/backups?image_key=${encodeURIComponent(imageKey)}`);
    const items = (Array.isArray(data) ? data : []);
    const empty = () => {
        tbody.innerHTML = '<tr><td colspan="3" class="py-6 px-4 text-center text-zinc-500 dark:text-zinc-400">Belum ada file snapshot backup untuk image ini.</td></tr>';
    };
    const renderRow = (snap) => {
        const row = document.createElement('tr');
        row.className = 'hover:bg-zinc-50/80 dark:hover:bg-zinc-900/50 border-b border-zinc-100 dark:border-zinc-800/80';
        const displayName = snap.name || (snap.path ? snap.path.split(/[\\/]/).pop() : `Snapshot #${snap.index}`);
        const displaySize = snap.size ? formatBytes(snap.size) : 'Auto Meta';
        const dateDisplay = snap.date ? `<span class="text-[11px] text-zinc-400 dark:text-zinc-500 block">${escapeHtml(snap.date)}</span>` : '';
        const safeImgKey = imageKey.replace(/'/g, "\\'");
        const safeName = displayName.replace(/'/g, "\\'");
        row.innerHTML = '<td class="py-1.5 px-2 min-w-0"><div class="font-mono text-[12px] font-medium text-zinc-900 dark:text-zinc-100 break-words">'
            + escapeHtml(displayName) + ' <span class="text-[11px] text-zinc-400 dark:text-zinc-500 font-normal">#' + snap.index + '</span></div>'
            + '<div class="text-[11px] font-mono text-zinc-500 dark:text-zinc-400 mt-0.5 break-words">' + escapeHtml(snap.path || '') + '</div>' + dateDisplay + '</td>'
            + '<td class="py-1.5 px-2 font-mono text-[12px] text-zinc-600 dark:text-zinc-400"><span class="inline-flex items-center px-2 py-0.5 rounded bg-zinc-100 dark:bg-zinc-800 border border-zinc-200 dark:border-zinc-700 text-zinc-700 dark:text-zinc-300 text-[11px]">' + displaySize + '</span></td>'
            + '<td class="py-1.5 px-2 text-right"><button class="btn-secondary inline-flex items-center justify-center px-2 py-1 text-[11px] font-medium cursor-pointer" onclick="restoreSnapshotAction(\'' + safeImgKey + '\', ' + snap.index + ', \'' + safeName + '\')">Restore</button></td>';
        return row;
    };
    if (window.UIFit && list) {
        window.UIFit.renderPaged({
            key: 'snapshots', items, container: list, pager, rowMinHeight: 36, max: 30, empty,
            render: ({ items: visible }) => {
                tbody.innerHTML = '';
                visible.forEach(snap => tbody.appendChild(renderRow(snap)));
                window.UIFit.watchTables(list);
            }
        });
    } else {
        tbody.innerHTML = '';
        if (items.length) items.forEach(snap => tbody.appendChild(renderRow(snap)));
        else empty();
    }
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
            renderDashboardClientsTable();
        } else {
            showToast((res && res.message) ? res.message : 'Gagal me-restore snapshot', 'error');
        }
    });
}

// Disk Management & Dynamic Storage Handlers
