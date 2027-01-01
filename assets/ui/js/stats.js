function initStatsStream() {
    let clientsSyncCounter = 0;
    let pollFailures = 0;

    const fetchStats = async () => {
        try {
            const data = await apiGet('/api/stats');
            if (data) {
                pollFailures = 0;
                handleStatsData(data);
            } else {
                pollFailures++;
                if (pollFailures >= 3) {
                    updateServiceCard('iscsi', { enabled: false, port: 0 });
                    updateServiceCard('dhcp', { enabled: false, port: 0 });
                    updateServiceCard('tftp', { enabled: false, port: 0 });
                    updateServiceCard('ccboot_cmd', { enabled: false, port: 0 });
                }
            }
        } catch (e) {
            console.error('Stats poll error:', e);
            pollFailures++;
            if (pollFailures >= 3) {
                updateServiceCard('iscsi', { enabled: false, port: 0 });
                updateServiceCard('dhcp', { enabled: false, port: 0 });
                updateServiceCard('tftp', { enabled: false, port: 0 });
                updateServiceCard('ccboot_cmd', { enabled: false, port: 0 });
            }
        }

        // Realtime sync clients.toml every 2 seconds to instantly capture auto-added clients
        clientsSyncCounter++;
        if (clientsSyncCounter >= 2) {
            clientsSyncCounter = 0;
            refreshClientsDataSilently();
        }
    };

    fetchStats();
    setInterval(fetchStats, 1000);
}

// Background silent client sync
async function refreshClientsDataSilently() {
    try {
        const data = await apiGet('/api/clients/json');
        if (data && Array.isArray(data.client)) {
            const oldStr = JSON.stringify(clientsObj ? clientsObj.client : []);
            const newStr = JSON.stringify(data.client);
            if (oldStr !== newStr) {
                clientsObj = data;
                renderClientsManagerTable();
                renderDashboardClientsTable();
            }
        }
    } catch (err) {
        console.error('refreshClientsDataSilently error:', err);
    }
}

function handleStatsData(data) {
    if (!data) return;
    stats = data;

    // 1. Update Service Cards
    if (data.services) {
        updateServiceCard('iscsi', data.services.iscsi);
        updateServiceCard('dhcp', data.services.dhcp);
        updateServiceCard('tftp', data.services.tftp);
        if (data.services.ccboot_cmd) updateServiceCard('ccboot_cmd', data.services.ccboot_cmd);
    }

    // 2. Active Connections Counter
    const connsEl = document.getElementById('stat-conns');
    if (connsEl) connsEl.textContent = data.active_sessions || 0;

    const idWriteEl = document.getElementById('stat-id-write');
    if (idWriteEl) idWriteEl.textContent = formatBytes(data.imagedisk_bytes_written || 0);
    const idReadEl = document.getElementById('stat-id-read');
    if (idReadEl) idReadEl.textContent = formatBytes(data.imagedisk_bytes_read || 0);
    const gdWriteEl = document.getElementById('stat-gd-write');
    if (gdWriteEl) gdWriteEl.textContent = formatBytes(data.gamedisk_bytes_written || 0);
    const gdReadEl = document.getElementById('stat-gd-read');
    if (gdReadEl) gdReadEl.textContent = formatBytes(data.gamedisk_bytes_read || 0);

    // Track sessions map
    activeSessionsMap.clear();
    if (data.clients) {
        data.clients.forEach(c => {
            activeSessionsMap.set(c.ip, c);
        });
    }

    updateImageCacheStats();

    const mergedClients = getMergedDashboardClients();
    const currentIps = mergedClients.map(c => c.ip).join(',');

    // Re-render table structure if client list changed
    if (currentIps !== renderedDashboardIps.join(',')) {
        renderDashboardClientsTable();
    }

    // 3. Zero-Flicker Cell Upgrades
    const now = Date.now();
    requestAnimationFrame(() => {
        mergedClients.forEach(c => {
            const statsInfo = activeSessionsMap.get(c.ip) || {
                active: false,
                bytes_read: 0,
                bytes_written: 0,
                uptime_secs: 0
            };

            let speedInfo = clientSpeedHistory.get(c.ip);
            if (!speedInfo) {
                speedInfo = {
                    lastTime: now,
                    lastRead: statsInfo.bytes_read,
                    lastWrite: statsInfo.bytes_written,
                    readSpeed: 0,
                    writeSpeed: 0
                };
                clientSpeedHistory.set(c.ip, speedInfo);
            } else {
                const elapsedSecs = (now - speedInfo.lastTime) / 1000.0;
                if (elapsedSecs >= 0.5) {
                    const deltaRead = statsInfo.bytes_read - speedInfo.lastRead;
                    const deltaWrite = statsInfo.bytes_written - speedInfo.lastWrite;

                    speedInfo.readSpeed = deltaRead > 0 ? (deltaRead / elapsedSecs) : 0;
                    speedInfo.writeSpeed = deltaWrite > 0 ? (deltaWrite / elapsedSecs) : 0;

                    speedInfo.lastTime = now;
                    speedInfo.lastRead = statsInfo.bytes_read;
                    speedInfo.lastWrite = statsInfo.bytes_written;
                }
            }

            const statusText = statsInfo.active ? ' Online' : ' Offline';
            const statusClass = `client-status-badge inline-flex items-center gap-1 text-[12px] font-medium px-1.5 py-0.5 rounded-md ${statsInfo.active ? 'bg-emerald-50/70 dark:bg-emerald-950/40 text-emerald-700 dark:text-emerald-400 border border-emerald-200 dark:border-emerald-800' : 'bg-rose-50/70 dark:bg-rose-950/40 text-rose-700 dark:text-rose-400 border border-rose-200 dark:border-rose-800'}`;

            const updateRowStats = (row) => {
                if (!row) return;
                const badge = row.querySelector('.client-status-badge');
                if (badge) {
                    const dot = statsInfo.active ? 'bg-emerald-500' : 'bg-rose-500';
                    badge.innerHTML = '<span class="h-1.5 w-1.5 rounded-full ' + dot + '"></span>' + statusText;
                    badge.className = statusClass;
                }
                const readTotalEl = row.querySelector('.client-read-total');
                if (readTotalEl) setTextIfChanged(readTotalEl, formatBytes(statsInfo.bytes_read));

                const readSpeedEl = row.querySelector('.client-read-speed');
                if (readSpeedEl) setTextIfChanged(readSpeedEl, ` ${formatSpeed(speedInfo.readSpeed)}`);

                const writeTotalEl = row.querySelector('.client-write-total');
                if (writeTotalEl) setTextIfChanged(writeTotalEl, formatBytes(statsInfo.bytes_written));

                const writeSpeedEl = row.querySelector('.client-write-speed');
                if (writeSpeedEl) setTextIfChanged(writeSpeedEl, ` ${formatSpeed(speedInfo.writeSpeed)}`);

                const readGdEl = row.querySelector('.client-read-gd');
                if (readGdEl) setTextIfChanged(readGdEl, formatBytes(statsInfo.gamedisk_bytes_read || 0));
                const readIdEl = row.querySelector('.client-read-id');
                if (readIdEl) setTextIfChanged(readIdEl, formatBytes(statsInfo.imagedisk_bytes_read || 0));
                const writeGdEl = row.querySelector('.client-write-gd');
                if (writeGdEl) setTextIfChanged(writeGdEl, formatBytes(statsInfo.gamedisk_bytes_written || 0));
                const writeIdEl = row.querySelector('.client-write-id');
                if (writeIdEl) setTextIfChanged(writeIdEl, formatBytes(statsInfo.imagedisk_bytes_written || 0));
                const wbGdEl = row.querySelector('.client-wb-gamedisk');
                if (wbGdEl) setTextIfChanged(wbGdEl, (statsInfo.gamedisk_writeback_paths || []).join(', ') || '-');
                const wbIdEl = row.querySelector('.client-wb-imagedisk');
                if (wbIdEl) setTextIfChanged(wbIdEl, statsInfo.imagedisk_writeback_path || '-');

                const uptimeEl = row.querySelector('.client-uptime');
                if (uptimeEl) {
                    setTextIfChanged(uptimeEl, statsInfo.active ? formatDuration(statsInfo.uptime_secs) : 'Offline');
                    uptimeEl.className = `client-uptime text-[12px] font-medium ${statsInfo.active ? 'text-zinc-900 dark:text-zinc-100' : 'text-zinc-400 dark:text-zinc-500'}`;
                }
            };

            updateRowStats(document.querySelector(`#dashboard-clients-tbody tr[data-ip="${c.ip}"]`));
            updateRowStats(document.querySelector(`#clients-tbody tr[data-ip="${c.ip}"]`));
        });
    });
}

