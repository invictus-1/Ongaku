/* @ds-bundle: {"format":4,"namespace":"Ongaku","components":[{"name":"Icon"},{"name":"Button"},{"name":"IconButton"},{"name":"Toggle"},{"name":"Segmented"},{"name":"Slider"},{"name":"SeekBar"},{"name":"Volume"},{"name":"PlayerBar"},{"name":"Spectrum"},{"name":"Equalizer"},{"name":"Art"},{"name":"AlbumTile"},{"name":"TrackRow"},{"name":"TrackList"},{"name":"FormatBadge"},{"name":"Sidebar"},{"name":"SearchField"},{"name":"BookCard"},{"name":"BookPlayer"},{"name":"ChapterList"},{"name":"BookmarkItem"},{"name":"ThemePicker"},{"name":"WaveSeek"},{"name":"Logo"},{"name":"Scene"},{"name":"Installer"},{"name":"FxText"}]} */
(function () {
  'use strict';
  var React = window.React;
  var h = React.createElement;
  var useState = React.useState, useRef = React.useRef, useEffect = React.useEffect, useCallback = React.useCallback, useLayoutEffect = React.useLayoutEffect;

  var ICONS = {"play":{"f":true,"d":"M7 4.6v14.8a1.1 1.1 0 0 0 1.66.94l12.1-7.4a1.1 1.1 0 0 0 0-1.88L8.66 3.66A1.1 1.1 0 0 0 7 4.6z"},"pause":{"f":true,"d":"M7 4h2.6a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1zm7.4 0H17a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1h-2.6a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z"},"prev":{"f":true,"d":"M5 5h2.2v14H5zM19.5 5.9v12.2a1 1 0 0 1-1.56.83L9.2 13.2a1.45 1.45 0 0 1 0-2.4l8.74-5.73a1 1 0 0 1 1.56.83z"},"next":{"f":true,"d":"M16.8 5H19v14h-2.2zM4.5 5.9v12.2a1 1 0 0 0 1.56.83l8.74-5.73a1.45 1.45 0 0 0 0-2.4L6.06 5.07A1 1 0 0 0 4.5 5.9z"},"shuffle":{"d":"M16 3h5v5M4 20 21 3M21 16v5h-5M15 15l6 6M4 4l5 5"},"repeat":{"d":"M17 2l4 4-4 4M3 11v-1a4 4 0 0 1 4-4h14M7 22l-4-4 4-4M21 13v1a4 4 0 0 1-4 4H3"},"repeat-one":{"d":"M17 2l4 4-4 4M3 11v-1a4 4 0 0 1 4-4h14M7 22l-4-4 4-4M21 13v1a4 4 0 0 1-4 4H3M11 10.5l1.5-1v5"},"volume":{"d":"M11 5 6 9H3v6h3l5 4zM15.5 8.5a5 5 0 0 1 0 7M18.5 5.5a9.2 9.2 0 0 1 0 13"},"volume-low":{"d":"M11 5 6 9H3v6h3l5 4zM15.5 8.5a5 5 0 0 1 0 7"},"mute":{"d":"M11 5 6 9H3v6h3l5 4zM22 9l-6 6M16 9l6 6"},"heart":{"d":"M20.8 4.6a5.5 5.5 0 0 0-7.8 0L12 5.7l-1-1.1a5.5 5.5 0 0 0-7.8 7.8l1 1.1L12 21l7.8-7.5 1-1.1a5.5 5.5 0 0 0 0-7.8z"},"queue":{"d":"M3 6h13M3 12h13M3 18h8M16 15.5v5l4-2.5z"},"search":{"d":"M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM20 20l-4-4"},"note":{"d":"M9 18V5l12-2v13M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0zM21 16a3 3 0 1 1-6 0 3 3 0 0 1 6 0z"},"disc":{"d":"M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 9.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5z"},"mic":{"d":"M12 2a3 3 0 0 0-3 3v6a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3zM19 10v1a7 7 0 0 1-14 0v-1M12 18v4M8 22h8"},"playlist":{"d":"M3 6h12M3 12h12M3 18h7M17 18V8l4-1.5M17 18a2 2 0 1 1-4 0 2 2 0 0 1 4 0z"},"folder":{"d":"M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"},"book":{"d":"M4 19.5v-15A2.5 2.5 0 0 1 6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5zM4 19.5A2.5 2.5 0 0 1 6.5 17H20"},"bookmark":{"d":"M6 3h12v18l-6-4-6 4z"},"bookmark-add":{"d":"M6 3h12v18l-6-4-6 4zM12 7v6M9 10h6"},"skip-back":{"d":"M3.5 12a8.5 8.5 0 1 0 2.5-6M3 3v5h5"},"skip-fwd":{"d":"M20.5 12a8.5 8.5 0 1 1-2.5-6M21 3v5h-5"},"speed":{"d":"M12 14l4.5-4.5M3.3 18a10 10 0 1 1 17.4 0M12 14h.01"},"moon":{"d":"M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z"},"eq":{"d":"M5 21v-7M5 10V3M12 21v-9M12 8V3M19 21v-5M19 12V3M2 14h6M9 8h6M16 16h6"},"tune":{"d":"M3 6h11M18 6h3M3 12h3M10 12h11M3 18h13M20 18h1M16 4v4M8 10v4M18 16v4"},"wave":{"d":"M3 12h1M7 8v8M11 4v16M15 7v10M19 10v4M22 12h-1"},"clock":{"d":"M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 7v5l3 2"},"headphones":{"d":"M3 18v-6a9 9 0 0 1 18 0v6M21 19a2 2 0 0 1-2 2h-1v-6h3zM3 19a2 2 0 0 0 2 2h1v-6H3z"},"grid":{"d":"M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z"},"list":{"d":"M8 6h13M8 12h13M8 18h13M3.5 6h.01M3.5 12h.01M3.5 18h.01"},"more":{"f":true,"d":"M5 10.4a1.6 1.6 0 1 1 0 3.2 1.6 1.6 0 0 1 0-3.2zm7 0a1.6 1.6 0 1 1 0 3.2 1.6 1.6 0 0 1 0-3.2zm7 0a1.6 1.6 0 1 1 0 3.2 1.6 1.6 0 0 1 0-3.2z"},"plus":{"d":"M12 5v14M5 12h14"},"check":{"d":"M5 12.5l4.5 4.5L19 7"},"close":{"d":"M6 6l12 12M18 6 6 18"},"chevron-right":{"d":"M9 6l6 6-6 6"},"chevron-down":{"d":"M6 9l6 6 6-6"},"expand":{"d":"M14 4h6v6M10 20H4v-6M20 4l-7 7M4 20l7-7"},"palette":{"d":"M12 3a9 9 0 0 0 0 18c1.1 0 1.8-.8 1.8-1.7 0-.5-.2-.9-.5-1.2-.3-.3-.5-.7-.5-1.2 0-.9.8-1.7 1.8-1.7H17a4 4 0 0 0 4-4c0-4.5-4-8.2-9-8.2zM7.5 12h.01M9.5 7.5h.01M14.5 7.5h.01"}};

  // ---------- helpers ----------
  function cx() { return Array.prototype.filter.call(arguments, Boolean).join(' '); }
  function clamp(v, a, b) { return Math.min(b, Math.max(a, v)); }
  function pad(n) { return (n < 10 ? '0' : '') + n; }
  function fmtTime(sec) {
    sec = Math.max(0, Math.floor(sec || 0));
    var hh = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60), s = sec % 60;
    return hh ? hh + ':' + pad(m) + ':' + pad(s) : m + ':' + pad(s);
  }
  function fmtLeft(sec) {
    sec = Math.max(0, Math.round(sec || 0));
    if (sec < 60) return '<1 m left';
    var hh = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60);
    return (hh ? hh + ' h ' : '') + m + ' m left';
  }
  function fmtSpeed(x) { return (Math.round(x * 100) / 100).toString() + '×'; }
  function reducedMotion() { return !!(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches); }

  // One indicator that slides to the selected item (Sidebar, Segmented). The first placement is instant.
  function useIndicator(box, selector, deps) {
    var s = useState(null), ind = s[0], setInd = s[1], placed = useRef(false);
    useLayoutEffect(function () {
      function measure() {
        var el = box.current && box.current.querySelector(selector);
        if (!el) { setInd(null); return; }
        var next = { x: el.offsetLeft, y: el.offsetTop, w: el.offsetWidth, h: el.offsetHeight, book: el.classList.contains('og-tone-book'), instant: !placed.current };
        placed.current = true;
        setInd(function (o) { return o && o.x === next.x && o.y === next.y && o.w === next.w && o.h === next.h && o.book === next.book ? o : next; });
      }
      measure();
      var ro = new ResizeObserver(measure); ro.observe(box.current);
      return function () { ro.disconnect(); };
    }, deps);
    return ind;
  }
  function Indicator(p) {
    var i = p.ind;
    return h('span', { className: cx('og-ind', i && i.book && 'og-tone-book', !i && 'is-off'), 'aria-hidden': 'true',
      style: i ? { width: i.w, height: i.h, transform: 'translate(' + i.x + 'px, ' + i.y + 'px)', transition: i.instant ? 'none' : undefined } : null });
  }

  // Theme switch with a circular reveal from the click point. apply() must change the theme synchronously.
  // Theme switch. The new theme is revealed in its own way (--og-switch, see motion.md): a circle from
  // the click in Studio, a page wipe in Liner notes, a flicker in Hi-Fi, a glitch in Netrunner, and so on.
  function switchReveal(kind, x, y, r) {
    var c0 = 'circle(0px at ' + x + 'px ' + y + 'px)', c1 = 'circle(' + r + 'px at ' + x + 'px ' + y + 'px)', st = 'steps(1, end)';
    switch (kind) {
      case 'wipe': return [{ clipPath: ['inset(0 100% 0 0)', 'inset(0 0 0 0)'] }, { duration: 640, easing: 'cubic-bezier(0.65, 0, 0.35, 1)' }];
      case 'flicker': return [[{ opacity: 0, easing: st }, { opacity: 0.85, easing: st, offset: 0.18 }, { opacity: 0.1, easing: st, offset: 0.28 }, { opacity: 1, easing: st, offset: 0.44 }, { opacity: 0.5, easing: st, offset: 0.56 }, { opacity: 1 }], { duration: 440 }];
      case 'spring': return [{ clipPath: [c0, c1] }, { duration: 760, easing: 'cubic-bezier(0.34, 1.4, 0.64, 1)' }];
      case 'cut': return [[{ clipPath: 'inset(0 100% 0 0)', filter: 'brightness(2.5)' }, { clipPath: 'inset(0 0 0 0)', filter: 'brightness(2.5)', offset: 0.6 }, { clipPath: 'inset(0 0 0 0)', filter: 'none' }], { duration: 240, easing: 'cubic-bezier(0.2, 0, 0, 1)' }];
      case 'fade': return [{ opacity: [0, 1] }, { duration: 820, easing: 'cubic-bezier(0.65, 0, 0.35, 1)' }];
      case 'glitch': return [[
        { clipPath: 'inset(0 0 100% 0)', transform: 'none', easing: st },
        { clipPath: 'inset(8% 0 64% 0)', transform: 'translateX(-14px)', easing: st, offset: 0.12 },
        { clipPath: 'inset(46% 0 22% 0)', transform: 'translateX(12px)', easing: st, offset: 0.26 },
        { clipPath: 'inset(0 0 52% 0)', transform: 'translateX(-6px)', easing: st, offset: 0.42 },
        { clipPath: 'inset(22% 0 0 0)', transform: 'translateX(5px)', easing: st, offset: 0.58 },
        { clipPath: 'inset(0 0 8% 0)', transform: 'translateX(-2px)', easing: st, offset: 0.74 },
        { clipPath: 'inset(0 0 0 0)', transform: 'none' }], { duration: 420 }];
      case 'scan': return [[{ clipPath: 'inset(0 0 100% 0)', filter: 'brightness(1.9) saturate(1.4)' }, { clipPath: 'inset(0 0 0 0)', filter: 'brightness(1.3)', offset: 0.7 }, { clipPath: 'inset(0 0 0 0)', filter: 'none' }], { duration: 600, easing: 'cubic-bezier(0.16, 1, 0.3, 1)' }];
      default: return [{ clipPath: [c0, c1] }, { duration: 620, easing: 'cubic-bezier(0.16, 1, 0.3, 1)' }];
    }
  }
  function switchTheme(apply, at) {
    if (!document.startViewTransition || reducedMotion()) { apply(); return; }
    var W = window.innerWidth, H = window.innerHeight, x = at ? at.x : W / 2, y = at ? at.y : H / 2;
    var r = Math.hypot(Math.max(x, W - x), Math.max(y, H - y));
    var before = new Map(); document.querySelectorAll('[data-theme]').forEach(function (e) { before.set(e, e.getAttribute('data-theme')); });
    var vt = document.startViewTransition(function () { if (window.ReactDOM && window.ReactDOM.flushSync) window.ReactDOM.flushSync(apply); else apply(); });
    vt.ready.then(function () {
      // The reveal belongs to the theme that just changed (the innermost one, if several did).
      var el = document.documentElement;
      document.querySelectorAll('[data-theme]').forEach(function (e) { if (before.get(e) !== e.getAttribute('data-theme')) el = e; });
      var fx = switchReveal(getComputedStyle(el).getPropertyValue('--og-switch').trim(), x, y, r);
      document.documentElement.animate(fx[0], Object.assign({ pseudoElement: '::view-transition-new(root)' }, fx[1]));
    }).catch(function () {});
  }

  // Text that arrives in the theme's way (--og-title-fx): Netrunner decrypts it from random glyphs,
  // Hi-Fi types it out with a block cursor like a VFD. Other themes show it plainly.
  var GLYPHS = 'アイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホ0123456789#$%&<>/=+';
  function FxText(p) {
    var ref = useRef(null), text = p.children == null ? '' : String(p.children);
    useLayoutEffect(function () {
      var el = ref.current; if (!el) return;
      el.textContent = text;
      if (reducedMotion()) return;
      var fx = getComputedStyle(el).getPropertyValue('--og-title-fx').trim(), n = text.length;
      if ((fx !== 'scramble' && fx !== 'type') || !n) return;
      var t0 = performance.now(), raf, dur = fx === 'type' ? Math.min(900, 28 * n + 160) : Math.min(720, 20 * n + 300);
      function frame(now) {
        var k = Math.min(1, (now - t0) / dur), m = Math.floor(k * n), out = text.slice(0, m);
        if (fx === 'type') out += k < 1 ? '▌' : '';
        else for (var i = m; i < n; i++) out += text[i] === ' ' ? ' ' : GLYPHS[(Math.random() * GLYPHS.length) | 0];
        el.textContent = out;
        if (k < 1) raf = requestAnimationFrame(frame);
      }
      raf = requestAnimationFrame(frame);
      return function () { cancelAnimationFrame(raf); el.textContent = text; };
    }, [text]);
    return h(p.as || 'span', { className: p.className, title: p.title || text, style: p.style },
      h('span', { className: 'og-sr' }, text), h('span', { ref: ref, 'aria-hidden': 'true' }));
  }

  function hash(str) { var x = 2166136261; str = String(str || ''); for (var i = 0; i < str.length; i++) { x ^= str.charCodeAt(i); x = Math.imul(x, 16777619); } return x >>> 0; }

  // ---------- Icon ----------
  function Icon(p) {
    var def = ICONS[p.name]; if (!def) return null;
    var size = p.size || 20;
    return h('svg', {
      className: cx('og-icon', p.className), width: size, height: size, viewBox: '0 0 24 24',
      fill: def.f ? 'currentColor' : 'none', stroke: def.f ? 'none' : 'currentColor',
      strokeWidth: 1.75, strokeLinecap: 'round', strokeLinejoin: 'round',
      role: p.label ? 'img' : undefined, 'aria-label': p.label, 'aria-hidden': p.label ? undefined : 'true'
    }, h('path', { d: def.d }));
  }

  // ---------- Button ----------
  function Button(p) {
    var variant = p.variant || 'secondary', rest = Object.assign({}, p);
    ['variant', 'tone', 'size', 'icon', 'className', 'children'].forEach(function (k) { delete rest[k]; });
    return h('button', Object.assign({ type: 'button' }, rest, {
      className: cx('og-btn', 'og-btn-' + variant, p.size === 'sm' && 'og-btn-sm', p.tone === 'book' && 'og-tone-book', p.className)
    }), p.icon && h(Icon, { name: p.icon, size: p.size === 'sm' ? 16 : 18 }), p.children);
  }

  // ---------- IconButton ----------
  function IconButton(p) {
    var rest = Object.assign({}, p);
    ['icon', 'label', 'size', 'variant', 'tone', 'active', 'className', 'iconSize', 'badge'].forEach(function (k) { delete rest[k]; });
    var size = p.size || 'md';
    var isz = p.iconSize || (p.variant === 'play' ? (size === 'lg' ? 28 : 22) : size === 'sm' ? 18 : size === 'lg' ? 24 : 20);
    return h('button', Object.assign({ type: 'button', 'aria-label': p.label, title: p.label }, rest, {
      'aria-pressed': p.active === undefined ? undefined : !!p.active,
      className: cx('og-iconbtn', 'og-iconbtn-' + size, p.variant && 'og-iconbtn-' + p.variant, p.tone === 'book' && 'og-tone-book', p.className)
    }), h(Icon, { key: p.icon, name: p.icon, size: isz }), p.variant === 'play' && h('span', { key: 'r-' + p.icon, className: 'og-play-ring', 'aria-hidden': 'true' }),
      p.badge != null && h('span', { className: 'og-skipnum', 'aria-hidden': 'true' }, p.badge));
  }

  // ---------- Toggle ----------
  function Toggle(p) {
    var id = useRef('og-t' + Math.random().toString(36).slice(2, 8)).current;
    return h('div', { className: 'og-toggle' },
      h('div', { className: 'og-toggle-text' },
        h('label', { htmlFor: id }, p.label),
        p.description && h('span', { className: 'og-toggle-desc' }, p.description)),
      h('button', {
        id: id, type: 'button', role: 'switch', 'aria-checked': !!p.checked, disabled: p.disabled,
        className: cx('og-switch', p.tone === 'book' && 'og-tone-book'),
        onClick: function () { p.onChange && p.onChange(!p.checked); }
      }));
  }

  // ---------- Segmented ----------
  function Segmented(p) {
    var opts = p.options || [], box = useRef(null);
    var ind = useIndicator(box, 'button[aria-checked="true"]', [p.value, opts.length]);
    function key(e, i) {
      var d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0; if (!d) return;
      e.preventDefault(); var n = (i + d + opts.length) % opts.length; p.onChange && p.onChange(opts[n].value);
      var btns = e.currentTarget.parentNode.querySelectorAll('button'); btns[n] && btns[n].focus();
    }
    return h('div', { ref: box, className: cx('og-seg', ind && 'has-ind', p.className), role: 'radiogroup', 'aria-label': p.label },
      h(Indicator, { ind: ind }),
      opts.map(function (o, i) {
        var on = o.value === p.value;
        return h('button', {
          key: String(o.value), type: 'button', role: 'radio', 'aria-checked': on, tabIndex: on || (p.value == null && i === 0) ? 0 : -1,
          onClick: function () { p.onChange && p.onChange(o.value); }, onKeyDown: function (e) { key(e, i); }
        }, o.icon && h(Icon, { name: o.icon, size: 16 }), o.label);
      }));
  }

  // ---------- Slider (horizontal) ----------
  function Slider(p) {
    var ref = useRef(null);
    var st = useState(false), dragging = st[0], setDragging = st[1];
    var hv = useState(null), hover = hv[0], setHover = hv[1];
    var value = clamp(p.value || 0, 0, 1), step = p.step || 0.05;
    function at(ev) { var r = ref.current.getBoundingClientRect(); return clamp((ev.clientX - r.left) / r.width, 0, 1); }
    function down(e) { if (e.button !== 0) return; ref.current.setPointerCapture(e.pointerId); setDragging(true); p.onChange && p.onChange(at(e), 'drag'); }
    function move(e) { var v = at(e); setHover(v); if (dragging && p.onChange) p.onChange(v, 'drag'); }
    function up(e) { if (!dragging) return; setDragging(false); p.onCommit && p.onCommit(at(e)); }
    function key(e) {
      var d = { ArrowRight: step, ArrowUp: step, ArrowLeft: -step, ArrowDown: -step, PageUp: step * 4, PageDown: -step * 4 }[e.key];
      var v = d != null ? clamp(value + d, 0, 1) : e.key === 'Home' ? 0 : e.key === 'End' ? 1 : null;
      if (v == null) return; e.preventDefault(); p.onChange && p.onChange(v, 'key'); p.onCommit && p.onCommit(v);
    }
    var shown = dragging ? value : hover;
    return h('div', {
      ref: ref, role: 'slider', tabIndex: 0, 'aria-label': p.label, 'aria-valuemin': 0, 'aria-valuemax': 100,
      'aria-valuenow': Math.round(value * 100), 'aria-valuetext': p.valueText ? p.valueText(value) : Math.round(value * 100) + '%',
      className: cx('og-slider', dragging && 'is-dragging', p.tone === 'book' && 'og-tone-book', p.className),
      onPointerDown: down, onPointerMove: move, onPointerUp: up, onPointerCancel: up,
      onPointerLeave: function () { setHover(null); }, onKeyDown: key
    }, h('div', { className: 'og-slider-track' },
      p.buffered != null && h('div', { className: 'og-slider-buffer', style: { width: clamp(p.buffered, 0, 1) * 100 + '%' } }),
      h('div', { className: 'og-slider-fill', style: { width: value * 100 + '%' } }),
      (p.marks || []).map(function (m, i) { return h('div', { key: i, className: cx('og-slider-mark', m.kind === 'bookmark' && 'is-bookmark'), style: { left: clamp(m.at, 0, 1) * 100 + '%' } }); }),
      h('div', { className: 'og-slider-thumb', style: { left: value * 100 + '%' } })),
      p.tip && shown != null && h('div', { className: 'og-slider-tip', style: { left: shown * 100 + '%' } }, p.tip(shown)));
  }

  // ---------- SeekBar ----------
  function SeekBar(p) {
    var dur = p.duration || 0;
    var r = useState(false), remaining = r[0], setRemaining = r[1];
    var d = useState(null), drag = d[0], setDrag = d[1];
    var pos = drag != null ? drag * dur : (p.position || 0);
    var marks = (p.marks || []).map(function (m) { return { at: dur ? m.time / dur : 0, kind: m.kind }; });
    return h('div', { className: cx('og-seek', p.tone === 'book' && 'og-tone-book', p.className) },
      h('span', { className: 'og-time og-tick', key: 't' + fmtTime(pos) }, fmtTime(pos)),
      h(Slider, {
        label: p.label || 'Seek', value: dur ? pos / dur : 0, step: dur ? 5 / dur : 0.01, tone: p.tone, marks: marks,
        buffered: p.buffered != null && dur ? p.buffered / dur : undefined,
        valueText: function (v) { return fmtTime(v * dur) + ' of ' + fmtTime(dur); },
        tip: function (v) { return fmtTime(v * dur); },
        onChange: function (v, how) { if (how === 'drag') setDrag(v); else p.onSeek && p.onSeek(v * dur); },
        onCommit: function (v) { setDrag(null); p.onSeek && p.onSeek(v * dur); }
      }),
      h('button', {
        type: 'button', className: 'og-time', style: { background: 'none', border: 0, cursor: 'pointer', padding: 0 },
        title: remaining ? 'Show length' : 'Show time left', onClick: function () { setRemaining(!remaining); }
      }, remaining ? '-' + fmtTime(dur - pos) : fmtTime(dur)));
  }

  // ---------- Volume ----------
  function Volume(p) {
    var v = p.muted ? 0 : (p.value || 0);
    return h('div', { className: 'og-vol' },
      h(IconButton, { icon: v === 0 ? 'mute' : v < 0.5 ? 'volume-low' : 'volume', label: p.muted ? 'Unmute' : 'Mute', size: 'sm', onClick: function () { p.onMute && p.onMute(!p.muted); } }),
      h(Slider, { label: 'Volume', value: v, onChange: function (x) { p.onChange && p.onChange(x); }, tip: function (x) { return Math.round(x * 100) + '%'; } }));
  }

  // ---------- Art ----------
  var COMPOSITIONS = [
    function (c) { return [h('rect', { key: 0, className: c[3], width: 100, height: 100 }), h('circle', { key: 1, className: c[0], cx: 58, cy: 46, r: 30 }), h('rect', { key: 2, className: c[1], x: 12, y: 72, width: 76, height: 14 })]; },
    function (c) { return [h('rect', { key: 0, className: c[3], width: 100, height: 100 }), h('rect', { key: 1, className: c[0], y: 58, width: 100, height: 8 }), h('rect', { key: 2, className: c[2], y: 66, width: 100, height: 8 }), h('rect', { key: 3, className: c[1], y: 74, width: 100, height: 8 }), h('circle', { key: 4, className: c[0], cx: 26, cy: 30, r: 10 })]; },
    function (c) { return [h('rect', { key: 0, className: c[3], width: 100, height: 100 }), h('path', { key: 1, className: c[0], d: 'M0 50A50 50 0 0 1 50 0v50z' }), h('path', { key: 2, className: c[1], d: 'M50 100a50 50 0 0 1 50-50v50z' }), h('path', { key: 3, className: c[2], d: 'M50 50h50A50 50 0 0 1 50 100z' })]; },
    function (c) { return [h('rect', { key: 0, className: c[3], width: 100, height: 100 }), h('path', { key: 1, className: c[0], d: 'M10 100a40 40 0 0 1 80 0z' }), h('rect', { key: 2, className: c[1], x: 62, y: 14, width: 24, height: 24, rx: 12 }), h('rect', { key: 3, className: c[2], x: 10, y: 22, width: 36, height: 4 })]; },
    function (c) { var out = [h('rect', { key: 'g', className: c[3], width: 100, height: 100 })]; for (var i = 0; i < 8; i++) { var hgt = 18 + ((i * 37) % 52); out.push(h('rect', { key: i, className: i % 3 === 2 ? c[1] : c[0], x: 10 + i * 10.5, y: 86 - hgt, width: 6, height: hgt, rx: 3 })); } return out; }
  ];
  var ART_SETS = [['a1', 'a2', 'a5', 'a4'], ['a2', 'a1', 'a3', 'a4'], ['a1', 'a5', 'a2', 'a6'], ['a2', 'a5', 'a1', 'a7'], ['a5', 'a1', 'a2', 'a4']];
  function Art(p) {
    var size = typeof p.size === 'number' ? p.size : ({ sm: 40, md: 168, lg: 320 })[p.size || 'md'];
    var k = hash(p.seed || p.title);
    return h('div', { className: cx('og-art', size <= 48 && 'og-art-sm', p.className), style: { width: size, height: size }, role: 'img', 'aria-label': p.alt || (p.title ? 'Cover of ' + p.title : 'Cover') },
      p.src ? h('img', { src: p.src, alt: '', loading: 'lazy', decoding: 'async', draggable: false })
        : h('svg', { viewBox: '0 0 100 100', preserveAspectRatio: 'xMidYMid slice', 'aria-hidden': 'true' }, COMPOSITIONS[k % COMPOSITIONS.length](ART_SETS[(k >>> 4) % ART_SETS.length])));
  }

  // ---------- AlbumTile ----------
  function AlbumTile(p) {
    return h('div', { className: 'og-tile' },
      h('div', { className: 'og-tile-art' },
        h(Art, { title: p.title, seed: p.seed, src: p.src, size: p.size || 'md' }),
        h(IconButton, { className: 'og-tile-play', icon: p.playing ? 'pause' : 'play', variant: 'play', label: (p.playing ? 'Pause ' : 'Play ') + p.title, onClick: p.onPlay })),
      h('div', { className: 'og-tile-title og-ellipsis', title: p.title }, p.title),
      h('div', { className: 'og-tile-sub og-ellipsis' }, [p.artist, p.year].filter(Boolean).join(' · ')));
  }

  // ---------- FormatBadge ----------
  function FormatBadge(p) {
    var kind = p.kind || (/^(flac|alac|wav|aiff|ape|wv|dsd)/i.test(p.codec || '') ? 'lossless' : 'lossy');
    return h('span', { className: cx('og-badge', 'og-badge-' + kind), title: p.title }, h('b', null, p.codec), p.detail && h('span', null, p.detail));
  }

  // ---------- TrackRow / TrackList ----------
  function Live(p) { return h('span', { className: cx('og-live', p.paused && 'is-paused'), 'aria-label': p.paused ? 'Paused' : 'Playing', role: 'img' }, h('i'), h('i'), h('i')); }
  function TrackRow(p) {
    var t = p.track || {};
    return h('div', {
      role: 'row', 'aria-selected': !!p.selected, 'aria-current': p.current ? 'true' : undefined,
      className: cx('og-row-track', p.current && 'is-current', p.selected && 'is-selected', p.compact && 'is-compact', p.enter != null && 'og-enter'),
      style: p.enter != null ? { '--i': p.enter } : undefined,
      onClick: p.onSelect, onDoubleClick: p.onPlay
    },
      h('div', { className: 'og-row-num', role: 'cell' },
        p.current ? h(Live, { paused: !p.playing }) : h('span', null, p.index),
        h(IconButton, { icon: p.current && p.playing ? 'pause' : 'play', label: (p.current && p.playing ? 'Pause ' : 'Play ') + t.title, size: 'sm', iconSize: 16, onClick: function (e) { e.stopPropagation(); p.onPlay && p.onPlay(); } })),
      h('div', { className: 'og-row-title og-ellipsis', role: 'cell', title: t.title }, t.title),
      h('div', { className: 'og-ellipsis', role: 'cell' }, t.artist),
      h('div', { className: 'og-ellipsis', role: 'cell' }, t.album),
      h('div', { role: 'cell' }, t.codec && h(FormatBadge, { codec: t.codec, detail: t.detail })),
      h('div', { className: 'og-time og-row-dur', role: 'cell' }, fmtTime(t.duration)),
      h('div', { role: 'cell' }, h(IconButton, { className: 'og-row-like', icon: 'heart', size: 'sm', iconSize: 16, label: p.liked ? 'Remove from favourites' : 'Add to favourites', active: !!p.liked, onClick: function (e) { e.stopPropagation(); p.onLike && p.onLike(!p.liked); } })));
  }
  function TrackList(p) {
    var tracks = p.tracks || [];
    return h('div', { className: 'og-tracks', role: 'table', 'aria-label': p.label || 'Songs' },
      h('div', { className: 'og-tracks-head', role: 'row' }, h('span', { role: 'columnheader', style: { textAlign: 'center' } }, '#'), h('span', { role: 'columnheader' }, 'Title'), h('span', { role: 'columnheader' }, 'Artist'), h('span', { role: 'columnheader' }, 'Album'), h('span', { role: 'columnheader' }, 'Format'), h('span', { role: 'columnheader', style: { textAlign: 'right' } }, 'Time'), h('span', { role: 'columnheader' })),
      (function () { var n = 0; return tracks.map(function (t, i) {
        if (t.header) return h('div', { key: 'g' + i, className: cx('og-tracks-group', p.enter !== false && 'og-enter'), style: { '--i': i }, role: 'row' }, h('span', { role: 'cell', className: 'og-ellipsis' }, t.header), h('span', { role: 'cell', className: 'og-time' }, t.meta));
        n++;
        return h(TrackRow, {
          key: t.id || i, track: t, index: n, compact: p.compact, enter: p.enter === false ? null : i,
          current: t.id === p.currentId, playing: p.playing, selected: t.id === p.selectedId, liked: p.liked && p.liked[t.id],
          onPlay: function () { p.onPlay && p.onPlay(t.id); }, onSelect: function () { p.onSelect && p.onSelect(t.id); }, onLike: function (v) { p.onLike && p.onLike(t.id, v); }
        });
      }); })());
  }

  // ---------- WaveSeek (canvas) ----------
  function WaveSeek(p) {
    var ref = useRef(null), box = useRef(null);
    var hv = useState(null), hover = hv[0], setHover = hv[1];
    var dg = useState(false), dragging = dg[0], setDragging = dg[1];
    var rm = useState(false), remaining = rm[0], setRemaining = rm[1];
    var dur = p.duration || 0, pos = p.position || 0, frac = dur ? clamp(pos / dur, 0, 1) : 0;
    var sz = useState(0), setSize = sz[1];
    useEffect(function () { var ro = new ResizeObserver(function () { setSize(function (x) { return x + 1; }); }); ro.observe(box.current); return function () { ro.disconnect(); }; }, []);
    useEffect(function () {
      var cv = ref.current, ctx = cv.getContext('2d'), r = cv.getBoundingClientRect(), d = window.devicePixelRatio || 1;
      var W = Math.max(1, r.width), H = Math.max(1, r.height); cv.width = Math.round(W * d); cv.height = Math.round(H * d); ctx.setTransform(d, 0, 0, d, 0, 0);
      var cs = getComputedStyle(cv), played = cs.getPropertyValue(p.tone === 'book' ? '--book' : '--accent').trim(), rest = cs.getPropertyValue('--line-strong').trim(), head = cs.getPropertyValue('--ink').trim(), mark = cs.getPropertyValue('--book').trim();
      var peaks = p.peaks || [], step = 3, bars = Math.floor(W / step), mid = H / 2;
      for (var i = 0; i < bars; i++) {
        var a = Math.floor(i / bars * peaks.length), b = Math.max(a + 1, Math.floor((i + 1) / bars * peaks.length)), m = 0;
        for (var k = a; k < b && k < peaks.length; k++) m = Math.max(m, peaks[k]);
        var hh = Math.max(1, m * (H - 4) / 2), x = i * step;
        ctx.fillStyle = x / W < frac ? played : rest; ctx.globalAlpha = x / W < frac ? 1 : 0.7;
        ctx.fillRect(x, mid - hh, 2, hh * 2);
      }
      ctx.globalAlpha = 1;
      (p.marks || []).forEach(function (mk) { if (!dur) return; var mx = Math.round(mk.time / dur * W); ctx.fillStyle = mark; ctx.fillRect(mx - 1, 0, 2, 6); ctx.fillRect(mx - 1, H - 6, 2, 6); });
      ctx.fillStyle = head; ctx.fillRect(Math.round(frac * W) - 1, 0, 2, H);
      if (hover != null) { ctx.globalAlpha = 0.5; ctx.fillRect(Math.round(hover * W), 0, 1, H); ctx.globalAlpha = 1; }
    }, [p.peaks, frac, hover, p.tone, p.marks, sz[0], p.theme]);
    function at(ev) { var r = box.current.getBoundingClientRect(); return clamp((ev.clientX - r.left) / r.width, 0, 1); }
    function key(e) {
      var d = { ArrowRight: 5, ArrowLeft: -5, PageUp: 30, PageDown: -30 }[e.key];
      var t = d != null ? clamp(pos + d, 0, dur) : e.key === 'Home' ? 0 : e.key === 'End' ? dur : null;
      if (t == null) return; e.preventDefault(); p.onSeek && p.onSeek(t);
    }
    return h('div', { className: cx('og-seek', p.className) },
      h('span', { className: 'og-time og-tick', key: 't' + fmtTime(dragging && hover != null ? hover * dur : pos) }, fmtTime(dragging && hover != null ? hover * dur : pos)),
      h('div', {
        ref: box, className: 'og-wave', style: { height: p.height || 48 }, role: 'slider', tabIndex: 0, 'aria-label': p.label || 'Seek',
        'aria-valuemin': 0, 'aria-valuemax': Math.round(dur), 'aria-valuenow': Math.round(pos), 'aria-valuetext': fmtTime(pos) + ' of ' + fmtTime(dur),
        onPointerDown: function (e) { if (e.button !== 0) return; box.current.setPointerCapture(e.pointerId); setDragging(true); setHover(at(e)); },
        onPointerMove: function (e) { setHover(at(e)); },
        onPointerUp: function (e) { if (dragging) { setDragging(false); p.onSeek && p.onSeek(at(e) * dur); } },
        onPointerLeave: function () { if (!dragging) setHover(null); }, onKeyDown: key
      }, h('canvas', { ref: ref, 'aria-hidden': 'true' }),
        hover != null && h('span', { className: 'og-slider-tip', style: { left: hover * 100 + '%', bottom: 'auto', top: -22 } }, fmtTime(hover * dur))),
      h('button', { type: 'button', className: 'og-time', style: { background: 'none', border: 0, cursor: 'pointer', padding: 0 }, title: remaining ? 'Show length' : 'Show time left', onClick: function () { setRemaining(!remaining); } }, remaining ? '-' + fmtTime(dur - pos) : fmtTime(dur)));
  }

  // ---------- Logo ----------
  function Logo(p) {
    var size = p.size || 28;
    return h('span', { className: cx('og-logo', p.className), role: 'img', 'aria-label': 'Ongaku' },
      h('svg', { width: size, height: size, viewBox: '0 0 64 64', 'aria-hidden': 'true' },
        h('g', { className: 'og-logo-mark', transform: 'translate(0 1.5)', strokeLinecap: 'round' },
          h('path', { d: 'M9 40V31A23 23 0 0 1 55 31V40', fill: 'none', strokeWidth: 6 }),
          h('rect', { x: 5, y: 31, width: 15, height: 22, rx: 6, stroke: 'none' }),
          h('rect', { x: 44, y: 31, width: 15, height: 22, rx: 6, stroke: 'none' }),
          h('path', { d: 'M26 32V40M32 25V47M38 30V42', fill: 'none', strokeWidth: 3.4 }))),
      p.wordmark !== false && h('span', { className: 'og-logo-word og-display' }, 'Ongaku'),
      p.kanji && h('small', { className: 'og-logo-kanji' }, '音楽'));
  }

  // ---------- Spectrum (canvas) ----------
  function Spectrum(p) {
    var ref = useRef(null), live = useRef(p);
    live.current = p;
    useEffect(function () {
      var cv = ref.current, ctx = cv.getContext('2d'), raf = 0, frame = 0, colors = null, mode = 'bars', W = 0, H = 0;
      var n = p.bars || 32, lv = new Float32Array(n), peak = new Float32Array(n), t0 = performance.now();
      var reduce = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
      function readStyle() {
        var cs = getComputedStyle(cv);
        colors = { low: cs.getPropertyValue('--viz-low').trim(), mid: cs.getPropertyValue('--viz-mid').trim(), peak: cs.getPropertyValue('--viz-peak').trim(), accent: cs.getPropertyValue('--accent').trim(), book: cs.getPropertyValue('--book').trim(), glow: (cs.getPropertyValue('--og-glow-box').trim() || 'none') !== 'none' };
        var v = live.current.variant; mode = v && v !== 'auto' ? v : (cs.getPropertyValue('--og-viz').trim() || 'bars');
      }
      function size() { var r = cv.getBoundingClientRect(), d = window.devicePixelRatio || 1; W = Math.max(1, r.width); H = Math.max(1, r.height); cv.width = Math.round(W * d); cv.height = Math.round(H * d); ctx.setTransform(d, 0, 0, d, 0, 0); }
      function target(i, t) {
        var x = i / n, tilt = 0.95 - x * 0.45;
        var s = 0.5 + 0.25 * Math.sin(t * 2.1 + i * 0.7) + 0.18 * Math.sin(t * 5.3 + i * 1.9) + 0.1 * Math.sin(t * 11.7 + i * 0.3);
        var beat = Math.pow(Math.max(0, Math.sin(t * 3.4)), 8) * (x < 0.25 ? 0.5 : 0.15);
        return clamp(s * tilt + beat, 0.04, 1);
      }
      function draw() {
        ctx.clearRect(0, 0, W, H);
        var gap = mode === 'segments' ? 3 : 2, bw = (W - gap * (n - 1)) / n;
        if (mode === 'line') {
          ctx.beginPath();
          for (var i = 0; i < n; i++) { var x = i * (W / (n - 1)), y = H - lv[i] * (H - 4) - 2; if (!i) ctx.moveTo(x, y); else { var px = (i - 1) * (W / (n - 1)), py = H - lv[i - 1] * (H - 4) - 2; ctx.quadraticCurveTo(px, py, (px + x) / 2, (py + y) / 2); } }
          ctx.lineTo(W, H - lv[n - 1] * (H - 4) - 2);
          ctx.strokeStyle = colors.low; ctx.lineWidth = 2; ctx.lineJoin = 'round'; ctx.stroke();
          ctx.lineTo(W, H); ctx.lineTo(0, H); ctx.closePath(); ctx.globalAlpha = 0.14; ctx.fillStyle = colors.low; ctx.fill(); ctx.globalAlpha = 1;
          return;
        }
        ctx.shadowBlur = 0;
        if (mode === 'rain') {
          var rg = ctx.createLinearGradient(0, 0, W, 0); rg.addColorStop(0, colors.accent); rg.addColorStop(0.5, colors.mid); rg.addColorStop(1, colors.book);
          var rbw = Math.max(1, (W - (n - 1)) / n);
          ctx.fillStyle = rg; if (colors.glow) { ctx.shadowBlur = 6; ctx.shadowColor = colors.low; }
          for (var a = 0; a < n; a++) { var ax = a * (rbw + 1), ah = Math.max(1, lv[a] * (H - 4)); ctx.fillRect(ax, H - ah, rbw, ah); ctx.globalAlpha = 0.85; ctx.fillRect(ax, H - peak[a] * (H - 4) - 3, rbw, 1.5); ctx.globalAlpha = 1; }
          ctx.shadowBlur = 0; return;
        }
        if (mode === 'mirror') {
          var mid = H / 2, mg = ctx.createLinearGradient(0, 0, 0, H); mg.addColorStop(0, colors.peak); mg.addColorStop(0.3, colors.mid); mg.addColorStop(0.5, colors.low); mg.addColorStop(0.7, colors.mid); mg.addColorStop(1, colors.peak);
          ctx.fillStyle = mg; if (colors.glow) { ctx.shadowBlur = 10; ctx.shadowColor = colors.low; }
          for (var b = 0; b < n; b++) { var bx = b * (bw + gap), bh2 = Math.max(1, lv[b] * (mid - 2)); ctx.fillRect(bx, mid - bh2, bw, bh2 * 2); }
          ctx.shadowBlur = 0; return;
        }
        var grad = ctx.createLinearGradient(0, H, 0, 0); grad.addColorStop(0, colors.low); grad.addColorStop(0.62, colors.low); grad.addColorStop(0.82, colors.mid); grad.addColorStop(1, colors.peak);
        for (var j = 0; j < n; j++) {
          var x0 = j * (bw + gap), bh = lv[j] * H;
          if (mode === 'segments') {
            var seg = 4, sg = 2, count = Math.floor((H + sg) / (seg + sg)), lit = Math.round(lv[j] * count);
            for (var k = 0; k < count; k++) { var f = k / count; ctx.fillStyle = f > 0.85 ? colors.peak : f > 0.62 ? colors.mid : colors.low; ctx.globalAlpha = k < lit ? 1 : 0.1; ctx.fillRect(x0, H - (k + 1) * (seg + sg) + sg, bw, seg); }
            ctx.globalAlpha = 1;
          } else {
            ctx.fillStyle = grad;
            if (mode === 'bars') { var rr = Math.min(bw / 2, 3); ctx.beginPath(); if (ctx.roundRect) ctx.roundRect(x0, H - bh, bw, bh, [rr, rr, 0, 0]); else ctx.rect(x0, H - bh, bw, bh); ctx.fill(); }
            else { ctx.fillRect(x0, H - bh, bw, bh); ctx.fillStyle = colors.peak; ctx.fillRect(x0, H - peak[j] * H - 3, bw, 2); }
          }
        }
      }
      function tick(now) {
        if ((frame++ % 30) === 0) readStyle();
        var t = (now - t0) / 1000, on = live.current.playing !== false;
        for (var i = 0; i < n; i++) {
          var g = on ? target(i, t) : 0.03;
          lv[i] += (g - lv[i]) * (g > lv[i] ? 0.45 : 0.12);
          peak[i] = Math.max(lv[i], peak[i] - 0.012);
        }
        draw();
        if (!reduce && !document.hidden) raf = requestAnimationFrame(tick);
      }
      readStyle(); size();
      if (reduce) { for (var i = 0; i < n; i++) { lv[i] = target(i, 1.3) * 0.8; peak[i] = lv[i]; } draw(); }
      else raf = requestAnimationFrame(tick);
      var ro = new ResizeObserver(function () { size(); if (reduce) draw(); }); ro.observe(cv);
      function vis() { if (!document.hidden && !reduce) { cancelAnimationFrame(raf); raf = requestAnimationFrame(tick); } }
      document.addEventListener('visibilitychange', vis);
      return function () { cancelAnimationFrame(raf); ro.disconnect(); document.removeEventListener('visibilitychange', vis); };
    }, [p.bars, p.variant]);
    return h('canvas', { ref: ref, className: cx('og-spectrum', p.className), style: { height: p.height || 64 }, role: 'img', 'aria-label': p.playing === false ? 'Visualizer, paused' : 'Visualizer' });
  }

  // ---------- Equalizer ----------
  var EQ_FREQS = ['31', '62', '125', '250', '500', '1k', '2k', '4k', '8k', '16k'];
  var EQ_PRESETS = {
    Flat: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    Bass: [6, 5, 4, 2, 0, 0, 0, 0, 0, 0],
    Vocal: [-2, -1, 0, 2, 4, 4, 3, 1, 0, -1],
    Bright: [0, 0, 0, 0, 0, 1, 2, 4, 5, 6]
  };
  function VSlider(p) {
    var ref = useRef(null), st = useState(false), dragging = st[0], setDragging = st[1];
    var range = p.range || 12, v = clamp(p.value || 0, -range, range), frac = (v + range) / (2 * range);
    function at(ev) { var r = ref.current.getBoundingClientRect(); var f = 1 - clamp((ev.clientY - r.top) / r.height, 0, 1); return Math.round((f * 2 * range - range) * 2) / 2; }
    function key(e) {
      var d = { ArrowUp: 0.5, ArrowRight: 0.5, ArrowDown: -0.5, ArrowLeft: -0.5, PageUp: 3, PageDown: -3 }[e.key];
      var nv = d != null ? clamp(v + d, -range, range) : e.key === 'Home' ? range : e.key === 'End' ? -range : e.key === '0' ? 0 : null;
      if (nv == null) return; e.preventDefault(); p.onChange(nv);
    }
    var top = (1 - frac) * 100, mid = 50;
    return h('div', {
      ref: ref, role: 'slider', tabIndex: 0, 'aria-orientation': 'vertical', 'aria-label': p.label, 'aria-valuemin': -range, 'aria-valuemax': range, 'aria-valuenow': v, 'aria-valuetext': (v > 0 ? '+' : '') + v + ' dB',
      className: 'og-vslider', title: p.label + ': ' + (v > 0 ? '+' : '') + v + ' dB',
      onPointerDown: function (e) { if (e.button !== 0) return; ref.current.setPointerCapture(e.pointerId); setDragging(true); p.onChange(at(e)); },
      onPointerMove: function (e) { if (dragging) p.onChange(at(e)); }, onPointerUp: function () { setDragging(false); }, onPointerCancel: function () { setDragging(false); },
      onDoubleClick: function () { p.onChange(0); }, onKeyDown: key
    }, h('div', { className: 'og-vslider-track' },
      h('div', { className: 'og-vslider-zero' }),
      h('div', { className: 'og-vslider-fill', style: { top: Math.min(top, mid) + '%', bottom: (100 - Math.max(top, mid)) + '%' } }),
      h('div', { className: 'og-vslider-thumb', style: { top: top + '%' } })));
  }
  function Equalizer(p) {
    var gains = p.gains || EQ_PRESETS.Flat;
    var preset = Object.keys(EQ_PRESETS).filter(function (k) { return EQ_PRESETS[k].every(function (g, i) { return g === gains[i]; }); })[0] || null;
    var pts = gains.map(function (g, i) { return [(i + 0.5) * 10, 50 - (g / 12) * 50]; });
    var d = 'M' + pts.map(function (q, i) { if (!i) return q.join(' '); var a = pts[i - 1]; return 'C' + (a[0] + 5) + ' ' + a[1] + ' ' + (q[0] - 5) + ' ' + q[1] + ' ' + q[0] + ' ' + q[1]; }).join(' ');
    return h('section', { className: cx('og-eq', p.enabled === false && 'is-off'), 'aria-label': 'Equalizer' },
      h('div', { className: 'og-eq-head' },
        h('div', { className: 'og-eq-title' }, h(Icon, { name: 'eq', size: 18 }), 'Equalizer'),
        h(Segmented, { label: 'Preset', value: preset, options: Object.keys(EQ_PRESETS).map(function (k) { return { value: k, label: k }; }), onChange: function (k) { p.onChange && p.onChange(EQ_PRESETS[k].slice()); } }),
        h('div', { style: { minWidth: 120 } }, h(Toggle, { label: 'On', checked: p.enabled !== false, onChange: p.onToggle }))),
      h('div', { className: 'og-eq-field' },
        h('div', { className: 'og-eq-scale', 'aria-hidden': 'true' }, h('span', null, '+12'), h('span', null, '0'), h('span', null, '−12')),
        EQ_FREQS.map(function (f, i) {
          return h('div', { key: f, className: 'og-eq-band' },
            h(VSlider, { label: f + ' Hz', value: gains[i], onChange: function (v) { var g = gains.slice(); g[i] = v; p.onChange && p.onChange(g); } }),
            h('span', { className: 'og-eq-freq' }, f));
        }),
        h('svg', { className: 'og-eq-curve', viewBox: '0 0 100 100', preserveAspectRatio: 'none', 'aria-hidden': 'true' }, h('path', { d: d }))));
  }

  // ---------- PlayerBar ----------
  var SPEEDS = [0.8, 1, 1.1, 1.25, 1.5, 1.75, 2];
  function PlayerBar(p) {
    var t = p.track || {}, book = p.mode === 'book', tone = book ? 'book' : undefined;
    var repeatIcon = p.repeat === 'one' ? 'repeat-one' : 'repeat';
    return h('footer', { className: 'og-player', 'aria-label': 'Player' },
      h('div', { key: t.id || t.title || 'none', className: 'og-player-now og-swap' },
        h(Art, { title: t.album || t.title, seed: t.seed, src: t.src, size: 'sm' }),
        h('div', { className: 'og-player-meta og-swap-text' },
          h(FxText, { className: 'og-player-title og-ellipsis' }, t.title || 'Nothing playing'),
          h('span', { className: 'og-player-sub og-ellipsis' }, book ? [t.artist, t.chapter].filter(Boolean).join(' · ') : [t.artist, t.album].filter(Boolean).join(' · '))),
        book ? h(IconButton, { icon: 'bookmark-add', label: 'Add bookmark (B)', size: 'sm', tone: 'book', onClick: p.onBookmark })
          : h(IconButton, { className: 'og-row-like', icon: 'heart', label: p.liked ? 'Remove from favourites' : 'Add to favourites', size: 'sm', active: !!p.liked, onClick: function () { p.onLike && p.onLike(!p.liked); } })),
      h('div', { className: 'og-player-center' },
        h('div', { className: 'og-transport' },
          book ? h(IconButton, { icon: 'moon', label: p.sleep ? 'Sleep timer: ' + p.sleep : 'Sleep timer', size: 'sm', tone: 'book', active: !!p.sleep, onClick: p.onSleep })
            : h(IconButton, { icon: 'shuffle', label: 'Shuffle', size: 'sm', active: !!p.shuffle, onClick: function () { p.onShuffle && p.onShuffle(!p.shuffle); } }),
          book ? h(IconButton, { icon: 'skip-back', label: 'Back ' + (p.skip || 30) + ' seconds', badge: p.skip || 30, onClick: function () { p.onSkip && p.onSkip(-(p.skip || 30)); } })
            : h(IconButton, { icon: 'prev', label: 'Previous', onClick: p.onPrev }),
          h(IconButton, { icon: p.playing ? 'pause' : 'play', variant: 'play', tone: tone, label: p.playing ? 'Pause' : 'Play', onClick: p.onPlayPause }),
          book ? h(IconButton, { icon: 'skip-fwd', label: 'Forward ' + (p.skip || 30) + ' seconds', badge: p.skip || 30, onClick: function () { p.onSkip && p.onSkip(p.skip || 30); } })
            : h(IconButton, { icon: 'next', label: 'Next', onClick: p.onNext }),
          book ? h('button', { type: 'button', className: 'og-iconbtn og-iconbtn-sm og-speed-btn', title: 'Playback speed', onClick: function () { var i = SPEEDS.indexOf(p.speed || 1); p.onSpeed && p.onSpeed(SPEEDS[(i + 1) % SPEEDS.length]); } }, fmtSpeed(p.speed || 1))
            : h(IconButton, { icon: repeatIcon, label: 'Repeat: ' + (p.repeat || 'off'), size: 'sm', active: p.repeat === 'all' || p.repeat === 'one', onClick: function () { p.onRepeat && p.onRepeat(p.repeat === 'all' ? 'one' : p.repeat === 'one' ? 'off' : 'all'); } })),
        h(SeekBar, { position: p.position, duration: p.duration, onSeek: p.onSeek, tone: tone, marks: p.marks })),
      h('div', { className: 'og-player-right' },
        h(IconButton, { icon: book ? 'list' : 'queue', label: book ? 'Chapters' : 'Queue', size: 'sm', onClick: p.onQueue }),
        !book && h(IconButton, { icon: 'eq', label: 'Equalizer', size: 'sm', onClick: p.onEq }),
        h(Volume, { value: p.volume, muted: p.muted, onChange: p.onVolume, onMute: p.onMute }),
        h(IconButton, { icon: 'expand', label: 'Full screen', size: 'sm', onClick: p.onExpand })));
  }

  // ---------- Sidebar ----------
  var NAV = [
    { id: 'songs', label: 'Songs', icon: 'note', group: 'library' },
    { id: 'albums', label: 'Albums', icon: 'disc', group: 'library' },
    { id: 'artists', label: 'Artists', icon: 'mic', group: 'library' },
    { id: 'folders', label: 'Folders', icon: 'folder', group: 'library' },
    { id: 'playlists', label: 'Playlists', icon: 'playlist', group: 'library' },
    { id: 'shelf', label: 'Shelf', icon: 'book', group: 'books' },
    { id: 'bookmarks', label: 'Bookmarks', icon: 'bookmark', group: 'books' }
  ];
  function Sidebar(p) {
    var items = p.items || NAV, box = useRef(null);
    var ind = useIndicator(box, '[aria-current="page"]', [p.active, items.length]);
    function group(g, label) {
      var list = items.filter(function (i) { return i.group === g; });
      return h('div', { className: 'og-side-group', role: 'group', 'aria-label': label },
        h('div', { className: 'og-side-label' }, label),
        list.map(function (i) {
          return h('button', { key: i.id, type: 'button', className: cx('og-nav-item', g === 'books' && 'og-tone-book'), 'aria-current': p.active === i.id ? 'page' : undefined, onClick: function () { p.onSelect && p.onSelect(i.id); } },
            h(Icon, { name: i.icon, size: 18 }), h('span', { className: 'og-nav-label' }, i.label), i.count != null && h('span', { className: 'og-nav-count' }, i.count));
        }));
    }
    return h('nav', { ref: box, className: cx('og-side', ind && 'has-ind'), 'aria-label': 'Main' },
      h(Indicator, { ind: ind }),
      h('div', { className: 'og-side-brand' }, h(Logo, { size: 26, kanji: true })),
      p.search,
      group('library', 'Library'), group('books', 'Audiobooks'),
      h('div', { style: { marginTop: 'auto' } }, h('button', { type: 'button', className: 'og-nav-item', style: { width: '100%' }, onClick: function () { p.onSelect && p.onSelect('settings'); }, 'aria-current': p.active === 'settings' ? 'page' : undefined }, h(Icon, { name: 'tune', size: 18 }), h('span', { className: 'og-nav-label' }, 'Settings'))));
  }

  // ---------- SearchField ----------
  function SearchField(p) {
    return h('label', { className: 'og-search', style: p.style },
      h(Icon, { name: 'search', size: 16 }),
      h('span', { className: 'og-sr' }, p.label || 'Search'),
      h('input', { className: 'og-input', type: 'search', value: p.value || '', placeholder: p.placeholder || 'Search songs, albums, books', onChange: function (e) { p.onChange && p.onChange(e.target.value); } }),
      p.value ? h(IconButton, { icon: 'close', label: 'Clear search', size: 'sm', iconSize: 14, onClick: function () { p.onChange && p.onChange(''); } })
        : h('span', { className: 'og-kbd', 'aria-hidden': 'true' }, p.shortcut || 'Ctrl K'));
  }

  // ---------- BookCard ----------
  function BookCard(p) {
    var status = p.status || (p.progress > 0 ? 'reading' : 'new');
    return h('article', { className: 'og-book' },
      h(Art, { title: p.title, seed: p.seed, src: p.src, size: 96 }),
      h('div', { className: 'og-book-body' },
        h('div', { className: 'og-book-title' }, p.title),
        h('div', { className: 'og-book-by og-ellipsis' }, [p.author, p.narrator && 'read by ' + p.narrator].filter(Boolean).join(' · ')),
        status === 'reading' && h('div', { className: 'og-progress', role: 'progressbar', 'aria-label': 'Progress', 'aria-valuenow': Math.round(p.progress * 100), 'aria-valuemin': 0, 'aria-valuemax': 100 }, h('i', { style: { width: p.progress * 100 + '%' } })),
        h('div', { className: 'og-book-foot' },
          status === 'finished' ? h('span', { className: 'og-book-done' }, h(Icon, { name: 'check', size: 16 }), 'Finished')
            : h('span', { className: 'og-book-left' }, status === 'new' ? fmtLeft(p.left).replace(' left', '') + ' · New' : fmtLeft(p.left)),
          status !== 'finished' && h(Button, { variant: 'primary', tone: 'book', size: 'sm', icon: 'play', onClick: p.onResume }, status === 'new' ? 'Start' : 'Resume'))));
  }

  // ---------- BookPlayer ----------
  var SLEEPS = [{ value: 'off', label: 'Off' }, { value: 15, label: '15 m' }, { value: 30, label: '30 m' }, { value: 60, label: '60 m' }, { value: 'chapter', label: 'End of chapter' }];
  function Chips(p) {
    return h('div', { className: 'og-chips', role: 'radiogroup', 'aria-label': p.label },
      p.options.map(function (o) { var on = o.value === p.value; return h('button', { key: String(o.value), type: 'button', role: 'radio', 'aria-checked': on, className: 'og-chip', onClick: function () { p.onChange && p.onChange(o.value); } }, o.label); }));
  }
  function BookPlayer(p) {
    var b = p.book || {}, ch = p.chapter || {}, speed = p.speed || 1, skip = p.skip || 30;
    var chapterScope = p.scope !== 'book';
    var pos = chapterScope ? p.chapterPosition : p.position, dur = chapterScope ? p.chapterDuration : p.duration;
    var marks = (p.marks || []).map(function (m) { return { time: chapterScope ? m.time - (p.chapterStart || 0) : m.time, kind: m.kind }; }).filter(function (m) { return m.time >= 0 && m.time <= dur; });
    return h('section', { className: 'og-bp', 'aria-label': 'Book player' },
      h('div', { className: 'og-bp-motif og-motif', 'aria-hidden': 'true' }),
      h(Art, { title: b.title, seed: b.seed, src: b.src, size: p.artSize || 180 }),
      h('div', { className: 'og-bp-info' },
        h('span', { className: 'og-overline' }, 'Now reading'),
        h('div', { className: 'og-bp-title' }, b.title),
        h('div', { className: 'og-bp-by' }, [b.author, b.narrator && 'read by ' + b.narrator].filter(Boolean).join(' · ')),
        h('div', { className: 'og-bp-chapter' }, 'Chapter ' + ch.index + ' of ' + ch.count + ' · ' + ch.title),
        h('div', { className: 'og-bp-left' }, h('strong', null, fmtTime((p.duration - p.position) / speed)), h('span', null, 'left at ' + fmtSpeed(speed) + ' · ' + fmtLeft((p.chapterDuration - p.chapterPosition) / speed).replace('left', 'left in chapter'))),
        h(SeekBar, { position: pos, duration: dur, tone: 'book', marks: marks, label: chapterScope ? 'Seek in chapter' : 'Seek in book', onSeek: function (s) { p.onSeek && p.onSeek(s, chapterScope ? 'chapter' : 'book'); } }),
        h('div', { className: 'og-bp-controls' },
          h('div', { className: 'og-bp-transport' },
            h(IconButton, { icon: 'skip-back', label: 'Back ' + skip + ' seconds', size: 'lg', badge: skip, onClick: function () { p.onSkip && p.onSkip(-skip); } }),
            h(IconButton, { icon: p.playing ? 'pause' : 'play', variant: 'play', tone: 'book', size: 'lg', label: p.playing ? 'Pause' : 'Play', onClick: p.onPlayPause }),
            h(IconButton, { icon: 'skip-fwd', label: 'Forward ' + skip + ' seconds', size: 'lg', badge: skip, onClick: function () { p.onSkip && p.onSkip(skip); } })),
          h('div', { className: 'og-row' },
            h(Segmented, { label: 'Seek bar follows', value: chapterScope ? 'chapter' : 'book', options: [{ value: 'chapter', label: 'Chapter' }, { value: 'book', label: 'Book' }], onChange: p.onScope }),
            h(Button, { icon: 'bookmark-add', size: 'sm', onClick: p.onBookmark }, 'Bookmark'))),
        h('div', { className: 'og-bp-opts' },
          h('div', { className: 'og-bp-optrow' }, h('span', { className: 'og-bp-optlabel' }, h(Icon, { name: 'speed', size: 16 }), 'Speed'),
            h(Chips, { label: 'Speed', value: speed, options: SPEEDS.map(function (s) { return { value: s, label: fmtSpeed(s) }; }), onChange: p.onSpeed })),
          h('div', { className: 'og-bp-optrow' }, h('span', { className: 'og-bp-optlabel' }, h(Icon, { name: 'moon', size: 16 }), 'Sleep'),
            h(Chips, { label: 'Sleep timer', value: p.sleep || 'off', options: SLEEPS, onChange: p.onSleep })))));
  }

  // ---------- ChapterList ----------
  function ChapterList(p) {
    var chs = p.chapters || [];
    return h('div', { className: 'og-chapters', role: 'list', 'aria-label': 'Chapters' },
      chs.map(function (c, i) {
        var cur = i === p.current, done = i < p.current;
        return h('button', { key: i, type: 'button', role: 'listitem', 'aria-current': cur ? 'true' : undefined, className: cx('og-chapter', cur && 'is-current', done && 'is-done'), onClick: function () { p.onSelect && p.onSelect(i); } },
          h('span', { className: 'og-chapter-n' }, done ? h(Icon, { name: 'check', size: 14 }) : pad(i + 1)),
          h('span', { className: 'og-chapter-title og-ellipsis' }, c.title),
          h('span', { className: 'og-time' }, cur ? fmtLeft(c.duration - (p.position || 0)) : fmtTime(c.duration)),
          cur && h('span', { className: 'og-chapter-bar', 'aria-hidden': 'true' }, h('i', { style: { width: clamp((p.position || 0) / c.duration, 0, 1) * 100 + '%' } })));
      }));
  }

  // ---------- BookmarkItem ----------
  function BookmarkItem(p) {
    return h('div', { className: 'og-mark' },
      h('span', { className: 'og-mark-rail', 'aria-hidden': 'true' }),
      h('button', { type: 'button', className: 'og-mark-body', onClick: p.onJump, title: 'Jump to ' + fmtTime(p.time) },
        h('span', { className: 'og-mark-head' }, h('span', { className: 'og-mark-time' }, fmtTime(p.time)), h('span', { className: 'og-mark-chapter og-ellipsis' }, p.chapter)),
        p.note ? h('span', { className: 'og-mark-note' }, p.note) : h('span', { className: 'og-mark-chapter' }, 'No note')),
      h('div', { style: { display: 'flex', alignItems: 'flex-start', gap: 4 } },
        p.when && h('span', { className: 'og-mark-when' }, p.when),
        h(IconButton, { icon: 'more', label: 'Bookmark options', size: 'sm', iconSize: 16, onClick: p.onMore })));
  }

  // ---------- ThemePicker ----------
  var THEMES = [
    { id: 'studio', name: 'Studio', kanji: '音', room: 'A quiet control room at night.' },
    { id: 'liner', name: 'Liner notes', kanji: '紙', room: 'The booklet inside the sleeve.' },
    { id: 'hifi', name: 'Hi-Fi', kanji: '光', room: 'A fluorescent amplifier display.' },
    { id: 'cassette', name: 'Cassette', kanji: '巻', room: 'Cream shell, striped label.' },
    { id: 'club', name: 'Club', kanji: '夜', room: 'Black room, lime laser.' },
    { id: 'kissa', name: 'Kissa', kanji: '珈', room: 'Walnut, brass and slow jazz.' },
    { id: 'netrunner', name: 'Netrunner', kanji: '電', room: 'Neon on a circuit board.' },
    { id: 'synthwave', name: 'Synthwave', kanji: '夕', room: 'A sunset drive in 1986.' }
  ];
  function ThemePicker(p) {
    var themes = p.themes || THEMES;
    return h('div', { className: 'og-themes', role: 'radiogroup', 'aria-label': 'Theme' },
      themes.map(function (t) {
        return h('button', { key: t.id, type: 'button', role: 'radio', 'aria-checked': p.value === t.id, 'data-theme': t.id, className: 'og-theme', onClick: function (e) { p.onChange && p.onChange(t.id, { x: e.clientX, y: e.clientY }); }, onMouseEnter: function () { p.onPreview && p.onPreview(t.id); }, onMouseLeave: function () { p.onPreview && p.onPreview(null); } },
          h('span', { className: 'og-theme-hero' }, h('span', { className: 'og-theme-kanji', 'aria-hidden': 'true' }, t.kanji),
            h('span', { className: 'og-theme-swatches', 'aria-hidden': 'true' }, h('i', { style: { background: 'var(--accent)' } }), h('i', { style: { background: 'var(--viz-mid)' } }), h('i', { style: { background: 'var(--book)' } }))),
          h('span', { className: 'og-theme-bar', 'aria-hidden': 'true' }, h('span', { className: 'og-theme-dot' }, h(Icon, { name: 'play', size: 12 })), h('span', { className: 'og-theme-track' }, h('i'))),
          h('span', { className: 'og-theme-text' }, h('span', { className: 'og-theme-name', style: { display: 'block' } }, t.name), h('span', { className: 'og-theme-room' }, t.room)));
      }));
  }

  // ---------- Scene ----------
  // One continuous background for the whole window. Every theme has its own scene (see themes.md);
  // all layers are drawn and the theme turns them on with --og-s-* variables.
  function rnd(seed) { var x = seed; return function () { x = (x * 9301 + 49297) % 233280; return x / 233280; }; }
  // Netrunner: a city in three depths standing on the horizon, fading into lit smog, with neon signs.
  function citySign(x0, y0, text, tone, flick, key) {
    var ch = text.split('');
    return h('g', { key: key, className: 'sign ' + tone + (flick ? ' flick' : '') },
      h('rect', { x: x0, y: y0, width: 26, height: ch.length * 24 + 14, rx: 3 }),
      ch.map(function (c, i) { return h('text', { key: i, x: x0 + 13, y: y0 + 26 + i * 24, textAnchor: 'middle' }, c); }));
  }
  var CITY = (function () {
    var r = rnd(11), k = 0, x, far = [], spires = [], beacons = [], mid = [], strips = [], near = [], nwin = [], edges = [], signs = [], bars = [];
    for (x = -20; x < 1620; k++) {
      var w = 24 + Math.floor(r() * 40), hh = r() < 0.25 ? 140 + Math.floor(r() * 80) : 220 + Math.floor(r() * 250);
      far.push(h('rect', { key: k, x: x, y: 520 - hh, width: w, height: hh }));
      if (hh > 390 && r() < 0.7) {
        spires.push(h('rect', { key: k, x: x + w / 2 - 1, y: 520 - hh - 44, width: 2, height: 44 }));
        beacons.push(h('circle', { key: k, cx: x + w / 2, cy: 520 - hh - 44, r: 2.4, style: { animationDelay: (-r() * 3).toFixed(2) + 's' } }));
      }
      x += w + 3 + Math.floor(r() * 12);
    }
    for (x = -30; x < 1620; k++) {
      var mw = 60 + Math.floor(r() * 70), mh = 130 + Math.floor(r() * 170), top = 520 - mh, tone = r() < 0.78 ? 'w1' : 'w3';
      mid.push(h('rect', { key: k, x: x, y: top, width: mw, height: mh }));
      for (var fy = top + 12; fy < 506; fy += 8) if (r() < 0.26) {
        var sx = x + 6 + Math.floor(r() * mw * 0.4), sw = Math.max(8, Math.floor((x + mw - 6 - sx) * (0.35 + r() * 0.65)));
        strips.push(h('rect', { key: strips.length, x: sx, y: fy, width: sw, height: 2, className: tone }));
      }
      x += mw + 4 + Math.floor(r() * 16);
    }
    var words = ['音楽', '電脳', '夜', '光', '酒場', '街'], wi = 0;
    for (x = -40; x < 1640; k++) {
      var nw = 80 + Math.floor(r() * 100), nh = 50 + Math.floor(r() * 120), nt = 520 - nh;
      near.push(h('rect', { key: k, x: x, y: nt, width: nw, height: nh }));
      edges.push(h('rect', { key: k, x: x, y: nt, width: nw, height: 1.5 }));
      for (var ny = nt + 14; ny < 510; ny += 9) if (r() < 0.12) { var nx = x + 8 + Math.floor(r() * nw * 0.5); nwin.push(h('rect', { key: nwin.length, x: nx, y: ny, width: Math.max(6, Math.floor((x + nw - 8 - nx) * r())), height: 2, className: 'wn' })); }
      if (r() < 0.35) near.push(h('rect', { key: 'r' + k, x: x + 12 + Math.floor(r() * (nw - 50)), y: nt - 10, width: 18 + Math.floor(r() * 16), height: 10 }));
      var q = r();
      if (nh > 80 && q < 0.42) { var word = words[wi++ % words.length]; signs.push(citySign(x + nw - 34, nt - 26 - word.length * 6, word, r() < 0.5 ? 's1' : 's2', r() < 0.35, k)); }
      else if (q < 0.7) bars.push(h('rect', { key: k, x: x + 10, y: nt + 8, width: Math.min(nw - 20, 30 + Math.floor(r() * 40)), height: 3, rx: 1.5, className: r() < 0.5 ? 's1' : 's2' }));
      x += nw + Math.floor(r() * 8);
    }
    return h('svg', { className: 'og-scene-city', viewBox: '0 0 1600 520', preserveAspectRatio: 'xMidYMax slice' },
      h('defs', null, h('linearGradient', { id: 'og-city-fog', x1: 0, y1: 0, x2: 0, y2: 1 }, h('stop', { offset: '0', className: 'fog0' }), h('stop', { offset: '1', className: 'fog1' }))),
      h('g', { className: 'c-far' }, far, spires), h('g', { className: 'c-beacon' }, beacons),
      h('rect', { className: 'c-fog', x: -60, y: 160, width: 1720, height: 360, fill: 'url(#og-city-fog)' }),
      h('g', { className: 'c-mid' }, mid), h('g', { className: 'c-win' }, strips),
      h('rect', { className: 'c-fog c-fog2', x: -60, y: 300, width: 1720, height: 220, fill: 'url(#og-city-fog)' }),
      h('g', { className: 'c-near' }, near), h('g', { className: 'c-win c-win-near' }, nwin), h('g', { className: 'c-edge' }, edges), h('g', { className: 'c-bars' }, bars), h('g', { className: 'c-signs' }, signs));
  })();
  var RAIN = (function () {
    var r = rnd(5), out = [];
    for (var i = 0; i < 38; i++) { var x = (r() * 100).toFixed(2) + '%', len = 30 + Math.floor(r() * 90); out.push(h('line', { key: i, x1: x, x2: x, y1: 0, y2: len, style: { '--d': (1.6 + r() * 2.8).toFixed(2) + 's', '--dl': (-r() * 4).toFixed(2) + 's' } })); }
    return h('svg', { className: 'og-scene-rain' }, out);
  })();
  function reel(cx0, key) {
    var spokes = []; for (var i = 0; i < 3; i++) spokes.push(h('rect', { key: i, x: cx0 - 3, y: 80 - 30, width: 6, height: 20, rx: 2, transform: 'rotate(' + i * 120 + ' ' + cx0 + ' 80)' }));
    return h('g', { key: key, className: 'og-reel' }, h('circle', { cx: cx0, cy: 80, r: 58, fill: 'none', stroke: 'currentColor', strokeWidth: 3 }), h('circle', { cx: cx0, cy: 80, r: 34, fill: 'none', stroke: 'currentColor', strokeWidth: 10, strokeDasharray: '6 8' }), h('circle', { cx: cx0, cy: 80, r: 14, fill: 'currentColor' }), h('g', { fill: 'currentColor' }, spokes));
  }
  var REELS = h('div', { className: 'og-scene-reels' }, h('svg', { viewBox: '0 0 420 170' },
    h('rect', { x: 2, y: 2, width: 416, height: 156, rx: 22, fill: 'none', stroke: 'currentColor', strokeWidth: 3 }),
    h('rect', { x: 112, y: 54, width: 196, height: 52, rx: 26, fill: 'none', stroke: 'currentColor', strokeWidth: 2 }),
    reel(106, 'a'), reel(314, 'b')));
  var SCENE_BG = h('div', { className: 'og-scene-bg', 'aria-hidden': 'true' },
    h('div', { className: 'og-scene-atmos' }), h('div', { className: 'og-scene-texture' }), h('div', { className: 'og-scene-mark' }),
    h('div', { className: 'og-scene-sky' }, h('div', { className: 'og-scene-sunglow' }), h('div', { className: 'og-scene-sun' })), h('div', { className: 'og-scene-stars' }), h('div', { className: 'og-scene-street' }),
    h('div', { className: 'og-scene-floor' }, h('div', { className: 'og-scene-grid' })),
    CITY, RAIN, h('div', { className: 'og-scene-beam' }), h('div', { className: 'og-scene-beam b2' }), h('div', { className: 'og-scene-band' }), REELS, h('div', { className: 'og-scene-steam' }, h('i'), h('i'), h('i')), h('div', { className: 'og-scene-sweep' }), h('div', { className: 'og-scene-scan' }));
  function Scene(p) {
    var style = Object.assign({}, p.style); if (p.tint) style['--og-tint'] = p.tint;
    return h(p.as || 'div', { className: cx('og-scene', p.playing && 'is-playing', p.className), style: style, role: p.role, 'aria-label': p.label }, SCENE_BG, p.children);
  }
  // The colour a cover contributes to the scene. The app takes the cover's dominant colour (clamped so contrast holds);
  // the placeholder art uses its first theme colour.
  function artTint(title) { var set = ART_SETS[(hash(title) >>> 4) % ART_SETS.length][0]; return { a1: 'var(--accent)', a2: 'var(--book)', a5: 'var(--viz-mid)' }[set] || 'var(--accent)'; }

  // ---------- Sun (the logo as a progress meter; the name is from the old sunset mark) ----------
  // The headphones in parts, so they can come in one after another: band, cups, the sound.
  var MARK_PARTS = [
    { d: 'M9 40V31A23 23 0 0 1 55 31V40', w: 6 },
    { d: 'M11 31h3a6 6 0 0 1 6 6v10a6 6 0 0 1-6 6h-3a6 6 0 0 1-6-6v-10a6 6 0 0 1 6-6zM50 31h3a6 6 0 0 1 6 6v10a6 6 0 0 1-6 6h-3a6 6 0 0 1-6-6v-10a6 6 0 0 1 6-6z' },
    { d: 'M26 32V40M32 25V47M38 30V42', w: 3.4 }];
  function markPart(part, cls, clip) {
    return h('path', { className: cls, d: part.d, style: part.w ? { fill: 'none' } : { stroke: 'none' }, strokeWidth: part.w, strokeLinecap: 'round', clipPath: clip });
  }
  function Sun(p) {
    var size = p.size || 112, prog = p.progress == null ? 1 : clamp(p.progress, 0, 1);
    var id = useRef('og-s' + Math.random().toString(36).slice(2, 8)).current;
    // Fills from the bottom up as the install goes.
    return h('svg', { className: cx('og-sun', p.intro && 'is-intro', p.done && 'is-done', p.className), width: size, height: size, viewBox: '0 0 64 64', role: 'img', 'aria-label': p.label || 'Ongaku' },
      h('defs', null, h('clipPath', { id: id }, h('rect', { className: 'og-sun-fillrect', x: 0, width: 64, y: 8 + 47 * (1 - prog), height: 47 * prog }))),
      h('g', { transform: 'translate(0 1.5)' }, MARK_PARTS.map(function (part, i) {
        return h('g', { key: i, className: 'og-sun-bar', style: { '--i': i, '--dir': i % 2 ? 1 : -1 } },
          markPart(part, 'og-sun-rest'), markPart(part, 'og-sun-fill', 'url(#' + id + ')'));
      })));
  }

  // ---------- Installer ----------
  var SETUP_STEPS = ['Unpacking', 'Copying fonts and themes', 'Adding the Start menu shortcut', 'Registering file types', 'Finishing'];
  function Installer(p) {
    var step = p.step || 'welcome', prog = clamp(p.progress || 0, 0, 1), o = p.options || {};
    var si = Math.min(SETUP_STEPS.length - 1, Math.floor(prog * SETUP_STEPS.length));
    function opt(k, label, desc) { return h(Toggle, { key: k, label: label, description: desc, checked: o[k] !== false, onChange: function (v) { p.onOption && p.onOption(k, v); } }); }
    function e(i, el) { return h('div', { key: i, className: 'og-enter', style: { '--i': i } }, el); }
    var hero = step === 'done' ? h('div', { className: 'og-setup-done' }, h(Sun, { size: 152, done: true }), h('span', { className: 'og-setup-check' }, h(Icon, { name: 'check', size: 20 })))
      : h(Sun, { size: 152, progress: step === 'installing' ? prog : 1, intro: step === 'welcome' });
    var body;
    if (step === 'welcome') body = [
      e(0, h('h1', { className: 'og-setup-title og-display' }, 'Ongaku')),
      e(1, h('p', { className: 'og-setup-sub' }, 'Music and audiobooks, right where you left them.')),
      e(2, h('div', { className: 'og-setup-actions' }, h(Button, { variant: 'primary', className: 'og-btn-lg', onClick: p.onInstall }, 'Install'), h(Button, { variant: 'ghost', onClick: p.onOptions }, 'Options'))),
      e(3, h('p', { className: 'og-setup-note' }, 'Installs for your account in about two seconds. No admin prompt.')),
      e(4, h('div', { className: 'og-setup-looks' }, h('span', { className: 'og-overline' }, 'Pick a look'),
        h('div', { className: 'og-setup-dots', role: 'radiogroup', 'aria-label': 'Theme' }, THEMES.map(function (t) {
          return h('button', { key: t.id, type: 'button', role: 'radio', 'aria-checked': p.theme === t.id, 'aria-label': t.name, title: t.name, 'data-theme': t.id, className: 'og-setup-dot', onClick: function (ev) { p.onTheme && p.onTheme(t.id, { x: ev.clientX, y: ev.clientY }); } }, t.kanji);
        }))))
    ];
    else if (step === 'options') body = [
      e(0, h('h2', { className: 'og-setup-h2 og-display' }, 'Options')),
      e(1, h('div', { className: 'og-setup-path' }, h(Icon, { name: 'folder', size: 18 }), h('div', { className: 'og-setup-pathtext' }, h('span', { className: 'og-overline' }, 'Install to'), h('span', { className: 'og-ellipsis' }, p.path || '%LOCALAPPDATA%\\Programs\\Ongaku')), h(Button, { size: 'sm', onClick: p.onBrowse }, 'Change'))),
      e(2, h('div', { className: 'og-setup-opts' }, opt('startMenu', 'Start menu shortcut'), opt('desktop', 'Desktop shortcut'), opt('associate', 'Open music and audiobook files with Ongaku'),
        h(Toggle, { key: 'all', label: 'Install for everyone on this PC', description: 'Asks for administrator permission.', checked: !!o.allUsers, onChange: function (v) { p.onOption && p.onOption('allUsers', v); } }))),
      e(3, h('div', { className: 'og-setup-actions' }, h(Button, { variant: 'primary', className: 'og-btn-lg', onClick: p.onInstall }, 'Install'), h(Button, { variant: 'ghost', onClick: p.onBack }, 'Back')))
    ];
    else if (step === 'installing') body = [
      e(0, h('div', { className: 'og-setup-pct', role: 'progressbar', 'aria-label': 'Installing', 'aria-valuenow': Math.round(prog * 100), 'aria-valuemin': 0, 'aria-valuemax': 100 }, h('strong', null, Math.round(prog * 100)), h('span', null, '%'))),
      e(1, h('div', { className: 'og-setup-status' }, h('span', { key: si, className: 'og-setup-status-text' }, SETUP_STEPS[si] + '…'))),
      e(2, h('div', { className: 'og-setup-strip' }, h(Spectrum, { variant: 'rain', bars: 72, height: 40, playing: true })))
    ];
    else body = [
      e(0, h('h1', { className: 'og-setup-title og-display' }, 'Ready')),
      e(1, h('p', { className: 'og-setup-sub' }, 'Ongaku is in your Start menu. Your library opens in under a second.')),
      e(2, h('div', { className: 'og-setup-opts' }, opt('openMusic', 'Look in my Music folder on first start'))),
      e(3, h('div', { className: 'og-setup-actions' }, h(Button, { variant: 'primary', className: 'og-btn-lg', icon: 'play', onClick: p.onLaunch }, 'Open Ongaku'), h(Button, { variant: 'ghost', onClick: p.onClose }, 'Close')))
    ];
    return h(Scene, { className: 'og-setup', playing: step === 'installing' || step === 'done', role: 'dialog', label: 'Ongaku Setup', style: p.style },
      h('div', { className: 'og-setup-bar' }, h(Logo, { size: 16, wordmark: false }), h('span', null, 'Ongaku Setup'), h('span', { style: { flex: 1 } }), h(IconButton, { icon: 'close', label: 'Close', size: 'sm', iconSize: 16, onClick: p.onClose })),
      h('div', { className: 'og-setup-main' },
        h('div', { className: 'og-setup-hero' }, hero),
        h('div', { key: step, className: 'og-setup-panel og-glass is-' + step }, body)));
  }

  // ---------- demo data (invented; for previews only) ----------
  var demo = {
    tracks: [
      { id: 't1', title: 'Lanterns on the Water', artist: 'Hana Kurose', album: 'Paper Lanterns', duration: 221, codec: 'FLAC', detail: '24/96' },
      { id: 't2', title: 'Night Freight', artist: 'The Low Orbit', album: 'Night Freight', duration: 254, codec: 'FLAC', detail: '16/44' },
      { id: 't3', title: 'Glass Weather', artist: 'Maren Vale', album: 'Glass Weather', duration: 198, codec: 'OPUS', detail: '160k' },
      { id: 't4', title: 'Small Hours (Reprise)', artist: 'Kōji Ensemble', album: 'Kissa Sessions, Vol. 2', duration: 412, codec: 'ALAC', detail: '24/48' },
      { id: 't5', title: 'Signal Fires', artist: 'The Low Orbit', album: 'Night Freight', duration: 187, codec: 'MP3', detail: '320k' },
      { id: 't6', title: 'Northbound', artist: 'Maren Vale', album: 'Glass Weather', duration: 240, codec: 'FLAC', detail: '16/44' },
      { id: 't7', title: 'Tidewater', artist: 'Hana Kurose', album: 'Paper Lanterns', duration: 305, codec: 'FLAC', detail: '24/96' }
    ],
    albums: [
      { title: 'Paper Lanterns', artist: 'Hana Kurose', year: 2024 },
      { title: 'Night Freight', artist: 'The Low Orbit', year: 2023 },
      { title: 'Glass Weather', artist: 'Maren Vale', year: 2025 },
      { title: 'Kissa Sessions, Vol. 2', artist: 'Kōji Ensemble', year: 2021 },
      { title: 'Coastal Static', artist: 'Ida Rennick', year: 2022 },
      { title: 'Ninefold', artist: 'Orrin & the Lamps', year: 2026 }
    ],
    books: [
      { title: 'The Cartographer’s Daughter', author: 'E. M. Hollis', narrator: 'June Okafor', progress: 0.42, left: 24030, status: 'reading' },
      { title: 'A Short History of Rain', author: 'Tomas Arden', narrator: 'the author', progress: 0.08, left: 31500, status: 'reading' },
      { title: 'Salt and Signal', author: 'Priya Venn', narrator: 'Leo March', progress: 0, left: 41220, status: 'new' },
      { title: 'The Quiet Engine', author: 'R. S. Calder', narrator: 'Mina Sato', progress: 1, left: 0, status: 'finished' }
    ],
    chapters: [
      { title: 'The Map Room', duration: 1820 }, { title: 'Low Tide', duration: 2140 }, { title: 'Ink and Salt', duration: 1675 },
      { title: 'The Survey Ship', duration: 2410 }, { title: 'Northern Margin', duration: 1960 }, { title: 'What the River Kept', duration: 2230 },
      { title: 'The Salt Road', duration: 2575 }, { title: 'Soundings', duration: 1890 }
    ]
  };

  demo.peaks = (function () { var out = [], x = 7; for (var i = 0; i < 900; i++) { x = (x * 9301 + 49297) % 233280; var r = x / 233280, f = i / 900; var env = f < 0.05 ? f / 0.05 * 0.4 : f < 0.3 ? 0.55 : f < 0.36 ? 0.3 : f < 0.7 ? 0.85 : f < 0.78 ? 0.45 : f < 0.95 ? 0.9 : (1 - f) / 0.05 * 0.8; out.push(clamp(env * (0.55 + 0.45 * r), 0.02, 1)); } return out; })();
  demo.deck = [
    { id: 'd1', title: 'Lanterns on the Water', artist: 'Hana Kurose', album: 'Paper Lanterns', duration: 221, codec: 'FLAC', detail: '24/96' },
    { id: 'd2', title: 'Night Freight', artist: 'The Low Orbit', album: 'Night Freight', duration: 254, codec: 'MP3', detail: '320k' },
    { id: 'd3', title: 'Glass Weather', artist: 'Maren Vale', album: 'Glass Weather', duration: 198, codec: 'FLAC', detail: '16/44' },
    { header: 'Neon Avenue', meta: '3 / 12:46' },
    { id: 'd4', title: 'Afterglow Interchange', artist: 'Sora Lumen', album: 'Neon Avenue', duration: 262, codec: 'FLAC', detail: '24/48' },
    { id: 'd5', title: 'Rooftop 2:14 AM', artist: 'Sora Lumen', album: 'Neon Avenue', duration: 241, codec: 'FLAC', detail: '24/48' },
    { id: 'd6', title: 'Chrome Weather', artist: 'Ida Rennick', album: 'Neon Avenue', duration: 263, codec: 'MP3', detail: '256k' },
    { header: 'Tape Club', meta: '2 / 8:31' },
    { id: 'd7', title: 'Blue Hour Transit', artist: 'Orrin & the Lamps', album: 'Tape Club', duration: 268, codec: 'FLAC', detail: '16/44' },
    { id: 'd8', title: 'Static Kiss', artist: 'Orrin & the Lamps', album: 'Tape Club', duration: 243, codec: 'OPUS', detail: '160k' }
  ];

  var api = {
    Icon: Icon, Button: Button, IconButton: IconButton, Toggle: Toggle, Segmented: Segmented, Slider: Slider, SeekBar: SeekBar, Volume: Volume,
    PlayerBar: PlayerBar, Spectrum: Spectrum, Equalizer: Equalizer, Art: Art, AlbumTile: AlbumTile, TrackRow: TrackRow, TrackList: TrackList,
    FormatBadge: FormatBadge, Sidebar: Sidebar, SearchField: SearchField, BookCard: BookCard, BookPlayer: BookPlayer, ChapterList: ChapterList,
    BookmarkItem: BookmarkItem, ThemePicker: ThemePicker, WaveSeek: WaveSeek, Logo: Logo, Scene: Scene, Installer: Installer, FxText: FxText,
    switchTheme: switchTheme, artTint: artTint,
    icons: Object.keys(ICONS), themes: THEMES, nav: NAV, eqPresets: EQ_PRESETS, speeds: SPEEDS,
    format: { time: fmtTime, left: fmtLeft, speed: fmtSpeed }, demo: demo
  };
  window.Ongaku = Object.assign(window.Ongaku || {}, api);
})();
