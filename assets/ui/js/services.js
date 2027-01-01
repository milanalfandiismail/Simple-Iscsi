window.serviceBindings = { dhcp: null, tftp: [] };

const serviceBusy = new Set();

function setServicePillState(serviceName, state) {
    const pill = document.getElementById(`${serviceName}-status-pill`);
    if (!pill) return;
    const base = 'pill-status text-[12px] font-medium px-2 py-0.5 rounded-md border whitespace-nowrap shrink-0';
    if (state === 'restarting') {
        pill.textContent = 'Restarting...';
        pill.className = `${base} bg-amber-50 text-amber-700 border-amber-200`;
    } else if (state === 'running') {
        pill.textContent = 'Running';
        pill.className = `${base} bg-emerald-50 dark:bg-emerald-950/50 text-emerald-700 dark:text-emerald-400 border-emerald-200 dark:border-emerald-800`;
    } else if (state === 'error') {
        pill.textContent = 'Error';
        pill.className = `${base} bg-rose-50 dark:bg-rose-950/50 text-rose-700 dark:text-rose-400 border-rose-200 dark:border-rose-800`;
    }
}

function updateCcbootStatus(state) {
    const el = document.getElementById('ccboot-cmd-status');
    if (!el) return;
    const map = {
        Running: ['Aktif', 'text-emerald-400'],
        Stopped: ['Mati', 'text-zinc-500'],
        Restarting: ['Restart...', 'text-amber-400'],
        Error: ['Error', 'text-red-400']
    };
    const [label, color] = map[state] || ['Mati', 'text-zinc-500'];
    el.textContent = label;
    el.className = `text-[10px] ${color}`;
}

async function refreshServiceBindings() {
    const bind = await apiGet('/api/services/bind', 2500);
    if (!bind) return;
    window.serviceBindings = bind;
    const dhcpEl = document.getElementById('dhcp-port-info');
    if (dhcpEl) dhcpEl.textContent = bind.dhcp ? `Bind: ${bind.dhcp}` : 'Bind: -';
    const tftpEl = document.getElementById('tftp-port-info');
    if (tftpEl) tftpEl.textContent = bind.tftp && bind.tftp.length ? `Bind: ${bind.tftp.join(', ')}` : 'Bind: -';
}

async function refreshServiceStatus() {
    const status = await apiGet('/api/services/status');
    if (status) updateCcbootStatus(status.ccboot_cmd);
    await refreshServiceBindings();
    return status;
}

function setServiceBusy(serviceName, busy) {
    if (busy) serviceBusy.add(serviceName);
    else serviceBusy.delete(serviceName);
    const locked = serviceBusy.size > 0;
    document.querySelectorAll('[data-service]').forEach(btn => { btn.disabled = locked; });
    const allBtn = document.getElementById('btn-restart-all-services');
    if (allBtn) allBtn.disabled = locked;
}

async function waitForServiceState(serviceName, timeoutMs = 15000) {
    const expected = serviceName === 'all' ? ['iscsi', 'dhcp', 'tftp'] : [serviceName];
    const started = Date.now();
    let last = null;
    while (Date.now() - started < timeoutMs) {
        const status = await apiGet('/api/services/status', 2500);
        if (status) {
            last = status;
            let allRunning = true;
            for (const svc of expected) {
                const state = status[svc];
                if (state === 'Error' || state === 'Stopped') {
                    return { ok: false, service: svc, state, status };
                }
                if (state !== 'Running') allRunning = false;
            }
            if (allRunning) return { ok: true, status };
        }
        await new Promise(resolve => setTimeout(resolve, 250));
    }
    return { ok: false, timeout: true, status: last };
}

async function restartServiceAction(serviceName) {
    if (serviceBusy.size > 0) return;
    setServiceBusy(serviceName, true);
    const targets = serviceName === 'all' ? ['iscsi', 'dhcp', 'tftp'] : [serviceName];
    targets.forEach(s => setServicePillState(s, 'restarting'));
    showToast(`Memulai restart layanan ${serviceName.toUpperCase()}...`, 'info');
    const res = await apiPost('/api/services/restart', { service: serviceName }, 30000);
    if (!res || res.status !== 'ok') {
        setServiceBusy(serviceName, false);
        targets.forEach(s => setServicePillState(s, 'error'));
        showToast(`Gagal merestart layanan ${serviceName.toUpperCase()}${res && res.message ? `: ${res.message}` : ''}`, 'error');
        await loadInitialData();
        return;
    }
    const waited = await waitForServiceState(serviceName);
    setServiceBusy(serviceName, false);
    if (waited.ok) {
        targets.forEach(s => setServicePillState(s, 'running'));
        showToast(`Layanan ${serviceName.toUpperCase()} berhasil di-restart.`, 'success');
    } else {
        targets.forEach(s => setServicePillState(s, 'error'));
        const detail = waited.timeout ? 'timeout menunggu status Running' : `${waited.service} = ${waited.state}`;
        showToast(`Gagal merestart layanan ${serviceName.toUpperCase()}: ${detail}`, 'error');
    }
    await loadInitialData();
}

async function restartAllServicesAction() {
    if (serviceBusy.size > 0) return;
    setServiceBusy('all', true);
    showToast('Memulai restart seluruh layanan Simple-Iscsi...', 'info');
    ['iscsi', 'dhcp', 'tftp'].forEach(s => setServicePillState(s, 'restarting'));
    const res = await apiPost('/api/services/restart', { service: 'all' }, 30000);
    if (!res || res.status !== 'ok') {
        setServiceBusy('all', false);
        ['iscsi', 'dhcp', 'tftp'].forEach(s => setServicePillState(s, 'error'));
        showToast(`Gagal merestart seluruh layanan${res && res.message ? `: ${res.message}` : ''}`, 'error');
        await loadInitialData();
        return;
    }
    const waited = await waitForServiceState('all');
    setServiceBusy('all', false);
    if (waited.ok) {
        ['iscsi', 'dhcp', 'tftp'].forEach(s => setServicePillState(s, 'running'));
        showToast('Seluruh layanan berhasil di-restart.', 'success');
    } else {
        ['iscsi', 'dhcp', 'tftp'].forEach(s => setServicePillState(s, 'error'));
        const detail = waited.timeout ? 'timeout menunggu status Running' : `${waited.service} = ${waited.state}`;
        showToast(`Gagal merestart seluruh layanan: ${detail}`, 'error');
    }
    await loadInitialData();
}
