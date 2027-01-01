(function () {
    let logsPollingTimer = null;
    let logsText = '';
    let linesCache = [];

    function renderLogLines(items) {
        const box = document.getElementById('logs-lines');
        if (!box) return;
        box.innerHTML = items.map(line => '<div class="min-h-4">' + escapeHtml(line) + '</div>').join('');
    }

    function renderLogView() {
        const list = document.getElementById('logs-list');
        const pager = document.getElementById('logs-pager');
        if (!list || !window.UIFit) {
            renderLogLines(linesCache);
            return;
        }
        const auto = document.getElementById('logs-autoscroll')?.checked;
        window.UIFit.renderPaged({
            key: 'logs', items: linesCache, container: list, pager, rowMinHeight: 16, min: 1, max: 100,
            forcePage: auto ? linesCache.length : null,
            empty: () => renderLogLines(['(log kosong)']),
            render: ({ items }) => renderLogLines(items)
        });
    }

    async function loadLogs(force = false) {
        if (!force && activeTab !== 'logs') return;
        const level = document.getElementById('logs-level')?.value || 'all';
        const data = await apiGet('/api/logs?lines=400&level=' + encodeURIComponent(level));
        if (!data) return;
        linesCache = Array.isArray(data.lines) ? data.lines : [];
        logsText = linesCache.join('\n');
        renderLogView();
        const pathEl = document.getElementById('logs-path');
        if (pathEl) pathEl.textContent = data.path || '-';
        const sizeEl = document.getElementById('logs-size');
        if (sizeEl) sizeEl.textContent = formatBytes(data.size || 0);
        const countEl = document.getElementById('logs-count');
        if (countEl) countEl.textContent = linesCache.length + ' baris';
    }

    function startLogsPolling() {
        if (logsPollingTimer) return;
        loadLogs(true);
        logsPollingTimer = setInterval(() => loadLogs(), 2000);
    }

    function stopLogsPolling() {
        if (!logsPollingTimer) return;
        clearInterval(logsPollingTimer);
        logsPollingTimer = null;
    }

    function copyLogs() {
        if (!logsText) return;
        navigator.clipboard.writeText(logsText).then(() => showToast('Log disalin', 'success')).catch(() => showToast('Gagal menyalin log', 'error'));
    }

    window.loadLogs = loadLogs;
    window.startLogsPolling = startLogsPolling;
    window.stopLogsPolling = stopLogsPolling;
    window.copyLogs = copyLogs;
    window.LogsView = { loadLogs, startLogsPolling, stopLogsPolling, copyLogs, render: renderLogView };
})();
