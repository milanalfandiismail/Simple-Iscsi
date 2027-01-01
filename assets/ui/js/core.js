// App Lifecycle Initializer
document.addEventListener('DOMContentLoaded', async () => {
    initTheme();
    initContextMenus();
    initClientTableEvents();
    initClientPreferences();
    initPxeCombos();

    // Initial Data Sequence
    await loadInitialData();

    // Start Live Stats Polling Loop (1-second intervals)
    initStatsStream();

    // Background Auto-sync
    initAutoSyncIntervals();

    if (location.hash === '#logs' || location.search.includes('logs')) {
        switchTab('logs');
    }
});

// Theme Controller (Light / Dark Mode)
function initTheme() {
    const btn = document.getElementById('theme-toggle-btn');
    if (!btn) return;

    const applyTheme = (theme) => {
        if (theme === 'dark') {
            document.documentElement.classList.add('dark');
            document.body.classList.add('dark');
            btn.textContent = 'Mode Terang';
        } else {
            document.documentElement.classList.remove('dark');
            document.body.classList.remove('dark');
            btn.textContent = 'Mode Gelap';
        }
    };

    const savedTheme = localStorage.getItem('theme') || 'light';
    applyTheme(savedTheme);

    btn.addEventListener('click', () => {
        const isDark = document.documentElement.classList.contains('dark');
        const nextTheme = isDark ? 'light' : 'dark';
        localStorage.setItem('theme', nextTheme);
        applyTheme(nextTheme);
    });
}

// Navigation Tabs Controller
let logsPollingTimer = null;
let logsText = '';

function switchTab(tabId, btnEl = null) {
    activeTab = tabId;

    // 1. Toggle panels with smooth transition
    document.querySelectorAll('.tab-panel').forEach(panel => {
        panel.classList.remove('active');
    });
    const activePanel = document.getElementById(`tab-${tabId}`);
    if (activePanel) {
        activePanel.classList.add('active');
        window.scrollTo({ top: 0, behavior: 'instant' });
    }

    // 2. Identify active button if not provided directly
    if (!btnEl) {
        btnEl = document.querySelector(`.nav-item[onclick*="'${tabId}'"]`);
    }

    // 3. Toggle nav item styles (Shadcn Zinc Monochrome)
    document.querySelectorAll('.nav-item').forEach(btn => {
        btn.classList.remove('active', 'bg-zinc-100', 'dark:bg-zinc-900', 'text-zinc-900', 'dark:text-zinc-50', 'border', 'border-zinc-200', 'dark:border-zinc-800', 'font-medium', 'shadow-2xs');
        btn.classList.add('text-zinc-600', 'dark:text-zinc-400', 'hover:bg-zinc-100/70', 'dark:hover:bg-zinc-900/60', 'hover:text-zinc-900', 'dark:hover:text-zinc-100');
    });

    if (btnEl) {
        btnEl.classList.add('active', 'bg-zinc-100', 'dark:bg-zinc-900', 'text-zinc-900', 'dark:text-zinc-50', 'border', 'border-zinc-200', 'dark:border-zinc-800', 'font-medium', 'shadow-2xs');
        btnEl.classList.remove('text-zinc-600', 'dark:text-zinc-400', 'hover:bg-zinc-100/70', 'dark:hover:bg-zinc-900/60', 'hover:text-zinc-900', 'dark:hover:text-zinc-100');
    }

    // 4. Auto close mobile drawer if open
    const navContainer = document.getElementById('sidebar-nav');
    if (window.innerWidth < 1024 && navContainer && !navContainer.classList.contains('hidden')) {
        navContainer.classList.add('hidden');
    }

    if (tabId === 'logs') {
        startLogsPolling();
    } else {
        stopLogsPolling();
    }
    if (tabId === 'personal-disk') {
        loadPersonalDisk();
    } else {
        stopPersonalDiskPolling();
    }
    if (tabId === 'dhcp') refreshServiceStatus();
}

async function loadLogs(force = false) {
    if (!force && activeTab !== 'logs') return;
    const level = document.getElementById('logs-level')?.value || 'all';
    const data = await apiGet('/api/logs?lines=400&level=' + encodeURIComponent(level));
    if (!data) return;
    const lines = Array.isArray(data.lines) ? data.lines : [];
    logsText = lines.join('\n');
    const pre = document.getElementById('logs-pre');
    if (pre) {
        pre.textContent = logsText || '(log kosong)';
        const auto = document.getElementById('logs-autoscroll');
        if (auto && auto.checked) pre.scrollTop = pre.scrollHeight;
    }
    const pathEl = document.getElementById('logs-path');
    if (pathEl) pathEl.textContent = data.path || '-';
    const sizeEl = document.getElementById('logs-size');
    if (sizeEl) sizeEl.textContent = formatBytes(data.size || 0);
    const countEl = document.getElementById('logs-count');
    if (countEl) countEl.textContent = lines.length + ' baris';
}

function startLogsPolling() {
    if (logsPollingTimer) return;
    loadLogs(true);
    logsPollingTimer = setInterval(() => loadLogs(), 2000);
}

function stopLogsPolling() {
    if (logsPollingTimer) {
        clearInterval(logsPollingTimer);
        logsPollingTimer = null;
    }
}

function copyLogs() {
    if (!logsText) return;
    navigator.clipboard.writeText(logsText).then(() => showToast('Log disalin', 'success')).catch(() => showToast('Gagal menyalin log', 'error'));
}

function toggleMobileNav() {
    const navContainer = document.getElementById('sidebar-nav');
    if (navContainer) {
        navContainer.classList.toggle('hidden');
    }
}

// Initial Data Loader
