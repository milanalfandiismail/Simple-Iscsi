function renderVhdTable() {
    const tbody = document.getElementById('vhds-tbody');
    const list = document.getElementById('vhds-list');
    const pager = document.getElementById('vhds-pager');
    if (!tbody) return;
    const entries = (configObj && configObj.image_manager) ? Object.entries(configObj.image_manager) : [];
    const empty = () => {
        tbody.innerHTML = `<tr><td colspan="3" class="py-6 px-4 text-center"><div class="flex flex-col items-center gap-1"><h3 class="font-semibold text-[13px] text-zinc-900 dark:text-zinc-100">Belum Ada VHD</h3><p class="text-zinc-500 dark:text-zinc-400 text-[12px]">Daftarkan file VHD Windows yang akan di-boot oleh klien Anda.</p></div></td></tr>`;
    };
    if (!window.UIFit || !list) {
        if (entries.length === 0) { empty(); return; }
        tbody.innerHTML = entries.map(([key, path]) => {
            const safeKey = key.replace(/'/g, "\\'");
            return `<tr><td class="py-1.5 px-2 min-w-0"><div class="font-mono text-[12px] font-semibold text-zinc-900 dark:text-zinc-100">${escapeHtml(key)}</div><div class="text-[11px] font-mono text-zinc-500 dark:text-zinc-400 break-words">${escapeHtml(path)}</div></td><td class="py-1.5 px-2 min-w-0"><div class="text-[12px] font-medium" id="snapshots-count-${escapeHtml(key)}">Loading...</div><div class="text-[11px] text-zinc-400">Auto Snapshot Ready</div></td><td class="py-1.5 px-2"><div class="flex flex-wrap items-center gap-1 justify-end"><button class="btn-secondary px-2 py-1 text-[12px] font-medium cursor-pointer" onclick="openVhdCrudModal('${safeKey}')">Edit</button><button class="btn-primary px-2 py-1 text-[12px] font-medium cursor-pointer" onclick="showVhdSnapshots('${safeKey}')">Snapshots</button><button class="btn-danger px-2 py-1 text-[12px] font-medium cursor-pointer" onclick="deleteVhdMapping('${safeKey}')">Hapus</button></div></td></tr>`;
        }).join('');
        entries.forEach(([key]) => fetchSnapshotsCount(key));
        return;
    }
    window.UIFit.renderPaged({
        key: 'vhds',
        items: entries,
        container: list,
        pager,
        rowMinHeight: 34,
        max: 30,
        empty,
        render: ({ items }) => {
            tbody.innerHTML = items.map(([key, path]) => {
                const safeKey = key.replace(/'/g, "\\'");
                return `<tr class="hover:bg-zinc-50/80 dark:hover:bg-zinc-900/50 transition-colors border-b border-zinc-100 dark:border-zinc-800/80">
                    <td class="py-1.5 px-2 min-w-0"><div class="font-mono text-[12px] font-semibold text-zinc-900 dark:text-zinc-100">${escapeHtml(key)}</div><div class="text-[11px] font-mono text-zinc-500 dark:text-zinc-400 break-words">${escapeHtml(path)}</div></td>
                    <td class="py-1.5 px-2 min-w-0"><div class="text-[12px] font-medium text-zinc-800 dark:text-zinc-200" id="snapshots-count-${escapeHtml(key)}">Loading...</div><div class="text-[11px] text-zinc-400 dark:text-zinc-500">Auto Snapshot Ready</div></td>
                    <td class="py-1.5 px-2"><div class="flex flex-wrap items-center gap-1 justify-end"><button class="btn-secondary px-2 py-1 text-[12px] font-medium cursor-pointer" onclick="openVhdCrudModal('${safeKey}')">Edit</button><button class="btn-primary px-2 py-1 text-[12px] font-medium cursor-pointer" onclick="showVhdSnapshots('${safeKey}')">Snapshots</button><button class="btn-danger px-2 py-1 text-[12px] font-medium cursor-pointer" onclick="deleteVhdMapping('${safeKey}')">Hapus</button></div></td>
                </tr>`;
            }).join('');
            items.forEach(([key]) => fetchSnapshotsCount(key));
            window.UIFit.watchTables(list);
        }
    });
}

function getImageCacheTargetMap() {
    const map = {};
    const targets = (configObj && configObj.image_cache && configObj.image_cache.targets) || [];
    targets.forEach(t => { if (t && t.image !== undefined) map[String(t.image)] = Number(t.read_mb) || 0; });
    return map;
}

function renderImageCacheSettings() {
    const tbody = document.getElementById('image-cache-rows');
    const list = document.getElementById('image-cache-list');
    const pager = document.getElementById('image-cache-pager');
    if (!tbody) return;
    const maxEl = document.getElementById('image-cache-max-mb');
    if (maxEl) maxEl.value = (configObj && configObj.image_cache && configObj.image_cache.max_total_mb) || 0;
    const images = Object.keys((configObj && configObj.image_manager) || {});
    const targets = getImageCacheTargetMap();
    const values = {};
    document.querySelectorAll('[data-image-cache-key]').forEach(input => {
        values[input.getAttribute('data-image-cache-key')] = input.value;
    });
    const empty = () => { tbody.innerHTML = '<tr><td colspan="3" class="py-6 px-4 text-center text-zinc-500 dark:text-zinc-400 text-[12px]">Belum ada image VHD.</td></tr>'; };
    const renderRows = (keys) => keys.map(key => `<tr class="hover:bg-zinc-50/80 dark:hover:bg-zinc-900/50 transition-colors">
        <td class="py-1.5 px-2 font-mono text-[12px] font-semibold text-zinc-900 dark:text-zinc-100 break-words">${escapeHtml(key)}</td>
        <td class="py-1.5 px-2"><input type="number" min="0" step="1" value="${values[key] !== undefined ? escapeHtml(values[key]) : (targets[key] || 0)}" data-image-cache-key="${escapeHtml(key)}" class="w-24 max-w-full rounded-md border border-zinc-300 dark:border-zinc-700 bg-white dark:bg-zinc-900 px-2 py-1 text-[12px]"></td>
        <td class="py-1.5 px-2 text-[12px] text-zinc-600 dark:text-zinc-300" data-image-cache-stat="${escapeHtml(key)}">-</td>
    </tr>`).join('');
    if (!window.UIFit || !list) {
        tbody.innerHTML = images.length ? renderRows(images) : '';
        if (!images.length) empty();
        updateImageCacheStats();
        return;
    }
    window.UIFit.renderPaged({
        key: 'image-cache',
        items: images,
        container: list,
        pager,
        rowMinHeight: 34,
        max: 30,
        empty,
        render: ({ items }) => {
            tbody.innerHTML = renderRows(items);
            updateImageCacheStats();
            window.UIFit.watchTables(list);
        }
    });
}

function updateImageCacheStats() {
    const rows = document.querySelectorAll('[data-image-cache-stat]');
    if (!rows.length) return;
    const caches = (stats && stats.image_caches) || {};
    rows.forEach(el => {
        const key = el.getAttribute('data-image-cache-stat');
        const c = caches[key];
        if (!c) { el.textContent = 'Belum ada cache aktif'; return; }
        el.textContent = `${formatBytes(c.used_bytes || 0)} / ${formatBytes(c.capacity_bytes || 0)} · hit ${c.hits || 0} · miss ${c.misses || 0} · evict ${c.evictions || 0}`;
    });
}

async function saveImageCacheSettings() {
    if (!configObj) await loadConfigJson();
    if (!configObj) { showToast('Konfigurasi belum siap', 'error'); return; }
    const maxEl = document.getElementById('image-cache-max-mb');
    const maxTotal = Math.max(0, parseInt((maxEl && maxEl.value) || '0', 10) || 0);
    const targets = [];
    document.querySelectorAll('[data-image-cache-key]').forEach(input => {
        const key = input.getAttribute('data-image-cache-key');
        const readMb = Math.max(0, parseInt(input.value || '0', 10) || 0);
        if (readMb > 0) targets.push({ image: key, read_mb: readMb });
    });
    configObj.image_cache = { max_total_mb: maxTotal, targets };
    const ok = await saveConfigJsonFull();
    if (ok) {
        showToast('Konfigurasi image cache berhasil disimpan', 'success');
        await loadConfigJson();
    } else {
        showToast('Gagal menyimpan image cache (cek total MB)', 'error');
    }
}

