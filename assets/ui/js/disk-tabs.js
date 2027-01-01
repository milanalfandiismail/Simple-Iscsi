(function () {
    const names = ['allocation', 'storage', 'identity'];

    function show(name) {
        const root = document.getElementById('tab-disk-mgmt') || document;
        const tabs = root.querySelectorAll('[data-disk-tab]');
        const panels = root.querySelectorAll('[data-disk-panel]');
        const target = names.includes(name) ? name : 'allocation';
        tabs.forEach((tab) => {
            const active = tab.dataset.diskTab === target;
            tab.classList.toggle('active', active);
            tab.setAttribute('aria-selected', active ? 'true' : 'false');
        });
        panels.forEach((panel) => {
            panel.classList.toggle('active', panel.dataset.diskPanel === target);
        });
    }

    function init(root) {
        const scope = root || document.getElementById('tab-disk-mgmt');
        if (!scope) return;
        const tabs = scope.querySelectorAll('[data-disk-tab]');
        tabs.forEach((tab) => {
            if (tab.dataset.diskBound) return;
            tab.dataset.diskBound = '1';
            tab.addEventListener('click', () => show(tab.dataset.diskTab));
        });
        const active = scope.querySelector('[data-disk-tab].active');
        const initial = active ? active.dataset.diskTab : 'allocation';
        show(initial);
    }

    window.DiskTabs = { init, show };

    document.addEventListener('DOMContentLoaded', () => {
        init(document.getElementById('tab-disk-mgmt'));
    });
})();
