function openListModal(title, subtitle, html) {
    const modal = document.getElementById('list-modal');
    if (!modal) return;
    document.getElementById('list-modal-title').textContent = title;
    document.getElementById('list-modal-subtitle').textContent = subtitle || '';
    document.getElementById('list-modal-body').innerHTML = html;
    modal.style.display = 'flex';
}

function closeListModal() {
    const modal = document.getElementById('list-modal');
    if (modal) modal.style.display = 'none';
}

function simpleListTable(headers, rows) {
    return '<div class="overflow-x-hidden rounded-md border border-zinc-200 dark:border-zinc-800"><table class="w-full table-fixed text-left text-[12px]"><thead class="bg-zinc-50 dark:bg-zinc-900/90 border-b border-zinc-200 dark:border-zinc-800"><tr>'
        + headers.map(h => '<th class="py-2 px-3 text-[12px] font-medium uppercase tracking-wider text-zinc-500 dark:text-zinc-400">' + h + '</th>').join('')
        + '</tr></thead><tbody class="divide-y divide-zinc-100 dark:divide-zinc-800/80">'
        + (rows.length ? rows.join('') : '<tr><td colspan="' + headers.length + '" class="py-8 px-4 text-center text-zinc-500 dark:text-zinc-400">Tidak ada data.</td></tr>')
        + '</tbody></table></div>';
}

function openDashboardClientsList() {
    const all = getMergedDashboardClients();
    const rows = all.map(c => {
        const s = activeSessionsMap.get(c.ip) || { active: false };
        return '<tr><td class="py-2 px-3 min-w-0"><div class="font-medium text-zinc-900 dark:text-zinc-100 break-words">' + escapeHtml(c.hostname || c.ip) + '</div><div class="text-[10px] font-mono text-zinc-500">' + escapeHtml(c.ip) + '</div></td>'
            + '<td class="py-2 px-3 text-[12px] font-mono text-zinc-500 break-words">' + escapeHtml(c.image_manager || 'Gamedisk') + '</td>'
            + '<td class="py-2 px-3 text-[12px]">' + (s.active ? 'Online' : 'Offline') + '</td></tr>';
    });
    openListModal('Semua Klien', all.length + ' klien terdaftar', simpleListTable(['Klien', 'Image', 'Status'], rows));
}

function openVhdListModal() {
    const entries = Object.entries((configObj && configObj.image_manager) || {});
    const rows = entries.map(([key, path]) => {
        const safeKey = String(key).replace(/'/g, "\\'");
        return '<tr><td class="py-2 px-3 min-w-0"><div class="font-mono text-[12px] font-semibold text-zinc-900 dark:text-zinc-100 break-words">' + escapeHtml(key) + '</div><div class="text-[10px] font-mono text-zinc-500 break-words">' + escapeHtml(path) + '</div></td>'
            + '<td class="py-2 px-3"><div class="flex flex-wrap items-center justify-end gap-1.5"><button type="button" class="btn-secondary inline-flex items-center justify-center px-2.5 py-1.5 text-[12px] font-medium whitespace-nowrap cursor-pointer" onclick="openVhdCrudModal(\'' + safeKey + '\')">Edit</button><button type="button" class="btn-primary inline-flex items-center justify-center px-2.5 py-1.5 text-[12px] font-medium whitespace-nowrap cursor-pointer" onclick="showVhdSnapshots(\'' + safeKey + '\')">Snapshots</button><button type="button" class="btn-danger inline-flex items-center justify-center px-2.5 py-1.5 text-[12px] font-medium whitespace-nowrap cursor-pointer" onclick="deleteVhdMapping(\'' + safeKey + '\')">Hapus</button></div></td></tr>';
    });
    openListModal('Semua VHD Mapping', entries.length + ' mapping', simpleListTable(['Image & Path', 'Aksi'], rows));
}

function openTftpListModal() {
    const rows = (tftpFoldersCache || []).map(f => '<tr><td class="py-2 px-3 font-mono text-[12px] text-zinc-900 dark:text-zinc-100 break-words">' + escapeHtml(f) + '</td><td class="py-2 px-3 text-right"><button class="btn-danger px-2 py-1 text-[12px] font-medium cursor-pointer" onclick="deleteTftpFolderAction(\'' + String(f).replace(/'/g, "\\'") + '\')">Hapus</button></td></tr>');
    openListModal('Semua Folder TFTP', (tftpFoldersCache || []).length + ' folder', simpleListTable(['Nama Folder', 'Aksi'], rows));
}

// Client CRUD Handlers
