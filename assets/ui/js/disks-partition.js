function partitionUsedClientLetters(letter) {
    const used = new Set();
    const pd = configObj && configObj.personal_disk;
    if (pd && pd.enabled && pd.client_drive_letter) {
        used.add(String(pd.client_drive_letter).trim().toUpperCase());
    }
    const list = configObj && Array.isArray(configObj.gamedisk) ? configObj.gamedisk : [];
    list.forEach(gd => {
        if (!gd) return;
        if (gd.volume && String(gd.volume).trim().toUpperCase() === letter.toUpperCase() + ':') return;
        if (gd.client_drive_letter) used.add(String(gd.client_drive_letter).trim().toUpperCase());
    });
    return used;
}

function pickPartitionClientDrive(letter, existingGd) {
    const existing = existingGd && existingGd.client_drive_letter ? String(existingGd.client_drive_letter).trim().toUpperCase() : '';
    const used = partitionUsedClientLetters(letter);
    if (/^[D-Z]$/.test(existing) && !used.has(existing)) return existing;
    const preferred = letter.toUpperCase();
    if (/^[D-Z]$/.test(preferred) && !used.has(preferred)) return preferred;
    for (let c = 68; c <= 90; c++) {
        const ch = String.fromCharCode(c);
        if (!used.has(ch)) return ch;
    }
    return '';
}

function openPartitionModal(letter, currentRole) {
    if (letter.toUpperCase() === 'C') {
        showToast('Drive C: adalah drive sistem host dan dilarang untuk iSCSI', 'error');
        return;
    }
    const drive = (window._systemDrivesMap && window._systemDrivesMap[letter]) || { letter, physical_disk: '' };
    const physicalDisk = drive.physical_disk || '';
    const modal = document.getElementById('partition-modal');
    modal.style.display = 'flex';
    document.getElementById('partition-modal-desc').textContent = `Pilih fungsi atau lepas alokasi untuk Drive ${letter}.`;
    const mountInput = document.getElementById('partition-mount-point');
    mountInput.value = letter;
    mountInput.dataset.physicalDisk = physicalDisk;

    const radios = document.querySelectorAll('input[name="partition-role"]');
    radios.forEach(r => {
        r.checked = (r.value === currentRole);
    });
    const existingGd = (configObj && Array.isArray(configObj.gamedisk) ? configObj.gamedisk : [])
        .find(gd => gd && gd.volume && String(gd.volume).trim().toUpperCase() === letter.toUpperCase() + ':');
    document.getElementById('partition-client-drive').value = pickPartitionClientDrive(letter, existingGd);
    updatePartitionDriveField();
}

function updatePartitionDriveField() {
    const selectedRadio = document.querySelector('input[name="partition-role"]:checked');
    const role = selectedRadio ? selectedRadio.value : 'none';
    document.getElementById('partition-gamedisk-drive-wrap').classList.toggle('hidden', role !== 'gamedisk');
}

function closePartitionModal() {
    document.getElementById('partition-modal').style.display = 'none';
}

async function savePartitionRoleAction() {
    const letter = (document.getElementById('partition-mount-point').value || '').toUpperCase();
    if (letter === 'C') {
        showToast('Drive C: adalah drive sistem host dan dilarang untuk iSCSI', 'error');
        return;
    }
    const drive = (window._systemDrivesMap && window._systemDrivesMap[letter]) || {};
    const physicalDisk = drive.physical_disk || document.getElementById('partition-mount-point').dataset.physicalDisk || '';
    const selectedRadio = document.querySelector('input[name="partition-role"]:checked');
    const role = selectedRadio ? selectedRadio.value : 'none';

    if (!configObj) {
        showToast('Konfigurasi belum termuat. Muat ulang halaman lalu coba lagi.', 'error');
        return;
    }
    if (!configObj.windows) configObj.windows = {
        target_iqn_prefix: "iqn.2024-01.com.tmdebug:vhd-",
        vhd_dir: "",
        block_size: 512,
        vendor_id: "RUSTISCS",
        product_id: "WindowsBoot",
        product_revision: "1.00",
        discovery: false,
        super_client_ip: "",
        super_client_action: "none"
    };
    if (!configObj.writeback) configObj.writeback = {
        writeback_dirs: [],
        max_writeback_per_client_gb: 0,
        max_write_speed_mbps: 100000
    };
    if (!configObj.gamedisk) configObj.gamedisk = [];

    const normalizeDisk = (p) => (p || '').replace(/\\+/g, '\\').toLowerCase().trim();
    const normTargetPhys = normalizeDisk(physicalDisk);
    const normLetterVol = normalizeDisk(`\\\\.\\${letter}:`);
    const existingGd = (configObj.gamedisk || []).find(gd => gd && gd.volume && String(gd.volume).trim().toUpperCase() === letter + ':');
    const clientDrive = (document.getElementById('partition-client-drive').value || '').trim().toUpperCase();
    if (role === 'gamedisk' && !/^[D-Z]$/.test(clientDrive)) {
        showToast('Client drive letter GameDisk harus D-Z', 'error');
        return;
    }
    if (role === 'gamedisk' && partitionUsedClientLetters(letter).has(clientDrive)) {
        const pd = configObj.personal_disk;
        const owner = pd && pd.enabled && String(pd.client_drive_letter || '').trim().toUpperCase() === clientDrive ? 'Personal Disk' : 'GameDisk lain';
        showToast(`Client drive letter ${clientDrive} bentrok dengan ${owner}`, 'error');
        return;
    }

    // 1. Clear previous role for this drive letter
    if (configObj.windows && configObj.windows.vhd_dir && configObj.windows.vhd_dir.toUpperCase().startsWith(letter)) {
        configObj.windows.vhd_dir = "";
    }
    if (configObj.writeback && configObj.writeback.writeback_dirs) {
        configObj.writeback.writeback_dirs = configObj.writeback.writeback_dirs.filter(dir => dir && !dir.toUpperCase().startsWith(letter));
    }
    if (configObj.gamedisk && Array.isArray(configObj.gamedisk)) {
        configObj.gamedisk = configObj.gamedisk.filter(gd => {
            if (!gd) return false;
            if (gd.volume) return String(gd.volume).trim().toUpperCase() !== letter + ':';
            if (!gd.physical_disk) return false;
            const normGd = normalizeDisk(gd.physical_disk);
            const matchPhys = normTargetPhys && normGd === normTargetPhys;
            const matchVol = normGd === normLetterVol || normGd.includes(letter.toLowerCase() + ":");
            return !matchPhys && !matchVol;
        });
    }

    // 2. Apply new role if not 'none'
    if (role === 'boot') {
        configObj.windows.vhd_dir = `${letter}:\\`;
    } else if (role === 'writeback') {
        if (!configObj.writeback.writeback_dirs) configObj.writeback.writeback_dirs = [];
        configObj.writeback.writeback_dirs.push(`${letter}:\\writeback`);
    } else if (role === 'gamedisk') {
        if (!configObj.gamedisk) configObj.gamedisk = [];
        const defaultVendor = (configObj.gamedisk_target && configObj.gamedisk_target.vendor_id) || "RUSTISCS";
        const baseProduct = (configObj.gamedisk_target && configObj.gamedisk_target.product_id) || "GameDisk";
        const defaultRev = (configObj.gamedisk_target && configObj.gamedisk_target.product_revision) || "1.00";
        const newProduct = configObj.gamedisk.length > 0 ? baseProduct + '-' + configObj.gamedisk.length : baseProduct;
        configObj.gamedisk.push({
            ...(existingGd || {}),
            volume: letter + ':',
            physical_disk: (existingGd && existingGd.physical_disk) || "",
            block_size: (existingGd && existingGd.block_size) || 512,
            vendor_id: (existingGd && existingGd.vendor_id) || defaultVendor,
            product_id: (existingGd && existingGd.product_id) || newProduct,
            product_revision: (existingGd && existingGd.product_revision) || defaultRev,
            client_drive_letter: clientDrive
        });
    }

    // 3. Fallback ensure writeback_dirs is array
    if (!configObj.writeback.writeback_dirs) {
        configObj.writeback.writeback_dirs = [];
    }

    const saved = await saveConfigJsonFull();
    if (saved) {
        closePartitionModal();
        await loadConfigJson();
        await loadDiskPartitions();
        const roleLabels = {
            boot: 'IMAGE DISK',
            writeback: 'WRITEBACK',
            gamedisk: 'GAMEDISK'
        };
        const roleName = roleLabels[role] || role.toUpperCase();
        showToast(role === 'none' ? `Alokasi peran Drive ${letter}: berhasil dilepas` : `Peran Drive ${letter}: berhasil diubah ke ${roleName}`, 'success');
    } else {
        const reason = lastConfigSaveResponse && lastConfigSaveResponse.message ? ` ${lastConfigSaveResponse.message}` : '';
        showToast(`Gagal menyimpan alokasi partisi Drive ${letter}:${reason}`, 'error');
    }
}

