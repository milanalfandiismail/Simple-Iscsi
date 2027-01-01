function renderVhdTable() {
    const tbody = document.getElementById('vhds-tbody');
    if (!configObj || !configObj.image_manager || Object.keys(configObj.image_manager).length === 0) {
        tbody.innerHTML = `<tr><td colspan="3" class="py-12 px-6 text-center">
            <div class="flex flex-col items-center justify-center text-center gap-2">
                <h3 class="font-semibold text-[14px] text-zinc-900 dark:text-zinc-100 tracking-tight">Belum Ada VHD</h3>
                <p class="text-zinc-500 dark:text-zinc-400 text-[12px] max-w-sm">Daftarkan file VHD Windows yang akan di-boot oleh klien Anda.</p>
            </div>
        </td></tr>`;
        return;
    }

    tbody.innerHTML = '';
    Object.entries(configObj.image_manager).slice(0, 5).forEach(([key, path]) => {
        const row = document.createElement('tr');
        row.className = "hover:bg-zinc-50/80 dark:hover:bg-zinc-900/50 transition-colors border-b border-zinc-100 dark:border-zinc-800/80";
        const safeKey = key.replace(/'/g, "\\'");
        row.innerHTML = `
            <td class="py-2.5 px-3 sm:py-3 sm:px-3.5 min-w-0">
                <div class="flex items-center gap-2">

                    <span class="font-mono text-[12px] font-semibold text-zinc-900 dark:text-zinc-100">${key}</span>
                </div>
                <div class="text-[10px] font-mono text-zinc-500 dark:text-zinc-400 max-w-full mt-0.5 break-words" title="${path}">${path}</div>
            </td>
            <td class="py-2.5 px-3 sm:py-3 sm:px-3.5 min-w-0">
                <div class="text-[12px] font-medium text-zinc-800 dark:text-zinc-200" id="snapshots-count-${key}">Loading...</div>
                <div class="text-[10px] text-zinc-400 dark:text-zinc-500 mt-0.5">Auto Snapshot Ready</div>
            </td>
            <td class="py-2.5 px-2.5 sm:py-3 sm:px-3.5 text-right">
                <div class="inline-flex items-center gap-1.5 justify-end flex-nowrap">
                    <button class="btn-secondary inline-flex items-center justify-center px-2 sm:px-2.5 py-1 text-[12px] font-medium shrink-0 whitespace-nowrap cursor-pointer" onclick="openVhdCrudModal('${safeKey}')">Edit</button>
                    <button class="btn-primary inline-flex items-center justify-center px-2 sm:px-2.5 py-1 text-[12px] font-medium shadow-2xs shrink-0 whitespace-nowrap cursor-pointer" onclick="showVhdSnapshots('${safeKey}')">Snapshots</button>
                    <button class="btn-danger px-2 py-1 text-[12px] font-medium shrink-0 whitespace-nowrap cursor-pointer" onclick="deleteVhdMapping('${safeKey}')">Hapus</button>
                </div>
            </td>
        `;
        tbody.appendChild(row);

        fetchSnapshotsCount(key);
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
    if (!tbody) return;
    const maxEl = document.getElementById('image-cache-max-mb');
    if (maxEl) maxEl.value = (configObj && configObj.image_cache && configObj.image_cache.max_total_mb) || 0;
    const images = Object.keys((configObj && configObj.image_manager) || {});
    if (images.length === 0) {
        tbody.innerHTML = '<tr><td colspan="3" class="py-6 px-4 text-center text-zinc-500 dark:text-zinc-400">Belum ada image VHD.</td></tr>';
        return;
    }
    const targets = getImageCacheTargetMap();
    tbody.innerHTML = images.map(key => `
        <tr class="hover:bg-zinc-50/80 dark:hover:bg-zinc-900/50 transition-colors">
            <td class="py-2 px-3 font-mono text-[12px] font-semibold text-zinc-900 dark:text-zinc-100">${escapeHtml(key)}</td>
            <td class="py-2 px-3">
                <input type="number" min="0" step="1" value="${targets[key] || 0}" data-image-cache-key="${escapeHtml(key)}" class="w-24 rounded-md border border-zinc-300 dark:border-zinc-700 bg-white dark:bg-zinc-900 px-2 py-1 text-[12px]">
            </td>
            <td class="py-2 px-3 text-[12px] text-zinc-600 dark:text-zinc-300" data-image-cache-stat="${escapeHtml(key)}">-</td>
        </tr>
    `).join('');
    updateImageCacheStats();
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

