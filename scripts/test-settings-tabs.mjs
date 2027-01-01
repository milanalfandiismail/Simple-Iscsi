import fs from 'node:fs';
import assert from 'node:assert/strict';

const read = (p) => fs.readFileSync(p, 'utf8');
const html = read('assets/ui/partials/settings.html');
const js = read('assets/ui/js/settings-tabs.js');
const css = read('assets/ui/css/settings.css');
const input = read('assets/ui/input.css');
const scripts = read('assets/ui/partials/scripts.html');

const tabs = ['server', 'dhcp', 'ccboot', 'tftp', 'tftp-folders'];
for (const name of tabs) {
  assert.ok(html.includes(`data-settings-tab="${name}"`), `tab ${name}`);
  assert.ok(html.includes(`data-settings-panel="${name}"`), `panel ${name}`);
}
const groupIds = {
  server: ['set-server-address', 'set-server-port', 'set-gamedisk-iqn'],
  dhcp: ['set-dhcp-auto-add', 'set-dhcp-rename-boot', 'set-dhcp-enabled', 'set-dhcp-next', 'set-dhcp-start-ip', 'set-dhcp-end-ip', 'set-dhcp-mask', 'set-dhcp-gateway', 'set-dhcp-dns', 'add-nic-ip-input', 'nic-ips-list-container'],
  ccboot: ['global-ccachex-enabled', 'global-ccboot-cmd-enabled', 'ccboot-cmd-status'],
  tftp: ['set-tftp-dir', 'set-pxe-default'],
  'tftp-folders': ['tftp-folder-hint', 'tftp-folders-tbody'],
};
for (const [panel, ids] of Object.entries(groupIds)) {
  const start = html.indexOf(`data-settings-panel="${panel}"`);
  assert.ok(start >= 0, `panel ${panel} ada`);
  const next = tabs.map((n) => html.indexOf(`data-settings-panel="${n}"`, start + 1)).filter((i) => i > start);
  const end = next.length ? Math.min(...next) : html.length;
  const chunk = html.slice(start, end);
  for (const id of ids) assert.ok(chunk.includes(`id="${id}"`), `${panel} memuat ${id}`);
}
assert.ok(html.includes('id="tab-dhcp"'), 'section id tetap tab-dhcp');
assert.ok(html.includes('id="settings-form"'), 'form id tetap settings-form');
const formPos = html.indexOf('id="settings-form"');
const firstPanel = Math.min(...tabs.map((n) => html.indexOf(`data-settings-panel="${n}"`)));
assert.ok(formPos > 0 && formPos < firstPanel, 'semua panel berada di dalam form');
const ids = [...html.matchAll(/id="([^"]+)"/g)].map((m) => m[1]);
assert.equal(new Set(ids).size, ids.length, 'tidak ada ID duplikat');
assert.match(js, /window\.SettingsTabs\s*=/, 'export SettingsTabs');
assert.match(js, /DOMContentLoaded/, 'init saat DOMContentLoaded');
assert.match(css, /\.settings-panel\s*\{[^}]*display:\s*none/);
assert.match(css, /\.settings-panel\.active\s*\{[^}]*display:\s*block/);
assert.match(input, /@import\s+["']\.\/css\/settings\.css["']/);
assert.ok(scripts.includes('js/settings-tabs.js'), 'scripts memuat settings-tabs.js');
assert.ok(scripts.indexOf('js/settings-tabs.js') > scripts.indexOf('js/pxe.js'), 'settings-tabs setelah pxe');
console.log('PASS settings-tabs static');
