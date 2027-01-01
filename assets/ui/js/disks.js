async function loadDiskPartitions() {
    const drives = await apiGet('/api/system/logical_drives_detail');
    if (drives && Array.isArray(drives)) renderDiskGrid(drives);
}

function formatDriveDisplay(path) {
    if (!path) return '-';
    const match = path.match(/([a-zA-Z]):/);
    if (match) return `Drive ${match[1].toUpperCase()}`;
    if (window._systemDrivesMap) {
        const norm = (path || '').replace(/\\+/g, '\\').toLowerCase().trim();
        for (const [letter, d] of Object.entries(window._systemDrivesMap)) {
            if (d && d.physical_disk && d.physical_disk.replace(/\\+/g, '\\').toLowerCase().trim() === norm) return `Drive ${letter.toUpperCase()}`;
        }
    }
    const physMatch = path.match(/PhysicalDrive(\d+)/i);
    if (physMatch) return `Drive Disk ${physMatch[1]}`;
    return path;
}

function diskRoleInfo(drive) {
    const letter = (drive.letter || '').toUpperCase();
    const normalizeDisk = (p) => (p || '').replace(/\\+/g, '\\').toLowerCase().trim();
    const drivePhysNorm = normalizeDisk(drive.physical_disk);
    const letterVolNorm = normalizeDisk(`\\\\.\\${letter}:`);
    let currentRole = 'none';
    let gamediskClientDrive = '';
    if (configObj) {
        if (configObj.windows && configObj.windows.vhd_dir && configObj.windows.vhd_dir.toUpperCase().startsWith(letter)) currentRole = 'boot';
        else if (configObj.writeback && configObj.writeback.writeback_dirs && configObj.writeback.writeback_dirs.some(dir => dir && dir.toUpperCase().startsWith(letter))) currentRole = 'writeback';
        else if (configObj.gamedisk && Array.isArray(configObj.gamedisk)) {
            const matchedGd = configObj.gamedisk.find(gd => {
                if (!gd) return false;
                if (gd.volume) return String(gd.volume).trim().toUpperCase() === letter + ':';
                if (!gd.physical_disk) return false;
                const normGd = normalizeDisk(gd.physical_disk);
                return (drivePhysNorm && normGd === drivePhysNorm) || normGd === letterVolNorm || normGd.includes(letter.toLowerCase() + ':');
            });
            if (matchedGd) { currentRole = 'gamedisk'; gamediskClientDrive = matchedGd.client_drive_letter || '-'; }
        }
    }
    const configs = {
        boot: { label: 'BOOT VHD', badgeClass: 'bg-zinc-100 text-zinc-900 border-zinc-300 dark:bg-zinc-800 dark:text-zinc-100 dark:border-zinc-700', cardBorder: 'border-zinc-300 dark:border-zinc-700', desc: 'Master OS VHD', colorAccent: 'text-zinc-900 dark:text-zinc-100' },
        writeback: { label: 'WRITEBACK', badgeClass: 'bg-amber-50 text-amber-700 border-amber-200 dark:bg-amber-950/50 dark:text-amber-400 dark:border-amber-800', cardBorder: 'border-zinc-200 dark:border-zinc-800', desc: 'Client Cache I/O', colorAccent: 'text-amber-600 dark:text-amber-400' },
        gamedisk: { label: 'GAMEDISK', badgeClass: 'bg-emerald-50 text-emerald-700 border-emerald-200 dark:bg-emerald-950/50 dark:text-emerald-400 dark:border-emerald-800', cardBorder: 'border-zinc-200 dark:border-zinc-800', desc: 'Game Storage Target', colorAccent: 'text-emerald-600 dark:text-emerald-400' },
        none: { label: 'UNASSIGNED', badgeClass: 'bg-zinc-100 text-zinc-500 border-zinc-200 dark:bg-zinc-800 dark:text-zinc-400 dark:border-zinc-700', cardBorder: 'border-zinc-200 dark:border-zinc-800', desc: 'Belum dialokasikan', colorAccent: 'text-zinc-500 dark:text-zinc-400' }
    };
    return { currentRole, gamediskClientDrive, config: configs[currentRole] || configs.none };
}

function renderDiskGrid(drives) {
    const container = document.getElementById('disk-grid-container');
    const pager = document.getElementById('disks-pager');
    if (!container) return;
    const all = Array.isArray(drives) ? drives.filter(d => (d.letter || '').toUpperCase() !== 'C') : [];
    window._systemDrivesMap = {};
    all.forEach(drive => { window._systemDrivesMap[(drive.letter || '').toUpperCase()] = drive; });
    const empty = () => {
        container.innerHTML = '<div class="col-span-full py-6 text-center text-zinc-500 dark:text-zinc-400 text-[12px]">Memindai disk fisik...</div>';
    };
    const buildCard = (drive) => {
        const letter = (drive.letter || '').toUpperCase();
        const role = diskRoleInfo(drive);
        const roleConfig = role.config;
        const card = document.createElement('div');
        card.className = `bg-white dark:bg-zinc-900 border rounded-lg p-2 flex flex-col justify-between shadow-2xs transition-colors ${roleConfig.cardBorder}`;
        card.innerHTML = `<div>
            <div class="flex items-center justify-between gap-2 pb-1.5 border-b border-zinc-100 dark:border-zinc-800 mb-1.5">
                <h3 class="font-semibold text-[13px] text-zinc-900 dark:text-zinc-100 leading-tight">Drive ${escapeHtml(letter)}</h3>
                <span class="inline-flex items-center gap-1 text-[11px] font-medium px-1.5 py-0.5 rounded-md border shrink-0 ${roleConfig.badgeClass}">${roleConfig.label}</span>
            </div>
            <div class="text-[11px] text-zinc-500 dark:text-zinc-400 mb-1.5 flex items-center justify-between gap-2"><span class="font-medium">Fungsi Disk:</span><span class="font-medium ${roleConfig.colorAccent}">${roleConfig.desc}</span></div>
            ${role.currentRole === 'gamedisk' ? `<div class="text-[11px] text-zinc-500 dark:text-zinc-400 mb-1.5 flex items-center justify-between gap-2"><span class="font-medium">Client drive :</span><span class="font-semibold text-emerald-600 dark:text-emerald-400">${escapeHtml(role.gamediskClientDrive)}</span></div>` : ''}
            <button type="button" class="w-full px-2 py-1.5 rounded-md border border-zinc-200 dark:border-zinc-800 bg-zinc-50/50 dark:bg-zinc-950/50 hover:bg-zinc-100 dark:hover:bg-zinc-800/80 cursor-pointer flex items-center justify-between gap-2 transition-colors text-left" onclick="openPartitionModal('${escapeHtml(letter)}', '${role.currentRole}')">
                <span class="font-medium text-[12px] text-zinc-800 dark:text-zinc-200">Ubah Alokasi Role</span><span class="text-[12px] text-zinc-400 font-medium">→</span>
            </button>
        </div>`;
        return card;
    };
    if (!window.UIFit) {
        if (!all.length) { empty(); return; }
        container.innerHTML = '';
        all.forEach(d => container.appendChild(buildCard(d)));
        return;
    }
    window.UIFit.renderPaged({
        key: 'disks', items: all, container, pager, rowMinHeight: 36, max: 30, empty,
        render: ({ items }) => {
            container.innerHTML = '';
            items.forEach(d => container.appendChild(buildCard(d)));
        }
    });
}
