import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

const code = fs.readFileSync('assets/ui/js/cache-chart.js', 'utf8');
const context = { window: {} };
vm.createContext(context);
vm.runInContext(code, context);
const chart = context.window.CacheChart;
assert.ok(chart && typeof chart.buildModel === 'function', 'CacheChart API tersedia');

const caches = {
    '11': { hits: 80, misses: 20, evictions: 5 },
    '12': { hits: 10, misses: 30, evictions: 0 }
};
const model = chart.buildModel(caches, 0, 1);
assert.equal(model.entries.length, 1);
assert.equal(model.entries[0].key, '11');
assert.equal(model.totals.hits, 90);
assert.equal(model.totals.misses, 50);
assert.equal(model.totals.evictions, 5);
assert.ok(Math.abs(model.hitRate - (90 / 140) * 100) < 0.0001);
assert.equal(model.maxValue, 80);
assert.equal(model.totalPages, 2);
assert.equal(chart.buildModel(caches, 99, 1).page, 1);

assert.equal(chart.computeBarPercent(40, 80), 50);
assert.equal(chart.computeBarPercent(0, 80), 0);
assert.equal(chart.computeBarPercent(1, 1000), 2);

const many = {};
for (let i = 0; i < 7; i++) many[`im${i}`] = { hits: i + 1, misses: 1, evictions: 0 };
const paged = chart.buildModel(many, 1, 6);
assert.equal(paged.entries.length, 1);
assert.equal(paged.page, 1);
assert.equal(paged.totalPages, 2);

const empty = chart.buildModel({}, 0, 6);
assert.equal(empty.entries.length, 0);
assert.equal(empty.maxValue, 1);
assert.equal(empty.hitRate, 0);
assert.equal(empty.totalPages, 1);

const elements = {};
function fakeElement(id) {
    if (!elements[id]) {
        elements[id] = {
            id, textContent: '', innerHTML: '', style: {}, dataset: {}, disabled: false,
            addEventListener() {}
        };
    }
    return elements[id];
}
const domContext = {
    window: {},
    document: {
        getElementById: fakeElement,
        addEventListener() {}
    }
};
vm.createContext(domContext);
vm.runInContext(code, domContext);
domContext.window.CacheChart.update({ '11': { hits: 10, misses: 5, evictions: 2 } });
assert.equal(elements['cache-hit-rate'].textContent, '66.7%');
assert.equal(elements['image-cache-chart-pager'].style.display, 'none');
assert.ok(elements['image-cache-chart-body'].innerHTML.includes('cache-chart-wrap'));
assert.ok(elements['image-cache-chart-body'].innerHTML.includes('cache-bar-hit'));
assert.ok(elements['image-cache-chart-body'].innerHTML.includes('cache-bar-miss'));
assert.ok(elements['image-cache-chart-body'].innerHTML.includes('cache-bar-evict'));
domContext.window.CacheChart.update(Object.fromEntries(Array.from({ length: 7 }, (_, i) => [`im${i}`, { hits: 1, misses: 0, evictions: 0 }])));
assert.equal(elements['image-cache-chart-pager'].style.display, '');
assert.equal(elements['cache-chart-page'].textContent, '1 / 2');
assert.equal(elements['cache-chart-prev'].disabled, true);
assert.equal(elements['cache-chart-next'].disabled, false);
domContext.window.CacheChart.updateDashboard({ '11': { hits: 10, misses: 5, evictions: 2 } });
assert.equal(elements['dashboard-cache-hit-rate'].textContent, '66.7%');
assert.equal(elements['dashboard-image-cache-chart-pager'].style.display, 'none');
assert.ok(elements['dashboard-image-cache-chart-body'].innerHTML.includes('cache-chart-wrap'));
assert.ok(elements['dashboard-image-cache-chart-body'].innerHTML.includes('cache-bar-hit'));
domContext.window.CacheChart.updateDashboard(Object.fromEntries(Array.from({ length: 7 }, (_, i) => [`im${i}`, { hits: 1, misses: 0, evictions: 0 }])));
assert.equal(elements['dashboard-image-cache-chart-pager'].style.display, '');
assert.equal(elements['dashboard-cache-chart-page'].textContent, '1 / 2');
assert.equal(elements['dashboard-cache-chart-next'].disabled, false);

const html = fs.readFileSync('assets/ui/partials/vhd.html', 'utf8');
const dashboard = fs.readFileSync('assets/ui/partials/dashboard.html', 'utf8');
const scripts = fs.readFileSync('assets/ui/partials/scripts.html', 'utf8');
const inputCss = fs.readFileSync('assets/ui/input.css', 'utf8');
for (const id of ['image-cache-chart-body', 'cache-hit-rate', 'cache-total-hits', 'cache-total-misses', 'cache-total-evictions', 'image-cache-chart-pager', 'cache-chart-prev', 'cache-chart-page', 'cache-chart-next']) {
    assert.ok(html.includes(`id="${id}"`), `ID ${id} ada`);
}
assert.ok(html.includes('Cache Performance'));
assert.ok(!/overflow-x-auto|truncate|line-clamp/.test(html), 'tidak ada overflow/truncate di vhd.html');
for (const id of ['dashboard-image-cache-chart-body', 'dashboard-cache-hit-rate', 'dashboard-cache-total-hits', 'dashboard-cache-total-misses', 'dashboard-cache-total-evictions', 'dashboard-image-cache-chart-pager', 'dashboard-cache-chart-prev', 'dashboard-cache-chart-page', 'dashboard-cache-chart-next']) {
    assert.ok(dashboard.includes(`id="${id}"`), `ID dashboard ${id} ada`);
}
assert.ok(dashboard.includes('Cache Performance'));
assert.ok(!/overflow-x-auto|truncate|line-clamp/.test(dashboard), 'tidak ada overflow/truncate di dashboard.html');
assert.ok(scripts.includes('js/cache-chart.js'), 'script cache-chart dimuat');
assert.ok(inputCss.includes('./css/cache-chart.css'), 'CSS cache-chart diimpor');

console.log('cache-chart tests PASS');
