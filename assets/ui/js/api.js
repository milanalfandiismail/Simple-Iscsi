async function loadInitialData() {
    try {
        await loadNetworkInterfaces();
    } catch (err) {
        console.error('loadNetworkInterfaces error:', err);
    }

    try {
        await loadConfigJson();
    } catch (err) {
        console.error('loadConfigJson error:', err);
    }

    try {
        await loadClientsJson();
    } catch (err) {
        console.error('loadClientsJson error:', err);
    }


    try {
        await checkInitialMergeStatus();
    } catch (err) {
        console.error('checkInitialMergeStatus error:', err);
    }

    try {
        await loadWritebackFiles();
    } catch (err) {
        console.error('loadWritebackFiles error:', err);
    }
    try {
        await refreshServiceBindings();
    } catch (err) {
        console.error('refreshServiceBindings error:', err);
    }
}

function initAutoSyncIntervals() {
    setInterval(() => {
        if (activeTab === 'disk-mgmt') {
            loadDiskPartitions();
            loadWritebackFiles();
        }
    }, 2000);
    const levelEl = document.getElementById('logs-level');
    if (levelEl) levelEl.addEventListener('change', () => loadLogs(true));
}

// Server Connection State & API Base Resolution
let isServerConnected = null;

function setServerConnectionStatus(connected) {
    if (isServerConnected === connected) return;
    isServerConnected = connected;
    const statusEl = document.getElementById('engine-status-indicator');
    if (statusEl) {
        if (connected) {
            statusEl.innerHTML = `<span class="w-1.5 h-1.5 rounded-full bg-emerald-500 animate-pulse"></span> <span class="text-zinc-600 dark:text-zinc-300">Live API</span>`;
        } else {
            statusEl.innerHTML = `<span class="w-1.5 h-1.5 rounded-full bg-amber-500"></span> <span class="text-zinc-500 dark:text-zinc-400">Offline</span>`;
        }
    }
}

function getApiBase() {
    try {
        const custom = localStorage.getItem('simple_iscsi_api_base');
        if (custom) return custom.replace(/\/+$/, '');
    } catch (_) {}

    // When opened directly as a local file (file:///...) or empty host, target default server port 8080
    if (typeof window !== 'undefined' && (window.location.protocol === 'file:' || !window.location.host)) {
        return 'http://127.0.0.1:8080';
    }
    return '';
}

function resolveApiUrl(url) {
    if (!url) return '';
    if (url.startsWith('http://') || url.startsWith('https://')) return url;
    const base = getApiBase();
    const cleanUrl = url.startsWith('/') ? url : `/${url}`;
    return base ? `${base}${cleanUrl}` : cleanUrl;
}

// HTTP API Fetch Helpers
async function apiGet(url, timeoutMs = 3500) {
    const fullUrl = resolveApiUrl(url);
    const controller = new AbortController();
    const timeoutId = setTimeout(() => controller.abort(), timeoutMs);
    try {
        const res = await fetch(fullUrl, { signal: controller.signal });
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        const data = await res.json();
        clearTimeout(timeoutId);
        setServerConnectionStatus(true);
        return data;
    } catch (err) {
        clearTimeout(timeoutId);
        if (err.name !== 'AbortError') {
            setServerConnectionStatus(false);
            console.warn(`[Simple-Iscsi API] GET ${fullUrl} unavailable (${err.message || 'Offline'})`);
        }
        return null;
    }
}

async function apiPost(url, body = {}, timeoutMs = 4500) {
    const fullUrl = resolveApiUrl(url);
    const controller = new AbortController();
    const timeoutId = timeoutMs > 0 ? setTimeout(() => controller.abort(), timeoutMs) : 0;
    try {
        const res = await fetch(fullUrl, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: typeof body === 'string' ? body : JSON.stringify(body),
            signal: controller.signal
        });
        const contentType = res.headers.get('content-type');
        let result;
        if (contentType && contentType.includes('application/json')) {
            result = await res.json();
        } else {
            const text = await res.text();
            result = { status: res.ok ? 'ok' : 'error', message: text };
        }
        clearTimeout(timeoutId);
        if (!res.ok) {
            console.warn(`[Simple-Iscsi API] POST ${fullUrl} returned ${res.status}:`, result);
            return {
                status: 'error',
                message: (result && result.message) ? result.message : `HTTP ${res.status}`
            };
        }
        setServerConnectionStatus(true);
        return result;
    } catch (err) {
        clearTimeout(timeoutId);
        setServerConnectionStatus(false);
        console.warn(`[Simple-Iscsi API] POST ${fullUrl} failed:`, err.message || 'Network error');
        return { status: 'error', message: err.message || 'Network error / Server Offline' };
    }
}

// Formatters & DOM Helpers
