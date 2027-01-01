// App Lifecycle Initializer
document.addEventListener('DOMContentLoaded', async () => {
    initTheme();
    initContextMenus();
    initClientTableEvents();
    initClientPreferences();
    initPxeCombos();

    // Initial Data Sequence
    await loadInitialData();
    if (window.UIFit) window.UIFit.watchTables(document);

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
    const desktopBtn = document.getElementById('theme-toggle-btn');
    const mobileBtn = document.getElementById('theme-toggle-btn-mobile');
    const btns = [desktopBtn, mobileBtn].filter(Boolean);
    if (!btns.length) return;

    const applyTheme = (theme) => {
        const dark = theme === 'dark';
        document.documentElement.classList.toggle('dark', dark);
        document.body.classList.toggle('dark', dark);
        if (desktopBtn) desktopBtn.textContent = dark ? 'Mode Terang' : 'Mode Gelap';
        if (mobileBtn) mobileBtn.setAttribute('aria-label', dark ? 'Ganti ke mode terang' : 'Ganti ke mode gelap');
    };

    const savedTheme = localStorage.getItem('theme') || 'light';
    applyTheme(savedTheme);

    btns.forEach((btn) => {
        btn.addEventListener('click', () => {
            const nextTheme = document.documentElement.classList.contains('dark') ? 'light' : 'dark';
            localStorage.setItem('theme', nextTheme);
            applyTheme(nextTheme);
        });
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
        if (window.UIFit) window.UIFit.watchTables(activePanel);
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
    closeMobileNav();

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

function closeMobileNav() {
    const navContainer = document.getElementById('sidebar-nav');
    const overlay = document.getElementById('mobile-nav-overlay');
    const btn = document.getElementById('mobile-menu-btn');
    if (navContainer) navContainer.classList.add('hidden');
    if (overlay) overlay.classList.add('hidden');
    if (btn) btn.setAttribute('aria-expanded', 'false');
}

function toggleMobileNav() {
    const navContainer = document.getElementById('sidebar-nav');
    const overlay = document.getElementById('mobile-nav-overlay');
    const btn = document.getElementById('mobile-menu-btn');
    if (!navContainer) return;
    const willOpen = navContainer.classList.contains('hidden');
    navContainer.classList.toggle('hidden', !willOpen);
    if (overlay) overlay.classList.toggle('hidden', !willOpen);
    if (btn) btn.setAttribute('aria-expanded', willOpen ? 'true' : 'false');
}

window.addEventListener('resize', () => {
    if (window.innerWidth >= 1024) closeMobileNav();
});

// Initial Data Loader
