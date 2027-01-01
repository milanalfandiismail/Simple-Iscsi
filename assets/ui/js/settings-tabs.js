(function () {
    function initSettingsTabs() {
        const root = document.getElementById('tab-dhcp');
        if (!root || !window.UIFit) return;
        const ctrl = window.UIFit.wireTabs(root, {
            tabSelector: '[data-settings-tab]',
            panelSelector: '[data-settings-panel]',
            activeClass: 'active',
            onShow: (tab, target) => {
                try { localStorage.setItem('simpleiscsi.settingsTab', target); } catch (e) {}
                window.dispatchEvent(new Event('resize'));
            }
        });
        if (!ctrl) return;
        let saved = '';
        try { saved = localStorage.getItem('simpleiscsi.settingsTab') || ''; } catch (e) {}
        const savedTab = saved ? root.querySelector('[data-settings-tab="' + saved + '"]') : null;
        if (savedTab) ctrl.show(savedTab);
    }
    document.addEventListener('DOMContentLoaded', initSettingsTabs);
})();
