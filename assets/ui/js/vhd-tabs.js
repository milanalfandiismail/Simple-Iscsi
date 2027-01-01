(function () {
    const names = ['mapping', 'cache'];

    function show(name) {
        const root = document.getElementById('tab-vhd');
        if (!root) return;
        const target = names.includes(name) ? name : 'mapping';
        root.querySelectorAll('[data-vhd-tab]').forEach((tab) => {
            const active = tab.dataset.vhdTab === target;
            tab.classList.toggle('active', active);
            tab.setAttribute('aria-selected', active ? 'true' : 'false');
        });
        root.querySelectorAll('[data-vhd-panel]').forEach((panel) => {
            panel.classList.toggle('active', panel.dataset.vhdPanel === target);
        });
    }

    function init() {
        const root = document.getElementById('tab-vhd');
        if (!root) return;
        root.querySelectorAll('[data-vhd-tab]').forEach((tab) => {
            if (tab.dataset.vhdBound) return;
            tab.dataset.vhdBound = '1';
            tab.addEventListener('click', () => show(tab.dataset.vhdTab));
        });
        const active = root.querySelector('[data-vhd-tab].active');
        show(active ? active.dataset.vhdTab : 'mapping');
    }

    window.VhdTabs = { init, show };

    document.addEventListener('DOMContentLoaded', init);
})();
