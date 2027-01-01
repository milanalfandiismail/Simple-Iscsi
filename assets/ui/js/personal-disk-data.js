// Personal Disk data loader
let personalDiskStatusTimer = null;

async function loadPersonalDisk() {
    const data = await apiGet('/api/config/json');
    if (data) configObj = data;
    renderPersonalDiskRules();
    await loadPersonalDiskStatus();
}

function renderPersonalDiskRules() {
    const body = document.getElementById('personal-disk-rules-body');
    if (!body) return;
    const pd = (configObj && configObj.personal_disk) || {};
    const rules = Array.isArray(pd.rules) ? pd.rules : [];
    body.innerHTML = rules.length
        ? rules.map((rule, idx) => personalDiskRuleRow(rule, idx)).join('')
        : '<tr><td colspan="4" class="py-8 px-5 text-center text-zinc-500 dark:text-zinc-400 text-[12px]">Belum ada rule Shader Cache.</td></tr>';
    const enabledEl = document.getElementById('personal-disk-enabled-status');
    if (enabledEl) enabledEl.textContent = pd.enabled ? 'Aktif' : 'Nonaktif';
    const dirEl = document.getElementById('personal-disk-dir');
    if (dirEl) dirEl.textContent = pd.dir || '-';
    const driveEl = document.getElementById('personal-disk-drive');
    if (driveEl) driveEl.textContent = pd.client_drive_letter || '-';
}
