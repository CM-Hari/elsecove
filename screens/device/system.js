// What the phone does when you press a button on its body: sleep and the lock screen, the home screen, the camera, volume, silent mode and the Action button.
// The drawings are our own. What matters is real: while the page is out of sight it is told so, exactly as a phone would tell it, and the volume buttons change how loud it is.
import { calm, h } from './dom.js';
import { knobs } from './body.js';
import { createBars } from './bars.js';

const EASE = 'cubic-bezier(0.32, 0.72, 0, 1)', OUT = 'cubic-bezier(0.23, 1, 0.32, 1)', STEPS = 16;
const GLYPH = {
  sound: 'M4 9.5v5h3.4L12 18.5v-13L7.4 9.5zM15.2 9a4.2 4.2 0 0 1 0 6M17.8 6.4a8 8 0 0 1 0 11.2', mute: 'M4 9.5v5h3.4L12 18.5v-13L7.4 9.5zM15.5 9.5l5 5M20.5 9.5l-5 5',
  bell: 'M6.5 16.5h11l-1.4-2.3V10a4.1 4.1 0 0 0-8.2 0v4.2zM10.3 19a1.9 1.9 0 0 0 3.4 0', hush: 'M6.5 16.5h9.7M8 13.8V10c0-.6.1-1.2.4-1.7M10.2 6.3A4.1 4.1 0 0 1 16.1 10v3.2M10.3 19a1.9 1.9 0 0 0 3.4 0M5 4.5l14.5 15', lock: 'M7 11h10v8H7zM9 11V8.5a3 3 0 0 1 6 0V11',
  moon: 'M18.5 14A7.3 7.3 0 0 1 10 5.5a7.3 7.3 0 1 0 8.5 8.5Z', shot: 'M4 8h3.5L9 5.8h6L16.5 8H20v10.5H4zM12 16a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z', turn: 'M18 11.5A6.5 6.5 0 1 0 16.5 16M18.5 7v4.5H14', reload: 'M18 11.5A6.5 6.5 0 1 0 16.5 16M18.5 7v4.5H14',
  globe: 'M12 19.5a7.5 7.5 0 1 0 0-15 7.5 7.5 0 0 0 0 15ZM4.7 12h14.6M12 4.5c2.2 2 3.2 4.6 3.2 7.5s-1 5.5-3.2 7.5c-2.2-2-3.2-4.6-3.2-7.5s1-5.5 3.2-7.5Z',
  day: 'M5 6.5h14v12.5H5zM5 10.5h14M9 4.5v3.5M15 4.5v3.5', clock: 'M12 19.5a7.5 7.5 0 1 0 0-15 7.5 7.5 0 0 0 0 15ZM12 8v4.3l2.8 1.7', lines: 'M6 5h12v14H6zM9 9h6M9 12h6M9 15h3.5', pin: 'M12 20s6-5.5 6-10a6 6 0 0 0-12 0c0 4.5 6 10 6 10ZM12 12a2 2 0 1 0 0-4 2 2 0 0 0 0 4Z',
  sun: 'M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8ZM12 3.5v1.5M12 19v1.5M3.5 12H5M19 12h1.5M6 6l1 1M17 17l1 1M18 6l-1 1M7 17l-1 1', box: 'M4.5 7h5.5l1.5 2h8v9.5h-15z', dial: 'M5 8h7M16 8h3M5 16h3M12 16h7M14 5.8v4.4M10 13.8v4.4', call: 'M7 4.5l2.5 4L8 10.5c1 2.3 3.2 4.5 5.5 5.5l2-1.5 4 2.5c-.3 2-1.5 3-3.5 2.8C10 19 5 14 4.2 8 4 6 5 4.8 7 4.5Z', chat: 'M4.5 6h15v10H11l-4 3.5V16H4.5z', note: 'M9 17.5V6l9-1.5V16M9 17.5a2.2 2.2 0 1 1-4.4 0 2.2 2.2 0 0 1 4.4 0ZM18 16a2.2 2.2 0 1 1-4.4 0 2.2 2.2 0 0 1 4.4 0Z',
};
const glyph = name => { const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg'), p = document.createElementNS('http://www.w3.org/2000/svg', 'path'); s.setAttribute('viewBox', '0 0 24 24'); s.setAttribute('aria-hidden', 'true'); p.setAttribute('d', GLYPH[name]); s.append(p); return s; };
const APPS = [['Calendar', 'day', 20], ['Clock', 'clock', 250], ['Notes', 'lines', 85], ['Maps', 'pin', 150], ['Weather', 'sun', 225], ['Photos', 'shot', 330], ['Files', 'box', 210], ['Settings', 'dial', 270]], DOCK = [['Phone', 'call', 145], ['Messages', 'chat', 165], null, ['Music', 'note', 5]];
const SAYS = { up: 'Volume up', down: 'Volume down', power: 'Lock or wake. Hold for the assistant', action: '', silent: 'Ring or silent', camera: 'Camera', home: 'Home' };

export function createSystem({ screen, app, hold, sys, hud, box, back, tell, focus }) {
  let at = 'app', under = 'app', v = null, stamp = '', level = 1, silent = false, drop = null, hiding = null, noteTimer = null, volTimer = null;
  const run = (e, frames, o) => { if (calm() || !e) return Promise.resolve(); const a = e.animate(frames, { easing: OUT, fill: 'none', ...o }); return a.finished.catch(() => {}); };

  // ---- the screens ----
  const status = h('div', { id: 'systop' }), bars = createBars(status, () => {}), black = h('div', { class: 'black', title: 'Asleep. Press the side button or click to wake', onclick: () => go('lock') }), lock = h('div', { class: 'lock' }), home = h('div', { class: 'homes' }), camera = h('div', { class: 'camera' });
  sys.append(home, lock, camera, status, black);
  const time = () => { const d = new Date(); return `${d.getHours() % 12 || 12}:${String(d.getMinutes()).padStart(2, '0')}`; }, today = () => new Date().toLocaleDateString('en-GB', { weekday: 'long', day: 'numeric', month: 'long' }).replace(',', '');
  const face = h('b', { class: 'time' }), date = h('span', { class: 'date' }); lock.append(glyph('lock'), date, face, h('span', { class: 'gap' }), h('span', { class: 'hint' }, 'Click or swipe up to open'), h('i', { class: 'dash' }));
  const shutter = h('button', { class: 'shutter', title: 'Shutter', 'aria-label': 'Shutter', onclick: () => blink() }); camera.append(h('div', { class: 'view' }, h('i'), h('i'), h('i'), h('i'), h('p', {}, 'Your page is hidden while the camera is open. There is no real camera here.')), h('div', { class: 'under' }, h('button', { class: 'word', onclick: () => go('app') }, 'Back to the page'), shutter, h('span')));
  const blink = () => run(camera.firstChild, [{ opacity: 0 }, { opacity: 1 }], { duration: 260 });
  let mine = null;
  function shelfOf(d, name) {
    const tile = ([label, g, hue], cls = '') => h('button', { class: `tile ${cls}`, onclick: cls ? () => go('app') : e => { run(e.currentTarget, [{ transform: 'scale(.9)' }, { transform: 'none' }], { duration: 180 }); note('Only the browser opens here', 'globe'); } }, h('span', { class: 'ico', style: { '--h': hue } }, glyph(g)), h('small', {}, label));
    mine = tile([name, 'globe', 230], 'mine'); home.replaceChildren(h('div', { class: 'apps' }, APPS.map(a => tile(a))), h('span', { class: 'gap' }), h('div', { class: 'dock' }, DOCK.map(a => (a ? tile(a) : mine))), h('i', { class: 'dash' }));
  }
  // The page is hidden for real, a moment after you stop seeing it, so sites that pause in the background do.
  function away(on, soon = 260) { clearTimeout(hiding); if (!on) { tell('asleep', false); hold.style.visibility = ''; return; } hiding = setTimeout(() => { tell('asleep', true); hold.style.visibility = 'hidden'; }, calm() ? 0 : soon); }
  async function go(to) {
    if (to === at) return; const was = at, from = pulled(); at = to; sys.dataset.at = to; lock.style.transform = ''; tick(); for (const e of [black, lock, home, camera]) e.getAnimations().forEach(a => a.cancel());
    tell('state', to); if (to !== 'app') { focus(false); away(true, to === 'off' ? 160 : 300); } else { away(false); focus(true); }
    if (to === 'off') { under = was === 'home' ? 'home' : was === 'lock' ? under : 'app'; return run(black, [{ opacity: 0 }, { opacity: 1 }], { duration: 150, easing: 'linear' }); }
    if (to === 'lock') return run(lock, [{ opacity: 0, transform: 'scale(1.03)' }, { opacity: 1, transform: 'none' }], { duration: 260 });
    if (to === 'camera') return run(camera, [{ opacity: 0, transform: 'scale(.94)' }, { opacity: 1, transform: 'none' }], { duration: 240 });
    if (to === 'home') { if (was === 'app') { ghost(false, from); run(home, [{ opacity: 0, transform: 'scale(1.08)' }, { opacity: 1, transform: 'none' }], { duration: 300, easing: EASE }); } return; }
    if (was === 'home') ghost(true); else if (was === 'camera') run(app, [{ opacity: 0 }, { opacity: 1 }], { duration: 200 });
  }
  // The browser shrinks into its icon, or grows out of it.
  function ghost(open, from) {
    if (calm() || !mine) return; const s = screen.getBoundingClientRect(), i = mine.firstChild.getBoundingClientRect(), k = s.width / screen.offsetWidth, x = (i.x + i.width / 2 - s.x) / k - screen.offsetWidth / 2, y = (i.y + i.height / 2 - s.y) / k - screen.offsetHeight / 2;
    const small = { transform: `translate(${x}px, ${y}px) scale(${i.width / s.width})`, opacity: 0, borderRadius: '90px' }, full = { transform: from || 'none', opacity: 1, borderRadius: '44px' }; app.classList.add('over'); run(app, open ? [small, { opacity: 1, offset: .35 }, full] : [full, { opacity: 1, offset: .6 }, small], { duration: open ? 320 : 300, easing: EASE }).then(() => app.classList.remove('over'));
  }
  const unlock = async () => { const to = under; await run(lock, [{ transform: lock.style.transform || 'none', opacity: 1 }, { transform: 'translateY(-100%)', opacity: .6 }], { duration: 260, easing: EASE }); if (at === 'lock') go(to); };
  // While you drag up from the bottom line the page shrinks under your finger. That is only ever the drag: this undoes it, however the drag ended, and says how far it had come.
  function pulled(settle) { const from = app.style.transform; app.style.transform = app.style.borderRadius = ''; if (from && settle) run(app, [{ transform: from, borderRadius: '44px' }, { transform: 'none', borderRadius: '0px' }], { duration: 220, easing: EASE }); return from; }
  // Swiping up with the mouse, on the lock screen and at the bottom edge everywhere else. The mouse can be lost half way, to a menu or another window, so every end counts.
  function swipe(e, done, move, stop) {
    e.addEventListener('pointerdown', a => {
      if (a.button) return; e.setPointerCapture(a.pointerId); const k = screen.getBoundingClientRect().width / screen.offsetWidth, off = new AbortController(), o = { signal: off.signal }; let dy = 0, far = 0;
      const end = ok => { if (off.signal.aborted) return; off.abort(); drop = null; if (ok && (dy < -40 || far < 6)) done(); else stop(); };
      drop = lost => end(!lost); e.addEventListener('pointermove', b => { dy = (b.clientY - a.clientY) / k; far = Math.max(far, Math.abs(dy)); move(Math.min(0, dy)); }, o); e.addEventListener('pointerup', () => end(true), o); for (const name of ['pointercancel', 'lostpointercapture']) e.addEventListener(name, () => end(false), o);
    });
  }
  swipe(lock, unlock, dy => { if (at === 'lock') lock.style.transform = dy ? `translateY(${dy}px)` : ''; }, () => { const from = lock.style.transform; lock.style.transform = ''; if (from) run(lock, [{ transform: from }, { transform: 'none' }], { duration: 220, easing: EASE }); });
  const edge = h('div', { class: 'edge', title: 'Home: click, or swipe up' }); screen.append(edge); swipe(edge, () => (at === 'lock' ? unlock() : at !== 'off' && go('home')), dy => { if (at !== 'app') return; const p = Math.min(1, -dy / 300); app.style.transform = p ? `translateY(${-p * 60}px) scale(${1 - p * .3})` : ''; app.style.borderRadius = p ? '44px' : ''; }, () => pulled(true));

  // ---- what slides in at the edge ----
  const slider = h('div', { class: 'loud', 'aria-hidden': 'true' }, h('i'), h('span')), pill = h('div', { class: 'pill', role: 'status' }), glow = h('div', { class: 'glow' }); hud.append(slider, pill, glow);
  function volume(way) {
    const was = level; level = Math.max(0, Math.min(1, Math.round(level * STEPS + way) / STEPS)); tell('volume', level); const { d, s } = v, list = knobs(d, s.turned).filter(k => k.role === 'up' || k.role === 'down'); if (!list.length) return;
    const side = list[0].side, tall = side === 'l' || side === 'r', len = 168, mid = list.reduce((n, k) => n + (tall ? k.y + k.h / 2 - v.off.y : k.x + k.w / 2 - v.off.x), 0) / list.length, most = tall ? v.a.H : v.a.W, start = Math.max(26, Math.min(most - len - 26, mid - len / 2));
    slider.className = `loud on ${side} ${tall ? 'tall' : 'flat'} ${d.os === 'android' ? 'droid' : ''}`; Object.assign(slider.style, { left: '', right: '', top: '', bottom: '' }, tall ? { top: `${start}px`, [side === 'l' ? 'left' : 'right']: '14px' } : { left: `${start}px`, [side === 't' ? 'top' : 'bottom']: '14px' });
    slider.firstChild.style[tall ? 'height' : 'width'] = `${level * 100}%`; slider.firstChild.style[tall ? 'width' : 'height'] = ''; slider.lastChild.replaceChildren(glyph(level ? 'sound' : 'mute')); if (was === level) run(slider, [{ transform: 'none' }, { transform: tall ? `scaleY(1.03) translateY(${way > 0 ? -3 : 3}px)` : `scaleX(1.03) translateX(${way > 0 ? 3 : -3}px)` }, { transform: 'none' }], { duration: 180 });
    clearTimeout(volTimer); volTimer = setTimeout(() => slider.classList.remove('on'), 1400);
  }
  // A short message. On an iPhone with an island, the island itself grows to say it.
  function note(text, g) {
    const { d, s } = v, c = !s.turned && d.cut?.kind === 'island' ? d.cut : null; pill.replaceChildren(glyph(g), h('span', {}, text)); pill.className = `pill on${c ? ' island' : ''}`; pill.style.top = `${c ? c.y : (d.duo || d.kind !== 'phone' ? 14 : (v.a.status || 0) + 8)}px`; pill.style.height = `${c ? c.h + 36 : 40}px`; pill.style.paddingTop = `${c ? c.h - 4 : 0}px`; // under the camera, where there is room for words
    if (c && !pill.wasOn) run(pill, [{ clipPath: `inset(0 calc(50% - ${c.w / 2}px) 36px round 30px)` }, { clipPath: 'inset(0 0% 0 round 30px)' }], { duration: 280, easing: EASE }); else if (!pill.wasOn) run(pill, [{ opacity: 0, transform: 'translate(-50%, -10px)' }, { opacity: 1, transform: 'translate(-50%, 0)' }], { duration: 200 });
    pill.wasOn = true; clearTimeout(noteTimer); noteTimer = setTimeout(() => { pill.wasOn = false; pill.classList.remove('on'); if (c) run(pill, [{ opacity: 1, clipPath: 'inset(0 0% 0 round 30px)' }, { opacity: 1, clipPath: `inset(0 calc(50% - ${c.w / 2}px) 36px round 30px)` }], { duration: 220, easing: EASE }); }, 1700);
  }
  function hush(on) { silent = on; screen.classList.toggle('hush', on); back.classList.toggle('hush', on); note(on ? 'Silent mode on' : 'Silent mode off', on ? 'hush' : 'bell'); }

  // ---- the buttons ----
  const HELD = { action: 380, power: 600 };
  function held(role) { if (role === 'power') { if (at === 'off') return go('lock'); run(glow, [{ opacity: 0 }, { opacity: 1, offset: .25 }, { opacity: 1, offset: .7 }, { opacity: 0 }], { duration: 1500, easing: 'linear' }); note('The assistant would open here', 'globe'); } else if (role === 'action') { if (v.s.action === 'silent') hush(!silent); else { note(v.s.actionName, { dark: 'moon', shot: 'shot', turn: 'turn', reload: 'reload' }[v.s.action] ?? 'bell'); setTimeout(() => tell('act'), v.s.action === 'shot' ? 1900 : 0); } } }
  function brief(role) {
    if (role === 'power') return go(at === 'off' ? 'lock' : 'off'); if (role === 'silent') return hush(!silent); if (role === 'action') return at === 'off' ? go('lock') : note(`Hold for ${v.s.actionName.toLowerCase()}`, 'bell');
    if (role === 'home') return at === 'off' ? go('lock') : at === 'lock' ? unlock() : go('home'); if (role === 'camera') return at === 'camera' ? blink() : go(at === 'off' ? 'lock' : 'camera');
  }
  const sink = (k, on) => { const g = back.querySelector(`.hw[data-i="${k.i}"]`); if (g) { g.classList.toggle('down', on); g.classList.toggle('low', on && k.role === 'down' && g.classList.contains('rocker')); } };
  function knob(k) {
    let timer = null, again = null, long = false, on = false; const way = { up: 1, down: -1 }[k.role], stop = () => { clearTimeout(timer); clearInterval(again); timer = again = null; }, up = lost => { if (!on) return; on = false; drop = null; stop(); sink(k, false); if (!lost && !way && !long) brief(k.role); };
    const b = h('button', { class: `knob ${k.side}`, 'data-role': k.role, 'aria-label': SAYS[k.role] || 'Action button', title: k.role === 'action' ? `Hold for ${v.s.actionName.toLowerCase()}. Right-click to change it` : SAYS[k.role], style: { left: `${k.x}px`, top: `${k.y}px`, width: `${k.w}px`, height: `${k.h}px` } });
    b.addEventListener('pointerdown', e => { if (e.button) return; b.setPointerCapture(e.pointerId); on = true; long = false; drop = up; sink(k, true); if (way) { volume(way); timer = setTimeout(() => { again = setInterval(() => volume(way), 90); }, 420); } else if (HELD[k.role]) timer = setTimeout(() => { long = true; held(k.role); }, HELD[k.role]); });
    b.addEventListener('pointerup', () => up()); for (const name of ['pointercancel', 'lostpointercapture']) b.addEventListener(name, () => up(true));
    b.addEventListener('click', e => { if (!e.detail) press(k.role); }); b.addEventListener('contextmenu', e => { e.preventDefault(); if (k.role === 'action') tell('action'); });
    b.addEventListener('pointerenter', () => back.querySelector(`.hw[data-i="${k.i}"]`)?.classList.add('near')); b.addEventListener('pointerleave', () => back.querySelector(`.hw[data-i="${k.i}"]`)?.classList.remove('near'));
    return b;
  }
  // From the menu or the keyboard: the same as a short press. `action!` is the Action button, held.
  function press(role) {
    const real = role.replace('!', ''), k = v && knobs(v.d, v.s.turned).find(k => k.role === real); if (k) { sink(k, true); setTimeout(() => sink(k, false), 140); }
    if (real === 'up' || real === 'down') volume(real === 'up' ? 1 : -1); else if (role.endsWith('!')) held(real); else brief(real);
  }
  function tick() { const t = time(); if (face.textContent !== t) face.textContent = t; const d = today(); if (date.textContent !== d) date.textContent = d; bars.tick(); }

  return {
    press, note, tick, go, loose: lost => drop?.(lost), get at() { return at; }, home: () => go('home'),
    draw(next) {
      v = next; const { d, b, a, s, name } = v, mark = [d.id, s.turned, name, s.actionName].join();
      if (mark !== stamp) { stamp = mark; box.replaceChildren(...knobs(d, s.turned).map(knob)); shelfOf(d, name); sys.className = `${d.os === 'android' ? 'droid' : 'ios'} ${d.kind}${s.turned ? ' turned' : ''}${a.H < 480 ? ' short' : ''}${d.cut?.kind === 'lenses' ? ' lenses' : ''}`; const w = d.low > 0 ? (d.kind === 'phone' ? Math.min(a.W * .5, 260) : 340) : 0; edge.hidden = !w; Object.assign(edge.style, { width: `${w}px`, left: `${(a.W - w) / 2}px`, height: `${d.os === 'android' ? 20 : 17}px` }); }
      sys.dataset.at = at; bars.draw({ d, b, a, now: { look: { top: '#101828', bottom: '#101828', ground: '#101828', theme: '#101828' }, name: '', host: '' }, dark: true, bare: true }); tick();
    },
  };
}
