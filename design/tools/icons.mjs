// Ongaku icon set: 24×24, 1.75 stroke, round caps and joins. `f: true` = filled glyph.
// One source for the SVG assets and the Icon component in bundle.js.
export const ICONS = {
  play: { f: true, d: 'M7 4.6v14.8a1.1 1.1 0 0 0 1.66.94l12.1-7.4a1.1 1.1 0 0 0 0-1.88L8.66 3.66A1.1 1.1 0 0 0 7 4.6z' },
  pause: { f: true, d: 'M7 4h2.6a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1zm7.4 0H17a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1h-2.6a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z' },
  prev: { f: true, d: 'M5 5h2.2v14H5zM19.5 5.9v12.2a1 1 0 0 1-1.56.83L9.2 13.2a1.45 1.45 0 0 1 0-2.4l8.74-5.73a1 1 0 0 1 1.56.83z' },
  next: { f: true, d: 'M16.8 5H19v14h-2.2zM4.5 5.9v12.2a1 1 0 0 0 1.56.83l8.74-5.73a1.45 1.45 0 0 0 0-2.4L6.06 5.07A1 1 0 0 0 4.5 5.9z' },
  shuffle: { d: 'M16 3h5v5M4 20 21 3M21 16v5h-5M15 15l6 6M4 4l5 5' },
  repeat: { d: 'M17 2l4 4-4 4M3 11v-1a4 4 0 0 1 4-4h14M7 22l-4-4 4-4M21 13v1a4 4 0 0 1-4 4H3' },
  'repeat-one': { d: 'M17 2l4 4-4 4M3 11v-1a4 4 0 0 1 4-4h14M7 22l-4-4 4-4M21 13v1a4 4 0 0 1-4 4H3M11 10.5l1.5-1v5' },
  volume: { d: 'M11 5 6 9H3v6h3l5 4zM15.5 8.5a5 5 0 0 1 0 7M18.5 5.5a9.2 9.2 0 0 1 0 13' },
  'volume-low': { d: 'M11 5 6 9H3v6h3l5 4zM15.5 8.5a5 5 0 0 1 0 7' },
  mute: { d: 'M11 5 6 9H3v6h3l5 4zM22 9l-6 6M16 9l6 6' },
  heart: { d: 'M20.8 4.6a5.5 5.5 0 0 0-7.8 0L12 5.7l-1-1.1a5.5 5.5 0 0 0-7.8 7.8l1 1.1L12 21l7.8-7.5 1-1.1a5.5 5.5 0 0 0 0-7.8z' },
  queue: { d: 'M3 6h13M3 12h13M3 18h8M16 15.5v5l4-2.5z' },
  lyrics: { d: 'M5 3.5h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2h-7l-5 3.5v-3.5H5a2 2 0 0 1-2-2v-10a2 2 0 0 1 2-2zM13 13V7l3.5-1M13 13a1.75 1.75 0 1 1-3.5 0 1.75 1.75 0 0 1 3.5 0z' },
  search: { d: 'M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM20 20l-4-4' },
  note: { d: 'M9 18V5l12-2v13M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0zM21 16a3 3 0 1 1-6 0 3 3 0 0 1 6 0z' },
  disc: { d: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 9.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5z' },
  mic: { d: 'M12 2a3 3 0 0 0-3 3v6a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3zM19 10v1a7 7 0 0 1-14 0v-1M12 18v4M8 22h8' },
  playlist: { d: 'M3 6h12M3 12h12M3 18h7M17 18V8l4-1.5M17 18a2 2 0 1 1-4 0 2 2 0 0 1 4 0z' },
  folder: { d: 'M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z' },
  book: { d: 'M4 19.5v-15A2.5 2.5 0 0 1 6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5zM4 19.5A2.5 2.5 0 0 1 6.5 17H20' },
  bookmark: { d: 'M6 3h12v18l-6-4-6 4z' },
  'bookmark-add': { d: 'M6 3h12v18l-6-4-6 4zM12 7v6M9 10h6' },
  'skip-back': { d: 'M3.5 12a8.5 8.5 0 1 0 2.5-6M3 3v5h5' },
  'skip-fwd': { d: 'M20.5 12a8.5 8.5 0 1 1-2.5-6M21 3v5h-5' },
  speed: { d: 'M12 14l4.5-4.5M3.3 18a10 10 0 1 1 17.4 0M12 14h.01' },
  moon: { d: 'M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z' },
  eq: { d: 'M5 21v-7M5 10V3M12 21v-9M12 8V3M19 21v-5M19 12V3M2 14h6M9 8h6M16 16h6' },
  chart: { d: 'M3 20h18M6 16.5V12M10.5 16.5V6M15 16.5v-7M19.5 16.5V4' },
  tune: { d: 'M3 6h11M18 6h3M3 12h3M10 12h11M3 18h13M20 18h1M16 4v4M8 10v4M18 16v4' },
  wave: { d: 'M3 12h1M7 8v8M11 4v16M15 7v10M19 10v4M22 12h-1' },
  clock: { d: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 7v5l3 2' },
  headphones: { d: 'M3 18v-6a9 9 0 0 1 18 0v6M21 19a2 2 0 0 1-2 2h-1v-6h3zM3 19a2 2 0 0 0 2 2h1v-6H3z' },
  grid: { d: 'M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z' },
  list: { d: 'M8 6h13M8 12h13M8 18h13M3.5 6h.01M3.5 12h.01M3.5 18h.01' },
  more: { f: true, d: 'M5 10.4a1.6 1.6 0 1 1 0 3.2 1.6 1.6 0 0 1 0-3.2zm7 0a1.6 1.6 0 1 1 0 3.2 1.6 1.6 0 0 1 0-3.2zm7 0a1.6 1.6 0 1 1 0 3.2 1.6 1.6 0 0 1 0-3.2z' },
  plus: { d: 'M12 5v14M5 12h14' },
  check: { d: 'M5 12.5l4.5 4.5L19 7' },
  close: { d: 'M6 6l12 12M18 6 6 18' },
  pin: { d: 'M9 3h6M10 3v6l-3 4h10l-3-4V3M12 13v8' },
  'chevron-right': { d: 'M9 6l6 6-6 6' },
  'chevron-down': { d: 'M6 9l6 6 6-6' },
  expand: { d: 'M14 4h6v6M10 20H4v-6M20 4l-7 7M4 20l7-7' },
  palette: { d: 'M12 3a9 9 0 0 0 0 18c1.1 0 1.8-.8 1.8-1.7 0-.5-.2-.9-.5-1.2-.3-.3-.5-.7-.5-1.2 0-.9.8-1.7 1.8-1.7H17a4 4 0 0 0 4-4c0-4.5-4-8.2-9-8.2zM7.5 12h.01M9.5 7.5h.01M14.5 7.5h.01' },
  pencil: { d: 'M4 20h4L19 9l-4-4L4 16zM13.5 6.5l4 4' },
};

export const svg = (name) => {
  const { d, f } = ICONS[name];
  const paint = f ? 'fill="currentColor"' : 'fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"';
  return `<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" ${paint}><path d="${d}"/></svg>\n`;
};
