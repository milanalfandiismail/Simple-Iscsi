function escapeHtml(str) {
    if (str === null || str === undefined) return '';
    return String(str)
        .replace(/&/g, '&amp;')
        .replace(/</g, '&lt;')
        .replace(/>/g, '&gt;')
        .replace(/"/g, '&quot;')
        .replace(/'/g, '&#39;');
}

function renderCacheBadge(c) {
    if (!c || c.driver !== 'ccboot') return '';
    if (!c.cache_enabled) {
        return '<div class="mt-0.5"><span class="inline-flex items-center text-[12px] font-medium px-1.5 py-0.5 rounded-md bg-zinc-100 dark:bg-zinc-800 text-zinc-600 dark:text-zinc-400 border border-zinc-200 dark:border-zinc-700">Cache: Off</span></div>';
    }
    const label = c.cache_size_mb ? escapeHtml(String(c.cache_size_mb)) + ' MB' : 'Auto';
    return '<div class="mt-0.5"><span class="inline-flex items-center text-[12px] font-medium px-1.5 py-0.5 rounded-md bg-sky-50 dark:bg-sky-950/40 text-sky-700 dark:text-sky-400 border border-sky-200 dark:border-sky-800">Cache: ' + label + '</span></div>';
}

function onClientDriverChange() {
    const isCcboot = document.getElementById('client-driver').value === 'ccboot';
    const section = document.getElementById('client-ccachex-section');
    if (section) section.classList.toggle('hidden', !isCcboot);
    if (!isCcboot) {
        document.getElementById('client-cache-enabled').checked = false;
        document.getElementById('client-cache-size-mb').value = '0';
    }
    onClientCacheToggle();
    applyGlobalCacheState();
}

function applyGlobalCacheState() {
    const globalEl = document.getElementById('global-ccachex-enabled');
    const enabled = !!(globalEl && globalEl.checked);
    const cb = document.getElementById('client-cache-enabled');
    const size = document.getElementById('client-cache-size-mb');
    if (cb) {
        cb.disabled = !enabled;
        cb.title = enabled ? '' : 'Dimatikan global';
    }
    if (size) size.disabled = !enabled || !cb || !cb.checked;
}

function onClientCacheToggle() {
    const enabled = document.getElementById('client-cache-enabled').checked;
    const size = document.getElementById('client-cache-size-mb');
    size.disabled = !enabled;
    if (!enabled) size.value = '0';
}

async function loadWritebackFiles() {
    const data = await apiGet('/api/writeback/files');
    const tbody = document.getElementById('writeback-files-tbody');
    if (!tbody || !Array.isArray(data)) return;
    let totalPhysical = 0;
    const rows = data.map(file => {
        const physical = Number(file.size || 0);
        totalPhysical += physical;
        return '<tr>'
            + '<td class="py-2 px-3 font-mono text-zinc-800 dark:text-zinc-200 break-all">' + escapeHtml(file.name || '-') + '</td>'
            + '<td class="py-2 px-3 font-mono text-zinc-700 dark:text-zinc-300 whitespace-nowrap">' + formatBytes(physical) + '</td>'
            + '</tr>';
    });
    tbody.innerHTML = rows.length ? rows.join('') : '<tr><td colspan="2" class="py-6 px-3 text-center text-zinc-500 dark:text-zinc-400">Tidak ada file writeback</td></tr>';
    const physEl = document.getElementById('wb-files-physical');
    if (physEl) physEl.textContent = formatBytes(totalPhysical);
}

function formatBytes(bytes) {
    if (!bytes || bytes === 0) return '0 B';
    const k = 1024;
    const sizes = ['B', 'KB', 'MB', 'GB', 'TB'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return parseFloat((bytes / Math.pow(k, i)).toFixed(1)) + ' ' + sizes[i];
}

function formatSpeed(bytesPerSec) {
    if (!bytesPerSec || bytesPerSec === 0) return '0 B/s';
    const k = 1024;
    const sizes = ['B/s', 'KB/s', 'MB/s', 'GB/s'];
    const i = Math.floor(Math.log(bytesPerSec) / Math.log(k));
    return parseFloat((bytesPerSec / Math.pow(k, i)).toFixed(1)) + ' ' + sizes[i];
}

function formatDuration(seconds) {
    if (!seconds || seconds <= 0) return '0s';
    const d = Math.floor(seconds / 86400);
    const h = Math.floor((seconds % 86400) / 3600);
    const m = Math.floor((seconds % 3600) / 60);
    const s = Math.floor(seconds % 60);

    if (d > 0) return `${d}d ${h}h`;
    if (h > 0) return `${h}h ${m}m`;
    if (m > 0) return `${m}m ${s}s`;
    return `${s}s`;
}

function setTextIfChanged(el, text) {
    if (el && el.textContent !== text) {
        el.textContent = text;
    }
}

function setHtmlIfChanged(el, html) {
    if (el && el.innerHTML !== html) {
        el.innerHTML = html;
    }
}

function showToast(message, type = 'info', title = null) {
    const container = document.getElementById('toast-container');
    if (!container) return;

    const titles = { success: 'Berhasil', error: 'Gagal', warning: 'Perhatian', info: 'Info' };
    const dots = { success: 'bg-emerald-500', error: 'bg-rose-500', warning: 'bg-amber-500', info: 'bg-sky-500' };
    const durations = { success: 4000, info: 4000, warning: 5000, error: 6000 };
    const toast = document.createElement('div');
    toast.className = 'toast-msg pointer-events-auto flex items-start gap-2.5 px-3.5 py-3 rounded-md text-[12px] border border-zinc-200 dark:border-zinc-700 bg-white dark:bg-zinc-900 text-zinc-900 dark:text-zinc-100 shadow-lg';
    toast.setAttribute('role', type === 'error' ? 'alert' : 'status');
    toast.innerHTML = '<span class="mt-1 h-2 w-2 shrink-0 rounded-full ' + (dots[type] || dots.info) + '"></span>'
        + '<div class="min-w-0 flex-1"><div class="font-medium leading-4">' + escapeHtml(title || titles[type] || titles.info) + '</div>'
        + '<div class="mt-0.5 text-[10px] leading-4 text-zinc-500 dark:text-zinc-400 break-words">' + escapeHtml(message == null ? '' : String(message)) + '</div></div>'
        + '<button type="button" class="shrink-0 text-zinc-400 hover:text-zinc-700 dark:hover:text-zinc-200 text-[12px] leading-none cursor-pointer" data-toast-close aria-label="Tutup">×</button>';

    const remove = () => {
        toast.classList.remove('show');
        setTimeout(() => toast.remove(), 200);
    };
    toast.querySelector('[data-toast-close]').addEventListener('click', remove);
    container.appendChild(toast);
    while (container.children.length > 3) container.firstElementChild.remove();
    requestAnimationFrame(() => toast.classList.add('show'));
    setTimeout(remove, durations[type] || 4000);
}

// Server Network Interfaces
async function loadNetworkInterfaces() {
    const data = await apiGet('/api/system/network_interfaces');
    if (data && Array.isArray(data)) {
        availableNetworkIps = data;
        populateNetworkDropdowns();
    }
}

function populateNetworkDropdowns() {
    const serverSelect = document.getElementById('set-server-address');
    const dhcpNext = document.getElementById('set-dhcp-next');
    const clientNext = document.getElementById('client-next-server');
    const nicSelect = document.getElementById('add-nic-ip-input');

    const currentServer = serverSelect ? serverSelect.value : '';
    const currentDhcp = dhcpNext ? dhcpNext.value : '';
    const currentClient = clientNext ? clientNext.value : '';
    const currentNic = nicSelect ? nicSelect.value : '';

    if (serverSelect) { serverSelect.innerHTML = ''; serverSelect.add(new Option('0.0.0.0 (Semua Interface)', '0.0.0.0')); }
    if (dhcpNext) { dhcpNext.innerHTML = ''; dhcpNext.add(new Option('Pilih IP...', '')); }
    if (clientNext) { clientNext.innerHTML = ''; clientNext.add(new Option('Auto / Global', '')); }
    if (nicSelect) { nicSelect.innerHTML = ''; nicSelect.add(new Option('Pilih IP NIC...', '')); }

    availableNetworkIps.forEach(ip => {
        if (ip !== '0.0.0.0') {
            if (serverSelect) serverSelect.add(new Option(ip, ip));
            if (dhcpNext) dhcpNext.add(new Option(ip, ip));
            if (clientNext) clientNext.add(new Option(ip, ip));
            if (nicSelect) nicSelect.add(new Option(ip, ip));
        }
    });

    const cfgAddr = configObj && configObj.server ? (Array.isArray(configObj.server.address) ? configObj.server.address[0] : configObj.server.address) : '';
    setSelectValueWithFallback(serverSelect, currentServer || cfgAddr || '0.0.0.0');
    setSelectValueWithFallback(dhcpNext, currentDhcp || (configObj && configObj.dhcp ? configObj.dhcp.next_server : '') || '');
    setSelectValueWithFallback(clientNext, currentClient || '');
    setSelectValueWithFallback(nicSelect, currentNic || '');
}

function setSelectValueWithFallback(select, value) {
    if (!select) return;
    if (value && !Array.from(select.options).some(o => o.value === value)) {
        select.add(new Option(value + ' (configured)', value));
    }
    select.value = value || (select.options[0] ? select.options[0].value : '');
}

// Live Stats Polling Loop & Realtime Client Sync
