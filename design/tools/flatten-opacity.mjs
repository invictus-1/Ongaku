// Makes a drawing in crates/ongaku-app/assets/rooms quicker to render without changing how it looks.
// node design/tools/flatten-opacity.mjs <file.svg>...
//
// `opacity` on a shape makes the renderer paint it on a layer of its own first. A shape that only
// has a fill or only a stroke looks the same with that opacity on the paint itself. Run this on a
// new or changed drawing before it goes into the app.
import { readFileSync, writeFileSync } from 'node:fs';

for (const file of process.argv.slice(2)) {
  let moved = 0;
  const out = readFileSync(file, 'utf8').replace(/<(path|rect|ellipse|circle)\b([^>]*?)(\/?)>/g, (all, tag, attrs, end) => {
    const get = (name) => new RegExp(`\\s${name}="([^"]*)"`).exec(attrs)?.[1];
    const opacity = get('opacity');
    if (opacity === undefined) return all;
    const fills = get('fill') !== 'none';
    const strokes = (get('stroke') ?? 'none') !== 'none';
    if (fills && strokes) return all;
    const paint = fills ? 'fill-opacity' : 'stroke-opacity';
    const value = Number((Number(opacity) * Number(get(paint) ?? 1)).toFixed(4));
    moved++;
    const rest = attrs.replace(/\sopacity="[^"]*"/, '').replace(new RegExp(`\\s${paint}="[^"]*"`), '');
    return `<${tag}${rest}${value === 1 ? '' : ` ${paint}="${value}"`}${end}>`;
  });
  writeFileSync(file, out);
  console.log(`${file}: ${moved} shapes`);
}
