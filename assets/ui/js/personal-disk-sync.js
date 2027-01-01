// Personal Disk sync status and client list
function personalDiskStatusLabel(status) {
    if (status === 'synced') return { text: 'Tersinkron', cls: 'ui-badge bg-emerald-50 text-emerald-700 border border-emerald-200 dark:bg-emerald-950/40 dark:text-emerald-400 dark:border-emerald-800' };
    if (status === 'skipped_online') return { text: 'Online — lewati', cls: 'ui-badge bg-amber-50 text-amber-700 border border-amber-200 dark:bg-amber-950/40 dark:text-amber-400 dark:border-amber-800' };
    if (status === 'error') return { text: 'Error', cls: 'ui-badge bg-rose-50 text-rose-700 border border-rose-200 dark:bg-rose-950/40 dark:text-rose-400 dark:border-rose-800' };
    if (status === 'active') return { text: 'Online', cls: 'ui-badge bg-sky-50 text-sky-700 border border-sky-200 dark:bg-sky-950/40 dark:text-sky-400 dark:border-sky-800' };
    return { text: '-', cls: 'text-zinc-500' };
}

async function loadPersonalDiskStatus() {
    if (activeTab !== 'personal-disk') return null;
    const data = await apiGet('/api/personal-disks');
    if (data) renderPersonalDiskStatus(data);
    return data;
}

function renderPersonalDiskStatus(data) {
    const enabledEl = document.getElementById('personal-disk-enabled-status');
    if (enabledEl) enabledEl.textContent = data.enabled ? 'Aktif' : 'Nonaktif';
    const dirEl = document.getElementById('personal-disk-dir');
    if (dirEl) dirEl.textContent = data.dir || '-';
    const driveEl = document.getElementById('personal-disk-drive');
    if (driveEl) driveEl.textContent = data.client_drive_letter || '-';
    const tplEl = document.getElementById('personal-disk-template-status');
    if (tplEl) tplEl.textContent = data.template_exists ? 'Tersedia' : 'Belum dibuat';
    const sync = data.sync || { running: false, results: [] };
    const syncEl = document.getElementById('personal-disk-sync-status');
    if (syncEl) syncEl.textContent = sync.running ? 'Sedang berjalan...' : 'Siap';
    const syncBtn = document.getElementById('personal-disk-sync-btn');
    if (syncBtn) syncBtn.disabled = !data.enabled || !!sync.running;
    const tplBtn = document.getElementById('personal-disk-template-btn');
    if (tplBtn) tplBtn.disabled = !data.enabled;
    const resultMap = {};
    (sync.results || []).forEach(r => { resultMap[r.client_id] = r; });
    const body = document.getElementById('personal-disk-clients-body');
    if (body) {
        const rows = Array.isArray(data.clients) ? data.clients : [];
        body.innerHTML = rows.length ? rows.map(c => {
            const res = resultMap[c.client_id];
            const status = c.last_status || (res && res.status) || '';
            const label = personalDiskStatusLabel(status);
            const ip = escapeHtml(c.ip || '');
            const host = escapeHtml(c.hostname || '-');
            const vhd = c.vhd_exists
                ? `Ada${c.vhd_size_bytes ? ' (' + formatBytes(c.vhd_size_bytes) + ')' : ''}`
                : 'Belum ada';
            const msg = res && res.message ? `<div class="text-[10px] text-zinc-500">${escapeHtml(res.message)}</div>` : '';
            return `<tr>
                <td class="font-medium">${escapeHtml(c.client_id || '-')}</td>
                <td>${host}<div class="text-[10px] text-zinc-500 font-mono">${ip}</div></td>
                <td>${escapeHtml(vhd)}</td>
                <td>${c.active ? 'Online' : 'Offline'}</td>
                <td><span class="${label.cls}">${label.text}</span>${msg}</td>
            </tr>`;
        }).join('') : '<tr><td colspan="5" class="ui-empty">Belum ada client.</td></tr>';
    }
    if (sync.running && activeTab === 'personal-disk') startPersonalDiskPolling();
    else stopPersonalDiskPolling();
}

function stopPersonalDiskPolling() {
    if (personalDiskStatusTimer) {
        clearInterval(personalDiskStatusTimer);
        personalDiskStatusTimer = null;
    }
}

function startPersonalDiskPolling() {
    if (personalDiskStatusTimer) return;
    personalDiskStatusTimer = setInterval(async () => {
        if (activeTab !== 'personal-disk') {
            stopPersonalDiskPolling();
            return;
        }
        const data = await loadPersonalDiskStatus();
        if (data && data.sync && !data.sync.running) stopPersonalDiskPolling();
    }, 1000);
}

async function startPersonalDiskSync() {
    const res = await apiPost('/api/personal-disks/sync', {});
    if (res && res.status === 'ok') {
        showToast('Sync Personal Disk dimulai', 'success');
        await loadPersonalDiskStatus();
    } else {
        showToast((res && res.message) || 'Gagal memulai sync', 'error');
    }
}
