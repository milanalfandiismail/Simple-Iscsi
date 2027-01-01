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
            const label = document.getElementById('theme-toggle-label');
            if (label) label.textContent = 'Mode Terang'; else btn.textContent = 'Mode Terang';
        } else {
            document.documentElement.classList.remove('dark');
            document.body.classList.remove('dark');
            const label = document.getElementById('theme-toggle-label');
            if (label) label.textContent = 'Mode Gelap'; else btn.textContent = 'Mode Gelap';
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

    // 3. Toggle active nav item + aria-current
    document.querySelectorAll('.nav-item').forEach(btn => {
        btn.classList.remove('active');
        btn.removeAttribute('aria-current');
    });
    if (btnEl) {
        btnEl.classList.add('active');
        btnEl.setAttribute('aria-current', 'page');
    }

    // 4. Auto close mobile drawer if open
    if (window.innerWidth < 1024) toggleMobileNav(false);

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

function toggleMobileNav(forceOpen) {
    const navContainer = document.getElementById('sidebar-nav');
    if (!navContainer) return;
    const isOpen = typeof forceOpen === 'boolean' ? forceOpen : navContainer.classList.contains('hidden');
    navContainer.classList.toggle('hidden', !isOpen);
    navContainer.classList.toggle('flex', isOpen);
    document.getElementById('mobile-nav-backdrop')?.classList.toggle('hidden', !isOpen);
    document.getElementById('mobile-menu-btn')?.setAttribute('aria-expanded', String(isOpen));
}

document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') toggleMobileNav(false);
});

// Initial Data Loader
