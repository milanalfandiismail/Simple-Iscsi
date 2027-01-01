function updateServiceCard(name, service) {
    const portEl = document.getElementById(`${name}-port-info`);
    const pillEl = document.getElementById(`${name}-status-pill`);
    if (portEl) {
        const bind = window.serviceBindings || {};
        if (name === 'dhcp' && bind.dhcp) portEl.textContent = `Bind: ${bind.dhcp}`;
        else if (name === 'tftp' && bind.tftp && bind.tftp.length) portEl.textContent = `Bind: ${bind.tftp.join(', ')}`;
        else portEl.textContent = `Port: ${service.port || 0}`;
    }
    if (pillEl && serviceBusy.size === 0) {
        if (service.enabled) {
            pillEl.textContent = 'Enabled';
            pillEl.className = 'pill-status text-[12px] font-medium px-2 py-0.5 rounded-md bg-emerald-50 dark:bg-emerald-950/50 text-emerald-700 dark:text-emerald-400 border border-emerald-200 dark:border-emerald-800 whitespace-nowrap shrink-0';
        } else {
            pillEl.textContent = 'Disabled';
            pillEl.className = 'pill-status text-[12px] font-medium px-2 py-0.5 rounded-md bg-rose-50 dark:bg-rose-950/50 text-rose-700 dark:text-rose-400 border border-rose-200 dark:border-rose-800 whitespace-nowrap shrink-0';
        }
    }
}

// Client Listing for Dashboard (Purely Registered Clients from clients.toml)
function ipSortValue(ip) {
    const parts = String(ip || '').trim().split('.');
    if (parts.length !== 4) return null;
    const nums = parts.map(p => /^\d+$/.test(p) ? Number(p) : NaN);
    if (nums.some(n => !Number.isInteger(n) || n < 0 || n > 255)) return null;
    return nums;
}

function compareClientsByIp(a, b) {
    const av = ipSortValue(a && a.ip);
    const bv = ipSortValue(b && b.ip);
    if (av && bv) {
        for (let i = 0; i < 4; i++) {
            if (av[i] !== bv[i]) return av[i] - bv[i];
        }
    } else if (av) return -1;
    else if (bv) return 1;
    return String((a && (a.hostname || a.mac)) || '').localeCompare(String((b && (b.hostname || b.mac)) || ''));
}

function getMergedDashboardClients() {
    const list = (clientsObj && Array.isArray(clientsObj.client)) ? [...clientsObj.client] : [];
    return list.sort(compareClientsByIp);
}

// Render Dashboard Clients Table

const CLIENT_COLUMN_DEFS = [
    { key: 'ip', label: 'IP Address', defaultOn: true },
    { key: 'read', label: 'Read I/O', defaultOn: true },
    { key: 'write', label: 'Write I/O', defaultOn: true },
    { key: 'wb_gamedisk', label: 'WB GameDisk', defaultOn: true },
    { key: 'wb_imagedisk', label: 'WB ImageDisk', defaultOn: true },
    { key: 'mac', label: 'MAC Address', defaultOn: true },
    { key: 'gateway', label: 'Gateway', defaultOn: true },
    { key: 'dns', label: 'DNS', defaultOn: true },
    { key: 'next_server', label: 'Next Server', defaultOn: true },
    { key: 'pxe', label: 'PXE', defaultOn: true },
    { key: 'image', label: 'Image', defaultOn: true },
    { key: 'driver', label: 'Driver', defaultOn: true },
    { key: 'cache', label: 'Cache', defaultOn: true },
    { key: 'uptime', label: 'Uptime', defaultOn: true }
];

function initClientPreferences() {
    clientColumns = {};
    CLIENT_COLUMN_DEFS.forEach(d => clientColumns[d.key] = d.defaultOn);
    try {
        const saved = JSON.parse(localStorage.getItem('simpleiscsi.clientColumns.v1') || '{}');
        CLIENT_COLUMN_DEFS.forEach(d => {
            if (typeof saved[d.key] === 'boolean') clientColumns[d.key] = saved[d.key];
        });
    } catch (_) { }
    renderClientColumnsMenu();
    applyClientColumns();
}

function saveClientColumns() {
    localStorage.setItem('simpleiscsi.clientColumns.v1', JSON.stringify(clientColumns));
}


function renderClientColumnsMenu() {
    const list = document.getElementById('client-columns-list');
    if (!list) return;
    list.innerHTML = CLIENT_COLUMN_DEFS.map(d =>
        `<label class="flex items-center gap-2 px-2 py-1 text-[12px] text-zinc-700 dark:text-zinc-300 cursor-pointer"><input type="checkbox" data-client-column="${d.key}" ${clientColumns[d.key] !== false ? 'checked' : ''} class="rounded border-zinc-300 dark:border-zinc-700"><span>${d.label}</span></label>`
    ).join('');
    list.querySelectorAll('[data-client-column]').forEach(cb => {
        cb.addEventListener('change', () => setClientColumn(cb.dataset.clientColumn, cb.checked));
    });
}

function toggleClientColumnsMenu() {
    const menu = document.getElementById('client-columns-menu');
    if (menu) menu.classList.toggle('hidden');
}

function setClientColumn(key, on) {
    clientColumns[key] = !!on;
    saveClientColumns();
    applyClientColumns();
    renderClientColumnsMenu();
}

function applyClientColumns() {
    CLIENT_COLUMN_DEFS.forEach(d => {
        const on = clientColumns[d.key] !== false;
        document.querySelectorAll('#clients-table [data-client-col="' + d.key + '"]').forEach(el => el.classList.toggle('hidden', !on));
        document.querySelectorAll('#clients-tbody .client-col-' + d.key).forEach(el => el.classList.toggle('hidden', !on));
    });
}







function dashboardClientCells(c, statsInfo) {
    const status = statsInfo.active
        ? '<span class="client-status-badge inline-flex items-center gap-1 text-[12px] font-medium px-1.5 py-0.5 rounded-md bg-emerald-50/70 dark:bg-emerald-950/40 text-emerald-700 dark:text-emerald-400 border border-emerald-200 dark:border-emerald-800"><span class="h-1.5 w-1.5 rounded-full bg-emerald-500"></span>Online</span>'
        : '<span class="client-status-badge inline-flex items-center gap-1 text-[12px] font-medium px-1.5 py-0.5 rounded-md bg-rose-50/70 dark:bg-rose-950/40 text-rose-700 dark:text-rose-400 border border-rose-200 dark:border-rose-800"><span class="h-1.5 w-1.5 rounded-full bg-rose-500"></span>Offline</span>';
    const isSuper = configObj && configObj.windows && configObj.windows.super_client_ip === c.ip;
    const superBadge = isSuper ? ' <span class="inline-flex items-center text-[12px] font-medium px-1.5 py-0.5 rounded-md bg-amber-50 dark:bg-amber-950/40 text-amber-700 dark:text-amber-400 border border-amber-200 dark:border-amber-800 ml-1">Super</span>' : '';

    return `<td data-label="Status" class="py-1.5 px-2 whitespace-nowrap">${status}</td>`
        + `<td data-label="Hostname" class="py-1.5 px-2 min-w-0 font-medium text-zinc-900 dark:text-zinc-100 break-words">${escapeHtml(c.hostname || c.ip)}${superBadge}</td>`
        + `<td data-label="IP Address" class="py-1.5 px-2 min-w-0 font-mono text-zinc-700 dark:text-zinc-300 break-words">${escapeHtml(c.ip || '-')}</td>`
        + `<td data-label="MAC Address" class="py-1.5 px-2 min-w-0 font-mono text-zinc-700 dark:text-zinc-300 break-words">${escapeHtml(c.mac || '-')}</td>`;
}

function clientManagerCells(c, statsInfo, speedInfo) {
    const selected = selectedClientMacs.has(String(c.mac || '').toLowerCase());
    const status = statsInfo.active
        ? '<span class="client-status-badge inline-flex items-center gap-1 text-[12px] font-medium px-1.5 py-0.5 rounded-md bg-emerald-50/70 dark:bg-emerald-950/40 text-emerald-700 dark:text-emerald-400 border border-emerald-200 dark:border-emerald-800"><span class="h-1.5 w-1.5 rounded-full bg-emerald-500"></span>Online</span>'
        : '<span class="client-status-badge inline-flex items-center gap-1 text-[12px] font-medium px-1.5 py-0.5 rounded-md bg-rose-50/70 dark:bg-rose-950/40 text-rose-700 dark:text-rose-400 border border-rose-200 dark:border-rose-800"><span class="h-1.5 w-1.5 rounded-full bg-rose-500"></span>Offline</span>';
    const isSuper = configObj && configObj.windows && configObj.windows.super_client_ip === c.ip;
    const superBadge = isSuper ? ' <span class="inline-flex items-center text-[12px] font-medium px-1.5 py-0.5 rounded-md bg-amber-50 dark:bg-amber-950/40 text-amber-700 dark:text-amber-400 border border-amber-200 dark:border-amber-800 ml-1">Super</span>' : '';
    const driver = c.driver === 'ccboot' ? 'CCBoot' : 'Native';

    return `<td data-select-cell class="py-2 px-3 text-center"><input type="checkbox" data-client-select="${escapeHtml(c.mac)}" ${selected ? 'checked' : ''} aria-label="Pilih ${escapeHtml(c.hostname || c.ip)}" class="rounded border-zinc-300 dark:border-zinc-700"></td>`
        + `<td class="client-col-status py-2 px-3 whitespace-nowrap">${status}</td>`
        + `<td class="client-col-name py-2 px-3 whitespace-nowrap font-medium text-zinc-900 dark:text-zinc-100">${escapeHtml(c.hostname || c.ip)}${superBadge}</td>`
        + `<td class="client-col-ip py-2 px-3 whitespace-nowrap font-mono text-zinc-700 dark:text-zinc-300">${escapeHtml(c.ip || '-')}</td>`
        + '<td class="client-col-read py-2 px-3 whitespace-nowrap font-mono text-zinc-700 dark:text-zinc-300"><span class="client-read-total">' + formatBytes(statsInfo.bytes_read) + '</span> - <span class="client-read-speed">' + formatSpeed(speedInfo.readSpeed) + '</span><div class="text-[10px] text-zinc-400">GD <span class="client-read-gd">' + formatBytes(statsInfo.gamedisk_bytes_read || 0) + '</span> - ID <span class="client-read-id">' + formatBytes(statsInfo.imagedisk_bytes_read || 0) + '</span></div></td>'
        + '<td class="client-col-write py-2 px-3 whitespace-nowrap font-mono text-zinc-700 dark:text-zinc-300"><span class="client-write-total">' + formatBytes(statsInfo.bytes_written) + '</span> - <span class="client-write-speed">' + formatSpeed(speedInfo.writeSpeed) + '</span><div class="text-[10px] text-zinc-400">GD <span class="client-write-gd">' + formatBytes(statsInfo.gamedisk_bytes_written || 0) + '</span> - ID <span class="client-write-id">' + formatBytes(statsInfo.imagedisk_bytes_written || 0) + '</span></div></td>'
        + '<td class="client-col-wb_gamedisk py-2 px-3 whitespace-nowrap font-mono text-zinc-700 dark:text-zinc-300"><span class="client-wb-gamedisk">' + escapeHtml((statsInfo.gamedisk_writeback_paths || []).join(', ') || '-') + '</span></td>'
        + '<td class="client-col-wb_imagedisk py-2 px-3 whitespace-nowrap font-mono text-zinc-700 dark:text-zinc-300"><span class="client-wb-imagedisk">' + escapeHtml(statsInfo.imagedisk_writeback_path || '-') + '</span></td>'
        + `<td class="client-col-mac py-2 px-3 whitespace-nowrap font-mono text-zinc-700 dark:text-zinc-300">${escapeHtml(c.mac || '-')}</td>`
        + `<td class="client-col-gateway py-2 px-3 whitespace-nowrap font-mono text-zinc-700 dark:text-zinc-300">${escapeHtml(c.gateway || '-')}</td>`
        + `<td class="client-col-dns py-2 px-3 whitespace-nowrap font-mono text-zinc-700 dark:text-zinc-300">${escapeHtml(c.dns || '-')}</td>`
        + `<td class="client-col-next_server py-2 px-3 whitespace-nowrap font-mono text-zinc-700 dark:text-zinc-300">${escapeHtml(c.next_server || '-')}</td>`
        + `<td class="client-col-pxe py-2 px-3 whitespace-nowrap">${escapeHtml(c.pxe || 'Default')}</td>`
        + `<td class="client-col-image py-2 px-3 whitespace-nowrap font-mono">${escapeHtml(c.image_manager || 'Gamedisk')}</td>`
        + `<td class="client-col-driver py-2 px-3 whitespace-nowrap">${driver}</td>`
        + `<td class="client-col-cache py-2 px-3 whitespace-nowrap">${renderCacheBadge(c)}</td>`
        + `<td class="client-col-uptime py-2 px-3 whitespace-nowrap font-mono text-zinc-700 dark:text-zinc-300"><span class="client-uptime">${statsInfo.active ? formatDuration(statsInfo.uptime_secs) : 'Offline'}</span></td>`;
}

function getClientByMac(mac) {
    const key = String(mac || '').toLowerCase();
    return (clientsObj.client || []).find(c => String(c.mac || '').toLowerCase() === key);
}

