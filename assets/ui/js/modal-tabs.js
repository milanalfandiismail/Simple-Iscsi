(function () {
    const controllers = new WeakMap();

    function init(root) {
        if (!root || !window.UIFit) return null;
        if (controllers.has(root)) return controllers.get(root);
        const ctrl = window.UIFit.wireTabs(root, {
            tabSelector: '[data-modal-tab]',
            panelSelector: '[data-modal-panel]',
            activeClass: 'active'
        });
        controllers.set(root, ctrl);
        return ctrl;
    }

    function reset(root) {
        if (!root) return;
        const ctrl = init(root);
        if (!ctrl || !ctrl.tabs || !ctrl.tabs.length) return;
        const preferred = root.querySelector('[data-modal-tab][data-default-tab="1"]') || ctrl.tabs[0];
        if (preferred) ctrl.show(preferred);
    }

    function initAll() {
        document.querySelectorAll('.modal-backdrop').forEach(modal => init(modal));
    }

    document.addEventListener('DOMContentLoaded', initAll);
    window.ModalTabs = { init, reset, initAll };
})();
