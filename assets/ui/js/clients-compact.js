function clientCompactActions(c) {
    const mac = escapeHtml(c.mac || '');
    return `<div class="action-group"><button type="button" class="btn-secondary" data-client-edit="${mac}">Edit</button><button type="button" class="btn-danger" data-client-delete="${mac}">Hapus</button></div>`;
}

function deleteClientByMac(mac) {
    const key = String(mac || '').toLowerCase();
    const target = getClientByMac(mac);
    if (!target) return;
    const stats = activeSessionsMap.get(target.ip);
    if (stats && stats.active) {
        showToast(`Klien '${target.hostname || target.ip}' sedang ONLINE dan tidak dapat dihapus.`, 'warning', 'Aksi Ditolak');
        return;
    }
    showConfirmModal('Hapus Klien', `Yakin hapus klien '${target.hostname || target.ip}' (${target.mac})?`, async () => {
        const original = clientsObj.client || [];
        clientsObj.client = original.filter(c => String(c.mac || '').toLowerCase() !== key);
        if (!await saveClientsJson()) {
            clientsObj.client = original;
            return;
        }
        renderClientsManagerTable();
        renderDashboardClientsTable();
        showToast('Klien berhasil dihapus', 'success', 'Klien dihapus');
    });
}

function clientCompactCard(c, statsInfo, speedInfo) {
    const selected = selectedClientMacs.has(String(c.mac || '').toLowerCase());
    const online = statsInfo.active;
    const status = `<span class="text-[11px] font-medium ${online ? 'text-emerald-600 dark:text-emerald-400' : 'text-rose-600 dark:text-rose-400'}">${online ? 'Online' : 'Offline'}</span>`;
    const driver = c.driver === 'ccboot' ? 'CCBoot' : 'Native';
    return `<div class="compact-card" data-mac="${escapeHtml(c.mac || '')}" data-ip="${escapeHtml(c.ip || '')}">
        <div class="flex items-start gap-2">
            <input type="checkbox" data-client-select="${escapeHtml(c.mac || '')}" ${selected ? 'checked' : ''} aria-label="Pilih klien" class="mt-0.5 rounded border-zinc-300 dark:border-zinc-700">
            <div class="min-w-0 flex-1">
                <div class="flex flex-wrap items-center gap-x-2 gap-y-0.5">
                    <strong class="text-[12px] text-zinc-900 dark:text-zinc-100">${escapeHtml(c.hostname || c.ip)}</strong>
                    ${status}
                    <span class="text-[11px] font-mono text-zinc-600 dark:text-zinc-300">${escapeHtml(c.ip || '-')}</span>
                </div>
                <div class="mt-1 grid grid-cols-2 gap-x-2 gap-y-0.5 text-[11px] text-zinc-600 dark:text-zinc-300">
                    <span>Image: <span class="font-mono">${escapeHtml(c.image_manager || 'Gamedisk')}</span></span>
                    <span>Driver: ${driver}</span>
                    <span>PXE: ${escapeHtml(c.pxe || 'Default')}</span>
                    <span>Personal Disk: ${c.personal_disk_enabled ? 'ON' : 'OFF'}</span>
                    <span>Read: ${formatBytes(statsInfo.bytes_read)} (${formatSpeed(speedInfo.readSpeed)})</span>
                    <span>Write: ${formatBytes(statsInfo.bytes_written)} (${formatSpeed(speedInfo.writeSpeed)})</span>
                    <span>Uptime: ${online ? formatDuration(statsInfo.uptime_secs) : 'Offline'}</span>
                    <span>MAC: <span class="font-mono">${escapeHtml(c.mac || '-')}</span></span>
                </div>
                <div class="mt-2">${clientCompactActions(c)}</div>
            </div>
        </div>
    </div>`;
}

function renderClientsCompactCards(all) {
    const box = document.getElementById('clients-cards');
    if (!box) return;
    initClientCompactCardsEvents();
    if (!all.length) {
        box.innerHTML = '<div class="text-[12px] text-zinc-500 p-3">Belum ada klien.</div>';
        return;
    }
    box.innerHTML = all.map(c => {
        const statsInfo = activeSessionsMap.get(c.ip) || { active: false, bytes_read: 0, bytes_written: 0, uptime_secs: 0 };
        const speedInfo = clientSpeedHistory.get(c.ip) || { readSpeed: 0, writeSpeed: 0 };
        return clientCompactCard(c, statsInfo, speedInfo);
    }).join('');
}

function initClientCompactCardsEvents() {
    const box = document.getElementById('clients-cards');
    if (!box || box.dataset.bound) return;
    box.dataset.bound = '1';
    box.addEventListener('click', e => {
        const cb = e.target.closest('[data-client-select]');
        if (cb) {
            e.stopPropagation();
            toggleClientSelection(cb.dataset.clientSelect, cb.checked);
            return;
        }
        if (e.target.closest('button')) return;
        const card = e.target.closest('[data-mac]');
        if (!card) return;
        const c = getClientByMac(card.dataset.mac);
        if (c) openClientCrudModal(c);
    });
    box.addEventListener('contextmenu', e => {
        const card = e.target.closest('[data-mac]');
        if (!card) return;
        e.preventDefault();
        const c = getClientByMac(card.dataset.mac);
        if (!c) return;
        const s = activeSessionsMap.get(c.ip) || { active: false };
        showContextMenu(e, { ip: c.ip, active: s.active, image_manager: c.image_manager, clientObj: c });
    });
}

document.addEventListener('click', e => {
    const edit = e.target.closest('[data-client-edit]');
    if (edit) {
        e.stopPropagation();
        const c = getClientByMac(edit.dataset.clientEdit);
        if (c) openClientCrudModal(c);
        return;
    }
    const del = e.target.closest('[data-client-delete]');
    if (del) {
        e.stopPropagation();
        deleteClientByMac(del.dataset.clientDelete);
    }
});
