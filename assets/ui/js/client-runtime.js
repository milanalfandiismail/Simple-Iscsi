function clientRuntimeItem(label, value, mono) {
    return `<div class="min-w-0"><div class="text-[10px] uppercase tracking-wider text-zinc-500 dark:text-zinc-400">${label}</div><div class="${mono ? 'font-mono' : ''} text-[11px] text-zinc-800 dark:text-zinc-200 break-words">${value}</div></div>`;
}

function renderClientRuntimeDetails(client) {
    const box = document.getElementById('client-runtime-details');
    if (!box) return;
    if (!client) {
        box.classList.add('hidden');
        box.innerHTML = '';
        return;
    }
    const stats = activeSessionsMap.get(client.ip) || { active: false };
    const speed = clientSpeedHistory.get(client.ip) || { readSpeed: 0, writeSpeed: 0 };
    const wbGd = (stats.gamedisk_writeback_paths || []).join(', ') || '-';
    const wbId = stats.imagedisk_writeback_path || '-';
    const cache = client.cache_enabled ? `${client.cache_size_mb || 0} MB` : 'Off';
    box.classList.remove('hidden');
    box.className = 'mb-4 rounded-md border border-zinc-200 dark:border-zinc-800 bg-zinc-50 dark:bg-zinc-950/50 p-3';
    box.innerHTML = `<div class="text-[11px] font-semibold text-zinc-700 dark:text-zinc-300 mb-2">Detail Runtime</div>
        <div class="grid grid-cols-2 sm:grid-cols-4 gap-2">
            ${clientRuntimeItem('Status', stats.active ? 'Online' : 'Offline')}
            ${clientRuntimeItem('Uptime', stats.active ? formatDuration(stats.uptime_secs) : 'Offline')}
            ${clientRuntimeItem('Read', `${formatBytes(stats.bytes_read)} / ${formatSpeed(speed.readSpeed)}`, true)}
            ${clientRuntimeItem('Write', `${formatBytes(stats.bytes_written)} / ${formatSpeed(speed.writeSpeed)}`, true)}
            ${clientRuntimeItem('Driver', client.driver === 'ccboot' ? 'CCBoot' : 'Native')}
            ${clientRuntimeItem('Cache', cache)}
            ${clientRuntimeItem('Personal Disk', client.personal_disk_enabled ? 'ON' : 'OFF')}
            ${clientRuntimeItem('Image', escapeHtml(client.image_manager || 'Gamedisk'), true)}
            ${clientRuntimeItem('WB GameDisk', escapeHtml(wbGd), true)}
            ${clientRuntimeItem('WB ImageDisk', escapeHtml(wbId), true)}
        </div>`;
}
