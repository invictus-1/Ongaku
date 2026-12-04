// Local check only: compiles tokens.json to CSS and wraps each preview into a standalone page
// under design/.harness/ (not part of the published system). Open .harness/index.html.
import { readFileSync, writeFileSync, mkdirSync, readdirSync, existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';
const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const T = JSON.parse(readFileSync(join(root, 'project/tokens.json'), 'utf8'));
const first = T.color.themes[0].id;
const val = (v) => (typeof v === 'string' && /^\{.+\}$/.test(v) ? `var(--${v.slice(1, -1)})` : v);
let css = '';
for (const th of T.color.themes) {
  const sel = th.id === first ? `:root, [data-theme="${th.id}"]` : `[data-theme="${th.id}"]`;
  css += sel + ' {\n';
  for (const t of T.color.tokens) css += `  --${t.name}: ${val(typeof t.value === 'string' ? t.value : (t.value[th.id] ?? t.value[first]))};\n`;
  for (const t of T.shadow.tokens) css += `  --${t.name}: ${typeof t.value === 'string' ? t.value : (t.value[th.id] ?? t.value[first])};\n`;
  css += '}\n';
}
css += ':root {\n';
for (const fam of ['spacing', 'radius', 'size']) for (const t of T[fam].tokens) css += `  --${t.name}: ${t.value};\n`;
for (const [k, v] of Object.entries(T.type.families)) css += `  --font-${k}: ${v};\n`;
css += '}\n';
const out = join(root, '.harness'); mkdirSync(out, { recursive: true });
writeFileSync(join(out, 'tokens.css'), css);
const comps = readdirSync(join(root, 'project/components'), { withFileTypes: true }).filter((d) => d.isDirectory() && existsSync(join(root, 'project/components', d.name, 'preview.html'))).map((d) => d.name);
const head = `<link rel="stylesheet" href="tokens.css"><link rel="stylesheet" href="../project/components/bundle.css">
<script src="https://cdn.jsdelivr.net/npm/react@18.3.1/umd/react.production.min.js"></script>
<script src="https://cdn.jsdelivr.net/npm/react-dom@18.3.1/umd/react-dom.production.min.js"></script>
<script src="../project/components/bundle.js"></script>
<script>var q=new URLSearchParams(location.search).get('theme'); if(q) document.documentElement.setAttribute('data-theme', q); else document.documentElement.setAttribute('data-theme','${first}'); window.addEventListener('error',function(e){document.title='ERROR '+e.message;});</script>`;
for (const c of comps) {
  const src = readFileSync(join(root, 'project/components', c, 'preview.html'), 'utf8');
  writeFileSync(join(out, c + '.html'), src.replace('<head>', '<head>' + head));
}
writeFileSync(join(out, 'index.html'), `<!doctype html><meta charset="utf-8"><body style="font-family:sans-serif">${comps.map((c) => `<a href="${c}.html">${c}</a>`).join(' · ')}</body>`);
console.log(comps.length, 'pages in .harness');
