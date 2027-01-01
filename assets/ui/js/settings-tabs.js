(function () {
    const names = ['server', 'dhcp', 'ccboot', 'tftp', 'tftp-folders'];

    function show(name) {
        const root = document.getElementById('settings-form') || document;
        const tabs = root.querySelectorAll('[data-settings-tab]');
        const panels = root.querySelectorAll('[data-settings-panel]');
        const target = names.includes(name) ? name : 'server';
        tabs.forEach((tab) => {
            const active = tab.dataset.settingsTab === target;
            tab.classList.toggle('active', active);
            tab.setAttribute('aria-selected', active ? 'true' : 'false');
        });
        panels.forEach((panel) => {
            panel.classList.toggle('active', panel.dataset.settingsPanel === target);
        });
    }

    function init(root) {
        const scope = root || document.getElementById('settings-form');
        if (!scope) return;
        const tabs = scope.querySelectorAll('[data-settings-tab]');
        tabs.forEach((tab) => {
            if (tab.dataset.settingsBound) return;
            tab.dataset.settingsBound = '1';
            tab.addEventListener('click', () => show(tab.dataset.settingsTab));
        });
        const active = scope.querySelector('[data-settings-tab].active');
        const initial = active ? active.dataset.settingsTab : (scope.querySelector('[data-settings-tab="server"]') ? 'server' : tabs[0]?.dataset.settingsTab);
        if (initial) show(initial);
    }

    function current() {
        const active = document.querySelector('[data-settings-tab].active');
        return active ? active.dataset.settingsTab : 'server';
    }

    window.SettingsTabs = { init, show, current };

    document.addEventListener('DOMContentLoaded', () => {
        init(document.getElementById('settings-form'));
    });
})();
