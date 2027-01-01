let pxeComboPanel = null;
let pxeComboInput = null;
let pxeComboItems = [];
let pxeComboIndex = -1;

function closePxeCombo() {
    if (pxeComboPanel) pxeComboPanel.remove();
    pxeComboPanel = null;
    pxeComboInput = null;
    pxeComboItems = [];
    pxeComboIndex = -1;
}

function renderPxeCombo() {
    if (!pxeComboPanel || !pxeComboInput) return;
    const term = pxeComboInput.value.trim().toLowerCase();
    pxeComboItems = (tftpFoldersCache || []).filter(f => !term || String(f).toLowerCase().includes(term));
    if (pxeComboIndex >= pxeComboItems.length) pxeComboIndex = pxeComboItems.length - 1;
    pxeComboPanel.innerHTML = pxeComboItems.length
        ? pxeComboItems.map((f, i) => '<div data-pxe-idx="' + i + '" class="px-3 py-1.5 text-[12px] cursor-pointer ' + (i === pxeComboIndex ? 'bg-zinc-100 dark:bg-zinc-800' : 'hover:bg-zinc-100 dark:hover:bg-zinc-800') + '">' + escapeHtml(f) + '</div>').join('')
        : '<div class="px-3 py-1.5 text-[10px] text-zinc-500 dark:text-zinc-400">Tidak ada folder cocok. Nilai manual tetap dipakai.</div>';
}

function openPxeCombo(input) {
    if (!input) return;
    if (pxeComboPanel && pxeComboInput === input) { renderPxeCombo(); return; }
    closePxeCombo();
    pxeComboInput = input;
    pxeComboPanel = document.createElement('div');
    pxeComboPanel.className = 'fixed z-[100] max-h-56 overflow-auto rounded-md border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-900 shadow-lg py-1';
    pxeComboPanel.style.zIndex = '10000';
    const r = input.getBoundingClientRect();
    pxeComboPanel.style.left = r.left + 'px';
    pxeComboPanel.style.top = (r.bottom + 4) + 'px';
    pxeComboPanel.style.width = r.width + 'px';
    document.body.appendChild(pxeComboPanel);
    pxeComboPanel.addEventListener('mousedown', (e) => {
        const row = e.target.closest('[data-pxe-idx]');
        if (!row || !pxeComboInput) return;
        e.preventDefault();
        const val = pxeComboItems[Number(row.getAttribute('data-pxe-idx'))];
        if (val !== undefined) {
            pxeComboInput.value = val;
            pxeComboInput.dispatchEvent(new Event('input', { bubbles: true }));
        }
        closePxeCombo();
    });
    renderPxeCombo();
}

function attachPxeCombo(input) {
    if (!input || input.dataset.pxeCombo === '1') return;
    input.dataset.pxeCombo = '1';
    input.removeAttribute('list');
    input.addEventListener('focus', () => openPxeCombo(input));
    input.addEventListener('click', () => openPxeCombo(input));
    input.addEventListener('input', () => {
        if (pxeComboInput !== input) openPxeCombo(input);
        else { pxeComboIndex = -1; renderPxeCombo(); }
    });
    input.addEventListener('keydown', (e) => {
        if (!pxeComboPanel || pxeComboInput !== input) return;
        if (e.key === 'ArrowDown') {
            e.preventDefault();
            if (pxeComboItems.length) { pxeComboIndex = (pxeComboIndex + 1) % pxeComboItems.length; renderPxeCombo(); }
        } else if (e.key === 'ArrowUp') {
            e.preventDefault();
            if (pxeComboItems.length) { pxeComboIndex = pxeComboIndex <= 0 ? pxeComboItems.length - 1 : pxeComboIndex - 1; renderPxeCombo(); }
        } else if (e.key === 'Enter') {
            if (pxeComboIndex >= 0 && pxeComboItems[pxeComboIndex] !== undefined) {
                e.preventDefault();
                input.value = pxeComboItems[pxeComboIndex];
                input.dispatchEvent(new Event('input', { bubbles: true }));
                closePxeCombo();
            }
        } else if (e.key === 'Escape') {
            e.preventDefault();
            closePxeCombo();
        }
    });
}

function initPxeCombos() {
    attachPxeCombo(document.getElementById('set-pxe-default'));
    attachPxeCombo(document.getElementById('client-pxe'));
}

document.addEventListener('mousedown', (e) => {
    if (!pxeComboPanel) return;
    if (pxeComboPanel.contains(e.target) || e.target === pxeComboInput) return;
    closePxeCombo();
});
window.addEventListener('resize', closePxeCombo);
window.addEventListener('scroll', (e) => {
    if (pxeComboPanel && !pxeComboPanel.contains(e.target)) closePxeCombo();
}, true);

async function loadTftpFolders() {
    const folders = await apiGet('/api/system/tftp_folders');
    const tbody = document.getElementById('tftp-folders-tbody');
    tftpFoldersCache = Array.isArray(folders) ? folders : [];

    const rootInfo = await apiGet('/api/system/tftp_root');
    const hint = document.getElementById('tftp-folder-hint');
    if (hint) {
        if (!rootInfo || !rootInfo.absolute) {
            hint.textContent = 'TFTP root belum diatur. Edit config.toml [dhcp] tftp_dir.';
        } else if (!rootInfo.exists) {
            hint.textContent = 'Folder TFTP root belum ada: ' + rootInfo.absolute;
        } else {
            hint.textContent = 'Folder harus di dalam TFTP root: ' + rootInfo.absolute + ' (contoh: ' + rootInfo.absolute + '\\sb-custom)';
        }
    }

    if (!tbody) return;
    const list = document.getElementById('tftp-folders-list');
    const pager = document.getElementById('tftp-folders-pager');
    const renderRow = (f) => {
        const row = document.createElement('tr');
        row.className = 'hover:bg-zinc-50/80 dark:hover:bg-zinc-900/50 border-b border-zinc-100 dark:border-zinc-800/80';
        row.innerHTML = '<td class="py-1.5 px-2 font-mono text-[12px] font-medium text-zinc-900 dark:text-zinc-100 break-all">' + escapeHtml(f) + '</td>'
            + '<td class="py-1.5 px-2 text-right"><button type="button" data-tftp-delete class="btn-danger px-2 py-1 text-[12px] font-medium cursor-pointer">Hapus</button></td>';
        row.querySelector('[data-tftp-delete]').addEventListener('click', () => deleteTftpFolderAction(f));
        return row;
    };
    const empty = () => {
        tbody.innerHTML = '<tr><td colspan="2" class="py-6 px-4 text-center text-zinc-500 dark:text-zinc-400 text-[12px]">Belum ada folder bootloader kustom.</td></tr>';
    };
    if (window.UIFit && list) {
        window.UIFit.renderPaged({
            key: 'tftp-folders', items: tftpFoldersCache, container: list, pager, rowMinHeight: 34, max: 30, empty,
            render: ({ items }) => {
                tbody.innerHTML = '';
                items.forEach(f => tbody.appendChild(renderRow(f)));
                window.UIFit.watchTables(list);
            }
        });
    } else {
        tbody.innerHTML = '';
        if (tftpFoldersCache.length) tftpFoldersCache.forEach(f => tbody.appendChild(renderRow(f)));
        else empty();
    }
}

async function pickTftpFolderAction() {
    showToast('Pilih folder di dialog Windows yang terbuka', 'info');
    const res = await apiPost('/api/system/tftp_folders/pick', {}, 0);
    if (!res || !res.name) return;
    const created = await apiPost('/api/system/tftp_folders/create', { name: res.name });
    if (created && created.success) {
        showToast('Folder TFTP ditambahkan', 'success');
        loadTftpFolders();
    } else {
        showToast((created && created.error) ? created.error : 'Gagal menambahkan folder TFTP', 'error');
    }
}

function deleteTftpFolderAction(folderName) {
    showConfirmModal('Hapus Folder TFTP', `Yakin ingin menghapus folder TFTP '${folderName}'?`, async () => {
        const res = await apiPost('/api/system/tftp_folders/delete', { name: folderName });
        if (res && res.status === 'ok') {
            showToast(`Folder TFTP '${folderName}' berhasil dihapus`, 'success');
            loadTftpFolders();
        } else {
            showToast('Gagal menghapus folder TFTP', 'error');
        }
    });
}

// Context Menu Handlers
