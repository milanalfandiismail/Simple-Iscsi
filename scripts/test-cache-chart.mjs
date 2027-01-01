import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

const canvasCode = fs.readFileSync('assets/ui/js/cache-chart-canvas.js', 'utf8');
const chartCode = fs.readFileSync('assets/ui/js/cache-chart.js', 'utf8');
const context = { window: { devicePixelRatio: 1, addEventListener() {} } };
vm.createContext(context);
vm.runInContext(canvasCode, context);
vm.runInContext(chartCode, context);
const chart = context.window.CacheChart;
const canvasApi = context.window.CacheChartCanvas;
assert.ok(chart && typeof chart.update === 'function', 'CacheChart API tersedia');
assert.ok(canvasApi && typeof canvasApi.nearestPoint === 'function', 'CacheChartCanvas API tersedia');

const aggregate = chart.aggregateCaches({
    '11': { hits: 80, misses: 20, evictions: 5 },
    '12': { hits: 10, misses: 30, evictions: 0 },
    broken: { hits: -4, misses: '2' }
});
assert.equal(aggregate.hits, 90);
assert.equal(aggregate.misses, 52);
assert.equal(aggregate.evictions, 5);
assert.equal(chart.WINDOW_MS, 300000);

chart.reset();
chart.update({ a: { hits: 10, misses: 5, evictions: 1 } }, 1000);
let points = chart.getPoints();
assert.equal(points.length, 1);
assert.equal(points[0].t, 1000);
assert.equal(points[0].hits, 0);
assert.equal(points[0].misses, 0);
assert.equal(points[0].evictions, 0);

chart.update({ a: { hits: 16, misses: 8, evictions: 2 } }, 2000);
points = chart.getPoints();
assert.equal(points[1].hits, 6);
assert.equal(points[1].misses, 3);
assert.equal(points[1].evictions, 1);

chart.update({ a: { hits: 2, misses: 1, evictions: 0 } }, 3000);
points = chart.getPoints();
assert.equal(points[2].hits, 0);
assert.equal(points[2].misses, 0);
assert.equal(points[2].evictions, 0);

chart.update({ a: { hits: 5, misses: 1, evictions: 1 } }, 4000);
points = chart.getPoints();
assert.equal(points[3].hits, 3);
assert.equal(points[3].misses, 0);
assert.equal(points[3].evictions, 1);

chart.reset();
chart.update({ a: { hits: 1, misses: 0, evictions: 0 } }, 1000);
chart.update({ a: { hits: 2, misses: 0, evictions: 0 } }, 200000);
chart.update({ a: { hits: 3, misses: 0, evictions: 0 } }, 400000);
points = chart.getPoints();
assert.equal(points.length, 2);
assert.equal(points[0].t, 200000);
assert.equal(points[1].t, 400000);
assert.equal(points[1].hits, 1);

chart.reset();
for (let i = 0; i < 620; i++) {
    chart.update({ a: { hits: i, misses: 0, evictions: 0 } }, 1000 + i * 10);
}
assert.equal(chart.getPoints().length, chart.MAX_POINTS);
assert.equal(chart.MAX_POINTS, 600);

const nearest = [
    { t: 1000, hits: 1 },
    { t: 2000, hits: 2 },
    { t: 3000, hits: 3 }
];
assert.equal(canvasApi.nearestPoint(nearest, 0, 1000, 3000).t, 1000);
assert.equal(canvasApi.nearestPoint(nearest, 0.5, 1000, 3000).t, 2000);
assert.equal(canvasApi.nearestPoint(nearest, 1, 1000, 3000).t, 3000);
assert.equal(canvasApi.nearestPoint(nearest, 2, 1000, 3000).t, 3000);
assert.equal(canvasApi.nearestPoint([], 0.5, 1000, 3000), null);
assert.equal(canvasApi.timeRatio(2000, 1000, 3000), 0.5);
assert.equal(canvasApi.timeRatio(1000, 1000, 1000), 1);

const listeners = {};
const ctx = {
    setTransform() {}, clearRect() {}, beginPath() {}, moveTo() {}, lineTo() {},
    stroke() {}, arc() {}, fill() {}, fillText() {},
    strokeStyle: '', fillStyle: '', lineWidth: 0, lineJoin: '', lineCap: '',
    font: '', textAlign: '', textBaseline: ''
};
const canvas = {
    width: 0, height: 0, clientWidth: 600, clientHeight: 220,
    getContext() { return ctx; },
    getBoundingClientRect() { return { left: 10, top: 20, width: 600, height: 220 }; },
    addEventListener(type, fn) { listeners[type] = fn; }
};
const tooltip = {
    style: { display: 'none' }, innerHTML: '', offsetWidth: 120, offsetHeight: 64
};
const elements = { 'image-cache-chart-canvas': canvas, 'image-cache-chart-tooltip': tooltip };
const domContext = {
    window: {
        devicePixelRatio: 1,
        addEventListener() {}
    },
    document: {
        documentElement: { classList: { contains() { return false; } } },
        getElementById(id) { return elements[id] || null; }
    }
};
vm.createContext(domContext);
vm.runInContext(canvasCode, domContext);
vm.runInContext(chartCode, domContext);
const domChart = domContext.window.CacheChart;
const base = 1000000;
domChart.update({ a: { hits: 10, misses: 5, evictions: 1 } }, base);
domChart.update({ a: { hits: 16, misses: 8, evictions: 2 } }, base + 1000);
assert.equal(canvas.width, 600);
assert.equal(canvas.height, 220);
listeners.pointermove({ clientX: 598, clientY: 120 });
assert.equal(tooltip.style.display, 'block');
assert.ok(tooltip.innerHTML.includes('Hit: 6'));
assert.ok(tooltip.innerHTML.includes('Miss: 3'));
assert.ok(tooltip.innerHTML.includes('Evict: 1'));
assert.equal(tooltip.style.left, '472px');
listeners.pointerleave();
assert.equal(tooltip.style.display, 'none');

const html = fs.readFileSync('assets/ui/partials/vhd.html', 'utf8');
const dashboard = fs.readFileSync('assets/ui/partials/dashboard.html', 'utf8');
const scripts = fs.readFileSync('assets/ui/partials/scripts.html', 'utf8');
const inputCss = fs.readFileSync('assets/ui/input.css', 'utf8');
const chartCss = fs.readFileSync('assets/ui/css/cache-chart.css', 'utf8');
for (const [source, prefix] of [[html, ''], [dashboard, 'dashboard-']]) {
    for (const id of ['image-cache-chart-canvas', 'image-cache-chart-tooltip']) {
        assert.ok(source.includes(`id="${prefix}${id}"`), `ID ${prefix}${id} ada`);
    }
    assert.ok(source.includes('Cache Performance'));
    assert.ok(source.includes('Hit') && source.includes('Miss') && source.includes('Evict'));
    assert.ok(!/overflow-x-auto|truncate|line-clamp/.test(source), 'tidak ada overflow/truncate');
    assert.ok(!/cache-hit-rate|cache-total-|cache-chart-pager|cache-chart-prev|cache-chart-next|cache-chart-page/.test(source), 'tidak ada ringkasan/pager lama');
}
assert.ok(scripts.indexOf('js/cache-chart-canvas.js') > -1, 'script canvas dimuat');
assert.ok(scripts.indexOf('js/cache-chart-canvas.js') < scripts.indexOf('js/cache-chart.js'), 'canvas dimuat sebelum chart');
assert.ok(inputCss.includes('./css/cache-chart.css'), 'CSS cache-chart diimpor');
assert.ok(chartCss.includes('.cache-chart-tooltip') && !chartCss.includes('.cache-bar'));

console.log('cache-chart tests PASS');
