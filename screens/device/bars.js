// The parts of the screen that belong to the phone and its browser: status bar, address bar, buttons, home indicator. Drawn from measurements, with our own icons and no browser's logo.
import { h } from './dom.js';
import { tell } from './tell.mjs';

const ICON = {
  back: 'M14.5 5 7.5 12l7 7', forward: 'm9.5 5 7 7-7 7', reload: 'M18.6 9.2A7.3 7.3 0 1 0 19.3 13M19 4.6v4.9h-4.9', plus: 'M12 5v14M5 12h14', close: 'm7 7 10 10M17 7 7 17',
  share: 'M12 15V3.6M8.2 7.2 12 3.4l3.8 3.8M8 10.5H5.8V20h12.4v-9.5H16', tabs: 'M8.5 8.5h11v11h-11zM15.5 8.5v-4h-11v11h4', lines: 'M4.5 5h15v8.5h-15zM4.5 17h15M4.5 20.5h9', book: 'M12 6.5C10 5 7 4.6 3.8 4.8v13.4c3.2-.2 6.2.2 8.2 1.7 2-1.5 5-1.9 8.2-1.7V4.8C17 4.6 14 5 12 6.5Zm0 0v13.4',
  side: 'M3.8 5.5h16.4v13H3.8zM9.4 5.5v13', home: 'M4.5 11 12 4.5l7.5 6.5M6.3 9.6V19.5h11.4V9.6', shield: 'M12 3.4 19 6v5.6c0 4.3-2.9 7.4-7 9-4.1-1.6-7-4.7-7-9V6z', tune: 'M4 8.5h8.5M17.5 8.5H20M4 15.5h2.5M11.5 15.5H20M15 6v5M9 13v5', square: 'M6 5h12a1.5 1.5 0 0 1 1.5 1.5V18A1.5 1.5 0 0 1 18 19.5H6A1.5 1.5 0 0 1 4.5 18V6.5A1.5 1.5 0 0 1 6 5Z',
};
const svg = (d, cls = '', box = 24) => { const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg'); s.setAttribute('viewBox', typeof box === 'number' ? `0 0 ${box} ${box}` : box); s.setAttribute('class', cls); s.setAttribute('aria-hidden', 'true'); const p = document.createElementNS('http://www.w3.org/2000/svg', 'path'); p.setAttribute('d', d); s.append(p); return s; };
const dots = up => svg(up ? 'M12 5.5h.01M12 12h.01M12 18.5h.01' : 'M5.5 12h.01M12 12h.01M18.5 12h.01', 'dots'), glyph = n => (n === 'more' ? dots(false) : n === 'menu' ? dots(true) : svg(ICON[n]));

// Any colour a page can name, as numbers. Anything that is not a colour gives nothing.
const pen = document.createElement('canvas').getContext('2d', { willReadFrequently: true }); pen.canvas.width = pen.canvas.height = 1;
export function rgb(c) { if (!c || !CSS.supports('color', c)) return null; pen.clearRect(0, 0, 1, 1); pen.fillStyle = c; pen.fillRect(0, 0, 1, 1); const [r, g, b, a] = pen.getImageData(0, 0, 1, 1).data; return a > 200 ? [r, g, b] : null; }
const isDark = v => (v ? v[0] * .299 + v[1] * .587 + v[2] * .114 < 140 : false), css = v => `rgb(${v.join(' ')})`;

const clock = () => { const d = new Date(); return `${d.getHours() % 12 || 12}:${String(d.getMinutes()).padStart(2, '0')}`; };
const signal = () => svg('M1 9.5h2.6v2.5H1zM5.5 7.5h2.6V12H5.5zM10 5h2.6v7H10zM14.5 2h2.6v10h-2.6z', 'full', '0 0 18 13'), wifi = () => svg('M8.5 12 6.3 9.7a3.2 3.2 0 0 1 4.4 0zM3.7 7a6.9 6.9 0 0 1 9.6 0l1.5-1.6a9.1 9.1 0 0 0-12.6 0zM1.2 4.4l-1-1.1a12 12 0 0 1 16.6 0l-1 1.1a10.5 10.5 0 0 0-14.6 0z', 'full', '0 0 17 12');
const battery = () => { const s = svg('M3.8.5h17.4a3.3 3.3 0 0 1 3.3 3.3v4.4a3.3 3.3 0 0 1-3.3 3.3H3.8A3.3 3.3 0 0 1 .5 8.2V3.8A3.3 3.3 0 0 1 3.8.5Z', 'cell', '0 0 28 12'); const p = document.createElementNS('http://www.w3.org/2000/svg', 'path'); p.setAttribute('d', 'M4 2h17a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2ZM26 4c1 .3 1.6 1 1.6 2S27 7.7 26 8z'); p.setAttribute('class', 'fill'); s.append(p); return s; };
const ring = () => { const s = svg('M19 2a17 17 0 1 1 0 34a17 17 0 1 1 0-34', 'ring', 38), w = svg('M8.5 12 6.3 9.7a3.2 3.2 0 0 1 4.4 0zM3.7 7a6.9 6.9 0 0 1 9.6 0l1.5-1.6a9.1 9.1 0 0 0-12.6 0zM1.2 4.4l-1-1.1a12 12 0 0 1 16.6 0l-1 1.1a10.5 10.5 0 0 0-14.6 0z', 'full', '0 0 17 12'); return h('span', { class: 'round-battery' }, s, w); };
const hush = () => svg('M6.5 16.5h9.7M8 13.8V10c0-.6.1-1.2.4-1.7M10.2 6.3A4.1 4.1 0 0 1 16.1 10v3.2M10.3 19a1.9 1.9 0 0 0 3.4 0M5 4.5l14.5 15', 'hushed');
const upright = () => { const s = svg('M2.5 2h1V.8h3V2h1A1 1 0 0 1 8.5 3v10a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1z', 'full', '0 0 10 14.5'); return s; };

// `now` is what the page looks like at the moment, `run` does what a button says. A button that would do nothing in the app is drawn but cannot be pressed.
export function createBars(box, run) {
  let parts = [], v = null, words = [], stamp = '';
  const place = (e, p) => { const s = e.style; s.left = `${p.x}px`; s.top = `${p.y}px`; s.width = `${p.w}px`; s.height = `${p.h}px`; s.opacity = p.o ?? 1; s.transform = p.s ? `scale(${p.s})` : ''; e.classList.toggle('gone', p.o === 0); };
  const part = (cls, open, shut, ...kids) => { const e = h('div', { class: `part ${cls}` }, ...kids); e.at = [open, shut ?? open]; parts.push(e); return e; };
  const LABEL = { back: 'Back', forward: 'Forward', reload: 'Reload', plus: 'Open another page', share: 'Copy link' }, DOES = { plus: 'fresh', share: 'copy' };
  const key = (name, cls = '') => (LABEL[name] ? h('button', { class: `key ${name} ${cls}`, title: LABEL[name], 'aria-label': LABEL[name], onclick: () => run(DOES[name] ?? name) }, glyph(name)) : h('span', { class: `key still ${cls}`, 'aria-hidden': 'true' }, glyph(name)));
  const count = () => { const k = h('span', { class: 'key still count', 'aria-hidden': 'true' }, svg(ICON.square), h('i', {}, '1')); return k; };
  const word = (full, cls = '') => { const e = h('button', { class: `host ${cls}`, title: 'Change the address', onclick: () => run('address') }); e.full = full; words.push(e); return e; };
  const row = (...kids) => h('div', { class: 'row' }, ...kids), load = () => h('div', { class: 'load' });

  function build() {
    const { d, b, a } = v, { W, H, turned } = a, T = a.status ?? 0, home = d.low > 0, up = (p, by, o = 0) => ({ ...p, y: p.y + by, o }), mid = w => (W - w) / 2; parts = []; words = [];
    const list = [], add = (...e) => list.push(...e), pill = Math.min(W * .6, 62 + 7.4 * (v.now.host || '').length);
    if (v.bare) { // the home and lock screens have only the clock and the line at the bottom
      add(d.duo && !T ? duoFace(a) : status(d, W, T || 24, d.os === 'android' ? a.page.x : 0));
    } else if (d.duo && (d.duo === 'outer' || b === 'safari')) duo(add, pill);
    else if (d.os !== 'android') {
      const phone = d.kind === 'phone';
      if (phone && turned && a.page.x) add(part('fill ground', { x: 0, y: 0, w: a.page.x, h: H }), part('fill ground', { x: W - a.page.x, y: 0, w: a.page.x, h: H }));
      if (b === 'safari' && phone && !turned) {
        const q = home ? 0 : 6, y = H - 82 + q;
        add(part('fill under', { x: 0, y: H - 98 + q, w: W, h: 98 - q }, { x: 0, y: H - 58 + q, w: W, h: 58 - q }), part('glassy round', { x: 34, y, w: 48, h: 48 }, { x: 62, y: y + 26, w: 48, h: 48, o: 0, s: .6 }, key('back')), part('glassy round', { x: W - 82, y, w: 48, h: 48 }, { x: W - 110, y: y + 26, w: 48, h: 48, o: 0, s: .6 }, key('more')),
          part('glassy cap', { x: 90, y, w: W - 180, h: 48 }, { x: mid(pill), y: H - 46 + q, w: pill, h: 32 }, key('lines', 'near'), word(false), key('reload', 'far'), load()));
      } else if (b === 'safari' && phone) {
        const L = T || d.top, s = home ? L : 10, bar = (p, ...k) => part('glassy cap', p, up(p, -64), ...k), aw = Math.min(318, W - 2 * s - 330);
        add(part('fill over', { x: 0, y: 0, w: W, h: 64 }, { x: 0, y: -64, w: W, h: 64 }), bar({ x: s + 10, y: 10, w: 44, h: 44 }, key('back')), bar({ x: s + 66, y: 10, w: 44, h: 44 }, key('book')), bar({ x: mid(aw), y: 10, w: aw, h: 44 }, key('lines', 'near'), word(false), key('reload', 'far'), load()), bar({ x: W - s - 142, y: 10, w: 132, h: 44 }, row(key('share'), key('plus'), key('tabs'))));
      } else if (b === 'safari') {
        const y = T + 8, aw = Math.min(480, W * .44), off = p => ({ ...p, y: T - 14, o: 0 }), bar = (p, ...k) => part('glassy cap', p, off(p), ...k);
        add(part('fill over', { x: 0, y: 0, w: W, h: T + 62 }, { x: 0, y: 0, w: W, h: T + 33 }), bar({ x: 11, y, w: 44, h: 44 }, key('side')), bar({ x: 65, y, w: 44, h: 44 }, key('back')), part('glassy cap', { x: mid(aw), y, w: aw, h: 44 }, { x: mid(pill), y: T + 1, w: pill, h: 28 }, key('lines', 'near'), word(false), key('reload', 'far'), load()), bar({ x: W - 143, y, w: 132, h: 44 }, row(key('share'), key('plus'), key('tabs'))));
      } else if (phone && !turned) {
        const chrome = b === 'chrome', f = chrome ? { x: 9, y: T + 4, w: W - 18, h: 46 } : { x: 12, y: T + 5, w: W - 24, h: 44 }, foot = { x: 0, y: H - a.foot, w: W, h: a.foot };
        add(part('fill bar', { x: 0, y: 0, w: W, h: T + a.head }, { x: 0, y: 0, w: W, h: T + a.small }), part(`field ${b}`, f, { x: mid(pill + 40), y: T - 2, w: pill + 40, h: a.small }, chrome ? key('tune', 'near') : '', word(true), chrome ? key('reload', 'far') : key('shield', 'far lit'), load()),
          part('fill bar foot', foot, { ...foot, y: H + 2 }, row(key('back'), key('forward'), key('plus', chrome ? 'disc' : ''), chrome ? count() : key('tabs'), key('more'))));
      } else {
        const chrome = b === 'chrome', strip = chrome && !phone ? 44 : 0, y = T + strip, tall = phone ? (chrome ? 62 : 44) : chrome ? 62 : 52, small = phone ? (chrome ? 40 : 0) : 20, s = phone ? (home ? (d.top || 0) + 6 : 10) : 10;
        const p = { x: 0, y: 0, w: W, h: y + tall };
        add(part('fill bar', p, { ...p, h: y + small, o: phone && !small ? 0 : 1 }), strip ? part('strip', { x: 0, y: T, w: W, h: 44 }, null, h('div', { class: 'tab' }, titled(), glyph('close')), key('plus')) : '',
          part('tools', { x: s, y, w: W - 2 * s, h: tall }, { x: s, y: y - 20, w: W - 2 * s, h: tall, o: 0 }, row(key('back'), key('forward'), key('reload'), h('div', { class: `field ${b}` }, word(true), chrome ? '' : key('shield', 'far lit'), load()), key('share'), key('plus'), chrome ? count() : key('tabs'), key('more'))), small ? part('tiny', { x: 0, y: y + 8, w: W, h: 20, o: 0 }, { x: 0, y, w: W, h: small }, word(false)) : '');
      }
      if (T) add(phone ? part('fill over status', { x: 0, y: 0, w: W, h: T }) : '', status(d, W, T));
      if (home) { const w = phone ? (turned ? W * .26 : W * .345) : 320; add(part('home', { x: mid(w), y: H - (phone ? 13 : 11), w, h: 5 })); }
    } else {
      const wide = d.kind !== 'phone', side = a.page.x, at = T + (wide ? 42 : 0), tall = wide ? 98 : 56, f = b === 'brave';
      const bar = { x: side, y: at, w: W - side, h: 56 };
      add(part('fill bar tint', { x: side, y: T, w: W - side, h: tall }, { x: side, y: T - tall, w: W - side, h: tall }));
      if (wide) add(part('strip', { x: 0, y: T, w: W, h: 42 }, { x: 0, y: T - tall, w: W, h: 42 }, h('div', { class: 'tab' }, titled(), glyph('close')), key('plus')));
      add(part('tools tint', bar, { ...bar, y: at - tall }, row(wide ? [key('back'), key('forward'), key('reload')] : key('home'), h('div', { class: `field ${b}` }, wide ? key('tune', 'near') : key('tune', 'near'), word(true, 'start'), f ? key('shield', 'far lit') : ''), count(), key('menu'))), part('line', { x: side, y: T + tall - 2, w: W - side, h: 2 }, { x: side, y: T, w: W - side, h: 2 }, load()));
      add(part('fill tint status', { x: side, y: 0, w: W - side, h: T }), side ? part('fill black', { x: 0, y: 0, w: side, h: H }) : '', status(d, W, T, side));
      const g = { x: side, y: H - d.low, w: W - side, h: d.low }; add(part('fill bar gesture', g, wide ? g : { ...g, y: H + 1 }), part('home android', { x: side + (W - side - 108) / 2, y: H - 14, w: 108, h: 4 }));
    }
    parts = parts.filter(Boolean); box.replaceChildren(...list.filter(Boolean)); box.className = `${d.os === 'android' ? 'droid' : 'ios'} ${b} ${d.kind}${turned ? ' turned' : ''}`;
  }
  // The clock and the battery of an iPhone Duo. Closed, they sit under the camera. Open, at the right end of the bar.
  function duoFace(a, shut) {
    if (v.d.duo === 'inner') { const x = a.W - 47.7, at = y => ({ x: x - 81, y, w: 100, h: 38 }); return part('duo flat', at(23), shut ? at(5.5) : at(23), h('b', { class: 'clock' }, clock()), ring()); }
    return part('duo', { x: (a.turned ? 48 : a.W - 48) - 36, y: 80, w: 72, h: 70 }, null, h('b', { class: 'clock' }, clock()), ring());
  }
  function duo(add, pill) {
    const { d, b, a } = v, { W, H, turned, page: q } = a, chrome = b === 'chrome', safari = b === 'safari', mid = w => q.x + (q.w - w) / 2, gone = (p, by) => ({ ...p, y: p.y + by, o: 0 });
    if (d.duo === 'inner') {
      const x = turned ? 295 : 184, w = turned ? 361 : 241.5, bar = (x, w, ...k) => part(w > 60 ? 'glassy cap' : 'glassy round', { x, y: 18, w, h: 48 }, gone({ x, y: 18, w, h: 48 }, -22), ...k);
      add(part('fill over', { x: 0, y: 0, w: W, h: 84 }, { x: 0, y: 0, w: W, h: 49 }), bar(24, 48, key('back')), bar(84, 48, key('book')), part('glassy cap', { x, y: 18, w, h: 48 }, { x: (W - pill) / 2, y: 9.5, w: pill, h: 28 }, key('lines', 'near'), word(false), key('reload', 'far'), load()), bar(W - 236.7, 102, row(key('plus'), key('tabs'))), duoFace(a, true));
    } else {
      const c = turned ? 48 : W - 48, round = (y, k) => part('glassy round', { x: c - 24, y, w: 48, h: 48 }, null, k), foot = { x: q.x, y: H - (safari ? 98 : a.foot), w: q.w, h: safari ? 98 : a.foot };
      add(part(`fill ${safari ? 'ground' : 'bar'}`, { x: a.side, y: 0, w: 84, h: H }), duoFace(a));
      if (safari) add(part('fill under', foot, { ...foot, y: H - 60, h: 60 }), round(174, key('back')), round(234, key('book')), part('glassy cap up', { x: c - 24, y: H - 136, w: 48, h: 102 }, null, key('plus'), key('tabs')), part('glassy cap', { x: q.x + 24, y: H - 82, w: q.w - 48, h: 48 }, { x: mid(pill), y: H - 46, w: pill, h: 32 }, key('lines', 'near'), word(false), key('reload', 'far'), load()));
      else if (!turned) {
        const f = { x: 9, y: 4, w: q.w - 12, h: chrome ? 46 : 44 };
        add(part('fill bar', { x: 0, y: 0, w: q.w, h: a.head }, { x: 0, y: 0, w: q.w, h: a.small }), part(`field ${b}`, f, { x: mid(pill + 40), y: 0, w: pill + 40, h: a.small }, chrome ? key('tune', 'near') : '', word(true), chrome ? key('reload', 'far') : key('shield', 'far lit'), load()), part('fill bar foot', foot, { ...foot, y: H + 2 }, row(key('back'), key('forward'), key('plus', chrome ? 'disc' : ''), chrome ? count() : key('tabs'), key('more'))));
      } else {
        const tall = chrome ? 62 : 44, small = chrome ? 40 : 0, p = { x: q.x, y: 0, w: q.w, h: tall };
        add(part('fill bar', p, { ...p, h: small, o: small ? 1 : 0 }), part('tools', { ...p, x: q.x + 4, w: q.w - 14 }, gone({ ...p, x: q.x + 4, w: q.w - 14 }, -20), row(key('back'), key('forward'), h('div', { class: `field ${b}` }, word(true), chrome ? '' : key('shield', 'far lit'), load()), key('reload'), key('plus'), chrome ? count() : key('tabs'), key('more'))), small ? part('tiny', { ...p, y: 8, h: 20, o: 0 }, { ...p, h: small }, word(false)) : '');
      }
    }
    const w = d.duo === 'inner' ? 320 : W * .345; add(part('home', { x: (W - w) / 2, y: H - 13, w, h: 5 }));
  }
  const titled = () => { const e = h('span', { class: 'title' }); e.title = ''; e.isTitle = true; words.push(e); return e; };
  function status(d, W, T, side = 0) {
    const t = h('b', { class: 'clock' }, clock()), droid = d.os === 'android';
    if (d.kind === 'tablet') { const y = droid && T > 40 ? (T - 24) / 2 : 0; return part('status wide', { x: 0, y, w: W, h: droid ? T - 2 * y : T + 6 }, null, t, h('span', { class: 'day' }, new Date().toLocaleDateString('en-GB', { weekday: 'short', day: 'numeric', month: 'short' }).replace(',', '')), h('span', { class: 'gap' }), droid ? signal() : '', wifi(), droid ? upright() : h('span', { class: 'level' }, '100%'), droid ? '' : battery()); }
    if (droid) { const c = d.cut?.kind === 'hole' && !side ? d.cut.y + d.cut.h / 2 : T / 2; return part('status droid', { x: side, y: c - 12, w: W - side, h: 24 }, null, t, hush(), h('span', { class: 'gap' }), wifi(), signal(), upright()); }
    if (T < 30) return part('status small', { x: 0, y: 0, w: W, h: T }, null, signal(), wifi(), h('span', { class: 'gap' }), t, h('span', { class: 'gap' }), hush(), battery());
    const ear = d.cut.kind === 'notch' ? (W - d.cut.w) / 2 : 148, y = d.cut.kind === 'notch' ? 14 : T * .526 - 11;
    return part('status', { x: 0, y, w: W, h: 22 }, null, h('div', { class: 'ear', style: { width: `${ear}px` } }, t, hush()), h('span', { class: 'gap' }), h('div', { class: 'ear', style: { width: `${ear + (d.cut.kind === 'notch' ? 0 : 4)}px` } }, signal(), wifi(), battery()));
  }

  function paint() {
    const { d, b, now, dark } = v, look = now.look ?? {}, base = dark ? [18, 18, 20] : [255, 255, 255], ground = rgb(look.ground) ?? base, pick = c => rgb(c) ?? ground;
    const chromeish = d.os === 'android' ? (dark ? [19, 19, 20] : [255, 255, 255]) : b === 'brave' ? (dark ? [23, 23, 31] : [255, 255, 255]) : dark ? [31, 31, 31] : [255, 255, 255];
    const safari = b === 'safari', top = safari ? pick(look.top) : chromeish, tint = d.os === 'android' ? rgb(look.theme) ?? chromeish : chromeish, bottom = safari ? pick(look.bottom) : chromeish, s = box.style;
    s.setProperty('--ground', css(ground)); s.setProperty('--over', css(top)); s.setProperty('--under', css(bottom)); s.setProperty('--bar', css(chromeish)); s.setProperty('--tint', css(tint));
    box.classList.toggle('dark', dark); box.classList.toggle('lightink', isDark(safari ? top : tint)); box.classList.toggle('lightunder', isDark(safari && d.kind === 'phone' && !v.a.turned ? bottom : safari ? top : chromeish)); box.classList.toggle('coloured', d.os === 'android' && !!rgb(look.theme));
    box.classList.toggle('lightside', !!v.bare || isDark(d.duo === 'inner' ? top : safari ? ground : chromeish));
    box.classList.toggle('lighthome', isDark(v.a.folded || (safari && d.kind !== 'phone') || v.a.turned ? pick(look.bottom) : bottom));
  }
  return {
    draw(next) {
      v = next; const { d, b, a, now } = v, mark = [d.id, b, a.turned, a.page.x, a.H, now.host, v.bare].join('|');
      if (mark !== stamp) { stamp = mark; box.classList.add('still'); build(); requestAnimationFrame(() => requestAnimationFrame(() => box.classList.remove('still'))); }
      for (const e of parts) place(e, e.at[a.folded ? 1 : 0]);
      for (const e of words) { const t = e.isTitle ? now.title || now.host : (e.full ? now.host : now.name) || ''; if (e.isTitle) { if (e.textContent !== t) e.textContent = t; } else { const path = e.full ? now.path : '', key = `${t}\n${path}\n${now.url}`; if (e.was !== key) { e.was = key; e.title = `${tell(now.url || '')}\nChange the address`.trim(); e.replaceChildren(h('b', {}, h('bdi', { dir: 'ltr' }, t)), path ? h('i', {}, path) : ''); } } }
      box.classList.toggle('folded', a.folded); box.classList.toggle('loading', !!now.loading);
      for (const k of box.querySelectorAll('.key.back')) k.disabled = !now.back; for (const k of box.querySelectorAll('.key.forward')) k.disabled = !now.forward;
      paint();
    },
    tick() { for (const c of box.querySelectorAll('.clock')) { const t = clock(); if (c.textContent !== t) c.textContent = t; } },
  };
}
