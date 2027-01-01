// Personal Disk data loader
let personalDiskStatusTimer = null;
let personalDiskDirDirty = false;

async function loadPersonalDisk() {
    const data = await apiGet('/api/config/json');
    if (data) {
        configObj = data;
        personalDiskDirDirty = false;
    }
    renderPersonalDiskRules();
    await loadPersonalDiskStatus();
}

async function pickPersonalDiskDir() {
    const res = await apiPost('/api/personal-disks/pick-dir', {}, 0);
    if (!res) return;
    if (res.status === 'cancelled') return;
    if (res.status === 'ok' && res.path) {
        if (!configObj) configObj = {};
        if (!configObj.personal_disk) configObj.personal_disk = { enabled: false, dir: 'personal_disks', size_gb: 20, client_drive_letter: 'S', lun: 1, rules: [] };
        configObj.personal_disk.dir = res.path;
        personalDiskDirDirty = true;
        const input = document.getElementById('personal-disk-dir-input');
        if (input) input.value = res.path;
        showToast('Folder dipilih. Klik Simpan Rule untuk menyimpan.', 'success');
        return;
    }
    showToast((res && res.message) || 'Gagal memilih folder', 'error');
}

function renderPersonalDiskRules() {
    const body = document.getElementById('personal-disk-rules-body');
    const list = document.getElementById('personal-disk-rules-list');
    const pager = document.getElementById('personal-disk-rules-pager');
    if (!body) return;
    const pd = (configObj && configObj.personal_disk) || {};
    const rules = Array.isArray(pd.rules) ? pd.rules : [];
    const empty = () => {
        body.innerHTML = '<tr><td colspan="4" class="py-6 px-4 text-center text-zinc-500 dark:text-zinc-400 text-[12px]">Belum ada rule Shader Cache.</td></tr>';
    };
    if (window.UIFit && list) {
        window.UIFit.renderPaged({
            key: 'pd-rules', items: rules, container: list, pager, rowMinHeight: 34, max: 30, empty,
            render: ({ items }) => {
                body.innerHTML = items.map((rule, idx) => personalDiskRuleRow(rule, rules.indexOf(rule))).join('');
                window.UIFit.watchTables(list);
            }
        });
    } else {
        body.innerHTML = rules.length ? rules.map((rule, idx) => personalDiskRuleRow(rule, idx)).join('') : '';
        if (!rules.length) empty();
    }
    const enabledEl = document.getElementById('personal-disk-enabled-status');
    if (enabledEl) enabledEl.textContent = pd.enabled ? 'Aktif' : 'Nonaktif';
    const dirEl = document.getElementById('personal-disk-dir-input');
    if (dirEl && !personalDiskDirDirty) dirEl.value = pd.dir || '';
    const letterSel = document.getElementById('personal-disk-letter-select');
    if (letterSel) {
        if (!letterSel.options.length) {
            for (let code = 68; code <= 90; code++) {
                const ch = String.fromCharCode(code);
                const opt = document.createElement('option');
                opt.value = ch;
                opt.textContent = ch + ':';
                letterSel.appendChild(opt);
            }
        }
        letterSel.value = (pd.client_drive_letter || 'S').toUpperCase();
    }
    const driveEl = document.getElementById('personal-disk-drive');
    if (driveEl) driveEl.textContent = pd.client_drive_letter || '-';
}
