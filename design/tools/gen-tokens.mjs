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
  { id: 'hearth', name: 'Hearth' },
  { id: 'lofi', name: 'Lo-fi' },
  { id: 'yatai', name: 'Yatai' },
  { id: 'train', name: 'Last train' },
  { id: 'canal', name: 'Jiangnan' },
  { id: 'satoyama', name: 'Satoyama' },
  { id: 'metro', name: 'Night Shift' },
  { id: 'orbit', name: 'Orbital' },
  { id: 'tide', name: 'Sea of Ink' },
  { id: 'garden', name: 'Glasshouse' },
];

// name: [usage, {theme: value}]
const P = {
  bg:               ['App background behind every view; the ground for the library grid and lists.',
    { studio: '#101215', liner: '#f6efe3', hifi: '#070e10', cassette: '#f5e7cf', club: '#080909', kissa: '#1b100b', netrunner: '#090e1b', synthwave: '#130a25', hearth: '#1c100e', lofi: '#16142c', yatai: '#100d20', train: '#091223', canal: '#061423', satoyama: '#eef5e6', metro: '#0e0b27', orbit: '#0e1029', tide: '#f0f2ee', garden: '#ecf3e9' }],
  surface:          ['Sidebar, player bar and side panels: one step off `bg`.',
    { studio: '#191c20', liner: '#fcf7ef', hifi: '#0e1718', cassette: '#fdf2dd', club: '#111212', kissa: '#241811', netrunner: '#101928', synthwave: '#1c1031', hearth: '#261712', lofi: '#1f1b38', yatai: '#181528', train: '#101c31', canal: '#0c1f30', satoyama: '#f7fbee', metro: '#171332', orbit: '#171933', tide: '#f9faf4', garden: '#f8faf2' }],
  'surface-raised': ['Cards, menus, popovers, the now-playing art frame. Never nest raised in raised.',
    { studio: '#22262c', liner: '#fffdfa', hifi: '#142125', cassette: '#fffbf2', club: '#1b1c1e', kissa: '#302117', netrunner: '#192536', synthwave: '#281943', hearth: '#302018', lofi: '#2a2446', yatai: '#211e36', train: '#192741', canal: '#152c40', satoyama: '#fffff8', metro: '#231e46', orbit: '#212443', tide: '#fffff9', garden: '#fffffb' }],
  'surface-sunken': ['Seek and volume tracks, input wells, the EQ field.',
    { studio: '#090b0e', liner: '#ece3d3', hifi: '#030707', cassette: '#efe1c6', club: '#030405', kissa: '#100905', netrunner: '#050a11', synthwave: '#0b0519', hearth: '#130b09', lofi: '#0e0c21', yatai: '#080612', train: '#060b16', canal: '#030d18', satoyama: '#e2eddc', metro: '#07061a', orbit: '#07091c', tide: '#e0e9e4', garden: '#e2ebdc' }],
  line:             ['Hairlines between rows and panels. Decorative only: never the sole edge of a control.',
    { studio: '#35373b', liner: '#e1dcd5', hifi: '#2b3334', cassette: '#e1d8c5', club: '#2e2f2f', kissa: '#3e342e', netrunner: '#2d3542', synthwave: '#372d4a', hearth: '#40332f', lofi: '#3a3750', yatai: '#343142', train: '#2d374a', canal: '#293a49', satoyama: '#dce0d4', metro: '#33304b', orbit: '#33354c', tide: '#dedfd9', garden: '#dddfd8' }],
  'line-strong':    ['Control edges (inputs, switch tracks, unchecked boxes): at least 3:1 on `surface` and `surface-raised`.',
    { studio: '#858688', liner: '#7a7773', hifi: '#7c8181', cassette: '#787369', club: '#7c7c7c', kissa: '#89827f', netrunner: '#7e838b', synthwave: '#837d8f', hearth: '#8a827f', lofi: '#898796', yatai: '#817f89', train: '#808692', canal: '#7e8891', satoyama: '#777973', metro: '#828090', orbit: '#828391', tide: '#787976', garden: '#787975' }],
  ink:              ['Primary text and icons on `bg`, `surface`, `surface-raised`, `accent-soft` and `book-soft`.',
    { studio: '#f7f7f7', liner: '#201f1e', hifi: '#f7f7f7', cassette: '#201e1c', club: '#f7f7f7', kissa: '#f7f7f7', netrunner: '#f7f7f7', synthwave: '#f7f7f8', hearth: '#f7f7f7', lofi: '#f7f7f8', yatai: '#f7f7f7', train: '#f7f7f8', canal: '#f6f7f8', satoyama: '#1f1f1e', metro: '#f7f7f8', orbit: '#f7f7f8', tide: '#1f1f1f', garden: '#1f1f1e' }],
  'ink-muted':      ['Artist and album lines, secondary labels. Readable on every surface and on the soft tints.',
    { studio: '#c4c5c6', liner: '#454441', hifi: '#bec1c1', cassette: '#46423d', club: '#bebebe', kissa: '#c6c3c1', netrunner: '#c1c3c6', synthwave: '#c3bfc8', hearth: '#c6c3c1', lofi: '#c7c6cd', yatai: '#c1c1c6', train: '#c2c5cb', canal: '#c2c6cb', satoyama: '#454542', metro: '#c3c1c9', orbit: '#c3c4ca', tide: '#454544', garden: '#454543' }],
  'ink-faint':      ['Track numbers, durations at rest, disabled labels. Still 4.5:1 on `bg`, `surface` and `surface-raised`.',
    { studio: '#a4a5a7', liner: '#5d5b58', hifi: '#9a9e9e', cassette: '#5e5952', club: '#9a9a9a', kissa: '#a7a29f', netrunner: '#9ea1a7', synthwave: '#a19caa', hearth: '#a6a19e', lofi: '#a9a7b2', yatai: '#9f9ea6', train: '#a0a5ae', canal: '#a0a7ae', satoyama: '#5d5e59', metro: '#a19eab', orbit: '#a2a3ad', tide: '#5d5e5c', garden: '#5d5e5b' }],
  accent:           ['Music accent: the play button fill, seek progress, the playing row marker, active nav item. At most one large accent fill per view.',
    { studio: '#ff775e', liner: '#b73823', hifi: '#51f4cf', cassette: '#b34610', club: '#d0ff42', kissa: '#f2c173', netrunner: '#ff546d', synthwave: '#ff4da9', hearth: '#ff8247', lofi: '#ff8c77', yatai: '#ffa046', train: '#ffd071', canal: '#ff745f', satoyama: '#166b48', metro: '#54efff', orbit: '#ffc777', tide: '#b03628', garden: '#226344' }],
  'accent-ink':     ['Accent used as text (playing track title, links, active tab label) on `bg`, `surface`, `surface-raised` and `accent-soft`.',
    { studio: '#ff8169', liner: '#a73320', hifi: '#51f4cf', cassette: '#9a3c0e', club: '#d0ff42', kissa: '#f2c173', netrunner: '#ff768a', synthwave: '#ff68b6', hearth: '#ff8247', lofi: '#ff8c77', yatai: '#ffa046', train: '#ffd071', canal: '#ff826f', satoyama: '#166a47', metro: '#54efff', orbit: '#ffc777', tide: '#a93426', garden: '#226344' }],
  'accent-soft':    ['Tint behind the playing row, selected items and accent chips.',
    { studio: '#382828', liner: '#f4e0d7', hifi: '#173531', cassette: '#f4ddc4', club: '#2b3218', kissa: '#402f1e', netrunner: '#302131', synthwave: '#3b1841', hearth: '#432519', lofi: '#3d2a41', yatai: '#37282c', train: '#30343a', canal: '#2d2a36', satoyama: '#dceada', metro: '#1f314e', orbit: '#36303c', tide: '#f0e2dc', garden: '#dee8dd' }],
  'on-accent':      ['Text and icons on an `accent` fill (the play button glyph).',
    { studio: '#000000', liner: '#ffffff', hifi: '#000000', cassette: '#ffffff', club: '#000000', kissa: '#000000', netrunner: '#000000', synthwave: '#000000', hearth: '#000000', lofi: '#000000', yatai: '#000000', train: '#000000', canal: '#000000', satoyama: '#ffffff', metro: '#000000', orbit: '#000000', tide: '#ffffff', garden: '#ffffff' }],
  book:             ['Audiobook accent: the resume button, book progress, bookmark markers on the seek bar, the Audiobooks nav group. Lighter or darker than `accent` in every theme, never hue alone.',
    { studio: '#86e5cc', liner: '#203971', hifi: '#ff992c', cassette: '#08474a', club: '#ff579e', kissa: '#e17c58', netrunner: '#40e8f2', synthwave: '#ffbf58', hearth: '#c2e6ba', lofi: '#aaf5e6', yatai: '#9975ff', train: '#56a6ff', canal: '#ffd785', satoyama: '#103666', metro: '#ff65b7', orbit: '#a18aff', tide: '#083761', garden: '#651e38' }],
  'book-ink':       ['Book accent as text (current chapter, bookmark time) on `bg`, `surface`, `surface-raised` and `book-soft`.',
    { studio: '#86e5cc', liner: '#203971', hifi: '#ff992c', cassette: '#08474a', club: '#ff61a4', kissa: '#e58d6e', netrunner: '#40e8f2', synthwave: '#ffbf58', hearth: '#c2e6ba', lofi: '#aaf5e6', yatai: '#ab8eff', train: '#5ba9ff', canal: '#ffd785', satoyama: '#103666', metro: '#ff6ab9', orbit: '#a995ff', tide: '#083761', garden: '#651e38' }],
  'book-soft':      ['Tint behind the current chapter, bookmark chips and book badges.',
    { studio: '#283737', liner: '#e2e0e0', hifi: '#2f291b', cassette: '#e0ddcb', club: '#311b25', kissa: '#3e261b', netrunner: '#163543', synthwave: '#3b2836', hearth: '#3b3329', lofi: '#32384f', yatai: '#292245', train: '#192f4d', canal: '#2d383b', satoyama: '#dbe3de', metro: '#361e44', orbit: '#2a284f', tide: '#dce3e2', garden: '#e6e0dc' }],
  'on-book':        ['Text and icons on a `book` fill.',
    { studio: '#000000', liner: '#ffffff', hifi: '#000000', cassette: '#ffffff', club: '#000000', kissa: '#000000', netrunner: '#000000', synthwave: '#000000', hearth: '#000000', lofi: '#000000', yatai: '#000000', train: '#000000', canal: '#000000', satoyama: '#ffffff', metro: '#000000', orbit: '#000000', tide: '#ffffff', garden: '#ffffff' }],
  'viz-low':        ['Visualizer and level meter, quiet range. 3:1 on `bg` and `surface-sunken`.',
    { studio: '{accent}', liner: '{accent}', hifi: '{accent}', cassette: '{book}', club: '{accent}', kissa: '{accent}', netrunner: '{book}', synthwave: '{accent}', hearth: '{accent}', lofi: '{accent}', yatai: '{accent}', train: '{accent}', canal: '{accent}', satoyama: '{accent}', metro: '{accent}', orbit: '{accent}', tide: '{accent}', garden: '{accent}' }],
  'viz-mid':        ['Visualizer, middle range.',
    { studio: '#ffb879', liner: '#995321', hifi: '#a0f683', cassette: '#946000', club: '#ff64b6', kissa: '#f8d9a8', netrunner: '#f7eb75', synthwave: '#ff9658', hearth: '#ffc978', lofi: '#ffc2aa', yatai: '#ffd579', train: '#ff9876', canal: '#ffa461', satoyama: '#906109', metro: '#a58aff', orbit: '#f59aca', tide: '#166e76', garden: '#826000' }],
  'viz-peak':       ['Visualizer peaks and clip lights only.',
    { studio: '#fff0dc', liner: '#372920', hifi: '#ff7c56', cassette: '#713322', club: '#fffeff', kissa: '#fff5e5', netrunner: '#ff6684', synthwave: '#ffe880', hearth: '#fff3db', lofi: '#fff7ec', yatai: '#fff4dd', train: '#fff6e3', canal: '#fff5c8', satoyama: '#204535', metro: '#ffe4f7', orbit: '#e6e6ff', tide: '#0e3356', garden: '#473c28' }],
  focus:            ['Keyboard focus ring: 2px solid, 2px offset. 3:1 on every surface.',
    { studio: '#ffd479', liner: '#201f1e', hifi: '#ffffff', cassette: '#201e1c', club: '#fffeff', kissa: '#fff5e5', netrunner: '#f7f36a', synthwave: '#ffe880', hearth: '#ffd9a8', lofi: '#ffe08a', yatai: '#fff4dd', train: '#fff6e3', canal: '#fff5c8', satoyama: '#1f1f1e', metro: '#ffe4f7', orbit: '#e6e6ff', tide: '#1f1f1f', garden: '#1f1f1e' }],
  danger:           ['Errors and destructive actions, always with a word or icon. Text on `bg`, `surface`, `surface-raised`.',
    { studio: '#ff8990', liner: '#a6272a', hifi: '#ff8990', cassette: '#a6272a', club: '#ff8990', kissa: '#ff8990', netrunner: '#ff8990', synthwave: '#ff8990', hearth: '#ff8990', lofi: '#ff8990', yatai: '#ff8990', train: '#ff8990', canal: '#ff8990', satoyama: '#a6272a', metro: '#ff8990', orbit: '#ff8990', tide: '#a6272a', garden: '#a6272a' }],
  ok:               ['Success, “lossless”, scan finished. Always with a word or icon. Text on `bg`, `surface`, `surface-raised`.',
    { studio: '#8fe4af', liner: '#215e46', hifi: '#8fe4af', cassette: '#215e46', club: '#8fe4af', kissa: '#8fe4af', netrunner: '#8fe4af', synthwave: '#8fe4af', hearth: '#8fe4af', lofi: '#8fe4af', yatai: '#8fe4af', train: '#8fe4af', canal: '#8fe4af', satoyama: '#215e46', metro: '#8fe4af', orbit: '#8fe4af', tide: '#215e46', garden: '#215e46' }],
  scrim:            ['Overlay behind dialogs and the full-screen now-playing view.',
    { studio: 'rgba(9, 11, 14, 0.76)', liner: 'rgba(236, 227, 211, 0.52)', hifi: 'rgba(3, 7, 7, 0.76)', cassette: 'rgba(239, 225, 198, 0.52)', club: 'rgba(3, 4, 5, 0.76)', kissa: 'rgba(16, 9, 5, 0.76)', netrunner: 'rgba(5, 10, 17, 0.76)', synthwave: 'rgba(11, 5, 25, 0.76)', hearth: 'rgba(19, 11, 9, 0.76)', lofi: 'rgba(14, 12, 33, 0.76)', yatai: 'rgba(8, 6, 18, 0.76)', train: 'rgba(6, 11, 22, 0.76)', canal: 'rgba(3, 13, 24, 0.76)', satoyama: 'rgba(226, 237, 220, 0.52)', metro: 'rgba(7, 6, 26, 0.76)', orbit: 'rgba(7, 9, 28, 0.76)', tide: 'rgba(224, 233, 228, 0.52)', garden: 'rgba(226, 235, 220, 0.52)' }],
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
// The painted scenes limit the blurred channels to 127 (dark) or at least 128 (light).
// 89% frosted, 75% clear, 100% solid. Test the extreme samples for each.
const mixHex = (a, b, wa) => '#' + [0, 2, 4].map((i) => Math.round(parseInt(a.slice(1 + i, 3 + i), 16) * wa + parseInt(b.slice(1 + i, 3 + i), 16) * (1 - wa)).toString(16).padStart(2, '0')).join('');
for (const t of themes.map((x) => x.id)) {
  const surf = hex(P.surface[1][t], t);
  const bg = hex(P.bg[1][t], t);
  for (const weight of [0.75, 0.89, 1]) {
    const under = lum(bg) > 0.5 ? '#808080' : '#7f7f7f';
    const glass = mixHex(surf, under, weight);
    for (const [f, min] of [['ink', 4.5], ['ink-muted', 4.5], ['ink-faint', 4.5], ['accent-ink', 4.5], ['book-ink', 4.5], ['line-strong', 3], ['focus', 3], ['accent', 3], ['book', 3]]) {
      const r = ratio(hex(P[f][1][t], t), glass);
      if (r < min) { fails++; console.log(`FAIL ${t}: ${f} on glass over ${under} = ${r.toFixed(2)}`); }
    }
  }
}
console.log(fails ? `${fails} failing pairs` : 'all pairs pass');

if (fails) throw new Error('Fix contrast before exporting tokens');

// ---------- write ----------
const tokens = {
  name: 'Ongaku',
  version: 1,
  color: {
    note: 'Eighteen themes, one token set. `accent` belongs to music, `book` to audiobooks; every theme keeps that split.',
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
    { name: 'shadow-pop', value: { studio: '0 12px 32px rgba(0, 0, 0, 0.5)', liner: '0 8px 24px rgba(28, 25, 21, 0.14)', hifi: '0 0 0 1px rgba(62, 242, 208, 0.18), 0 12px 32px rgba(0, 0, 0, 0.6)', cassette: '0 6px 0 rgba(42, 28, 17, 0.14)', club: '0 0 0 1px rgba(255, 255, 255, 0.14)', kissa: '0 14px 36px rgba(0, 0, 0, 0.55)', netrunner: '0 0 0 1px rgba(45, 226, 230, 0.35), 0 0 18px rgba(45, 226, 230, 0.18)', synthwave: '0 0 0 1px rgba(255, 62, 165, 0.35), 0 0 24px rgba(255, 62, 165, 0.22)', hearth: '0 14px 36px rgba(0, 0, 0, 0.55)', lofi: '0 12px 32px rgba(4, 2, 16, 0.55)', yatai: '0 0 0 1px rgba(157, 123, 255, 0.3), 0 12px 32px rgba(0, 0, 0, 0.6)', train: '0 12px 32px rgba(0, 0, 0, 0.6)', canal: '0 12px 32px rgba(0, 0, 0, 0.55)', satoyama: '0 12px 32px rgba(0, 0, 0, 0.16)', metro: '0 12px 32px rgba(0, 0, 0, 0.55)', orbit: '0 12px 32px rgba(0, 0, 0, 0.55)', tide: '0 12px 32px rgba(0, 0, 0, 0.16)', garden: '0 12px 32px rgba(0, 0, 0, 0.16)' }, usage: 'Menus and popovers only. Panels separate by surface step, not shadow.' },
  ] },
};
writeFileSync(join(here, '..', 'project', 'tokens.json'), JSON.stringify(tokens, null, 2) + '\n');
