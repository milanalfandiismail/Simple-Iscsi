(function () {
    const PAGE_SIZE = 6;
    const TARGETS = {
        cache: {
            body: 'image-cache-chart-body',
            summary: ['cache-hit-rate', 'cache-total-hits', 'cache-total-misses', 'cache-total-evictions'],
            pager: 'image-cache-chart-pager', prev: 'cache-chart-prev', page: 'cache-chart-page', next: 'cache-chart-next'
        },
        dashboard: {
            body: 'dashboard-image-cache-chart-body',
            summary: ['dashboard-cache-hit-rate', 'dashboard-cache-total-hits', 'dashboard-cache-total-misses', 'dashboard-cache-total-evictions'],
            pager: 'dashboard-image-cache-chart-pager', prev: 'dashboard-cache-chart-prev', page: 'dashboard-cache-chart-page', next: 'dashboard-cache-chart-next'
        }
    };
    const state = {
        cache: { caches: {}, page: 0 },
        dashboard: { caches: {}, page: 0 }
    };

    function toCount(value) {
        const n = Number(value);
        return Number.isFinite(n) && n > 0 ? n : 0;
    }

    function formatCount(value) {
        return toCount(value).toLocaleString('id-ID');
    }

    function escapeText(value) {
        return String(value).replace(/[&<>"']/g, (ch) => ({
            '&': '&amp;',
            '<': '&lt;',
            '>': '&gt;',
            '"': '&quot;',
            "'": '&#39;'
        }[ch]));
    }

    function buildModel(caches, pageIndex, pageSize) {
        const safePageSize = Math.max(1, Number(pageSize) || PAGE_SIZE);
        const entries = Object.entries(caches || {}).map(([key, c]) => ({
            key,
            hits: toCount(c && c.hits),
            misses: toCount(c && c.misses),
            evictions: toCount(c && c.evictions),
            used_bytes: toCount(c && c.used_bytes),
            capacity_bytes: toCount(c && c.capacity_bytes)
        }));
        const totals = entries.reduce((acc, entry) => {
            acc.hits += entry.hits;
            acc.misses += entry.misses;
            acc.evictions += entry.evictions;
            return acc;
        }, { hits: 0, misses: 0, evictions: 0 });
        const events = totals.hits + totals.misses;
        const hitRate = events > 0 ? (totals.hits / events) * 100 : 0;
        const totalPages = Math.max(1, Math.ceil(entries.length / safePageSize));
        const page = Math.max(0, Math.min(Number(pageIndex) || 0, totalPages - 1));
        const pageEntries = entries.slice(page * safePageSize, (page + 1) * safePageSize);
        let maxValue = 1;
        pageEntries.forEach((entry) => {
            maxValue = Math.max(maxValue, entry.hits, entry.misses, entry.evictions);
        });
        return {
            entries: pageEntries,
            totals,
            hitRate,
            maxValue,
            page,
            totalPages,
            pageSize: safePageSize,
            totalEntries: entries.length
        };
    }

    function computeBarPercent(value, maxValue) {
        const count = toCount(value);
        if (count <= 0) return 0;
        const max = Math.max(1, toCount(maxValue));
        return Math.max(2, Math.min(100, (count / max) * 100));
    }

    function setText(id, value) {
        if (typeof document === 'undefined') return;
        const el = document.getElementById(id);
        if (el) el.textContent = value;
    }

    function renderSummary(model, ids) {
        const values = [`${model.hitRate.toFixed(1)}%`, formatCount(model.totals.hits), formatCount(model.totals.misses), formatCount(model.totals.evictions)];
        ids.summary.forEach((id, i) => setText(id, values[i]));
    }

    function barMarkup(entry, metric, label, cls, maxValue) {
        const value = entry[metric];
        const pct = computeBarPercent(value, maxValue).toFixed(2);
        return `<div class="cache-bar-item" title="${label}: ${formatCount(value)}">
            <span class="cache-bar-value">${formatCount(value)}</span>
            <div class="cache-bar-track"><span class="cache-bar ${cls}" style="height:${pct}%"></span></div>
        </div>`;
    }

    function renderChart(model, ids) {
        if (typeof document === 'undefined') return;
        const body = document.getElementById(ids.body);
        if (!body) return;
        if (model.totalEntries === 0) {
            body.innerHTML = '<div class="py-10 px-5 text-center text-[12px] text-zinc-500 dark:text-zinc-400">Belum ada cache aktif.</div>';
            return;
        }
        const groups = model.entries.map((entry) => {
            const bars = barMarkup(entry, 'hits', 'Hit', 'cache-bar-hit', model.maxValue)
                + barMarkup(entry, 'misses', 'Miss', 'cache-bar-miss', model.maxValue)
                + barMarkup(entry, 'evictions', 'Evict', 'cache-bar-evict', model.maxValue);
            return `<div class="cache-chart-group">
                <div class="cache-chart-plot"><div class="cache-chart-bars">${bars}</div></div>
                <div class="cache-chart-label" title="${escapeText(entry.key)}">${escapeText(entry.key)}</div>
            </div>`;
        }).join('');
        const midValue = formatCount(Math.round(model.maxValue / 2));
        body.innerHTML = `<div class="cache-chart-wrap">
            <div class="cache-chart-axis"><span>${formatCount(model.maxValue)}</span><span>${midValue}</span><span>0</span></div>
            <div class="cache-chart-groups">${groups}</div>
        </div>`;
    }

    function renderPager(model, ids) {
        if (typeof document === 'undefined') return;
        const pager = document.getElementById(ids.pager);
        if (!pager) return;
        const prev = document.getElementById(ids.prev);
        const next = document.getElementById(ids.next);
        if (model.totalPages <= 1) {
            pager.style.display = 'none';
            return;
        }
        pager.style.display = '';
        setText(ids.page, `${model.page + 1} / ${model.totalPages}`);
        if (prev) prev.disabled = model.page <= 0;
        if (next) next.disabled = model.page >= model.totalPages - 1;
    }

    function bindPager(name, ids) {
        if (typeof document === 'undefined') return;
        const prev = document.getElementById(ids.prev);
        const next = document.getElementById(ids.next);
        if (prev && !prev.dataset.chartBound) {
            prev.dataset.chartBound = '1';
            prev.addEventListener('click', () => setPage(state[name].page - 1, name));
        }
        if (next && !next.dataset.chartBound) {
            next.dataset.chartBound = '1';
            next.addEventListener('click', () => setPage(state[name].page + 1, name));
        }
    }

    function updateFor(name, caches) {
        const ids = TARGETS[name];
        const target = state[name];
        if (!ids || !target) return;
        target.caches = caches || {};
        const probe = buildModel(target.caches, target.page, PAGE_SIZE);
        target.page = probe.page;
        const model = buildModel(target.caches, target.page, PAGE_SIZE);
        renderSummary(model, ids);
        renderChart(model, ids);
        renderPager(model, ids);
        bindPager(name, ids);
    }

    function update(caches) { updateFor('cache', caches); }
    function updateDashboard(caches) { updateFor('dashboard', caches); }

    function setPage(pageIndex, name = 'cache') {
        if (!state[name]) return;
        state[name].page = Number(pageIndex) || 0;
        updateFor(name, state[name].caches);
    }

    window.CacheChart = { update, updateDashboard, setPage, buildModel, computeBarPercent };

    if (typeof document !== 'undefined') {
        document.addEventListener('DOMContentLoaded', () => {
            Object.keys(TARGETS).forEach((name) => bindPager(name, TARGETS[name]));
        });
    }
})();
