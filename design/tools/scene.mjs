// Writes the scene + motion part of project/components/bundle.css (between the @scene markers).
// Every theme sets every variable, so a theme nested inside another never inherits its scene.
// node design/tools/scene.mjs
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';
const file = join(dirname(fileURLToPath(import.meta.url)), '..', 'project', 'components', 'bundle.css');

const mix = (a, pct, b = 'transparent') => `color-mix(in srgb, var(--${a}) ${pct}%, ${b})`;
const glow = (color, pct, w, hgt, x, y) => `radial-gradient(${w}% ${hgt}% at ${x}% ${y}%, ${mix(color, pct)}, transparent 72%)`;

// features: sky, sun, floor, city, street, rain, beam, scan, stars, mark, band, reels, steam, sweep
const OFF = { sky: 'none', sun: 'none', floor: 'none', city: 'none', street: 'none', rain: 'none', beam: 'none', scan: 'none', stars: 'none', mark: 'none', band: 'none', reels: 'none', steam: 'none', sweep: 'none' };
const T = {
  studio: {
    kanji: '\\97F3', atmos: [glow('og-tint', 24, 60, 55, 10, 6), glow('book', 14, 50, 45, 94, 98)].join(', '),
    texture: 'none', mask: 'none', tex: 0, glass: 86, blur: '24px', on: { mark: 'block' }, markO: 0.035,
    enter: 'og-rise', dur: '380ms', ease: 'var(--og-ease-out)', stagger: '28ms',
  },
  liner: {
    kanji: '\\7D19', atmos: [glow('og-tint', 12, 70, 60, 6, 0), `linear-gradient(to bottom, transparent 55%, ${mix('ink', 5)})`].join(', '),
    texture: 'var(--og-motif)', mask: 'linear-gradient(to bottom, #000, transparent 42%)', tex: 0.9, glass: 90, blur: '16px', on: { mark: 'block' }, markO: 0.05,
    enter: 'og-rise', dur: '440ms', ease: 'var(--og-ease-out)', stagger: '34ms',
  },
  hifi: {
    kanji: '\\5149', atmos: [glow('accent', 18, 70, 42, 50, 0), glow('book', 12, 32, 32, 96, 100)].join(', '),
    texture: 'var(--og-motif)', mask: 'radial-gradient(70% 65% at 50% 0%, #000, transparent)', tex: 1, glass: 86, blur: '20px', on: { scan: 'block', mark: 'block', sweep: 'block' }, markO: 0.04,
    enter: 'og-flicker', dur: '420ms', ease: 'steps(12, end)', stagger: '40ms',
  },
  cassette: {
    kanji: '\\5DFB', atmos: [glow('viz-mid', 16, 60, 50, 86, 20), glow('book', 12, 50, 50, 0, 100)].join(', '),
    texture: 'none', mask: 'none', tex: 0, glass: 90, blur: '16px', on: { band: 'block', reels: 'block' }, markO: 0,
    enter: 'og-pop', dur: '460ms', ease: 'var(--og-ease-spring)', stagger: '36ms',
  },
  club: {
    kanji: '\\591C', atmos: [glow('accent', 12, 50, 40, 50, 0), glow('book', 8, 40, 30, 100, 100)].join(', '),
    texture: 'var(--og-motif)', mask: 'linear-gradient(135deg, #000, transparent 38%)', tex: 0.7, glass: 92, blur: '0px', on: { beam: 'block' }, markO: 0,
    enter: 'og-slide', dur: '260ms', ease: 'cubic-bezier(0.2, 0, 0, 1)', stagger: '22ms',
  },
  kissa: {
    kanji: '\\73C8', atmos: [glow('viz-mid', 24, 55, 55, 6, 2), glow('book', 10, 40, 40, 100, 100)].join(', '),
    texture: 'var(--og-motif)', mask: 'linear-gradient(to top, #000, transparent 48%)', tex: 0.75, glass: 86, blur: '22px', on: { mark: 'block', steam: 'block' }, markO: 0.045,
    enter: 'og-rise', dur: '560ms', ease: 'var(--og-ease-out)', stagger: '44ms',
  },
  netrunner: {
    kanji: '\\96FB', atmos: [glow('accent', 14, 50, 40, 0, 0), glow('book', 10, 50, 40, 100, 0)].join(', '),
    // Sky lit from below by the city: deep blue at the top, violet smog, a hot band on the horizon.
    sky: `linear-gradient(to bottom, var(--bg) 0%, color-mix(in oklab, var(--bg) 86%, var(--book)) 42%, color-mix(in oklab, var(--bg) 66%, #7a2a8c) 78%, color-mix(in oklab, var(--bg) 52%, var(--accent)) 100%)`,
    texture: 'var(--og-motif)', mask: 'radial-gradient(50% 55% at 100% 0%, #000, transparent 75%)', tex: 0.45, glass: 87, blur: '18px', on: { sky: 'block', city: 'block', street: 'block', rain: 'block', scan: 'block' }, markO: 0,
    enter: 'og-glitch', dur: '380ms', ease: 'linear', stagger: '30ms',
  },
  synthwave: {
    kanji: '\\5915',
    atmos: glow('accent', 10, 60, 40, 20, 0),
    sky: `linear-gradient(to bottom, var(--bg) 0%, color-mix(in oklab, var(--bg) 74%, var(--accent)) 55%, color-mix(in oklab, var(--bg) 42%, var(--viz-mid)) 100%)`,
    texture: 'none', mask: 'none', tex: 0, glass: 88, blur: '18px', on: { sky: 'block', sun: 'block', floor: 'block', stars: 'block' }, markO: 0,
    enter: 'og-scan', dur: '520ms', ease: 'var(--og-ease-out)', stagger: '34ms',
  },
};

// Each theme's details (motion.md › Each theme's details). Animations are shorthands; 'none' turns one off.
const M = {
  studio: { hover: 'og-h-nudge 220ms var(--og-ease-out) forwards', press: 'none', art: 'og-art-in 520ms var(--og-ease-out)', text: 'og-text-in 420ms var(--og-ease-out) 60ms',
    ind: '380ms var(--og-ease-spring)', indFx: 'none', like: 'og-heart 460ms var(--og-ease-spring)', burst: 'og-burst 520ms var(--og-ease-out)', burstR: '50%',
    ring: 'og-ring 620ms var(--og-ease-out)', tick: 'none', title: 'none', sw: 'circle' },
  liner: { hover: 'og-h-ink 420ms var(--og-ease-out) forwards', press: 'og-p-paper 160ms ease-out forwards', art: 'og-page 620ms var(--og-ease-out)', text: 'og-write 700ms var(--og-ease-in-out) 80ms',
    ind: '440ms var(--og-ease-out)', indFx: 'inset 3px 0 0 var(--accent)', like: 'og-stamp 420ms var(--og-ease-out)', burst: 'og-burst 600ms var(--og-ease-out)', burstR: '50%',
    ring: 'og-ring 900ms ease-out', tick: 'none', title: 'none', sw: 'wipe' },
  hifi: { hover: 'og-h-phos 320ms steps(6, end) forwards', press: 'og-p-seg 150ms steps(3, end)', art: 'og-flicker 420ms steps(12, end)', text: 'og-flicker 420ms steps(12, end) 40ms',
    ind: '260ms steps(4, jump-end)', indFx: `0 0 12px ${mix('accent', 35)}`, like: 'og-seg-blink 420ms steps(1, end)', burst: 'og-burst 420ms steps(4, end)', burstR: '0',
    ring: 'og-ring 420ms steps(4, end)', tick: 'og-tick 180ms steps(2, end)', title: 'type', sw: 'flicker' },
  cassette: { hover: 'og-h-wob 420ms var(--og-ease-spring) forwards', press: 'og-p-key 110ms ease-out forwards', art: 'og-slot 600ms var(--og-ease-spring)', text: 'og-pop 460ms var(--og-ease-spring) 80ms',
    ind: '560ms cubic-bezier(0.3, 1.8, 0.5, 1)', indFx: 'none', like: 'og-sticker 560ms var(--og-ease-spring)', burst: 'og-burst 560ms var(--og-ease-out)', burstR: '50%',
    ring: 'og-ring 720ms var(--og-ease-spring)', tick: 'none', title: 'none', sw: 'spring' },
  club: { hover: 'og-h-cut 90ms steps(1, end) forwards', press: 'og-p-strobe 140ms steps(1, end)', art: 'og-cut 200ms cubic-bezier(0.2, 0, 0, 1)', text: 'og-slam 260ms cubic-bezier(0.2, 0, 0, 1) 40ms',
    ind: '120ms cubic-bezier(0.2, 0, 0, 1)', indFx: 'none', like: 'og-strobe-heart 240ms steps(3, end)', burst: 'og-burst 300ms steps(3, end)', burstR: '0',
    ring: 'og-ring-flash 220ms steps(2, end)', tick: 'none', title: 'none', sw: 'cut' },
  kissa: { hover: 'og-h-warm 480ms ease-out forwards', press: 'none', art: 'og-record 900ms var(--og-ease-out)', text: 'og-rise 640ms var(--og-ease-out) 160ms',
    ind: '600ms var(--og-ease-in-out)', indFx: 'none', like: 'og-bloom 820ms var(--og-ease-out)', burst: 'og-burst 900ms var(--og-ease-out)', burstR: '50%',
    ring: 'og-ring 1100ms ease-out', tick: 'none', title: 'none', sw: 'fade' },
  netrunner: { hover: 'og-h-rgb 240ms steps(4, end) forwards', press: 'og-p-glitch 180ms steps(4, end)', art: 'og-glitch 380ms linear', text: 'og-glitch 380ms linear 60ms',
    ind: '220ms steps(3, jump-both)', indFx: `-2px 0 0 ${mix('book', 70)}, 2px 0 0 ${mix('accent', 70)}`, like: 'og-pixel 320ms steps(3, end)', burst: 'og-burst 360ms steps(4, end)', burstR: '0',
    ring: 'og-ring 360ms steps(3, end)', tick: 'og-tick-rgb 200ms steps(2, end)', title: 'scramble', sw: 'glitch' },
  synthwave: { hover: 'og-h-neon 460ms linear forwards', press: 'og-p-neon 300ms ease-out', art: 'og-scan 520ms var(--og-ease-out)', text: 'og-chrome 640ms var(--og-ease-out) 60ms',
    ind: '420ms var(--og-ease-out)', indFx: `0 0 16px ${mix('accent', 45)}, inset 0 0 0 1px ${mix('accent', 60)}`, like: 'og-neon-heart 560ms var(--og-ease-out)', burst: 'og-burst 600ms var(--og-ease-out)', burstR: '50%',
    ring: 'og-ring-neon 760ms var(--og-ease-out)', tick: 'none', title: 'none', sw: 'scan' },
};

let vars = '';
for (const [id, t] of Object.entries(T)) {
  const sel = id === 'studio' ? ':root, [data-theme="studio"]' : `[data-theme="${id}"]`;
  const f = Object.assign({}, OFF, t.on);
  vars += `${sel} {
  --og-tint: var(--accent);
  --og-atmos: ${t.atmos}; --og-sky: ${t.sky || 'none'};
  --og-texture: ${t.texture}; --og-texture-mask: ${t.mask}; --og-texture-o: ${t.tex};
  --og-glass: color-mix(in srgb, var(--surface) ${t.glass}%, transparent); --og-blur: ${t.blur};
  --og-kanji: "${t.kanji}"; --og-mark-o: ${t.markO};
  ${Object.entries(f).map(([k, v]) => `--og-s-${k}: ${v};`).join(' ')}
  --og-enter: ${t.enter}; --og-enter-dur: ${t.dur}; --og-enter-ease: ${t.ease}; --og-stagger: ${t.stagger};
  --og-hover: ${M[id].hover}; --og-press: ${M[id].press}; --og-swap-art: ${M[id].art}; --og-swap-txt: ${M[id].text};
  --og-ind-t: ${M[id].ind}; --og-ind-fx: ${M[id].indFx}; --og-like: ${M[id].like}; --og-burst: ${M[id].burst}; --og-burst-r: ${M[id].burstR};
  --og-ring: ${M[id].ring}; --og-tick: ${M[id].tick}; --og-title-fx: ${M[id].title}; --og-switch: ${M[id].sw};
}
`;
}

const css = `/* @scene-start (generated by tools/scene.mjs; edit there) */
/* ---------- motion tokens ---------- */
:root {
  --og-ease-out: cubic-bezier(0.16, 1, 0.3, 1);
  --og-ease-spring: cubic-bezier(0.34, 1.56, 0.64, 1);
  --og-ease-in-out: cubic-bezier(0.65, 0, 0.35, 1);
  --og-dur-press: 90ms; --og-dur-hover: 160ms; --og-dur-panel: 280ms; --og-dur-view: 420ms; --og-dur-scene: 900ms;
  --og-horizon: 72%; --og-sun-x: 80%; --og-sun-size: min(40vmin, 380px);
}
@property --og-tint { syntax: '<color>'; inherits: true; initial-value: transparent; }

/* ---------- per-theme scene + motion character ---------- */
${vars}
/* ---------- Scene: one continuous background behind the whole window ---------- */
.og-scene { position: relative; isolation: isolate; background: var(--bg); transition: --og-tint var(--og-dur-scene) var(--og-ease-in-out); }
.og-scene > .og-scene-bg { position: absolute; inset: 0; z-index: -1; overflow: hidden; pointer-events: none; }
.og-scene-bg > * { position: absolute; }
.og-scene-atmos { inset: -8%; background: var(--og-atmos); }
.og-scene-texture { inset: 0; background: var(--og-texture); opacity: var(--og-texture-o); -webkit-mask-image: var(--og-texture-mask); mask-image: var(--og-texture-mask); }
.og-scene-mark { display: var(--og-s-mark); right: -1%; bottom: -14%; font-family: var(--og-display); font-size: min(64vmin, 600px); line-height: 1; color: var(--ink); opacity: var(--og-mark-o); }
.og-scene-mark::before { content: var(--og-kanji); }
.og-scene-scan { display: var(--og-s-scan); inset: 0; background: repeating-linear-gradient(to bottom, transparent 0 2px, color-mix(in srgb, var(--surface-sunken) 55%, transparent) 2px 3px); opacity: 0.5; }
.og-scene-band { display: var(--og-s-band); left: 0; right: 0; top: 0; height: 18px; background: linear-gradient(to bottom, var(--accent) 0 6px, var(--viz-mid) 6px 12px, var(--book) 12px 18px); }
.og-scene-reels { display: var(--og-s-reels); right: 4%; bottom: 6%; width: min(46vmin, 440px); color: var(--line-strong); opacity: 0.45; }
.og-scene-reels svg { display: block; width: 100%; height: auto; overflow: visible; }
.og-scene-reels .og-reel { transform-box: fill-box; transform-origin: center; }
/* Synthwave: striped sun on the horizon, stars, and a grid floor that rolls while music plays */
.og-scene-sky { display: var(--og-s-sky); left: 0; right: 0; top: 0; height: var(--og-horizon); overflow: hidden; background: var(--og-sky); }
.og-scene-sunglow { display: var(--og-s-sun); position: absolute; left: var(--og-sun-x); bottom: 0; width: calc(var(--og-sun-size) * 2.2); aspect-ratio: 1; transform: translate(-50%, 50%); background: radial-gradient(closest-side, ${mix('accent', 42)}, ${mix('accent', 12)} 55%, transparent); }
.og-scene-sun { display: var(--og-s-sun); position: absolute; left: var(--og-sun-x); bottom: 0; width: var(--og-sun-size); aspect-ratio: 1; border-radius: 50%; transform: translate(-50%, 40%); background: linear-gradient(to bottom, var(--viz-peak) 6%, var(--viz-mid) 46%, var(--accent) 86%);
  -webkit-mask-image: linear-gradient(#000 0 48%, transparent 48% 51%, #000 51% 59%, transparent 59% 63%, #000 63% 69%, transparent 69% 74%, #000 74% 79%, transparent 79% 85%, #000 85%);
  mask-image: linear-gradient(#000 0 48%, transparent 48% 51%, #000 51% 59%, transparent 59% 63%, #000 63% 69%, transparent 69% 74%, #000 74% 79%, transparent 79% 85%, #000 85%); }
.og-scene-stars { display: var(--og-s-stars); left: 0; right: 0; top: 0; height: calc(var(--og-horizon) * 0.7); opacity: 0.55;
  background: radial-gradient(1.2px 1.2px at 12% 18%, var(--ink), transparent), radial-gradient(1px 1px at 33% 42%, var(--ink), transparent), radial-gradient(1.4px 1.4px at 58% 12%, var(--viz-peak), transparent), radial-gradient(1px 1px at 71% 55%, var(--ink), transparent), radial-gradient(1.2px 1.2px at 88% 26%, var(--ink), transparent), radial-gradient(1px 1px at 46% 70%, var(--book), transparent);
  background-size: 420px 260px; -webkit-mask-image: linear-gradient(#000 40%, transparent); mask-image: linear-gradient(#000 40%, transparent); }
.og-scene-floor { display: var(--og-s-floor); left: 0; right: 0; top: var(--og-horizon); bottom: 0; overflow: hidden; perspective: 420px; perspective-origin: var(--og-sun-x) 0;
  background: linear-gradient(to bottom, color-mix(in oklab, var(--viz-mid) 55%, var(--bg)) 0, color-mix(in oklab, var(--accent) 26%, var(--bg)) 10%, var(--bg) 80%); }
.og-scene-floor::before { content: ""; position: absolute; left: 0; right: 0; top: 0; height: 2px; background: var(--viz-peak); box-shadow: 0 0 16px 2px ${mix('viz-mid', 70)}; }
.og-scene-grid { position: absolute; left: -150%; right: -150%; top: 0; height: 400px; transform-origin: 50% 0; transform: rotateX(72deg);
  background: linear-gradient(90deg, ${mix('accent', 75)} 0 2px, transparent 2px) 0 0 / 56px 56px, linear-gradient(${mix('accent', 75)} 0 2px, transparent 2px) 0 0 / 56px 56px;
  -webkit-mask-image: linear-gradient(transparent, #000 8%); mask-image: linear-gradient(transparent, #000 8%); }
/* Netrunner: a city in three depths on the horizon, lit smog behind it, wet street below, fine rain */
.og-scene-city { display: var(--og-s-city); left: 0; width: 100%; bottom: calc(100% - var(--og-horizon)); height: min(calc(var(--og-horizon) * 0.78), 600px); }
.og-scene-city .c-far { fill: color-mix(in oklab, var(--bg) 70%, #5b3a8a); }
.og-scene-city .c-beacon { fill: var(--accent); }
.og-scene-city .c-beacon circle { animation: og-beacon 2.8s steps(1, end) infinite; }
.og-scene-city .fog0 { stop-color: var(--book); stop-opacity: 0; }
.og-scene-city .fog1 { stop-color: color-mix(in oklab, var(--accent) 55%, #6a2bd0); stop-opacity: 0.42; }
.og-scene-city .c-fog2 { opacity: 0.6; }
.og-scene-city .c-mid { fill: color-mix(in oklab, var(--bg) 82%, #3a2560); }
.og-scene-city .c-win .w1 { fill: var(--book); opacity: 0.32; } .og-scene-city .c-win .w3 { fill: var(--accent); opacity: 0.3; }
.og-scene-city .c-near { fill: color-mix(in oklab, var(--bg) 78%, #1c0f30); }
.og-scene-city .c-win .wn { fill: color-mix(in oklab, var(--book) 60%, var(--viz-mid)); opacity: 0.16; }
.og-scene-city .c-edge { fill: color-mix(in oklab, var(--book) 50%, transparent); }
.og-scene-city .s1 { color: var(--accent); fill: var(--accent); } .og-scene-city .s2 { color: var(--book); fill: var(--book); }
.og-scene-city .c-bars rect { filter: drop-shadow(0 0 4px currentColor); }
.og-scene-city .sign { filter: drop-shadow(0 0 2px currentColor) drop-shadow(0 0 9px currentColor); }
.og-scene-city .sign rect { fill: color-mix(in oklab, var(--bg) 82%, currentColor); stroke: currentColor; stroke-width: 1.5; }
.og-scene-city .sign text { stroke: none; font: 700 17px var(--font-sans); }
.og-scene-city .sign.flick { animation: og-neon-flick 7s steps(1, end) infinite; }
.og-scene-street { display: var(--og-s-street); left: 0; right: 0; top: var(--og-horizon); bottom: 0;
  background: linear-gradient(to bottom, color-mix(in oklab, var(--bg) 55%, var(--accent)) 0, color-mix(in oklab, var(--bg) 80%, #6a2bd0) 6%, var(--bg) 70%); }
.og-scene-street::before { content: ""; position: absolute; left: 0; right: 0; top: 0; height: 1px; background: color-mix(in srgb, var(--book) 70%, transparent); box-shadow: 0 0 12px 1px color-mix(in srgb, var(--accent) 55%, transparent); }
.og-scene-street::after { content: ""; position: absolute; inset: 0; opacity: 0.5;
  background: repeating-linear-gradient(90deg, transparent 0 9%, color-mix(in srgb, var(--book) 22%, transparent) 9% 9.4%, transparent 9.4% 23%, color-mix(in srgb, var(--accent) 22%, transparent) 23% 23.5%, transparent 23.5% 31%);
  -webkit-mask-image: linear-gradient(#000, transparent 60%); mask-image: linear-gradient(#000, transparent 60%); filter: blur(2px); }
.og-scene-rain { display: var(--og-s-rain); inset: 0; width: 100%; height: 100%; transform: skewX(-7deg); -webkit-mask-image: linear-gradient(#000, transparent 75%); mask-image: linear-gradient(#000, transparent 75%); }
.og-scene-rain line { stroke: color-mix(in oklab, var(--book) 70%, var(--ink)); stroke-width: 1; stroke-linecap: round; opacity: 0.22; }
/* Kissa: steam rising from a cup while music plays */
.og-scene-steam { display: var(--og-s-steam); right: 14%; bottom: 0; width: 140px; height: 70%; }
.og-scene-steam i { position: absolute; left: 30%; bottom: 0; width: 56px; height: 180px; border-radius: 50%; background: radial-gradient(closest-side, color-mix(in srgb, var(--ink) 9%, transparent), transparent); filter: blur(10px); opacity: 0; }
.og-scene.is-playing .og-scene-steam i { animation: og-steam 9s var(--og-ease-in-out) infinite; }
.og-scene-steam i:nth-child(2) { left: 46%; animation-delay: -3s !important; } .og-scene-steam i:nth-child(3) { left: 14%; animation-delay: -6s !important; }
/* Hi-Fi: the display refresh, a faint band rolling down the glass while music plays */
.og-scene-sweep { display: var(--og-s-sweep); left: 0; right: 0; top: -20%; height: 18%; background: linear-gradient(to bottom, transparent, color-mix(in srgb, var(--accent) 5%, transparent), transparent); }
.og-scene.is-playing .og-scene-sweep { animation: og-sweep-down 7s linear infinite; }
/* Club: two laser beams sweeping through haze */
.og-scene-beam { display: var(--og-s-beam); left: 50%; top: -6%; width: 2px; height: 170%; transform-origin: 50% 0; background: linear-gradient(to bottom, ${mix('accent', 90)}, transparent 75%); box-shadow: 0 0 18px 3px ${mix('accent', 35)}; transform: rotate(24deg); }
.og-scene-beam.b2 { left: 42%; background: linear-gradient(to bottom, ${mix('book', 80)}, transparent 65%); box-shadow: 0 0 18px 3px ${mix('book', 30)}; transform: rotate(-30deg); }

/* Glass: every region that holds text sits on glass, never straight on a scene feature */
.og-glass, .og-side, .og-player, .og-panel, .og-deck-list, .og-deck-now, .og-deck-transport, .og-eq, .og-book, .og-bp { background: var(--og-glass); -webkit-backdrop-filter: blur(var(--og-blur)) saturate(1.25); backdrop-filter: blur(var(--og-blur)) saturate(1.25); }
.og-hero { background: linear-gradient(90deg, var(--og-glass) 0, var(--og-glass) 55%, transparent); }

/* ---------- motion ---------- */
.og-scene.is-playing .og-scene-atmos { animation: og-drift 46s var(--og-ease-in-out) infinite alternate, og-breathe 2.6s ease-in-out infinite alternate; }
.og-scene.is-playing .og-scene-grid { animation: og-floor 1.1s linear infinite; }
.og-scene.is-playing .og-reel { animation: og-spin 3.2s linear infinite; }
.og-scene.is-playing .og-reel + .og-reel { animation-duration: 2.4s; }
.og-scene-stars { animation: og-twinkle 3.8s ease-in-out infinite alternate; }
.og-scene-rain line { animation: og-rain var(--d, 2.4s) linear infinite; animation-delay: var(--dl, 0s); }
.og-scene-beam { animation: og-sweep 11s var(--og-ease-in-out) infinite alternate; }
.og-scene-beam.b2 { animation-duration: 8s; animation-direction: alternate-reverse; }
@keyframes og-drift { to { transform: translate(2.5%, -2%) scale(1.05); } }
@keyframes og-breathe { from { opacity: 0.82; } to { opacity: 1; } }
@keyframes og-floor { to { background-position: 0 56px, 0 56px; } }
@keyframes og-spin { to { transform: rotate(360deg); } }
@keyframes og-twinkle { to { opacity: 0.3; } }
@keyframes og-rain { from { transform: translateY(-140px); } to { transform: translateY(110vh); } }
@keyframes og-sweep { from { transform: rotate(32deg); } to { transform: rotate(-26deg); } }
@keyframes og-beacon { 0%, 100% { opacity: 1; } 50% { opacity: 0.15; } }
@keyframes og-neon-flick { 0%, 100% { opacity: 1; } 61% { opacity: 0.25; } 62% { opacity: 1; } 64% { opacity: 0.4; } 65% { opacity: 1; } }
@keyframes og-steam { 0% { opacity: 0; transform: translateY(40px) scaleX(0.6); } 30% { opacity: 1; } 100% { opacity: 0; transform: translate(28px, -280px) scaleX(1.5); } }
@keyframes og-sweep-down { to { transform: translateY(700%); } }
.og-scene.is-playing .og-scene-sunglow { animation: og-breathe 2.6s ease-in-out infinite alternate; }

/* Entrances: each theme moves in its own way (see motion.md). Add .og-enter and --i for stagger. */
.og-enter { animation: var(--og-enter) var(--og-enter-dur) var(--og-enter-ease) backwards; animation-delay: calc(min(var(--i, 0), 14) * var(--og-stagger)); }
@keyframes og-rise { from { opacity: 0; transform: translateY(12px); } }
@keyframes og-pop { from { opacity: 0; transform: scale(0.94); } }
@keyframes og-slide { from { opacity: 0; transform: translateX(-20px); } }
@keyframes og-flicker { 0% { opacity: 0; } 18% { opacity: 0.85; } 26% { opacity: 0.1; } 42% { opacity: 1; } 54% { opacity: 0.45; } 66% { opacity: 1; } }
@keyframes og-glitch {
  0% { opacity: 0; transform: translateX(-8px); clip-path: inset(0 0 100% 0); }
  15% { opacity: 1; transform: translateX(6px); clip-path: inset(12% 0 58% 0); text-shadow: 3px 0 var(--book), -3px 0 var(--accent); }
  35% { transform: translateX(-4px); clip-path: inset(52% 0 14% 0); text-shadow: -2px 0 var(--book), 2px 0 var(--accent); }
  55% { transform: translateX(2px); clip-path: inset(0 0 36% 0); }
  75% { transform: none; clip-path: inset(0 0 0 0); text-shadow: 1px 0 var(--book), -1px 0 var(--accent); }
  100% { opacity: 1; clip-path: inset(-40px); }
}
@keyframes og-scan { from { opacity: 0; clip-path: inset(0 0 100% 0); filter: brightness(1.9) saturate(1.4); } 55% { opacity: 1; filter: brightness(1.3); } to { clip-path: inset(-40px); filter: none; } }

/* Each theme's details: keyframes */
@keyframes og-h-nudge { to { transform: translateX(2px); } }
@keyframes og-h-ink { from { background: linear-gradient(currentColor, currentColor) 0 100% / 0% 1px no-repeat; } to { background: linear-gradient(currentColor, currentColor) 0 100% / 100% 1px no-repeat; } }
@keyframes og-h-phos { 0% { opacity: 0.35; } 30% { opacity: 1; } 50% { opacity: 0.6; } 100% { opacity: 1; text-shadow: 0 0 6px currentColor; } }
@keyframes og-h-wob { 0% { transform: none; } 45% { transform: translateX(3px) rotate(-1deg); } 100% { transform: translateX(2px); } }
@keyframes og-h-cut { to { color: var(--accent-ink); transform: translateX(4px); } }
@keyframes og-h-warm { to { text-shadow: 0 0 14px color-mix(in srgb, var(--viz-mid) 55%, transparent); } }
@keyframes og-h-rgb { 0% { transform: translateX(2px); text-shadow: 2px 0 var(--book), -2px 0 var(--accent); } 35% { transform: translateX(-1px); text-shadow: -2px 0 var(--book), 2px 0 var(--accent); } 70% { transform: none; text-shadow: 1px 0 var(--book), -1px 0 var(--accent); } 100% { text-shadow: 1px 0 color-mix(in srgb, var(--book) 55%, transparent), -1px 0 color-mix(in srgb, var(--accent) 55%, transparent); } }
@keyframes og-h-neon { 0% { text-shadow: none; } 10% { text-shadow: 0 0 8px var(--accent); } 16% { text-shadow: none; } 30% { text-shadow: 0 0 8px var(--accent); } 36% { text-shadow: none; } 100% { text-shadow: 0 0 2px color-mix(in srgb, var(--accent) 90%, transparent), 0 0 10px color-mix(in srgb, var(--accent) 70%, transparent); } }
@keyframes og-p-paper { to { transform: translateY(1px) scale(0.98); box-shadow: none; } }
@keyframes og-p-seg { 0% { filter: brightness(2.2); } 50% { filter: brightness(0.6); } 100% { filter: none; } }
@keyframes og-p-key { to { transform: translateY(3px) scale(0.97); box-shadow: none; } }
@keyframes og-p-strobe { 0%, 49% { filter: invert(1); } 50%, 100% { filter: none; } }
@keyframes og-p-glitch { 0% { transform: translateX(-3px); filter: drop-shadow(2px 0 var(--book)) drop-shadow(-2px 0 var(--accent)); } 33% { transform: translateX(3px); filter: drop-shadow(-2px 0 var(--book)) drop-shadow(2px 0 var(--accent)); } 66% { transform: translateX(-1px) scale(0.96); } 100% { transform: scale(0.95); filter: none; } }
@keyframes og-p-neon { from { filter: brightness(1.7) drop-shadow(0 0 10px var(--accent)); } }
@keyframes og-page { from { opacity: 0; transform: perspective(700px) rotateY(-32deg); transform-origin: 0 50%; } to { transform-origin: 0 50%; } }
@keyframes og-write { from { clip-path: inset(0 100% 0 0); } to { clip-path: inset(0 0 0 0); } }
@keyframes og-slot { from { opacity: 0; transform: translateY(26px) rotate(-4deg); } 60% { opacity: 1; transform: translateY(-4px) rotate(1deg); } }
@keyframes og-cut { from { clip-path: inset(0 100% 0 0); filter: brightness(2.6); } 60% { clip-path: inset(0 0 0 0); filter: brightness(2.6); } to { filter: none; } }
@keyframes og-slam { from { opacity: 0; transform: translateX(-30px) skewX(-10deg); } 70% { opacity: 1; transform: translateX(3px); } }
@keyframes og-record { from { opacity: 0; transform: rotate(-38deg) scale(0.86); } }
@keyframes og-chrome { from { clip-path: inset(0 0 100% 0); filter: brightness(2.2) drop-shadow(0 0 6px var(--accent)); } 60% { clip-path: inset(0 0 0 0); filter: brightness(1.5) drop-shadow(0 0 8px var(--accent)); } to { filter: none; } }
@keyframes og-stamp { from { opacity: 0; transform: scale(1.9) rotate(-14deg); } 60% { opacity: 1; transform: scale(0.92) rotate(-5deg); } }
@keyframes og-seg-blink { 0%, 40% { opacity: 0; } 20%, 60%, 100% { opacity: 1; } }
@keyframes og-sticker { 0% { transform: scale(0.4) rotate(-30deg); } 60% { transform: scale(1.2) rotate(8deg); } }
@keyframes og-strobe-heart { from { transform: scale(1.6); filter: brightness(3); } }
@keyframes og-bloom { from { transform: scale(0.7); filter: drop-shadow(0 0 0 var(--accent)); } 50% { transform: scale(1.15); filter: drop-shadow(0 0 8px var(--accent)); } }
@keyframes og-pixel { 0% { transform: scale(0.4); } 33% { transform: scale(1.45); } 66% { transform: scale(0.9); } }
@keyframes og-neon-heart { 0% { transform: scale(0.6); filter: drop-shadow(0 0 0 var(--accent)); } 40% { transform: scale(1.3); filter: drop-shadow(0 0 10px var(--accent)); } 100% { filter: drop-shadow(0 0 3px var(--accent)); } }
@keyframes og-ring-flash { from { opacity: 0.9; box-shadow: 0 0 0 10px var(--ring-c, var(--accent)); } to { opacity: 0; box-shadow: 0 0 0 14px var(--ring-c, var(--accent)); } }
@keyframes og-ring-neon { from { opacity: 0.9; box-shadow: 0 0 0 0 var(--ring-c, var(--accent)), 0 0 18px 2px var(--ring-c, var(--accent)); } to { opacity: 0; box-shadow: 0 0 0 18px var(--ring-c, var(--accent)), 0 0 30px 8px transparent; } }
@keyframes og-tick { from { opacity: 0.3; } }
@keyframes og-tick-rgb { from { text-shadow: 2px 0 var(--book), -2px 0 var(--accent); } }

/* Press and hover */
.og-btn, .og-iconbtn, .og-chip, .og-deck-tab, .og-nav-item, .og-theme { transition-property: background-color, border-color, color, transform, box-shadow, filter; transition-duration: var(--og-dur-hover), var(--og-dur-hover), var(--og-dur-hover), 320ms, var(--og-dur-hover), var(--og-dur-hover); transition-timing-function: ease-out, ease-out, ease-out, var(--og-ease-spring), ease-out, ease-out; }
.og-btn:active, .og-iconbtn:active, .og-chip:active, .og-deck-tab:active, .og-nav-item:active { transform: scale(0.95); transition-duration: var(--og-dur-press); }
/* Each theme's details: hover, press, tick (see motion.md) */
.og-btn:active, .og-iconbtn:active, .og-deck-tab:active { animation: var(--og-press); }
.og-row-track:hover .og-row-title, .og-nav-item:hover .og-nav-label, .og-deck-tab:hover, .og-tile:hover .og-tile-title { animation: var(--og-hover); }
.og-tick { display: inline-block; animation: var(--og-tick); }
.og-iconbtn-play:hover { transform: scale(1.06); }
.og-iconbtn-play:active { transform: scale(0.92); }
.og-iconbtn-play .og-icon { animation: og-icon-in 360ms var(--og-ease-spring) backwards; }
.og-play-ring { position: absolute; inset: 0; border-radius: inherit; pointer-events: none; opacity: 0; animation: var(--og-ring); }
.og-tone-book .og-play-ring { --ring-c: var(--book); }
@keyframes og-icon-in { from { opacity: 0; transform: scale(0.4) rotate(-50deg); } }
@keyframes og-ring { from { opacity: 0.7; box-shadow: 0 0 0 0 var(--ring-c, var(--accent)); } to { opacity: 0; box-shadow: 0 0 0 16px var(--ring-c, var(--accent)); } }
.og-row-like[aria-pressed="true"] .og-icon { animation: var(--og-like); }
.og-row-like[aria-pressed="true"]::before { content: ""; position: absolute; left: 50%; top: 50%; width: 4px; height: 4px; margin: -2px; border-radius: var(--og-burst-r); pointer-events: none; color: var(--accent); opacity: 0;
  box-shadow: 0 -14px 0 currentColor, 12px -7px 0 var(--viz-mid), 12px 7px 0 currentColor, 0 14px 0 var(--book), -12px 7px 0 currentColor, -12px -7px 0 var(--viz-mid); animation: var(--og-burst); }
@keyframes og-heart { 0% { transform: scale(0.6); } 45% { transform: scale(1.35); } }
@keyframes og-burst { from { opacity: 1; transform: scale(0.3); } to { opacity: 0; transform: scale(1.5); } }
.og-tile-art { transition: transform 360ms var(--og-ease-spring); }
.og-tile-art .og-art { transition: box-shadow 240ms ease-out; }
.og-tile-art .og-art svg, .og-tile-art .og-art img { transition: transform 600ms var(--og-ease-out); }
.og-tile:hover .og-tile-art { transform: translateY(-6px); }
.og-tile:hover .og-tile-art .og-art { box-shadow: 0 16px 32px -12px color-mix(in srgb, var(--og-tint, var(--accent)) 60%, transparent), var(--og-glow-box); }
.og-tile:hover .og-tile-art .og-art svg, .og-tile:hover .og-tile-art .og-art img { transform: scale(1.06); }
.og-tile-play { transition: opacity 200ms ease-out, transform 360ms var(--og-ease-spring); transform: translateY(10px) scale(0.8); }
.og-slider-thumb { transition: opacity 120ms ease-out, transform 240ms var(--og-ease-spring); }
.og-slider:hover .og-slider-thumb, .og-slider.is-dragging .og-slider-thumb { transform: scale(1.3); }
.og-slider-fill { transition: width 90ms linear; }
.og-slider.is-dragging .og-slider-fill { transition: none; }
.og-seek .og-slider-fill { box-shadow: var(--og-glow-box); }
/* Track change: art and titles swap in */
.og-swap .og-art { animation: var(--og-swap-art) backwards; }
.og-swap .og-swap-text { animation: var(--og-swap-txt) backwards; }
@keyframes og-art-in { from { opacity: 0; transform: translateY(10px) scale(0.92); filter: blur(6px); } }
@keyframes og-text-in { from { opacity: 0; transform: translateY(8px); } }
/* Sliding selection: one indicator moves between items */
.og-ind { position: absolute; left: 0; top: 0; z-index: 0; pointer-events: none; border-radius: var(--og-corner-sm); background: var(--accent-soft); box-shadow: var(--og-ind-fx); transition: transform var(--og-ind-t), width var(--og-ind-t), height var(--og-ind-t), background-color 200ms ease-out; }
.og-ind.og-tone-book { background: var(--book-soft); }
.og-ind.is-off { opacity: 0; }
/* Panels open */
.og-panel, .og-eq { animation: og-panel-in var(--og-dur-panel) var(--og-ease-out) backwards; }
@keyframes og-panel-in { from { opacity: 0; transform: translateX(18px); } }
/* Theme switch: circular reveal (see Ongaku.switchTheme) */
::view-transition-old(root), ::view-transition-new(root) { animation: none; mix-blend-mode: normal; }
::view-transition-new(root) { z-index: 2; }

@media (prefers-reduced-motion: reduce) {
  .og-scene *, .og-enter, .og-panel, .og-eq, .og-swap *, .og-iconbtn-play .og-icon, .og-play-ring, .og-row-like .og-icon, .og-row-like::before, .og-btn, .og-iconbtn, .og-deck-tab, .og-row-title, .og-nav-label, .og-tile-title, .og-tick { animation: none !important; }
  .og-ind, .og-tile-art, .og-slider-thumb, .og-slider-fill { transition: none !important; }
  .og-scene-city .sign { filter: none; }
}
/* @scene-end */
`;

let src = readFileSync(file, 'utf8');
const a = src.indexOf('/* @scene-start'), b = src.indexOf('/* @scene-end */');
src = a >= 0 ? src.slice(0, a) + css + src.slice(b + '/* @scene-end */\n'.length) : src.replace(/\s*$/, '\n\n') + css;
writeFileSync(file, src);
console.log('scene css', css.length, 'bytes');
