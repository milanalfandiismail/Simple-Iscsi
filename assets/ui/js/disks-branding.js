async function saveGlobalStorageParams() {
    const throttleMb = parseInt(document.getElementById('disk-throttle-mb').value, 10) || 100000;

    if (!configObj) configObj = {};
    if (!configObj.writeback) configObj.writeback = {
        writeback_dirs: [],
        max_writeback_per_client_gb: 0,
        max_write_speed_mbps: 100000
    };

    // No cap: writeback VHD is not limited per client.
    configObj.writeback.max_writeback_per_client_gb = 0;
    configObj.writeback.max_write_speed_mbps = throttleMb;

    const saved = await saveConfigJsonFull();
    if (saved) {
        showToast('Parameter storage berhasil disimpan', 'success');
    } else {
        showToast('Gagal menyimpan parameter storage', 'error');
    }
}

// SCSI Disk Identity & Vendor Branding Handlers
function loadDiskBrandingParams() {
    if (!configObj) return;

    const winCfg = configObj.windows || {};
    const gtCfg = configObj.gamedisk_target || {};
    const gdList = configObj.gamedisk || [];
    const firstGd = gdList[0] || {};

    const osVendorEl = document.getElementById('disk-vendor-os');
    const osProductEl = document.getElementById('disk-product-os');
    const gmVendorEl = document.getElementById('disk-vendor-game');
    const gmProductEl = document.getElementById('disk-product-game');
    const revEl = document.getElementById('disk-revision-common');

    if (osVendorEl) osVendorEl.value = winCfg.vendor_id || 'RUSTISCS';
    if (osProductEl) osProductEl.value = winCfg.product_id || 'WindowsBoot';
    if (gmVendorEl) gmVendorEl.value = gtCfg.vendor_id || firstGd.vendor_id || 'RUSTISCS';
    if (gmProductEl) gmProductEl.value = gtCfg.product_id || firstGd.product_id || 'GameDisk-0';
    if (revEl) revEl.value = winCfg.product_revision || gtCfg.product_revision || firstGd.product_revision || '1.00';

    updateDiskBrandingPreview();
}

function updateDiskBrandingPreview() {
    const osVendor = (document.getElementById('disk-vendor-os')?.value || 'RUSTISCS').trim();
    const osProduct = (document.getElementById('disk-product-os')?.value || 'WindowsBoot').trim();
    const gmVendor = (document.getElementById('disk-vendor-game')?.value || 'RUSTISCS').trim();
    const gmProduct = (document.getElementById('disk-product-game')?.value || 'GameDisk-0').trim();

    const previewOs = document.getElementById('preview-os-disk-text');
    if (previewOs) {
        previewOs.textContent = `${osVendor || 'RUSTISCS'} ${osProduct || 'WindowsBoot'} SCSI Disk Device`;
    }

    const previewGame = document.getElementById('preview-game-disk-text');
    if (previewGame) {
        previewGame.textContent = `${gmVendor || 'RUSTISCS'} ${gmProduct || 'GameDisk-0'} SCSI Disk Device`;
    }
}

function applyDiskBrandingPreset(presetKey) {
    const presets = {
        hypernvme: {
            osVendor: 'HYPERVMD', osProduct: 'Gen5 NVMe Boost',
            gmVendor: 'HYPERVMD', gmProduct: 'GameVault Pro',
            rev: '2.00'
        },
        quantum: {
            osVendor: 'QUANTUM', osProduct: 'Q-Drive Master',
            gmVendor: 'QUANTUM', gmProduct: 'Q-Array HighIO',
            rev: '1.00'
        },
        apex: {
            osVendor: 'APEXPULS', osProduct: 'Prime OS Drive',
            gmVendor: 'APEXPULS', gmProduct: 'Titan GameDisk',
            rev: '1.00'
        },
        genesis: {
            osVendor: 'GENESIS', osProduct: 'Virtual Boot',
            gmVendor: 'GENESIS', gmProduct: 'Fast Storage',
            rev: '1.00'
        },
        stealth: {
            osVendor: 'STEALTH', osProduct: 'ZeroLatency SSD',
            gmVendor: 'STEALTH', gmProduct: 'StreamDisk Pro',
            rev: '1.00'
        },
        default: {
            osVendor: 'RUSTISCS', osProduct: 'WindowsBoot',
            gmVendor: 'RUSTISCS', gmProduct: 'GameDisk-0',
            rev: '1.00'
        }
    };

    const p = presets[presetKey] || presets.default;
    const osVendorEl = document.getElementById('disk-vendor-os');
    const osProductEl = document.getElementById('disk-product-os');
    const gmVendorEl = document.getElementById('disk-vendor-game');
    const gmProductEl = document.getElementById('disk-product-game');
    const revEl = document.getElementById('disk-revision-common');

    if (osVendorEl) osVendorEl.value = p.osVendor;
    if (osProductEl) osProductEl.value = p.osProduct;
    if (gmVendorEl) gmVendorEl.value = p.gmVendor;
    if (gmProductEl) gmProductEl.value = p.gmProduct;
    if (revEl) revEl.value = p.rev;

    updateDiskBrandingPreview();
}

async function saveDiskBrandingAction() {
    if (!configObj) configObj = {};
    if (!configObj.windows) configObj.windows = {};
    if (configObj.windows) {
        configObj.windows.client_cache_enabled = document.getElementById('global-ccachex-enabled')?.checked ?? false;
    }

    if (!configObj.gamedisk_target) {
        configObj.gamedisk_target = { target_iqn: 'iqn.2024-01.com.tmdebug:gamedisks', discovery: true };
    }

    const osVendor = (document.getElementById('disk-vendor-os')?.value || 'RUSTISCS').trim();
    const osProduct = (document.getElementById('disk-product-os')?.value || 'WindowsBoot').trim();
    const gmVendor = (document.getElementById('disk-vendor-game')?.value || 'RUSTISCS').trim();
    const gmProduct = (document.getElementById('disk-product-game')?.value || 'GameDisk-0').trim();
    const rev = (document.getElementById('disk-revision-common')?.value || '1.00').trim();

    configObj.windows.vendor_id = osVendor || 'RUSTISCS';
    configObj.windows.product_id = osProduct || 'WindowsBoot';
    configObj.windows.product_revision = rev || '1.00';

    // Simpan ke gamedisk_target agar tetap tersimpan di config.toml meski belum ada gamedisk yang dialokasikan
    configObj.gamedisk_target.vendor_id = gmVendor || 'RUSTISCS';
    configObj.gamedisk_target.product_id = gmProduct || 'GameDisk-0';
    configObj.gamedisk_target.product_revision = rev || '1.00';

    // Perbarui disk-disk yang sudah ada di array gamedisk
    if (Array.isArray(configObj.gamedisk)) {
        configObj.gamedisk.forEach((gd, idx) => {
            gd.vendor_id = gmVendor || 'RUSTISCS';
            gd.product_id = configObj.gamedisk.length > 1 ? `${gmProduct}-${idx}` : gmProduct;
            gd.product_revision = rev || '1.00';
        });
    }

    const ok = await saveConfigJsonFull();
    if (ok) {
        showToast('Identitas vendor disk berhasil disimpan & diperbarui!', 'success');
        await loadConfigJson();
    } else {
        showToast('Gagal menyimpan identitas disk', 'error');
    }
}

// Central Settings & Config Handlers
