async function loadDiskPartitions() {
    const drives = await apiGet('/api/system/logical_drives_detail');
    if (drives && Array.isArray(drives)) {
        renderDiskGrid(drives);
    }
}

function formatDriveDisplay(path) {
    if (!path) return '-';
    const match = path.match(/([a-zA-Z]):/);
    if (match) {
        return `Drive ${match[1].toUpperCase()}`;
    }
    if (window._systemDrivesMap) {
        const norm = (path || '').replace(/\\+/g, '\\').toLowerCase().trim();
        for (const [letter, d] of Object.entries(window._systemDrivesMap)) {
            if (d && d.physical_disk && d.physical_disk.replace(/\\+/g, '\\').toLowerCase().trim() === norm) {
                return `Drive ${letter.toUpperCase()}`;
            }
        }
    }
    const physMatch = path.match(/PhysicalDrive(\d+)/i);
    if (physMatch) {
        return `Drive Disk ${physMatch[1]}`;
    }
    return path;
}

function renderDiskGrid(drives) {
    const container = document.getElementById('disk-grid-container');
    if (!container) return;

    if (!Array.isArray(drives) || drives.length === 0) {
        container.innerHTML = `<div class="col-span-full py-10 text-center text-zinc-500 dark:text-zinc-400 text-[12px]">Memindai disk fisik...</div>`;
        return;
    }

    window._systemDrivesMap = {};
    container.innerHTML = '';

    const normalizeDisk = (p) => (p || '').replace(/\\+/g, '\\').toLowerCase().trim();

    drives.forEach(drive => {
        const letter = (drive.letter || '').toUpperCase();
        if (letter === 'C') return; // Eksklusi mutlak Drive C:
        window._systemDrivesMap[letter] = drive;
        let currentRole = 'none';
        let gamediskClientDrive = '';

        const drivePhysNorm = normalizeDisk(drive.physical_disk);
        const letterVolNorm = normalizeDisk(`\\\\.\\${letter}:`);

        if (configObj) {
            // 1. Check Boot VHD directory
            if (configObj.windows && configObj.windows.vhd_dir && configObj.windows.vhd_dir.toUpperCase().startsWith(letter)) {
                currentRole = 'boot';
            }
            // 2. Check Writeback directory
            else if (configObj.writeback && configObj.writeback.writeback_dirs && configObj.writeback.writeback_dirs.some(dir => dir && dir.toUpperCase().startsWith(letter))) {
                currentRole = 'writeback';
            }
            // 3. Check Gamedisk physical drives or volume
            else if (configObj.gamedisk && Array.isArray(configObj.gamedisk)) {
                const matchedGd = configObj.gamedisk.find(gd => {
                    if (!gd) return false;
                    if (gd.volume) return String(gd.volume).trim().toUpperCase() === letter + ':';
                    if (!gd.physical_disk) return false;
                    const normGd = normalizeDisk(gd.physical_disk);
                    const matchPhys = drivePhysNorm && normGd === drivePhysNorm;
                    const matchVol = normGd === letterVolNorm || normGd.includes(letter.toLowerCase() + ":");
                    return matchPhys || matchVol;
                });
                if (matchedGd) {
                    currentRole = 'gamedisk';
                    gamediskClientDrive = matchedGd.client_drive_letter || '-';
                }
            }
        }

        // Shadcn role styling configuration
        const roleConfig = {
            boot: {
                label: 'BOOT VHD',
                icon: '',
                badgeClass: 'bg-zinc-100 text-zinc-900 border-zinc-300 dark:bg-zinc-800 dark:text-zinc-100 dark:border-zinc-700',
                cardBorder: 'border-zinc-300 dark:border-zinc-700',
                desc: 'Master OS VHD',
                colorAccent: 'text-zinc-900 dark:text-zinc-100'
            },
            writeback: {
                label: 'WRITEBACK',
                icon: '',
                badgeClass: 'bg-amber-50 text-amber-700 border-amber-200 dark:bg-amber-950/50 dark:text-amber-400 dark:border-amber-800',
                cardBorder: 'border-zinc-200 dark:border-zinc-800',
                desc: 'Client Cache I/O',
                colorAccent: 'text-amber-600 dark:text-amber-400'
            },
            gamedisk: {
                label: 'GAMEDISK',
                icon: '',
                badgeClass: 'bg-emerald-50 text-emerald-700 border-emerald-200 dark:bg-emerald-950/50 dark:text-emerald-400 dark:border-emerald-800',
                cardBorder: 'border-zinc-200 dark:border-zinc-800',
                desc: 'Game Storage Target',
                colorAccent: 'text-emerald-600 dark:text-emerald-400'
            },
            none: {
                label: 'UNASSIGNED',
                icon: '',
                badgeClass: 'bg-zinc-100 text-zinc-500 border-zinc-200 dark:bg-zinc-800 dark:text-zinc-400 dark:border-zinc-700',
                cardBorder: 'border-zinc-200 dark:border-zinc-800',
                desc: 'Belum dialokasikan',
                colorAccent: 'text-zinc-500 dark:text-zinc-400'
            }
        }[currentRole] || {
            label: 'UNASSIGNED',
            icon: '',
            badgeClass: 'bg-zinc-100 text-zinc-500 border-zinc-200 dark:bg-zinc-800 dark:text-zinc-400 dark:border-zinc-700',
            cardBorder: 'border-zinc-200 dark:border-zinc-800',
            desc: 'Belum dialokasikan',
            colorAccent: 'text-zinc-500 dark:text-zinc-400'
        };

        const card = document.createElement('div');
        card.className = `bg-white dark:bg-zinc-900 border rounded-lg p-4 sm:p-5 flex flex-col justify-between shadow-2xs transition-colors ${roleConfig.cardBorder}`;

        card.innerHTML = `
            <div>
                <!-- Top Header: Drive Name & Physical Disk -->
                <div class="flex items-center justify-between gap-2 pb-3 border-b border-zinc-100 dark:border-zinc-800 mb-3.5">
                    <div class="flex items-center gap-2.5 min-w-0">
                        <div class="min-w-0 flex-1">
                            <h3 class="font-semibold text-[14px] text-zinc-900 dark:text-zinc-100 leading-tight">Drive ${drive.letter}</h3>
                        </div>
                    </div>
                    <span class="inline-flex items-center gap-1 text-[10px] font-medium px-2 py-0.5 rounded-md border shrink-0 ${roleConfig.badgeClass}">
                        <span>${roleConfig.icon}</span>
                        <span>${roleConfig.label}</span>
                    </span>
                </div>

                <!-- Role Info Description -->
                <div class="text-[10px] text-zinc-500 dark:text-zinc-400 mb-3.5 flex items-center justify-between px-0.5">
                    <span class="font-medium">Fungsi Disk:</span>
                    <span class="font-medium ${roleConfig.colorAccent}">${roleConfig.desc}</span>
                </div>

                ${currentRole === 'gamedisk' ? `
                <div class="text-[10px] text-zinc-500 dark:text-zinc-400 mb-3.5 flex items-center justify-between px-0.5">
                    <span class="font-medium">Client drive :</span>
                    <span class="font-semibold text-emerald-600 dark:text-emerald-400">${escapeHtml(gamediskClientDrive)}</span>
                </div>` : ''}

                <!-- Interactive Allocation Action Button -->
                <button type="button" class="w-full px-3 py-2 rounded-md border border-zinc-200 dark:border-zinc-800 bg-zinc-50/50 dark:bg-zinc-950/50 hover:bg-zinc-100 dark:hover:bg-zinc-800/80 cursor-pointer flex items-center justify-between transition-colors text-left" onclick="openPartitionModal('${letter}', '${currentRole}')">
                    <div class="flex items-center gap-1.5">

                        <span class="font-medium text-[12px] text-zinc-800 dark:text-zinc-200">Ubah Alokasi Role</span>
                    </div>
                    <span class="text-[12px] text-zinc-400 font-medium">→</span>
                </button>
            </div>
        `;
        container.appendChild(card);
    });
}

