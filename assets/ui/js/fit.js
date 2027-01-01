(function (global) {
  const BREAKPOINTS = { sm: 640, md: 768, lg: 1024, xl: 1280, xxl: 1536 };
  const stateMap = new Map();
  const latestOpts = new Map();
  const observers = new WeakMap();
  const observedTables = new WeakSet();

  function calculatePageSize(availableHeight, rowHeight, min = 1, max = 100) {
    const h = Number(availableHeight);
    const r = Number(rowHeight);
    const lo = Math.max(1, Number(min) || 1);
    const hi = Math.max(lo, Number(max) || 100);
    if (!Number.isFinite(h) || h <= 0 || !Number.isFinite(r) || r <= 0) return lo;
    return Math.max(lo, Math.min(hi, Math.floor(h / r)));
  }

  function clampPage(page, total, size) {
    const s = Math.max(1, Number(size) || 1);
    const pages = Math.max(1, Math.ceil(Math.max(0, Number(total) || 0) / s));
    const p = Math.floor(Number(page) || 0);
    return Math.max(0, Math.min(pages - 1, p));
  }

  function slicePage(items, page, size) {
    const list = Array.isArray(items) ? items : [];
    const s = Math.max(1, Number(size) || 1);
    const total = list.length;
    const pages = Math.max(1, Math.ceil(total / s));
    const p = clampPage(page, total, s);
    const start = p * s;
    const end = Math.min(total, start + s);
    return { items: list.slice(start, end), page: p, pages, total, start, end };
  }

  function renderPager(pager, state, total, onChange) {
    if (!pager) return;
    const { page, pages, start, end } = state;
    const prevDisabled = page <= 0 ? ' disabled' : '';
    const nextDisabled = page >= pages - 1 ? ' disabled' : '';
    const info = total === 0 ? '0 dari 0' : `${start + 1}-${end} dari ${total}`;
    pager.innerHTML = `<button type="button" class="btn-secondary px-2 py-1 text-[11px] font-medium cursor-pointer" data-fit-prev${prevDisabled}>Sebelumnya</button>`
      + `<span class="text-[11px] font-mono text-zinc-600 dark:text-zinc-400">Hal ${total === 0 ? 0 : page + 1}/${total === 0 ? 0 : pages} (${info})</span>`
      + `<button type="button" class="btn-secondary px-2 py-1 text-[11px] font-medium cursor-pointer" data-fit-next${nextDisabled}>Berikutnya</button>`;
    const prev = pager.querySelector('[data-fit-prev]');
    const next = pager.querySelector('[data-fit-next]');
    if (prev && !prev.disabled) prev.addEventListener('click', () => onChange(page - 1));
    if (next && !next.disabled) next.addEventListener('click', () => onChange(page + 1));
  }

  function renderPaged(opts) {
    const {
      key, items = [], container, pager, rowMinHeight = 28, min = 1, max = 100,
      render, empty, forcePage = null,
    } = opts || {};
    if (!container || !key) return;
    container.style.overflow = 'hidden';
    latestOpts.set(key, opts);
    const total = Array.isArray(items) ? items.length : 0;
    const prev = stateMap.get(key) || { page: 0, size: 0 };
    const measured = container.clientHeight;
    let size = measured > 0
      ? calculatePageSize(measured, rowMinHeight, min, max)
      : (prev.size > 0 ? prev.size : Math.min(max, Math.max(min, 8)));
    size = Math.max(min, Math.min(max, Math.max(1, Math.min(total || min, size))));
    let result = slicePage(items, forcePage == null ? prev.page : forcePage, size);
    if (total === 0) {
      if (typeof empty === 'function') empty();
      result = slicePage([], 0, size);
    } else {
      let guard = 0;
      while (guard < 150) {
        render(result);
        if (size <= min || container.scrollHeight <= container.clientHeight + 1) break;
        size -= 1;
        result = slicePage(items, result.page, size);
        guard += 1;
      }
    }
    stateMap.set(key, { page: result.page, size });
    renderPager(pager, result, total, (nextPage) => {
      renderPaged({ ...(latestOpts.get(key) || opts), forcePage: nextPage });
    });
    if (!observers.has(container) && typeof ResizeObserver !== 'undefined') {
      let raf = 0;
      const ro = new ResizeObserver(() => {
        cancelAnimationFrame(raf);
        raf = requestAnimationFrame(() => {
          const latest = latestOpts.get(key);
          const s = stateMap.get(key);
          if (latest && s) renderPaged({ ...latest, forcePage: s.page });
        });
      });
      ro.observe(container);
      observers.set(container, ro);
    }
  }

  function labelTable(table) {
    if (!table) return;
    const labels = Array.from(table.querySelectorAll('thead th')).map(th => th.textContent.trim());
    table.querySelectorAll('tbody tr').forEach(tr => {
      Array.from(tr.children).forEach((td, index) => {
        if (td.tagName === 'TD' && !td.hasAttribute('colspan')) {
          td.setAttribute('data-label', labels[index] || '');
        }
      });
    });
  }

  function watchTables(root) {
    const scope = root || (typeof document !== 'undefined' ? document : null);
    if (!scope || typeof scope.querySelectorAll !== 'function') return;
    const tables = Array.from(scope.querySelectorAll('table.fit-table'));
    if (scope.tagName === 'TABLE' && scope.classList.contains('fit-table')) tables.push(scope);
    tables.forEach(table => {
      labelTable(table);
      const tbody = table.querySelector('tbody');
      if (!tbody || observedTables.has(tbody)) return;
      observedTables.add(tbody);
      if (typeof MutationObserver !== 'undefined') {
        new MutationObserver(() => labelTable(table)).observe(tbody, { childList: true });
      }
    });
  }

  function wireTabs(root, options = {}) {
    if (!root) return null;
    const {
      tabSelector, panelSelector, activeClass = 'active', onShow = null,
    } = options;
    const tabs = Array.from(root.querySelectorAll(tabSelector));
    const panels = Array.from(root.querySelectorAll(panelSelector));
    const show = (tab) => {
      const target = tab.dataset.fitTarget || tab.dataset.settingsTab || tab.dataset.modalTab
        || tab.dataset.tab || '';
      tabs.forEach(t => t.classList.toggle(activeClass, t === tab));
      panels.forEach(p => {
        const id = p.dataset.settingsPanel || p.dataset.modalPanel || p.dataset.fitPanel || p.dataset.panel || '';
        p.classList.toggle(activeClass, id === target);
      });
      if (typeof onShow === 'function') onShow(tab, target);
    };
    tabs.forEach(tab => {
      if (tab.dataset.fitBound === '1') return;
      tab.dataset.fitBound = '1';
      tab.addEventListener('click', () => show(tab));
    });
    const initial = tabs.find(t => t.classList.contains(activeClass)) || tabs[0];
    if (initial) show(initial);
    return { show, tabs, panels };
  }

  global.UIFit = {
    BREAKPOINTS, calculatePageSize, clampPage, slicePage, renderPaged,
    watchTables, labelTable, wireTabs,
  };
})(typeof window !== 'undefined' ? window : globalThis);
