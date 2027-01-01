(function () {
    const PAGE_SIZE = 6;
    let lastCaches = {};
    let currentPage = 0;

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

    function renderSummary(model) {
        setText('cache-hit-rate', `${model.hitRate.toFixed(1)}%`);
        setText('cache-total-hits', formatCount(model.totals.hits));
        setText('cache-total-misses', formatCount(model.totals.misses));
        setText('cache-total-evictions', formatCount(model.totals.evictions));
    }

    function barMarkup(entry, metric, label, cls, maxValue) {
        const value = entry[metric];
        const pct = computeBarPercent(value, maxValue).toFixed(2);
        return `<div class="cache-bar-item" title="${label}: ${formatCount(value)}">
            <span class="cache-bar-value">${formatCount(value)}</span>
            <div class="cache-bar-track"><span class="cache-bar ${cls}" style="height:${pct}%"></span></div>
        </div>`;
    }

    function renderChart(model) {
        if (typeof document === 'undefined') return;
        const body = document.getElementById('image-cache-chart-body');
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

    function renderPager(model) {
        if (typeof document === 'undefined') return;
        const pager = document.getElementById('image-cache-chart-pager');
        if (!pager) return;
        const prev = document.getElementById('cache-chart-prev');
        const next = document.getElementById('cache-chart-next');
        if (model.totalPages <= 1) {
            pager.style.display = 'none';
            return;
        }
        pager.style.display = '';
        setText('cache-chart-page', `${model.page + 1} / ${model.totalPages}`);
        if (prev) prev.disabled = model.page <= 0;
        if (next) next.disabled = model.page >= model.totalPages - 1;
    }

    function bindPager() {
        if (typeof document === 'undefined') return;
        const prev = document.getElementById('cache-chart-prev');
        const next = document.getElementById('cache-chart-next');
        if (prev && !prev.dataset.chartBound) {
            prev.dataset.chartBound = '1';
            prev.addEventListener('click', () => setPage(currentPage - 1));
        }
        if (next && !next.dataset.chartBound) {
            next.dataset.chartBound = '1';
            next.addEventListener('click', () => setPage(currentPage + 1));
        }
    }

    function update(caches) {
        lastCaches = caches || {};
        const probe = buildModel(lastCaches, currentPage, PAGE_SIZE);
        currentPage = probe.page;
        const model = buildModel(lastCaches, currentPage, PAGE_SIZE);
        renderSummary(model);
        renderChart(model);
        renderPager(model);
        bindPager();
    }

    function setPage(pageIndex) {
        currentPage = Number(pageIndex) || 0;
        update(lastCaches);
    }

    window.CacheChart = { update, setPage, buildModel, computeBarPercent };

    if (typeof document !== 'undefined') {
        document.addEventListener('DOMContentLoaded', bindPager);
    }
})();
