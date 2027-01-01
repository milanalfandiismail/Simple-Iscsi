// Personal Disk ShaderCache rules editor
function personalDiskRuleRow(rule, idx) {
    const name = escapeHtml(rule.name || '');
    const source = escapeHtml(rule.source_path || '');
    const dest = escapeHtml(rule.destination || '');
    const inputCls = 'w-full min-w-0 px-2.5 py-1.5 text-[12px] rounded-md border border-zinc-200 dark:border-zinc-800 bg-white dark:bg-zinc-950 text-zinc-900 dark:text-zinc-100 focus:outline-none focus:ring-1 focus:ring-zinc-400 dark:focus:ring-zinc-600';
    return `<tr>
        <td class="py-2.5 px-3"><input type="text" class="${inputCls}" value="${name}" aria-label="Nama rule" oninput="personalDiskUpdateRule(${idx}, 'name', this.value)"></td>
        <td class="py-2.5 px-3"><input type="text" class="${inputCls} font-mono" value="${source}" aria-label="Source path" oninput="personalDiskUpdateRule(${idx}, 'source_path', this.value)"></td>
        <td class="py-2.5 px-3"><input type="text" class="${inputCls} font-mono" value="${dest}" aria-label="Folder di personal disk" oninput="personalDiskUpdateRule(${idx}, 'destination', this.value)"></td>
        <td class="py-2.5 px-3 text-right"><button type="button" class="btn-danger px-2.5 py-1 text-[12px] font-medium shrink-0 whitespace-nowrap cursor-pointer" onclick="removePersonalDiskRule(${idx})">Hapus</button></td>
    </tr>`;
}

function personalDiskUpdateLetter(letter) {
    if (!configObj) configObj = {};
    if (!configObj.personal_disk) configObj.personal_disk = { enabled: false, dir: 'personal_disks', size_gb: 20, client_drive_letter: 'S', lun: 1, rules: [] };
    const value = String(letter).toUpperCase();
    configObj.personal_disk.client_drive_letter = value;
    const driveEl = document.getElementById('personal-disk-drive');
    if (driveEl) driveEl.textContent = value;
}

function personalDiskUpdateRule(idx, field, value) {
    if (!configObj) configObj = {};
    if (!configObj.personal_disk) configObj.personal_disk = { enabled: false, dir: 'personal_disks', size_gb: 20, client_drive_letter: 'S', lun: 1, rules: [] };
    if (!Array.isArray(configObj.personal_disk.rules)) configObj.personal_disk.rules = [];
    if (configObj.personal_disk.rules[idx]) configObj.personal_disk.rules[idx][field] = value;
}

function addPersonalDiskRule() {
    if (!configObj) configObj = {};
    if (!configObj.personal_disk) configObj.personal_disk = { enabled: false, dir: 'personal_disks', size_gb: 20, client_drive_letter: 'S', lun: 1, rules: [] };
    if (!Array.isArray(configObj.personal_disk.rules)) configObj.personal_disk.rules = [];
    configObj.personal_disk.rules.push({ name: '', source_path: '', destination: 'ShaderCache\\' });
    renderPersonalDiskRules();
}

function removePersonalDiskRule(idx) {
    if (!configObj || !configObj.personal_disk || !Array.isArray(configObj.personal_disk.rules)) return;
    configObj.personal_disk.rules.splice(idx, 1);
    renderPersonalDiskRules();
}

async function savePersonalDiskRules(cfg = configObj) {
    if (!cfg) cfg = configObj;
    if (!cfg) return;
    const res = await apiPost('/api/config/json', cfg);
    if (res && res.status === 'ok') {
        personalDiskDirDirty = false;
        const input = document.getElementById('personal-disk-dir-input');
        if (input && cfg.personal_disk) input.value = cfg.personal_disk.dir || '';
        showToast('Pengaturan Personal Disk tersimpan', 'success');
        await loadPersonalDiskStatus();
    } else {
        showToast((res && res.message) || 'Gagal menyimpan rule', 'error');
    }
}

async function createPersonalDiskTemplate() {
    const tplEl = document.getElementById('personal-disk-template-status');
    const exists = tplEl && tplEl.textContent === 'Tersedia';
    if (exists && !confirm('Buat ulang template? VHD client lama tidak dihapus.')) return;
    const res = await apiPost('/api/personal-disks/template', { recreate: exists });
    if (res && res.status === 'ok') {
        showToast(res.message || 'Template Personal Disk sedang dibuat...', 'success');
        await loadPersonalDiskStatus();
    } else {
        showToast((res && res.message) || 'Gagal membuat template', 'error');
    }
}
