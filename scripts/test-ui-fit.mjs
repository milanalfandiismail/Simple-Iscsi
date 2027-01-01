import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import assert from 'node:assert/strict';

const root = process.cwd();
const read = (rel) => fs.readFileSync(path.join(root, rel), 'utf8');
const unitOnly = process.argv.includes('--unit');

function loadFit() {
  const ctx = vm.createContext({ window: {}, console });
  vm.runInContext(read('assets/ui/js/fit.js'), ctx);
  return ctx.window.UIFit;
}

function testFit() {
  const fit = loadFit();
  assert.ok(fit, 'UIFit global tersedia');
  assert.equal(fit.calculatePageSize(720, 36, 1, 30), 20);
  assert.equal(fit.calculatePageSize(50, 36, 1, 30), 1);
  assert.equal(fit.calculatePageSize(0, 36, 1, 30), 1);
  assert.equal(fit.calculatePageSize(5000, 36, 1, 30), 30);
  assert.equal(fit.calculatePageSize(-1, 36, 1, 30), 1);
  assert.equal(fit.clampPage(9, 25, 10), 2);
  assert.equal(fit.clampPage(-1, 0, 10), 0);
  assert.equal(fit.clampPage(5, 25, 10), 2);
  const sliced = fit.slicePage(Array.from({ length: 25 }, (_, i) => i), 2, 10);
  assert.deepEqual(sliced.items, [20, 21, 22, 23, 24]);
  assert.equal(sliced.pages, 3);
  assert.equal(sliced.start, 20);
  assert.equal(sliced.end, 25);
  assert.equal(sliced.page, 2);
  const empty = fit.slicePage([], 0, 10);
  assert.equal(empty.total, 0);
  assert.equal(empty.pages, 1);
  assert.deepEqual(empty.items, []);
  console.log('PASS unit: fit helper');
}

function listFiles(dir, ext) {
  const full = path.join(root, dir);
  if (!fs.existsSync(full)) return [];
  return fs.readdirSync(full).filter((f) => f.endsWith(ext)).map((f) => `${dir}/${f}`);
}

function audit() {
  const css = read('assets/ui/input.css');
  assert.match(css, /@import\s+["']\.\/css\/fit\.css["']/, 'input.css import fit.css');
  const scripts = read('assets/ui/partials/scripts.html');
  assert.ok(scripts.indexOf('js/fit.js') > 0, 'scripts.html memuat fit.js');
  assert.ok(scripts.indexOf('js/fit.js') < scripts.indexOf('js/core.js'), 'fit.js sebelum core.js');
  const head = read('assets/ui/partials/head.html');
  assert.match(head, /fit-app/, 'head.html memakai fit-app');
  const fitFiles = ['assets/ui/css/fit.css', 'assets/ui/css/fit-layout.css', 'assets/ui/css/fit-components.css'];
  const fitCss = fitFiles.map((f) => read(f)).join('\n');
  for (const token of ['100dvh', '.fit-list', '.fit-pager', '.fit-card-table', '.fit-modal-panel', '.fit-tab-panel']) {
    assert.ok(fitCss.includes(token), `fit.css memuat ${token}`);
  }
  const files = [
    ...listFiles('assets/ui/partials', '.html'),
    ...listFiles('assets/ui/js', '.js'),
    ...listFiles('assets/ui/css', '.css'),
    'scripts/test-ui-fit.mjs',
  ];
  const errors = [];
  const banned = [
    /overflow-auto/g, /overflow-scroll/g,
    /overflow-x-auto/g, /overflow-y-auto/g,
    /overflow-x-scroll/g, /overflow-y-scroll/g,
    /min-w-max/g, /text-ellipsis/g, /line-clamp-/g,
    /\btruncate\b/g,
  ];
  const fontBanned = /text-\[(?:8|9|10)px\]/g;
  const iconButton = /<button[^>]*>\s*(?:↻|×|✕|⟳)\s*<\/button>/g;
  for (const file of files) {
    const text = read(file);
    if (file !== 'scripts/test-ui-fit.mjs') {
      for (const re of banned) {
        const match = text.match(re);
        if (match) errors.push(`${file}: '${match[0]}'`);
      }
      const fonts = text.match(fontBanned);
      if (fonts && !/assets\/ui\/css\/fit.*\.css$/.test(file)) errors.push(`${file}: '${fonts[0]}'`);
      const icons = text.match(iconButton);
      if (icons) errors.push(`${file}: tombol ikon-only '${icons[0].slice(0, 40)}'`);
    }
    if (file !== 'scripts/test-ui-fit.mjs') {
      const lines = text.split(/\r?\n/).length;
      if (lines > 200) errors.push(`${file}: ${lines} baris (>200)`);
    }
  }
  if (errors.length) {
    console.error('FAIL audit:\n' + errors.join('\n'));
    process.exitCode = 1;
  } else {
    console.log(`PASS audit: ${files.length} file`);
  }
}

testFit();
if (!unitOnly) audit();
