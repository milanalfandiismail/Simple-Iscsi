function toggleClientSelection(mac, force) {
    const key = String(mac || '').toLowerCase();
    if (!key) return;
    const shouldSelect = typeof force === 'boolean' ? force : !selectedClientMacs.has(key);
    if (shouldSelect) selectedClientMacs.add(key); else selectedClientMacs.delete(key);
    updateClientSelectionUI();
}

function clearClientSelection() {
    selectedClientMacs.clear();
    updateClientSelectionUI();
}

function toggleSelectAllClients(checked) {
    selectedClientMacs.clear();
    if (checked) (clientsObj.client || []).forEach(c => selectedClientMacs.add(String(c.mac || '').toLowerCase()));
    updateClientSelectionUI();
}

function updateClientSelectionUI() {
    const all = clientsObj.client || [];
    const count = selectedClientMacs.size;
    const countEl = document.getElementById('client-selection-count');
    if (countEl) countEl.textContent = count + ' klien dipilih';
    ['btn-client-bulk-edit', 'btn-client-bulk-delete', 'btn-client-bulk-clear'].forEach(id => {
        const btn = document.getElementById(id);
        if (btn) btn.disabled = count === 0;
    });
    const header = document.getElementById('clients-select-all');
    if (header) {
        const selectedAll = all.length > 0 && all.every(c => selectedClientMacs.has(String(c.mac || '').toLowerCase()));
        header.checked = selectedAll;
        header.indeterminate = count > 0 && !selectedAll;
    }
    document.querySelectorAll('#clients-tbody tr[data-mac]').forEach(row => {
        const on = selectedClientMacs.has(String(row.dataset.mac || '').toLowerCase());
        const cb = row.querySelector('[data-client-select]');
        if (cb) cb.checked = on;
        row.classList.toggle('bg-zinc-50', on);
        row.classList.toggle('dark:bg-zinc-900/40', on);
    });
}

