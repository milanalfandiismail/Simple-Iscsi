let lastConfigSaveResponse = null;

async function finishConfigSave(success, label) {
    if (success) {
        await refreshServiceStatus();
        const services = lastConfigSaveResponse?.services || {};
        const failed = ['dhcp', 'tftp', 'ccboot_cmd'].filter(s => services[s] === 'Error');
        if (failed.length) {
            showToast(`${label} tersimpan, tetapi layanan error: ${failed.join(', ').toUpperCase()}`, 'warning');
        } else {
            showToast(`${label} berhasil disimpan`, 'success');
        }
        await loadConfigJson();
    } else {
        showToast(`Gagal menyimpan ${label}`, 'error');
    }
    return success;
}

async function saveConfigJsonFull() {
    if (configObj && configObj.writeback) {
        delete configObj.writeback.max_cache_per_client_gb;
    }
    const res = await apiPost('/api/config/json', configObj, 15000);
    lastConfigSaveResponse = res;
    return res && res.status === 'ok';
}

// TFTP Bootloader Folders
