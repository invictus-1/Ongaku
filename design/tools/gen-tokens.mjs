// Generates design/project/tokens.json from the palettes below and checks contrast.
// node design/tools/gen-tokens.mjs
import { writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const here = dirname(fileURLToPath(import.meta.url));

const themes = [
  { id: 'studio', name: 'Studio' },
  { id: 'liner', name: 'Liner notes' },
  { id: 'hifi', name: 'Hi-Fi' },
  { id: 'cassette', name: 'Cassette' },
  { id: 'club', name: 'Club' },
  { id: 'kissa', name: 'Kissa' },
  { id: 'netrunner', name: 'Netrunner' },
  { id: 'synthwave', name: 'Synthwave' },
  // Cozy: a cabin fire; a late-night room over a rainy city; a ramen stall under neon; the last train home.
  { id: 'hearth', name: 'Hearth' },
  { id: 'lofi', name: 'Lo-fi' },
  { id: 'yatai', name: 'Yatai' },
  { id: 'train', name: 'Last train' },
];

// name: [usage, {theme: value}]
const P = {
  bg:               ['App background behind every view; the ground for the library grid and lists.',
    { studio: '#0e0f12', liner: '#f3efe6', hifi: '#060809', cassette: '#eee3cc', club: '#050505', kissa: '#1a120d', netrunner: '#08121a', synthwave: '#110a22', hearth: '#1b100c', lofi: '#15132a', yatai: '#0c0d18', train: '#0a1020' }],
  surface:          ['Sidebar, player bar and side panels: one step off `bg`.',
    { studio: '#15171b', liner: '#faf7f0', hifi: '#0d1112', cassette: '#f6eddb', club: '#0e0e0f', kissa: '#22180f', netrunner: '#0d1a24', synthwave: '#190f30', hearth: '#23150f', lofi: '#1c1934', yatai: '#121423', train: '#0f172b' }],
  'surface-raised': ['Cards, menus, popovers, the now-playing art frame. Never nest raised in raised.',
    { studio: '#1e2127', liner: '#ffffff', hifi: '#151b1d', cassette: '#fffaef', club: '#18181a', kissa: '#2d2117', netrunner: '#142636', synthwave: '#241743', hearth: '#2e1c14', lofi: '#262245', yatai: '#1b1d31', train: '#172238' }],
  'surface-sunken': ['Seek and volume tracks, input wells, the EQ field.',
    { studio: '#08090b', liner: '#e6dfd1', hifi: '#020303', cassette: '#e8dcc3', club: '#000000', kissa: '#110b07', netrunner: '#050b10', synthwave: '#0a0617', hearth: '#120a07', lofi: '#0d0b1c', yatai: '#06070e', train: '#050912' }],
  line:             ['Hairlines between rows and panels. Decorative only: never the sole edge of a control.',
    { studio: '#272a31', liner: '#ddd5c5', hifi: '#1f2a2d', cassette: '#d6c6a4', club: '#262629', kissa: '#3e2f23', netrunner: '#1c3445', synthwave: '#33235a', hearth: '#432a1e', lofi: '#312b55', yatai: '#262944', train: '#1f2c47' }],
  'line-strong':    ['Control edges (inputs, switch tracks, unchecked boxes): at least 3:1 on `surface` and `surface-raised`.',
    { studio: '#6b7280', liner: '#8c8273', hifi: '#4f7c78', cassette: '#87704f', club: '#6e6e74', kissa: '#8a7058', netrunner: '#4a7d9b', synthwave: '#7d68b8', hearth: '#9a7660', lofi: '#7f76b6', yatai: '#71749f', train: '#6580ad' }],
  ink:              ['Primary text and icons on `bg`, `surface`, `surface-raised`, `accent-soft` and `book-soft`.',
    { studio: '#eef0f3', liner: '#1c1915', hifi: '#d6f7f1', cassette: '#2a1c11', club: '#f6f6f1', kissa: '#f2e5d1', netrunner: '#e4f6ff', synthwave: '#fbefff', hearth: '#f7e8da', lofi: '#f1edff', yatai: '#fff3e6', train: '#eef4ff' }],
  'ink-muted':      ['Artist and album lines, secondary labels. Readable on every surface and on the soft tints.',
    { studio: '#a6acb7', liner: '#58514a', hifi: '#86bdb5', cassette: '#5f4a37', club: '#b5b5ae', kissa: '#c7b096', netrunner: '#8db4c9', synthwave: '#c5abe2', hearth: '#d4b8a0', lofi: '#bfb6e2', yatai: '#c7bfd2', train: '#acbedb' }],
  'ink-faint':      ['Track numbers, durations at rest, disabled labels. Still 4.5:1 on `bg`, `surface` and `surface-raised`.',
    { studio: '#868d99', liner: '#6c6459', hifi: '#669a93', cassette: '#715a45', club: '#919189', kissa: '#a68e75', netrunner: '#6f94a9', synthwave: '#a18bc6', hearth: '#b2937b', lofi: '#9d94c8', yatai: '#a19bb3', train: '#8699bb' }],
  accent:           ['Music accent: the play button fill, seek progress, the playing row marker, active nav item. At most one large accent fill per view.',
    { studio: '#ff6b57', liner: '#c9361e', hifi: '#3ef2d0', cassette: '#b84714', club: '#c6ff2e', kissa: '#e6b45c', netrunner: '#ff4f6d', synthwave: '#ff3ea5', hearth: '#ff7a3d', lofi: '#ff8466', yatai: '#ff9a3c', train: '#ffc857' }],
  'accent-ink':     ['Accent used as text (playing track title, links, active tab label) on `bg`, `surface`, `surface-raised` and `accent-soft`.',
    { studio: '#ff8676', liner: '#ad2c16', hifi: '#56f4d8', cassette: '#a83c0c', club: '#d2ff5a', kissa: '#ebbd6d', netrunner: '#ff728a', synthwave: '#ff6cbc', hearth: '#ff9160', lofi: '#ff9c84', yatai: '#ffac5e', train: '#ffd27a' }],
  'accent-soft':    ['Tint behind the playing row, selected items and accent chips.',
    { studio: '#33201d', liner: '#f6dfd5', hifi: '#0e2a25', cassette: '#f5d5bd', club: '#202b0a', kissa: '#3a2a15', netrunner: '#3a1421', synthwave: '#3d1139', hearth: '#3d1e10', lofi: '#3a1f2c', yatai: '#3a2212', train: '#33280f' }],
  'on-accent':      ['Text and icons on an `accent` fill (the play button glyph).',
    { studio: '#1c0c09', liner: '#ffffff', hifi: '#03140f', cassette: '#ffffff', club: '#0a0f00', kissa: '#1f1405', netrunner: '#1c0309', synthwave: '#210011', hearth: '#210a00', lofi: '#240a04', yatai: '#1f0d00', train: '#1f1600' }],
  book:             ['Audiobook accent: the resume button, book progress, bookmark markers on the seek bar, the Audiobooks nav group. Lighter or darker than `accent` in every theme, never hue alone.',
    { studio: '#7fd4bb', liner: '#2c4a8c', hifi: '#f2962a', cassette: '#134f52', club: '#ff4fa3', kissa: '#d4714d', netrunner: '#2de2e6', synthwave: '#ffb84d', hearth: '#b9e0b0', lofi: '#a8f0dc', yatai: '#8a63ff', train: '#4ea8ff' }],
  'book-ink':       ['Book accent as text (current chapter, bookmark time) on `bg`, `surface`, `surface-raised` and `book-soft`.',
    { studio: '#8fdcc5', liner: '#2c4a8c', hifi: '#ffc46e', cassette: '#134f52', club: '#ff7dbb', kissa: '#e08a68', netrunner: '#5beaee', synthwave: '#ffc46e', hearth: '#b9e0b0', lofi: '#a8f0dc', yatai: '#b7a0ff', train: '#72baff' }],
  'book-soft':      ['Tint behind the current chapter, bookmark chips and book badges.',
    { studio: '#17302a', liner: '#dfe5f2', hifi: '#2c210e', cassette: '#cfe5df', club: '#3a0f25', kissa: '#3c2219', netrunner: '#0a3036', synthwave: '#3a2414', hearth: '#1f2e1d', lofi: '#173030', yatai: '#241a45', train: '#0f2a47' }],
  'on-book':        ['Text and icons on a `book` fill.',
    { studio: '#0a1f19', liner: '#ffffff', hifi: '#1c1000', cassette: '#ffffff', club: '#1a0010', kissa: '#1c0b05', netrunner: '#02191b', synthwave: '#241200', hearth: '#0e1d0c', lofi: '#0a2420', yatai: '#0f0626', train: '#001326' }],
  'viz-low':        ['Visualizer and level meter, quiet range. 3:1 on `bg` and `surface-sunken`.',
    { studio: '{accent}', liner: '{accent}', hifi: '{accent}', cassette: '{book}', club: '{accent}', kissa: '{accent}', netrunner: '{book}', synthwave: '{accent}', hearth: '{accent}', lofi: '{accent}', yatai: '{accent}', train: '{accent}' }],
  'viz-mid':        ['Visualizer, middle range.',
    { studio: '#ffb36b', liner: '#b25a12', hifi: '#b8f25e', cassette: '#9a6608', club: '#ff4fa3', kissa: '#f0d39a', netrunner: '#f7f36a', synthwave: '#ff8a3d', hearth: '#ffc06b', lofi: '#ffc6a8', yatai: '#ffd36e', train: '#ff8f6b' }],
  'viz-peak':       ['Visualizer peaks and clip lights only.',
    { studio: '#fff0d8', liner: '#1c1915', hifi: '#ff5c3a', cassette: '#a83c0c', club: '#ffffff', kissa: '#fff6e6', netrunner: '#ff4f6d', synthwave: '#ffe66d', hearth: '#fff1dc', lofi: '#fff4ec', yatai: '#fff3e0', train: '#fff6dd' }],
  focus:            ['Keyboard focus ring: 2px solid, 2px offset. 3:1 on every surface.',
    { studio: '#ffd479', liner: '#1c1915', hifi: '#ffffff', cassette: '#2a1c11', club: '#ffffff', kissa: '#fff1d6', netrunner: '#f7f36a', synthwave: '#7af6ff', hearth: '#ffd9a8', lofi: '#ffe08a', yatai: '#7cf2ff', train: '#ffffff' }],
  danger:           ['Errors and destructive actions, always with a word or icon. Text on `bg`, `surface`, `surface-raised`.',
    { studio: '#ff7b93', liner: '#b0241c', hifi: '#ff7a5c', cassette: '#a8261a', club: '#ff6b6b', kissa: '#ff8f7a', netrunner: '#ff6b6b', synthwave: '#ff7a7a', hearth: '#ff8a7a', lofi: '#ff8aa0', yatai: '#ff6b6b', train: '#ff7b7b' }],
  ok:               ['Success, “lossless”, scan finished. Always with a word or icon. Text on `bg`, `surface`, `surface-raised`.',
    { studio: '#79e0ad', liner: '#2a6e46', hifi: '#a6f27a', cassette: '#356b26', club: '#5cffb0', kissa: '#a9c98a', netrunner: '#7dffb0', synthwave: '#72f2b0', hearth: '#a9d98f', lofi: '#8fe8b8', yatai: '#7dffb0', train: '#7fe0a8' }],
  scrim:            ['Overlay behind dialogs and the full-screen now-playing view.',
    { studio: 'rgba(4, 5, 7, 0.72)', liner: 'rgba(28, 25, 21, 0.45)', hifi: 'rgba(0, 0, 0, 0.78)', cassette: 'rgba(42, 28, 17, 0.5)', club: 'rgba(0, 0, 0, 0.8)', kissa: 'rgba(10, 6, 3, 0.7)', netrunner: 'rgba(2, 8, 12, 0.78)', synthwave: 'rgba(8, 4, 18, 0.78)', hearth: 'rgba(12, 6, 3, 0.72)', lofi: 'rgba(8, 6, 20, 0.74)', yatai: 'rgba(4, 4, 10, 0.78)', train: 'rgba(3, 6, 14, 0.78)' }],
};

// ---------- contrast check ----------
const hex = (v, t) => {
  const m = /^\{(.+)\}$/.exec(v);
  if (m) return hex(P[m[1]][1][t], t);
  return v;
};
const lum = (h) => {
  const n = h.replace('#', '');
  const [r, g, b] = [0, 2, 4].map((i) => parseInt(n.slice(i, i + 2), 16) / 255)
    .map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };

const checks = [
  ...['ink', 'ink-muted', 'ink-faint'].flatMap((f) => ['bg', 'surface', 'surface-raised'].map((g) => [f, g, 4.5])),
  ['ink', 'accent-soft', 4.5], ['ink', 'book-soft', 4.5], ['ink-muted', 'accent-soft', 4.5], ['ink-muted', 'book-soft', 4.5],
  ...['bg', 'surface', 'surface-raised', 'accent-soft'].map((g) => ['accent-ink', g, 4.5]),
  ...['bg', 'surface', 'surface-raised', 'book-soft'].map((g) => ['book-ink', g, 4.5]),
  ['on-accent', 'accent', 4.5], ['on-book', 'book', 4.5],
  ...['bg', 'surface', 'surface-raised'].flatMap((g) => [['danger', g, 4.5], ['ok', g, 4.5], ['focus', g, 3], ['line-strong', g, 3]]),
  ...['surface', 'surface-sunken', 'surface-raised'].flatMap((g) => [['accent', g, 3], ['book', g, 3]]),
  ...['bg', 'surface-sunken'].flatMap((g) => [['viz-low', g, 3], ['viz-mid', g, 3], ['viz-peak', g, 3]]),
];
let fails = 0;
for (const t of themes.map((x) => x.id)) {
  for (const [f, g, min] of checks) {
    const r = ratio(hex(P[f][1][t], t), hex(P[g][1][t], t));
    if (r < min) { fails++; console.log(`FAIL ${t}: ${f} on ${g} = ${r.toFixed(2)} (< ${min})`); }
  }
  // accent vs book must differ in lightness
  const lr = ratio(hex(P.accent[1][t], t), hex(P.book[1][t], t));
  console.log(`${t}: accent/book lightness ratio ${lr.toFixed(2)}`); if (lr < 1.5) { fails++; console.log('FAIL lightness'); }
}
// Text sits on glass (surface at GLASS %) over the scene. Check it over the brightest scene colours,
// and over ink (Kissa's watermark is ink at 4.5%, well under the 16% the worst glass lets through).
const GLASS = { studio: 86, liner: 90, hifi: 86, cassette: 90, club: 92, kissa: 86, netrunner: 87, synthwave: 88, hearth: 87, lofi: 86, yatai: 87, train: 87 };
const mixHex = (a, b, wa) => '#' + [0, 2, 4].map((i) => Math.round(parseInt(a.slice(1 + i, 3 + i), 16) * wa + parseInt(b.slice(1 + i, 3 + i), 16) * (1 - wa)).toString(16).padStart(2, '0')).join('');
for (const t of themes.map((x) => x.id)) {
  const surf = hex(P.surface[1][t], t);
  const bg = hex(P.bg[1][t], t), c = (k) => hex(P[k][1][t], t);
  // What each scene can put behind glass, at the strength it is drawn (see tools/scene.mjs).
  const UNDER = {
    studio: [mixHex(c('accent'), bg, 0.24), mixHex(c('book'), bg, 0.14)],
    liner: [mixHex(c('accent'), bg, 0.12), c('line')],
    hifi: [mixHex(c('accent'), bg, 0.18), mixHex(c('book'), bg, 0.12)],
    cassette: [c('accent'), c('viz-mid'), c('book')],
    club: [mixHex(c('accent'), bg, 0.9), mixHex(c('book'), bg, 0.8)],
    kissa: [mixHex(c('viz-mid'), bg, 0.24), mixHex(c('book'), bg, 0.1)],
    netrunner: [mixHex(c('accent'), bg, 0.48), mixHex('#7a2a8c', bg, 0.34), mixHex(c('accent'), bg, 0.55), mixHex(c('book'), bg, 0.55)], // horizon smog; neon signs as the glass blur averages them
    synthwave: [c('viz-peak'), c('viz-mid'), c('accent')],
    // The scenes of the cozy four are drawn in the app (crates/ongaku-app/src/scene.rs).
    hearth: [mixHex(c('accent'), bg, 0.42), mixHex(c('viz-mid'), bg, 0.3), mixHex('#6f93c9', bg, 0.45)], // firelight; the snowy window
    lofi: [mixHex(c('accent'), bg, 0.3), mixHex(c('viz-mid'), bg, 0.45), mixHex(c('book'), bg, 0.22)], // lamp; city lights in the window
    yatai: [mixHex(c('accent'), bg, 0.55), mixHex(c('book'), bg, 0.5), mixHex(c('viz-mid'), bg, 0.35)], // lanterns; neon
    train: [mixHex(c('accent'), bg, 0.5), mixHex(c('book'), bg, 0.35), mixHex(c('viz-mid'), bg, 0.3)], // passing lights
  }[t];
  for (const under of [bg, ...UNDER]) {
    const glass = mixHex(surf, under, GLASS[t] / 100);
    for (const [f, min] of [['ink', 4.5], ['ink-muted', 4.5], ['ink-faint', 4.5], ['accent-ink', 4.5], ['book-ink', 4.5]]) {
      const r = ratio(hex(P[f][1][t], t), glass);
      if (r < min) { fails++; console.log(`FAIL ${t}: ${f} on glass over ${under} = ${r.toFixed(2)}`); }
    }
  }
}
console.log(fails ? `${fails} failing pairs` : 'all pairs pass');

// ---------- write ----------
const tokens = {
  name: 'Ongaku',
  version: 1,
  color: {
    note: 'Twelve themes, one token set. `accent` belongs to music, `book` to audiobooks; every theme keeps that split.',
    themes,
    tokens: Object.entries(P).map(([name, [usage, value]]) => ({ name, value, usage })),
  },
  type: {
    fonts: [],
    families: {
      sans: '"Geist", "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif',
      display: '"Bricolage Grotesque", "Geist", "Segoe UI Variable Display", system-ui, sans-serif',
      serif: '"Newsreader", "Iowan Old Style", Georgia, serif',
      mono: '"Geist Mono", "Cascadia Mono", Consolas, monospace',
      dot: '"DotGothic16", "Geist Mono", Consolas, monospace',
      tech: '"Rajdhani", "Geist", "Segoe UI Variable Display", system-ui, sans-serif',
      retro: '"Audiowide", "Bricolage Grotesque", system-ui, sans-serif',
    },
    groups: [
      { name: 'Display', family: 'display', styles: [
        { name: 'display-xl', fontSize: '44px', lineHeight: '48px', fontWeight: 700, letterSpacing: '-0.02em', sample: 'Glass Weather', usage: 'Track title in the full-screen now-playing view. One per screen.' },
        { name: 'display-l', fontSize: '30px', lineHeight: '36px', fontWeight: 700, letterSpacing: '-0.015em', sample: 'Albums', usage: 'View titles: Songs, Albums, Audiobooks. Each theme may swap the face (see Themes).' },
      ] },
      { name: 'Interface', family: 'sans', styles: [
        { name: 'title', fontSize: '18px', lineHeight: '24px', fontWeight: 600, sample: 'Night Freight', usage: 'Card and panel titles, album name on its page.' },
        { name: 'body-strong', fontSize: '14px', lineHeight: '20px', fontWeight: 600, sample: 'Lanterns on the Water', usage: 'Track title in rows and the player bar.' },
        { name: 'body', fontSize: '14px', lineHeight: '20px', fontWeight: 400, sample: 'Hana Kurose · Paper Lanterns', usage: 'Default UI text, menu items, settings.' },
        { name: 'caption', fontSize: '12px', lineHeight: '16px', fontWeight: 500, sample: '12 songs · 48 min', usage: 'Metadata lines, badges, hints.' },
        { name: 'overline', fontSize: '11px', lineHeight: '14px', fontWeight: 600, letterSpacing: '0.08em', sample: 'LIBRARY', usage: 'Sidebar group labels and table headers, set in capitals.' },
      ] },
      { name: 'Numerals', family: 'mono', styles: [
        { name: 'time', fontSize: '12px', lineHeight: '16px', fontWeight: 500, sample: '3:41', usage: 'Durations and seek times. Tabular, so digits never jitter while playing.' },
        { name: 'time-xl', fontSize: '28px', lineHeight: '32px', fontWeight: 400, letterSpacing: '-0.02em', sample: '4:12:07', usage: 'Time left in the audiobook player.' },
      ] },
      { name: 'Books', family: 'serif', styles: [
        { name: 'book-title', fontSize: '22px', lineHeight: '28px', fontWeight: 500, sample: 'The Cartographer’s Daughter', usage: 'Audiobook titles on the shelf and in the book player.' },
        { name: 'book-body', fontSize: '15px', lineHeight: '22px', fontWeight: 400, sample: 'She reads the map aloud before the river takes it.', usage: 'Bookmark notes, book descriptions, chapter names in the book player.' },
      ] },
    ],
  },
  spacing: { tokens: [
    { name: 'space-1', value: '4px', usage: 'Icon-to-label gap, badge padding.' },
    { name: 'space-2', value: '8px', usage: 'Gaps inside rows and control groups.' },
    { name: 'space-3', value: '12px', usage: 'Row side padding, button padding.' },
    { name: 'space-4', value: '16px', usage: 'Card padding, gaps between controls in the player bar.' },
    { name: 'space-5', value: '24px', usage: 'View padding, grid gutters.' },
    { name: 'space-6', value: '32px', usage: 'Space between page sections.' },
    { name: 'space-7', value: '48px', usage: 'Hero spacing in now-playing and book views.' },
  ] },
  radius: { tokens: [
    { name: 'radius-xs', value: '4px', usage: 'Badges, small art (≤ 40px), checkboxes.' },
    { name: 'radius-sm', value: '6px', usage: 'Buttons, inputs, rows on hover.' },
    { name: 'radius-md', value: '10px', usage: 'Cards, menus, album art.' },
    { name: 'radius-lg', value: '16px', usage: 'Dialogs, the now-playing panel.' },
    { name: 'radius-pill', value: '999px', usage: 'Play button, chips, slider thumbs, switches.' },
  ] },
  size: { note: 'Fixed sizes keep lists virtualizable and layout stable.', tokens: [
    { name: 'row-h', value: '36px', usage: 'Track row height. Fixed so lists of 100k songs virtualize.' },
    { name: 'row-h-compact', value: '28px', usage: 'Compact density track rows.' },
    { name: 'playerbar-h', value: '80px', usage: 'Bottom player bar.' },
    { name: 'sidebar-w', value: '232px', usage: 'Sidebar width; collapses to 64px icons-only.' },
    { name: 'art-sm', value: '40px', usage: 'Art in rows and the player bar.' },
    { name: 'art-md', value: '168px', usage: 'Album and book tiles.' },
    { name: 'art-lg', value: '320px', usage: 'Now-playing and book-player art.' },
    { name: 'hit-min', value: '32px', usage: 'Smallest click target for any control.' },
  ] },
  shadow: { tokens: [
    { name: 'shadow-pop', value: { studio: '0 12px 32px rgba(0, 0, 0, 0.5)', liner: '0 8px 24px rgba(28, 25, 21, 0.14)', hifi: '0 0 0 1px rgba(62, 242, 208, 0.18), 0 12px 32px rgba(0, 0, 0, 0.6)', cassette: '0 6px 0 rgba(42, 28, 17, 0.14)', club: '0 0 0 1px rgba(255, 255, 255, 0.14)', kissa: '0 14px 36px rgba(0, 0, 0, 0.55)', netrunner: '0 0 0 1px rgba(45, 226, 230, 0.35), 0 0 18px rgba(45, 226, 230, 0.18)', synthwave: '0 0 0 1px rgba(255, 62, 165, 0.35), 0 0 24px rgba(255, 62, 165, 0.22)', hearth: '0 14px 36px rgba(0, 0, 0, 0.55)', lofi: '0 12px 32px rgba(4, 2, 16, 0.55)', yatai: '0 0 0 1px rgba(157, 123, 255, 0.3), 0 12px 32px rgba(0, 0, 0, 0.6)', train: '0 12px 32px rgba(0, 0, 0, 0.6)' }, usage: 'Menus and popovers only. Panels separate by surface step, not shadow.' },
  ] },
};
writeFileSync(join(here, '..', 'project', 'tokens.json'), JSON.stringify(tokens, null, 2) + '\n');
