// Personal Disk sync status and client list
let personalDiskSyncPending = false;

function personalDiskStatusLabel(status) {
    if (status === 'synced') return { text: 'Tersinkron', cls: 'text-emerald-600 dark:text-emerald-400', dot: 'bg-emerald-500' };
    if (status === 'skipped_online') return { text: 'Online (lewati)', cls: 'text-amber-600 dark:text-amber-400', dot: 'bg-amber-500' };
    if (status === 'error') return { text: 'Error', cls: 'text-rose-600 dark:text-rose-400', dot: 'bg-rose-500' };
    if (status === 'active') return { text: 'Online', cls: 'text-sky-600 dark:text-sky-400', dot: 'bg-sky-500' };
    if (status === 'nonaktif') return { text: 'Nonaktif', cls: 'text-zinc-500 dark:text-zinc-400', dot: 'bg-zinc-400' };
    return { text: 'Belum disinkronkan', cls: 'text-zinc-500 dark:text-zinc-400', dot: 'bg-zinc-400' };
}

function personalDiskSyncCounts(results) {
    const list = Array.isArray(results) ? results : [];
    return {
        total: list.length,
        synced: list.filter(r => r.status === 'synced').length,
        skipped: list.filter(r => r.status === 'skipped_online').length,
        errors: list.filter(r => r.status === 'error').length,
    };
}

function personalDiskSyncStatusText(sync, template) {
    if (sync.running) return 'Sedang berjalan...';
    if (template.running) return 'Menunggu template...';
    if (template.error) return 'Error: ' + template.error;
    const counts = personalDiskSyncCounts(sync.results);
    if (!counts.total) return 'Belum disinkronkan';
    if (counts.errors > 0) return `Selesai (${counts.total} client, ${counts.errors} error)`;
    return `Selesai (${counts.total} client)`;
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
    const dirEl = document.getElementById('personal-disk-dir-input');
    if (dirEl && !personalDiskDirDirty) dirEl.value = data.dir || '';
    const driveEl = document.getElementById('personal-disk-drive');
    if (driveEl) driveEl.textContent = data.client_drive_letter || '-';
    const template = data.template || { running: false, error: null };
    const tplEl = document.getElementById('personal-disk-template-status');
    if (tplEl) tplEl.textContent = template.running ? 'Sedang dibuat...' : (template.error ? 'Error: ' + template.error : (data.template_exists ? 'Tersedia' : 'Belum dibuat'));
    const sync = data.sync || { running: false, results: [] };
    const busy = !!sync.running || !!template.running;
    const syncEl = document.getElementById('personal-disk-sync-status');
    if (syncEl) syncEl.textContent = personalDiskSyncStatusText(sync, template);
    const syncNote = document.getElementById('personal-disk-sync-note');
    if (syncNote) {
        const counts = personalDiskSyncCounts(sync.results);
        syncNote.textContent = counts.total
            ? `${counts.synced} tersinkron, ${counts.skipped} dilewati, ${counts.errors} error`
            : (template.error ? 'Template error: ' + template.error : '');
    }
    if (personalDiskSyncPending && !busy) {
        personalDiskSyncPending = false;
        const counts = personalDiskSyncCounts(sync.results);
        if (counts.errors > 0) showToast(`Sync selesai: ${counts.synced} tersinkron, ${counts.skipped} dilewati, ${counts.errors} error`, 'error');
        else showToast(`Sync selesai: ${counts.total} client diproses`, 'success');
    }
    const syncBtn = document.getElementById('personal-disk-sync-btn');
    if (syncBtn) syncBtn.disabled = !data.enabled || busy;
    const tplBtn = document.getElementById('personal-disk-template-btn');
    if (tplBtn) tplBtn.disabled = !data.enabled || busy;
    const resultMap = {};
    (sync.results || []).forEach(r => { resultMap[r.client_id] = r; });
    const body = document.getElementById('personal-disk-clients-body');
    if (body) {
        const rows = Array.isArray(data.clients) ? data.clients : [];
        body.innerHTML = rows.length ? rows.map(c => {
            const res = resultMap[c.client_id];
            const status = c.personal_disk_enabled ? (c.last_status || (res && res.status) || 'not_synced') : 'nonaktif';
            const label = personalDiskStatusLabel(status);
            const ip = escapeHtml(c.ip || '');
            const host = escapeHtml(c.hostname || '-');
            const vhd = c.vhd_exists
                ? `Ada${c.vhd_size_bytes ? ' (' + formatBytes(c.vhd_size_bytes) + ')' : ''}`
                : 'Belum ada';
            const msg = res && res.message ? `<div class="text-[10px] text-zinc-500 dark:text-zinc-400 mt-0.5">${escapeHtml(res.message)}</div>` : '';
            const pdBadge = c.personal_disk_enabled
                ? '<span class="inline-flex items-center px-1.5 py-0.5 rounded text-[10px] font-medium bg-emerald-50 text-emerald-700 dark:bg-emerald-900/30 dark:text-emerald-300">Aktif</span>'
                : '<span class="inline-flex items-center px-1.5 py-0.5 rounded text-[10px] font-medium bg-zinc-100 text-zinc-600 dark:bg-zinc-800 dark:text-zinc-400">Nonaktif</span>';
            return `<tr>
                <td class="py-2.5 px-3 font-medium text-zinc-900 dark:text-zinc-100">${escapeHtml(c.client_id || '-')}</td>
                <td class="py-2.5 px-3"><span class="text-zinc-900 dark:text-zinc-100">${host}</span><div class="text-[10px] text-zinc-500 dark:text-zinc-400 font-mono">${ip}</div></td>
                <td class="py-2.5 px-3">${pdBadge}</td>
                <td class="py-2.5 px-3 text-zinc-700 dark:text-zinc-300">${escapeHtml(vhd)}</td>
                <td class="py-2.5 px-3"><span class="inline-flex items-center gap-1.5 ${c.active ? 'text-emerald-600 dark:text-emerald-400' : 'text-zinc-500 dark:text-zinc-400'}"><span class="w-1.5 h-1.5 rounded-full ${c.active ? 'bg-emerald-500' : 'bg-zinc-400'}"></span>${c.active ? 'Online' : 'Offline'}</span></td>
                <td class="py-2.5 px-3"><span class="inline-flex items-center gap-1.5 font-medium ${label.cls}"><span class="w-1.5 h-1.5 rounded-full ${label.dot}"></span>${label.text}</span>${msg}</td>
            </tr>`;
        }).join('') : '<tr><td colspan="6" class="py-8 px-5 text-center text-zinc-500 dark:text-zinc-400 text-[12px]">Belum ada client.</td></tr>';
    }
    if ((sync.running || template.running) && activeTab === 'personal-disk') startPersonalDiskPolling();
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
        if (data && data.sync && !data.sync.running && !(data.template && data.template.running)) stopPersonalDiskPolling();
    }, 1000);
}

async function startPersonalDiskSync() {
    const btn = document.getElementById('personal-disk-sync-btn');
    if (btn) btn.disabled = true;
    const res = await apiPost('/api/personal-disks/sync', {});
    if (res && res.status === 'ok') {
        personalDiskSyncPending = true;
        showToast('Sync Personal Disk dimulai', 'success');
        await loadPersonalDiskStatus();
    } else {
        if (btn) btn.disabled = false;
        showToast((res && res.message) || 'Gagal memulai sync', 'error');
    }
}
