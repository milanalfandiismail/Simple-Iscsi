const BULK_FIELDS = [
    { key: 'gateway', label: 'Gateway', type: 'text', placeholder: '192.168.1.1' },
    { key: 'dns', label: 'DNS', type: 'text', placeholder: '1.1.1.1' },
    { key: 'next_server', label: 'Next Server', type: 'text', placeholder: '192.168.1.2' },
    { key: 'pxe', label: 'PXE Folder', type: 'text', placeholder: 'sb-custom' },
    { key: 'image_manager', label: 'Boot Image', type: 'select' },
    { key: 'bootfile_uefi', label: 'Bootfile UEFI', type: 'text', placeholder: 'ipxe.efi' },
    { key: 'bootfile_legacy', label: 'Bootfile Legacy', type: 'text', placeholder: 'undionly.kpxe' },
    { key: 'bootfile_ipxe', label: 'Bootfile iPXE', type: 'text', placeholder: 'ipxe.efi' },
    { key: 'driver', label: 'Driver', type: 'select', options: [['native', 'Native'], ['ccboot', 'CCBoot']], clearable: false },
    { key: 'cache_enabled', label: 'Cache CCacheX', type: 'select', options: [['false', 'Nonaktif'], ['true', 'Aktif']], clearable: false },
    { key: 'cache_size_mb', label: 'Cache Size (MB)', type: 'number', min: 0, max: 8192, step: 16 }
];

function bulkInputHtml(f) {
    if (f.key === 'image_manager') {
        const opts = [['', 'None (Gamedisk)']].concat(Object.keys((configObj && configObj.image_manager) || {}).map(k => [k, k]));
        return '<select data-bulk-input class="ui-input w-full px-2.5 py-1.5 text-[12px] rounded-md border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-950 text-zinc-900 dark:text-zinc-100" disabled>' + opts.map(o => '<option value="' + escapeHtml(o[0]) + '">' + escapeHtml(o[1]) + '</option>').join('') + '</select>';
    }
    if (f.type === 'select') {
        return '<select data-bulk-input class="ui-input w-full px-2.5 py-1.5 text-[12px] rounded-md border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-950 text-zinc-900 dark:text-zinc-100" disabled>' + f.options.map(o => '<option value="' + o[0] + '">' + o[1] + '</option>').join('') + '</select>';
    }
    const min = f.min !== undefined ? ' min="' + f.min + '"' : '';
    const max = f.max !== undefined ? ' max="' + f.max + '"' : '';
    const step = f.step !== undefined ? ' step="' + f.step + '"' : '';
    return '<input data-bulk-input type="' + f.type + '" placeholder="' + (f.placeholder || '') + '"' + min + max + step + ' class="ui-input w-full px-2.5 py-1.5 text-[12px] rounded-md border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-950 text-zinc-900 dark:text-zinc-100" disabled>';
}

function openClientBulkEditModal() {
    if (selectedClientMacs.size === 0) return;
    const selected = (clientsObj.client || []).filter(c => selectedClientMacs.has(String(c.mac || '').toLowerCase()));
    const names = selected.slice(0, 5).map(c => c.hostname || c.ip).join(', ');
    const summary = document.getElementById('client-bulk-summary');
    if (summary) summary.textContent = selected.length + ' klien dipilih: ' + names + (selected.length > 5 ? ', +' + (selected.length - 5) + ' lainnya' : '');
    const fields = document.getElementById('client-bulk-fields');
    if (!fields) return;
    fields.innerHTML = BULK_FIELDS.map(f =>
        '<div class="grid grid-cols-1 xl:grid-cols-[170px_1fr_95px] gap-2 items-center py-2 border-b border-zinc-100 dark:border-zinc-800" data-bulk-key="' + f.key + '">'
        + '<label class="flex items-center gap-2 text-[12px] font-medium text-zinc-700 dark:text-zinc-300"><input type="checkbox" data-bulk-toggle class="rounded border-zinc-300 dark:border-zinc-700">' + f.label + '</label>'
        + '<div>' + bulkInputHtml(f) + '</div>'
        + (f.clearable === false ? '' : '<label class="flex items-center gap-1 text-[11px] text-zinc-500 dark:text-zinc-400"><input type="checkbox" data-bulk-clear class="rounded border-zinc-300 dark:border-zinc-700" disabled>Kosongkan</label>')
        + '</div>'
    ).join('');
    fields.querySelectorAll('[data-bulk-key]').forEach(row => {        const toggle = row.querySelector('[data-bulk-toggle]');
        const input = row.querySelector('[data-bulk-input]');
        const clear = row.querySelector('[data-bulk-clear]');
        toggle.addEventListener('change', () => {
            input.disabled = !toggle.checked;
            if (clear) {
                clear.disabled = !toggle.checked;
                if (!toggle.checked) clear.checked = false;
            }
        });
        if (clear) clear.addEventListener('change', () => {
            input.disabled = clear.checked || !toggle.checked;
        });
    });
    attachPxeCombo(fields.querySelector('[data-bulk-key="pxe"] input[data-bulk-input]'));
    const modal = document.getElementById('client-bulk-edit-modal');
    if (modal) {
        modal.style.display = 'flex';
        if (window.ModalTabs) window.ModalTabs.reset(modal);
    }
}

function closeClientBulkEditModal() {
    closePxeCombo();
    const modal = document.getElementById('client-bulk-edit-modal');
    if (modal) modal.style.display = 'none';
}

function isValidIPv4(value) {
    return /^(\d{1,3}\.){3}\d{1,3}$/.test(value) && value.split('.').every(n => Number(n) >= 0 && Number(n) <= 255);
}

async function saveClientBulkEdit(e) {
    e.preventDefault();
    const updates = {};
    let validationError = '';
    document.querySelectorAll('#client-bulk-fields [data-bulk-key]').forEach(row => {
        const key = row.dataset.bulkKey;
        const toggle = row.querySelector('[data-bulk-toggle]');
        if (!toggle.checked) return;
        const input = row.querySelector('[data-bulk-input]');
        const clear = row.querySelector('[data-bulk-clear]');
        let value = (clear && clear.checked) ? '' : input.value.trim();
        if (key === 'cache_size_mb') value = parseInt(value || '0', 10) || 0;
        if (key === 'cache_enabled') value = value === 'true';
        updates[key] = value;
    });

    if (Object.keys(updates).length === 0) {
        showToast('Pilih minimal satu field untuk diubah.', 'warning', 'Tidak ada perubahan');
        return;
    }

    ['gateway', 'dns', 'next_server'].forEach(key => {
        if (updates[key] && !isValidIPv4(updates[key])) validationError = 'Format IP ' + key + ' tidak valid';
    });
    if (updates.driver === 'native') {
        updates.cache_enabled = false;
        updates.cache_size_mb = 0;
    }
    if (updates.cache_enabled === false) updates.cache_size_mb = 0;
    if (updates.cache_enabled === true && updates.cache_size_mb === undefined) updates.cache_size_mb = 0;
    if (updates.cache_enabled === true && !(updates.cache_size_mb === 0 || (updates.cache_size_mb >= 32 && updates.cache_size_mb <= 8192 && updates.cache_size_mb % 16 === 0))) {
        validationError = 'Ukuran cache harus 0 atau 32-8192 MB, kelipatan 16';
    }
    if (validationError) {
        showToast(validationError, 'error', 'Edit massal gagal');
        return;
    }

    let touched = 0;
    const original = clientsObj.client || [];
    const updated = original.map(c => {
        const key = String(c.mac || '').toLowerCase();
        if (!selectedClientMacs.has(key)) return c;
        const next = { ...c };
        Object.keys(updates).forEach(k => { next[k] = updates[k]; });
        if (next.driver === 'native') { next.cache_enabled = false; next.cache_size_mb = 0; }
        touched++;
        return next;
    });
    clientsObj.client = updated;
    const saved = await saveClientsJson();
    if (!saved) {
        clientsObj.client = original;
        showToast('Gagal menyimpan perubahan massal. Periksa data atau server.', 'error', 'Edit massal gagal');
        return;
    }
    closeClientBulkEditModal();
    clearClientSelection();
    renderClientsManagerTable();
    renderDashboardClientsTable();
    showToast(touched + ' klien diperbarui', 'success', 'Edit massal selesai');
}

function deleteSelectedClients() {
    const count = selectedClientMacs.size;
    if (!count) return;
    const selected = (clientsObj.client || []).filter(c => selectedClientMacs.has(String(c.mac || '').toLowerCase()));

    // Strict Block: Periksa apakah ada klien terpilih yang sedang ONLINE
    const onlineClients = selected.filter(c => {
        const s = activeSessionsMap.get(c.ip);
        return s && s.active;
    });

    if (onlineClients.length > 0) {
        const names = onlineClients.map(c => c.hostname || c.ip).join(', ');
        showToast(`Tidak dapat menghapus: Terdapat ${onlineClients.length} PC sedang ONLINE (${names}). Matikan PC terlebih dahulu.`, 'warning', 'Penghapusan Ditolak');
        return;
    }

    const names = selected.slice(0, 3).map(c => c.hostname || c.ip).join(', ');
    showConfirmModal('Hapus ' + count + ' klien?', 'Klien berikut akan dihapus permanen: ' + names + (count > 3 ? ', +' + (count - 3) + ' lainnya' : ''), async () => {
        const original = clientsObj.client || [];
        clientsObj.client = original.filter(c => !selectedClientMacs.has(String(c.mac || '').toLowerCase()));
        const saved = await saveClientsJson();
        if (!saved) {
            clientsObj.client = original;
            return;
        }
        clearClientSelection();
        renderClientsManagerTable();
        renderDashboardClientsTable();
        showToast(count + ' klien dihapus', 'success', 'Klien dihapus');
    });
}

