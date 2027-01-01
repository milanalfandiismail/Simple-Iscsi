(function () {
    const WINDOW_MS = 300000;
    const PADDING = { top: 12, right: 12, bottom: 10, left: 12 };
    const SERIES = [
        { key: 'hits', label: 'Hit', light: '#10b981', dark: '#34d399' },
        { key: 'misses', label: 'Miss', light: '#f43f5e', dark: '#fb7185' },
        { key: 'evictions', label: 'Evict', light: '#f59e0b', dark: '#fbbf24' }
    ];
    const targets = {};
    function clamp(value, min, max) { return Math.min(max, Math.max(min, value)); }
    function toCount(value) { const n = Number(value); return Number.isFinite(n) && n > 0 ? n : 0; }
    function timeRatio(time, windowStart, windowEnd) {
        if (windowEnd <= windowStart) return 1;
        return clamp((time - windowStart) / (windowEnd - windowStart), 0, 1);
    }
    function nearestPoint(points, ratio, windowStart, windowEnd) {
        if (!points || !points.length) return null;
        const targetTime = windowStart + clamp(ratio, 0, 1) * (windowEnd - windowStart);
        let best = points[0];
        let bestDistance = Math.abs(best.t - targetTime);
        for (let i = 1; i < points.length; i++) {
            const distance = Math.abs(points[i].t - targetTime);
            if (distance < bestDistance) {
                best = points[i];
                bestDistance = distance;
            }
        }
        return best;
    }
    function pad2(value) { return String(value).padStart(2, '0'); }
    function formatTime(ms) {
        const date = new Date(ms);
        return `${pad2(date.getHours())}:${pad2(date.getMinutes())}:${pad2(date.getSeconds())}`;
    }
    function isDark() {
        return typeof document !== 'undefined'
            && document.documentElement
            && document.documentElement.classList.contains('dark');
    }
    function showTooltip(target, point, clientX, clientY) {
        if (!target.tooltip) return;
        target.tooltip.innerHTML = `<div class="cache-tooltip-time">${formatTime(point.t)}</div>`
            + SERIES.map((series) => `<div class="cache-tooltip-row"><span class="cache-tooltip-dot cache-tooltip-${series.key}"></span><span>${series.label}: ${toCount(point[series.key])}</span></div>`).join('');
        target.tooltip.style.display = 'block';
        const rect = target.canvas.getBoundingClientRect();
        const width = rect.width || target.width;
        const height = rect.height || target.height;
        const tipWidth = target.tooltip.offsetWidth || 0;
        const tipHeight = target.tooltip.offsetHeight || 0;
        const left = clamp(clientX - rect.left + 12, 8, Math.max(8, width - tipWidth - 8));
        const top = clamp(clientY - rect.top - tipHeight - 10, 8, Math.max(8, height - tipHeight - 8));
        target.tooltip.style.left = `${left}px`;
        target.tooltip.style.top = `${top}px`;
    }
    function hideTooltip(target) {
        if (target.tooltip) target.tooltip.style.display = 'none';
    }
    function handleMove(target, event) {
        if (!target.points.length) return;
        const rect = target.canvas.getBoundingClientRect();
        const width = rect.width || target.width;
        const plotWidth = Math.max(1, width - PADDING.left - PADDING.right);
        const ratio = (event.clientX - rect.left - PADDING.left) / plotWidth;
        const point = nearestPoint(target.points, ratio, target.now - WINDOW_MS, target.now);
        if (!point) return;
        target.hover = point;
        paint(target);
        showTooltip(target, point, event.clientX, event.clientY);
    }
    function handleLeave(target) {
        target.hover = null;
        hideTooltip(target);
        paint(target);
    }
    function getTarget(name, ids) {
        if (typeof document === 'undefined') return null;
        if (targets[name]) return targets[name];
        const canvas = document.getElementById(ids.canvas);
        if (!canvas) return null;
        const target = {
            canvas,
            tooltip: document.getElementById(ids.tooltip),
            points: [],
            now: 0,
            hover: null,
            width: 0,
            height: 0,
            observer: null
        };
        targets[name] = target;
        canvas.addEventListener('pointermove', (event) => handleMove(target, event));
        canvas.addEventListener('pointerleave', () => handleLeave(target));
        if (window.ResizeObserver) {
            target.observer = new window.ResizeObserver(() => paint(target));
            target.observer.observe(canvas);
        } else if (window.addEventListener) {
            window.addEventListener('resize', () => paint(target));
        }
        return target;
    }
    function paint(target) {
        const canvas = target.canvas;
        const width = canvas.clientWidth || 0;
        const height = canvas.clientHeight || 0;
        if (!width || !height) return;
        target.width = width;
        target.height = height;
        const dpr = (typeof window !== 'undefined' && window.devicePixelRatio) || 1;
        const pixelWidth = Math.round(width * dpr);
        const pixelHeight = Math.round(height * dpr);
        if (canvas.width !== pixelWidth) canvas.width = pixelWidth;
        if (canvas.height !== pixelHeight) canvas.height = pixelHeight;
        const ctx = canvas.getContext('2d');
        if (!ctx) return;
        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        ctx.clearRect(0, 0, width, height);
        const dark = isDark();
        const left = PADDING.left;
        const top = PADDING.top;
        const right = width - PADDING.right;
        const bottom = height - PADDING.bottom;
        const plotWidth = Math.max(1, right - left);
        const plotHeight = Math.max(1, bottom - top);
        ctx.lineWidth = 1;
        ctx.strokeStyle = dark ? 'rgba(113,113,122,0.3)' : 'rgba(161,161,170,0.32)';
        for (let i = 0; i <= 3; i++) {
            const y = top + (plotHeight / 3) * i;
            ctx.beginPath();
            ctx.moveTo(left, y);
            ctx.lineTo(right, y);
            ctx.stroke();
        }
        if (!target.points.length) {
            ctx.fillStyle = dark ? '#a1a1aa' : '#71717a';
            ctx.font = '12px ui-sans-serif, system-ui, sans-serif';
            ctx.textAlign = 'center';
            ctx.textBaseline = 'middle';
            ctx.fillText('Memuat data cache...', width / 2, height / 2);
            return;
        }
        const windowStart = target.now - WINDOW_MS;
        let maxValue = 0;
        target.points.forEach((point) => {
            maxValue = Math.max(maxValue, point.hits, point.misses, point.evictions);
        });
        const scaleMax = Math.max(1, maxValue);
        const xOf = (time) => left + timeRatio(time, windowStart, target.now) * plotWidth;
        const yOf = (value) => bottom - (toCount(value) / scaleMax) * plotHeight;
        SERIES.forEach((series) => {
            const color = dark ? series.dark : series.light;
            ctx.strokeStyle = color;
            ctx.lineWidth = 1.75;
            ctx.lineJoin = 'round';
            ctx.lineCap = 'round';
            ctx.beginPath();
            target.points.forEach((point, index) => {
                const x = xOf(point.t);
                const y = yOf(point[series.key]);
                if (index === 0) ctx.moveTo(x, y);
                else ctx.lineTo(x, y);
            });
            ctx.stroke();
            if (target.points.length === 1) {
                ctx.fillStyle = color;
                ctx.beginPath();
                ctx.arc(xOf(target.points[0].t), yOf(target.points[0][series.key]), 2.5, 0, Math.PI * 2);
                ctx.fill();
            }
        });
        if (target.hover) {
            const x = xOf(target.hover.t);
            ctx.strokeStyle = dark ? 'rgba(161,161,170,0.6)' : 'rgba(113,113,122,0.45)';
            ctx.lineWidth = 1;
            ctx.beginPath();
            ctx.moveTo(x, top);
            ctx.lineTo(x, bottom);
            ctx.stroke();
            SERIES.forEach((series) => {
                ctx.fillStyle = dark ? series.dark : series.light;
                ctx.beginPath();
                ctx.arc(x, yOf(target.hover[series.key]), 3, 0, Math.PI * 2);
                ctx.fill();
            });
        }
    }
    function draw(name, ids, points, now) {
        const target = getTarget(name, ids);
        if (!target) return;
        target.points = points || [];
        target.now = Number(now) || 0;
        if (target.hover && !target.points.includes(target.hover)) {
            target.hover = null;
            hideTooltip(target);
        }
        paint(target);
    }
    window.CacheChartCanvas = { draw, nearestPoint, timeRatio };
})();
