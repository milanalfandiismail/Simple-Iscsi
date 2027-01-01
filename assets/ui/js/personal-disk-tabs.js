(function () {
    const names = ['status', 'rules', 'clients'];

    function show(name) {
        const root = document.getElementById('tab-personal-disk');
        if (!root) return;
        const target = names.includes(name) ? name : 'status';
        root.querySelectorAll('[data-pd-tab]').forEach((tab) => {
            const active = tab.dataset.pdTab === target;
            tab.classList.toggle('active', active);
            tab.setAttribute('aria-selected', active ? 'true' : 'false');
        });
        root.querySelectorAll('[data-pd-panel]').forEach((panel) => {
            panel.classList.toggle('active', panel.dataset.pdPanel === target);
        });
    }

    function init() {
        const root = document.getElementById('tab-personal-disk');
        if (!root) return;
        root.querySelectorAll('[data-pd-tab]').forEach((tab) => {
            if (tab.dataset.pdBound) return;
            tab.dataset.pdBound = '1';
            tab.addEventListener('click', () => show(tab.dataset.pdTab));
        });
        const active = root.querySelector('[data-pd-tab].active');
        show(active ? active.dataset.pdTab : 'status');
    }

    window.PersonalDiskTabs = { init, show };

    document.addEventListener('DOMContentLoaded', init);
})();
