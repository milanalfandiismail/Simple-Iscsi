async function loadWritebackFiles() {
    const data = await apiGet('/api/writeback/files');
    const tbody = document.getElementById('writeback-files-tbody');
    const list = document.getElementById('writeback-files-list');
    const pager = document.getElementById('writeback-files-pager');
    if (!tbody || !Array.isArray(data)) return;
    let totalPhysical = 0;
    data.forEach(file => { totalPhysical += Number(file.size || 0); });
    const empty = () => { tbody.innerHTML = '<tr><td colspan="2" class="py-6 px-3 text-center text-zinc-500 dark:text-zinc-400">Tidak ada file writeback</td></tr>'; };
    const renderRows = (items) => items.map(file => '<tr class="hover:bg-zinc-50/80 dark:hover:bg-zinc-900/50 transition-colors">'
        + '<td class="py-1.5 px-2 font-mono text-zinc-800 dark:text-zinc-200 break-all">' + escapeHtml(file.name || '-') + '</td>'
        + '<td class="py-1.5 px-2 font-mono text-zinc-700 dark:text-zinc-300">' + formatBytes(Number(file.size || 0)) + '</td>'
        + '</tr>').join('');
    if (window.UIFit && list) {
        window.UIFit.renderPaged({
            key: 'writeback-files', items: data, container: list, pager, rowMinHeight: 34, max: 30, empty,
            render: ({ items }) => {
                tbody.innerHTML = renderRows(items);
                window.UIFit.watchTables(list);
            }
        });
    } else {
        tbody.innerHTML = data.length ? renderRows(data) : '';
        if (!data.length) empty();
    }
    const physEl = document.getElementById('wb-files-physical');
    if (physEl) physEl.textContent = formatBytes(totalPhysical);
}
