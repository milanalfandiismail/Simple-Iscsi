function initClientTableEvents() {
    const tbody = document.getElementById('clients-tbody');
    if (!tbody) return;
    tbody.addEventListener('click', (e) => {
        const cb = e.target.closest('[data-client-select]');
        if (cb) {
            e.stopPropagation();
            toggleClientSelection(cb.dataset.clientSelect, cb.checked);
            return;
        }
        if (Date.now() < clientDrag.suppressClickUntil) return;
        const row = e.target.closest('tr[data-mac]');
        if (!row) return;
        if (e.ctrlKey) {
            e.preventDefault();
            toggleClientSelection(row.dataset.mac);
            return;
        }
        const c = getClientByMac(row.dataset.mac);
        if (c) openClientCrudModal(c);
    });
    tbody.addEventListener('mousedown', (e) => {
        if (e.target.closest('input')) return;
        const cell = e.target.closest('[data-select-cell]');
        if (!cell) return;
        const row = cell.closest('tr[data-mac]');
        if (!row) return;
        e.preventDefault();
        clientDrag.active = true;
        clientDrag.moved = false;
        clientDrag.mode = !selectedClientMacs.has(String(row.dataset.mac || '').toLowerCase());
        clientDrag.suppressClickUntil = Date.now() + 250;
        toggleClientSelection(row.dataset.mac, clientDrag.mode);
    });
    tbody.addEventListener('mouseover', (e) => {
        if (!clientDrag.active) return;
        const row = e.target.closest('tr[data-mac]');
        if (!row) return;
        clientDrag.moved = true;
        toggleClientSelection(row.dataset.mac, clientDrag.mode);
    });
    tbody.addEventListener('contextmenu', (e) => {
        const row = e.target.closest('tr[data-mac]');
        if (!row) return;
        e.preventDefault();
        const c = getClientByMac(row.dataset.mac);
        if (!c) return;
        const s = activeSessionsMap.get(c.ip) || { active: false };
        showContextMenu(e, { ip: c.ip, active: s.active, image_manager: c.image_manager, clientObj: c });
    });
    document.addEventListener('mouseup', () => {
        if (clientDrag.active) {
            clientDrag.active = false;
            clientDrag.suppressClickUntil = Date.now() + 250;
        }
    });
}

function renderDashboardClientsTable() {
    const tbody = document.getElementById('dashboard-clients-tbody');
    const list = document.getElementById('dashboard-clients-list');
    const pager = document.getElementById('dashboard-clients-pager');
    if (!tbody || !list) return;
    const all = getMergedDashboardClients();
    renderedDashboardIps = all.map(c => c.ip);
    const totalPcsEl = document.getElementById('stat-total-pcs');
    if (totalPcsEl) totalPcsEl.textContent = all.length;
    const empty = () => {
        tbody.innerHTML = '<tr><td colspan="4" class="py-6 px-4 text-center text-zinc-500 dark:text-zinc-400 text-[12px]">Belum ada klien terdaftar.</td></tr>';
    };
    if (!window.UIFit) {
        empty();
        return;
    }
    window.UIFit.renderPaged({
        key: 'dashboard-clients',
        items: all,
        container: list,
        pager,
        rowMinHeight: 34,
        max: 30,
        empty,
        render: ({ items }) => {
            tbody.innerHTML = '';
            items.forEach(c => {
                const statsInfo = activeSessionsMap.get(c.ip) || { active: false, bytes_read: 0, bytes_written: 0, uptime_secs: 0 };
                const row = document.createElement('tr');
                row.dataset.ip = c.ip;
                row.className = 'hover:bg-zinc-50/80 dark:hover:bg-zinc-900/50 border-b border-zinc-100 dark:border-zinc-800/80';
                row.innerHTML = dashboardClientCells(c, statsInfo);
                row.addEventListener('contextmenu', (e) => {
                    e.preventDefault();
                    showContextMenu(e, { ip: c.ip, active: statsInfo.active, image_manager: c.image_manager, clientObj: c });
                });
                tbody.appendChild(row);
            });
            if (window.UIFit) window.UIFit.watchTables(document);
        }
    });
}

function renderClientsManagerTable() {
    const tbody = document.getElementById('clients-tbody');
    const list = document.getElementById('clients-list');
    const pager = document.getElementById('clients-pager');
    if (!tbody || !list) return;
    const all = ((clientsObj && Array.isArray(clientsObj.client)) ? [...clientsObj.client] : []).sort(compareClientsByIp);
    const macs = new Set(all.map(c => String(c.mac || '').toLowerCase()));
    Array.from(selectedClientMacs).forEach(m => { if (!macs.has(m)) selectedClientMacs.delete(m); });
    renderedClientMacs = all.map(c => String(c.mac || '').toLowerCase());
    const empty = () => {
        tbody.innerHTML = '<tr><td colspan="17" class="py-6 px-4 text-center text-zinc-500 dark:text-zinc-400 text-[12px]">Belum ada klien. Klik Tambah Klien untuk memulai.</td></tr>';
        updateClientSelectionUI();
    };
    if (!window.UIFit) {
        empty();
        return;
    }
    window.UIFit.renderPaged({
        key: 'clients-manager',
        items: all,
        container: list,
        pager,
        rowMinHeight: 34,
        max: 30,
        empty,
        render: ({ items }) => {
            tbody.innerHTML = '';
            items.forEach(c => {
                const statsInfo = activeSessionsMap.get(c.ip) || { active: false, bytes_read: 0, bytes_written: 0, uptime_secs: 0 };
                const speedInfo = clientSpeedHistory.get(c.ip) || { readSpeed: 0, writeSpeed: 0 };
                const row = document.createElement('tr');
                row.dataset.mac = String(c.mac || '').toLowerCase();
                row.dataset.ip = c.ip;
                row.className = 'hover:bg-zinc-50/80 dark:hover:bg-zinc-900/50 border-b border-zinc-100 dark:border-zinc-800/80 cursor-pointer';
                row.innerHTML = clientManagerCells(c, statsInfo, speedInfo);
                tbody.appendChild(row);
            });
            applyClientColumns();
            updateClientSelectionUI();
            if (window.UIFit) window.UIFit.watchTables(list);
        }
    });
}
