// Personal Disk ShaderCache rules editor
function personalDiskRuleRow(rule, idx) {
    const name = escapeHtml(rule.name || '');
    const source = escapeHtml(rule.source_path || '');
    const dest = escapeHtml(rule.destination || '');
    return `<tr>
        <td><input type="text" class="input text-[11px] w-full" value="${name}" placeholder="AMD DxCache" oninput="personalDiskUpdateRule(${idx}, 'name', this.value)"></td>
        <td><input type="text" class="input text-[11px] w-full font-mono" value="${source}" placeholder="%LOCALAPPDATA%\\AMD\\DxCache" oninput="personalDiskUpdateRule(${idx}, 'source_path', this.value)"></td>
        <td><input type="text" class="input text-[11px] w-full font-mono" value="${dest}" placeholder="ShaderCache\\AMD\\DxCache" oninput="personalDiskUpdateRule(${idx}, 'destination', this.value)"></td>
        <td><button type="button" class="btn btn-danger" onclick="removePersonalDiskRule(${idx})">Hapus</button></td>
    </tr>`;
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
        showToast('Rule Personal Disk tersimpan', 'success');
        await loadPersonalDiskStatus();
    } else {
        showToast((res && res.message) || 'Gagal menyimpan rule', 'error');
    }
}

async function createPersonalDiskTemplate() {
    const res = await apiPost('/api/personal-disks/template', {});
    if (res && res.status === 'ok') {
        showToast(res.created ? 'Template Personal Disk dibuat' : 'Template sudah tersedia', 'success');
        await loadPersonalDiskStatus();
    } else {
        showToast((res && res.message) || 'Gagal membuat template', 'error');
    }
}
