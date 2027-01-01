(function () {
    const WINDOW_MS = 300000;
    const MAX_POINTS = 600;
    const TARGETS = {
        cache: { canvas: 'image-cache-chart-canvas', tooltip: 'image-cache-chart-tooltip' },
        dashboard: { canvas: 'dashboard-image-cache-chart-canvas', tooltip: 'dashboard-image-cache-chart-tooltip' }
    };
    const state = { baseline: null, points: [] };

    function toCount(value) {
        const n = Number(value);
        return Number.isFinite(n) && n > 0 ? n : 0;
    }

    function aggregateCaches(caches) {
        const totals = { hits: 0, misses: 0, evictions: 0 };
        Object.values(caches || {}).forEach((cache) => {
            totals.hits += toCount(cache && cache.hits);
            totals.misses += toCount(cache && cache.misses);
            totals.evictions += toCount(cache && cache.evictions);
        });
        return totals;
    }

    function appendSample(target, totals, now) {
        const keys = ['hits', 'misses', 'evictions'];
        const resetBaseline = target.baseline && keys.some((key) => totals[key] < target.baseline[key]);
        const sample = { t: now, hits: 0, misses: 0, evictions: 0 };
        if (target.baseline && !resetBaseline) {
            keys.forEach((key) => {
                sample[key] = Math.max(0, totals[key] - target.baseline[key]);
            });
        }
        target.baseline = { hits: totals.hits, misses: totals.misses, evictions: totals.evictions };
        target.points.push(sample);
        const cutoff = now - WINDOW_MS;
        while (target.points.length && target.points[0].t < cutoff) target.points.shift();
        while (target.points.length > MAX_POINTS) target.points.shift();
        return sample;
    }

    function update(caches, now) {
        const timestamp = Number.isFinite(Number(now)) ? Number(now) : Date.now();
        appendSample(state, aggregateCaches(caches), timestamp);
        if (!window.CacheChartCanvas) return;
        Object.keys(TARGETS).forEach((name) => {
            window.CacheChartCanvas.draw(name, TARGETS[name], state.points, timestamp);
        });
    }

    function reset() {
        state.baseline = null;
        state.points = [];
    }

    function getPoints() {
        return state.points;
    }

    window.CacheChart = { update, reset, aggregateCaches, getPoints, WINDOW_MS, MAX_POINTS };
})();
