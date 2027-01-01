let mergePollingTimer = null;

function showMergeModal(targetInfo = 'Base OS Image') {
    const modal = document.getElementById('modal-superclient-merge');
    if (!modal) return;

    const iconEl = document.getElementById('merge-modal-icon');
    const badgeEl = document.getElementById('merge-modal-status-badge');
    const targetInfoEl = document.getElementById('merge-modal-target-info');
    const pctEl = document.getElementById('merge-modal-pct');
    const barEl = document.getElementById('merge-modal-bar');
    const blocksEl = document.getElementById('merge-modal-blocks');
    const sizeEl = document.getElementById('merge-modal-size');
    const msgEl = document.getElementById('merge-modal-msg');
    const safetyNotice = document.getElementById('merge-modal-safety-notice');
    const successBox = document.getElementById('merge-modal-success-box');
    const errorBox = document.getElementById('merge-modal-error-box');
    const actionBtn = document.getElementById('merge-modal-action-btn');
    const btnText = document.getElementById('merge-modal-btn-text');
    const spinner = document.getElementById('merge-modal-spinner');

    if (iconEl) {
        iconEl.textContent = '';
        iconEl.className = 'animate-pulse text-amber-500';
    }
    if (badgeEl) {
        badgeEl.textContent = 'Sedang Berjalan';
        badgeEl.className = 'px-2 py-0.5 text-[12px] font-semibold rounded-full bg-amber-50 dark:bg-amber-950/60 text-amber-600 dark:text-amber-400 border border-amber-200 dark:border-amber-800 shrink-0';
    }
    if (targetInfoEl) targetInfoEl.textContent = `Target: ${targetInfo}`;
    if (pctEl) pctEl.textContent = '0%';
    if (barEl) barEl.style.width = '0%';
    if (blocksEl) blocksEl.textContent = 'Blok: 0 / 0';
    if (sizeEl) sizeEl.textContent = '0 MB / 0 MB';
    if (msgEl) msgEl.textContent = 'Mempersiapkan snapshot & backup metadata...';

    if (safetyNotice) safetyNotice.classList.remove('hidden');
    if (successBox) successBox.classList.add('hidden');
    if (errorBox) errorBox.classList.add('hidden');

    if (actionBtn) {
        actionBtn.disabled = true;
        actionBtn.className = 'w-full py-2.5 px-4 rounded-lg bg-zinc-200 dark:bg-zinc-800 text-zinc-400 dark:text-zinc-500 text-[12px] font-semibold cursor-not-allowed flex items-center justify-center gap-2 transition-all';
        actionBtn.onclick = null;
    }
    if (spinner) spinner.classList.remove('hidden');
    if (btnText) btnText.textContent = 'Sedang Menggabungkan VHD...';

    modal.style.display = 'flex';
    if (window.ModalTabs) window.ModalTabs.reset(modal);
}

function updateMergeModal(pct, currentBlock, totalBlocks, msg) {
    const pctEl = document.getElementById('merge-modal-pct');
    const barEl = document.getElementById('merge-modal-bar');
    const blocksEl = document.getElementById('merge-modal-blocks');
    const sizeEl = document.getElementById('merge-modal-size');
    const msgEl = document.getElementById('merge-modal-msg');

    const pctNum = Math.min(100, Math.max(0, parseInt(pct, 10) || 0));
    if (pctEl) pctEl.textContent = `${pctNum}%`;
    if (barEl) barEl.style.width = `${pctNum}%`;

    const curB = currentBlock || 0;
    const totB = totalBlocks || 0;
    if (blocksEl) blocksEl.textContent = `Blok: ${curB.toLocaleString()} / ${totB.toLocaleString()}`;

    // Dynamic VHD blocks are 2MB each
    const curMb = (curB * 2).toFixed(1);
    const totMb = (totB * 2).toFixed(1);
    if (sizeEl) sizeEl.textContent = `${curMb} MB / ${totMb} MB`;

    if (msgEl && msg) msgEl.textContent = msg;
}

function setMergeModalSuccess(msg) {
    updateMergeModal(100, 0, 0, msg || 'Commit Super Client selesai. Perubahan berhasil digabungkan.');

    const iconEl = document.getElementById('merge-modal-icon');
    const badgeEl = document.getElementById('merge-modal-status-badge');
    const safetyNotice = document.getElementById('merge-modal-safety-notice');
    const successBox = document.getElementById('merge-modal-success-box');
    const errorBox = document.getElementById('merge-modal-error-box');
    const actionBtn = document.getElementById('merge-modal-action-btn');
    const btnText = document.getElementById('merge-modal-btn-text');
    const spinner = document.getElementById('merge-modal-spinner');

    if (iconEl) {
        iconEl.textContent = '';
        iconEl.className = 'text-emerald-500 text-[14px]';
    }
    if (badgeEl) {
        badgeEl.textContent = 'Selesai 100%';
        badgeEl.className = 'px-2 py-0.5 text-[12px] font-semibold rounded-full bg-emerald-50 dark:bg-emerald-950/60 text-emerald-600 dark:text-emerald-400 border border-emerald-200 dark:border-emerald-800 shrink-0';
    }

    if (safetyNotice) safetyNotice.classList.add('hidden');
    if (errorBox) errorBox.classList.add('hidden');
    if (successBox) successBox.classList.remove('hidden');

    if (spinner) spinner.classList.add('hidden');
    if (btnText) btnText.textContent = 'Selesai & Tutup';

    if (actionBtn) {
        actionBtn.disabled = false;
        actionBtn.className = 'w-full py-2.5 px-4 rounded-lg bg-emerald-600 hover:bg-emerald-500 active:bg-emerald-700 text-white text-[12px] font-semibold shadow-md transition-all cursor-pointer flex items-center justify-center gap-2';
        actionBtn.onclick = closeMergeModal;
    }
}

function setMergeModalError(errMsg) {
    const iconEl = document.getElementById('merge-modal-icon');
    const badgeEl = document.getElementById('merge-modal-status-badge');
    const safetyNotice = document.getElementById('merge-modal-safety-notice');
    const errorBox = document.getElementById('merge-modal-error-box');
    const errorMsgEl = document.getElementById('merge-modal-error-msg');
    const actionBtn = document.getElementById('merge-modal-action-btn');
    const btnText = document.getElementById('merge-modal-btn-text');
    const spinner = document.getElementById('merge-modal-spinner');

    if (iconEl) {
        iconEl.textContent = '';
        iconEl.className = 'text-rose-500 text-[14px]';
    }
    if (badgeEl) {
        badgeEl.textContent = 'Gagal';
        badgeEl.className = 'px-2 py-0.5 text-[12px] font-semibold rounded-full bg-rose-50 dark:bg-rose-950/60 text-rose-600 dark:text-rose-400 border border-rose-200 dark:border-rose-800 shrink-0';
    }

    if (safetyNotice) safetyNotice.classList.add('hidden');
    if (errorBox) errorBox.classList.remove('hidden');
    if (errorMsgEl) errorMsgEl.textContent = errMsg || 'Terjadi kesalahan internal saat menggabungkan differencing VHD';

    if (spinner) spinner.classList.add('hidden');
    if (btnText) btnText.textContent = 'Tutup (Error)';

    if (actionBtn) {
        actionBtn.disabled = false;
        actionBtn.className = 'w-full py-2.5 px-4 rounded-lg bg-rose-600 hover:bg-rose-500 text-white text-[12px] font-semibold shadow-md transition-all cursor-pointer flex items-center justify-center gap-2';
        actionBtn.onclick = closeMergeModal;
    }
}

function closeMergeModal() {
    const modal = document.getElementById('modal-superclient-merge');
    if (modal) modal.style.display = 'none';
}

function startMergeProgressPolling(targetInfo = 'Base OS Image') {
    if (mergePollingTimer) {
        clearInterval(mergePollingTimer);
        mergePollingTimer = null;
    }

    showMergeModal(targetInfo);

    mergePollingTimer = setInterval(async () => {
        const data = await apiGet('/api/vhd/merge_status');
        if (!data) return;

        if (data.is_merging) {
            updateMergeModal(data.progress || 0, data.current_block || 0, data.total_blocks || 0, data.message || 'Menggabungkan differencing VHD...');
        } else {
            // Selesai atau Error
            clearInterval(mergePollingTimer);
            mergePollingTimer = null;

            if (data.error) {
                setMergeModalError(data.error);
                showToast(`Gagal merge VHD Super Client: ${data.error}`, 'error');
            } else {
                setMergeModalSuccess(data.message || 'Commit Super Client berhasil! Master VHD telah diperbarui.');
                showToast('Commit Super Client berhasil! Master VHD telah diperbarui.', 'success');

                // Pastikan status config & tabel di-refresh secara penuh
                if (!configObj) configObj = {};
                if (!configObj.windows) configObj.windows = {};
                configObj.windows.super_client_ip = '';
                configObj.windows.super_client_action = '';
                renderedDashboardIps = [];
                await loadConfigJson();
                await loadClientsJson();
                renderClientsManagerTable();
                renderDashboardClientsTable();
                renderVhdTable();
            }
        }
    }, 600);
}

async function checkInitialMergeStatus() {
    const data = await apiGet('/api/vhd/merge_status');
    if (data && data.is_merging) {
        startMergeProgressPolling(data.image_key || 'Base OS');
    }
}

