// Builds project/components/bundle.js and project/assets/Icons/*.svg from src/ and tools/icons.mjs.
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';
import { ICONS, svg } from './icons.mjs';
const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const src = readFileSync(join(root, 'src/bundle.src.js'), 'utf8');
const out = src.replace('__ICONS__', JSON.stringify(ICONS));
for (const bad of [/<\/script/i, /<!--/]) if (bad.test(out)) throw new Error('bundle contains ' + bad);
writeFileSync(join(root, 'project/components/bundle.js'), out);
const dir = join(root, 'project/assets/Icons'); mkdirSync(dir, { recursive: true });
for (const n of Object.keys(ICONS)) writeFileSync(join(dir, n + '.svg'), svg(n));
console.log('bundle', out.length, 'bytes;', Object.keys(ICONS).length, 'icons');
