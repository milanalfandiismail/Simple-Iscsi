import fs from 'node:fs';
import path from 'node:path';

const root = path.resolve(import.meta.dirname, '..');
const defaults = [
  'assets/ui/input.css',
  'assets/ui/css/compact.css',
  'assets/ui/css/utilities.css',
  'assets/ui/css/theme.css',
  'assets/ui/css/dark.css',
  'assets/ui/css/responsive.css',
  'assets/ui/partials',
  'assets/ui/js',
];
const args = process.argv.slice(2);
const targets = args.length ? args : defaults;
const files = [];

function addFile(p) {
  if (!fs.existsSync(p)) return;
  const st = fs.statSync(p);
  if (st.isDirectory()) {
    for (const name of fs.readdirSync(p)) addFile(path.join(p, name));
  } else if (/\.(html|js|css|mjs)$/.test(p)) {
    files.push(p);
  }
}

for (const t of targets) addFile(path.resolve(root, t));

const rules = [
  ['overflow-x-auto', /overflow-x-auto/g],
  ['min-w-max', /min-w-max/g],
  ['truncate', /(?<!no-)\btruncate\b/gi],
  ['text-ellipsis', /text-ellipsis/g],
  ['line-clamp', /line-clamp-/g],
];

let errors = 0;
for (const file of files) {
  const rel = path.relative(root, file).replaceAll('\\', '/');
  const text = fs.readFileSync(file, 'utf8');
  const lines = text.split(/\r?\n/);
  for (const [name, re] of rules) {
    lines.forEach((line, i) => {
      re.lastIndex = 0;
      if (re.test(line)) {
        console.log(`${rel}:${i + 1}: forbidden ${name}`);
        errors++;
      }
    });
  }
  if (file.endsWith('.html') || file.endsWith('.js')) {
    const re = /<button\b[^>]*>\s*(?:↻|✎|🗑|⏪)\s*<\/button>/gs;
    let m;
    while ((m = re.exec(text))) {
      const line = text.slice(0, m.index).split('\n').length;
      console.log(`${rel}:${line}: icon-only action button`);
      errors++;
    }
  }
}

const scanAll = !args.length;
const inputFile = path.join(root, 'assets/ui/input.css');
const checkInput = scanAll || files.includes(inputFile);
const input = fs.existsSync(inputFile) ? fs.readFileSync(inputFile, 'utf8') : '';
if (checkInput && !input.includes('@import "./css/compact.css";')) {
  console.log('assets/ui/input.css: missing @import "./css/compact.css";');
  errors++;
}

const clientsFile = path.join(root, 'assets/ui/partials/clients.html');
const checkClients = scanAll || files.includes(clientsFile);
const clients = fs.existsSync(clientsFile) ? fs.readFileSync(clientsFile, 'utf8') : '';
for (const id of ['clients-cards', 'clients-table-wrap']) {
  if (checkClients && !clients.includes(`id="${id}"`)) {
    console.log(`assets/ui/partials/clients.html: missing id="${id}"`);
    errors++;
  }
}

if (errors) {
  console.log(`\n${errors} UI layout violation(s) found.`);
  process.exit(1);
}
console.log(`UI layout audit OK (${files.length} files).`);
