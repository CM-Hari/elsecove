// One phone window. The app says which device, browser and page; everything you see around the page is drawn here, and nothing else: what is empty is see-through.
import { $, calm, h, icon } from './dom.js';
import { arrange, BROWSERS, device, folded as other, GROUPS, metal, offers, suited } from './devices.mjs';
import { corners, drawBack, drawFront, drawMini, knobs, measure } from './body.js';
import { createBars } from './bars.js';
import { createKeys, tall } from './keys.js';
import { createSystem } from './system.js';
import { dye } from './dye.js';

const tell = window.device.send, rig = $('#rig'), shelf = $('#shelf'), screen = $('#screen'), ask = $('#ask'), HEAD = 54, SWING = 'cubic-bezier(0.32, 0.72, 0, 1)'; // must match app/phone.mjs: the bar and the gap under it
let s = null, site = null, folded = false, cover = false, look = {}, field = null, body = '', anchor = 0, rest = 0, small = null, k = 1, sent = '', lift = 0, shown = false, solid = '';
const bars = createBars($('#bars'), what => { if (what === 'address' && folded) fold(false); if (what === 'address' || what === 'fresh') return enquire(what === 'fresh'); tell('do', what); });
const keys = createKeys($('#keys'), key => { if (!ask.hidden) return typed(key); if (key === 'done') { field = null; lift = 0; tell('do', 'blur'); draw(); } else tell('key', key); });
const phone = createSystem({ screen, app: $('#app'), hold: $('#hold'), sys: $('#sys'), hud: $('#hud'), box: $('#knobs'), back: $('#back'), focus: on => { if (on) site?.focus(); else { field = null; shutAsk(); draw(); site?.blur(); } },
  tell: (what, d) => tell(what, d) });

window.device.on('device', next => { const old = s; s = next; if (old && (old.model !== s.model || old.browser !== s.browser || old.turned !== s.turned)) { folded = false; anchor = 0; rest = performance.now() + 600; shutAsk(); } draw(old, !old); });
window.device.on('press', role => phone.press(role));
window.device.on('flash', () => { if (!calm()) screen.animate([{ filter: 'brightness(2.4) saturate(.2)' }, { filter: 'none' }], { duration: 320, easing: 'ease-out' }); });

// ---- the page tells what it looks like ----
// A page can never change whose logins it has, so another kind of site gets a fresh frame in the same phone.
window.device.on('page', n => {
  const w = document.createElement('webview'); w.id = 'site'; w.setAttribute('allowpopups', ''); w.src = `about:blank#${n}`; const mine = f => e => { if (site === w) f(e); };
  w.addEventListener('ipc-message', mine(e => {
    if (e.channel === 'look') { look = Object.fromEntries(Object.entries(e.args[0] ?? {}).filter(([, v]) => typeof v !== 'object' && !(typeof v === 'string' && v.length > 100))); if (!!look.cover !== cover) { cover = !!look.cover; fit(); } scrolled(+look.y || 0, +look.end || 0); draw(); }
    if (e.channel === 'field' && phone.at === 'app') { field = e.args[0] ?? null; if (!field) lift = 0; draw(); }
    if (e.channel === 'lift') { lift = field ? +e.args[0] || 0 : 0; draw(); }
  }));
  w.addEventListener('did-navigate', mine(() => { folded = false; cover = false; anchor = 0; rest = performance.now() + 500; field = null; lift = 0; look = { ...look, y: 0 }; fit(); draw(); }));
  w.addEventListener('close', mine(() => tell('do', 'closed'))); w.addEventListener('focus', () => { shutShelf(); shutAsk(); });
  site?.remove(); site = w; look = {}; field = null; $('#hold').append(w); if (s) draw(s, true);
});

// Phone browsers shrink their bars as you scroll down and bring them back when you scroll up. The page really gets taller and shorter, so anything built on 100vh shows here.
function scrolled(y, end) {
  if (performance.now() < rest || field) { anchor = y; return; }
  if (y <= 1) { anchor = 0; if (folded) fold(false); return; }
  if (!folded) { anchor = Math.min(anchor, y); if (y - anchor > 16 && y + end > 90) fold(true); } else { anchor = Math.max(anchor, y); if (anchor - y > 40) fold(false); }
}
function fold(on) { if (folded === on) return; folded = on; anchor = +look.y || 0; rest = performance.now() + 450; draw(); fit(); }
const fit = () => tell('fit', { folded, cover });

// ---- drawing ----
const now = () => { let u = null; try { u = new URL(s.url); } catch {} const name = u?.hostname.replace(/^www\./, '') ?? '', droid = device(s.model).os === 'android'; return { name, url: s.url, host: u ? u.host.replace(/^www\./, '') : '', path: droid && u && u.pathname !== '/' ? u.pathname : '', title: s.title, look, loading: s.loading, back: s.back, forward: s.forward }; };
const bulk = (d, turned) => { const m = measure(d); return { m, W: turned ? m.h : m.w, H: turned ? m.w : m.h }; };
function draw(old, first) {
  if (!s) return;
  const d = device(s.model), b = suited(d, s.browser), a = arrange(d, b, { turned: s.turned, folded, cover }), { m, W, H } = bulk(d, s.turned), root = document.documentElement.style, X = s.turned ? m.t : m.l, Y = s.turned ? m.r : m.t;
  root.setProperty('--hue', s.hue); root.setProperty('--tone', s.tone); dye('dye', s.hue, s.tone); root.setProperty('--wide', `${s.bar ?? 392}px`);
  const shape = [d.id, s.metal, s.turned].join(), changed = old && old.model !== s.model, turning = old && !changed && old.turned !== s.turned, before = k, was = old && bulk(device(old.model), old.turned);
  if (shape !== body) {
    body = shape; $('#back').innerHTML = drawBack(d, s.metal, s.turned); $('#front').innerHTML = drawFront(d, s.turned); // our own drawing, made from numbers alone
    for (const e of rig.querySelectorAll('#back svg, #front svg')) { e.style.width = `${W + 16}px`; e.style.height = `${H + 16}px`; }
    rig.style.width = `${W}px`; rig.style.height = `${H}px`; $('#shade').style.borderRadius = corners(m.round, s.turned);
    Object.assign(screen.style, { left: `${X}px`, top: `${Y}px`, width: `${a.W}px`, height: `${a.H}px`, borderRadius: corners(d.corner, s.turned, d.os === 'android' ? .98 : .92) });
  }
  k = s.k || 1; const left = (innerWidth - W * k) / 2; rig.style.left = `${left + W * (k - 1) / 2}px`; rig.style.top = `${HEAD + H * (k - 1) / 2}px`; rig.style.transform = `scale(${k})`;
  if (!calm()) {
    if (turning) rig.animate([{ transform: `translateY(${(was.H - H) * k / 2}px) rotate(${s.turned ? 90 : -90}deg) scale(${before})` }, { transform: `translateY(0) rotate(0) scale(${k})` }], { duration: 340, easing: SWING });
    else if (changed) { if (other(device(old.model))?.id === s.model) unfold(old, was, { d, m, W, H }); else rig.animate([{ opacity: 0, transform: `scale(${k * .97})` }, { opacity: 1, transform: `scale(${k})` }], { duration: 220, easing: 'ease-out' }); }
  }
  // the page. When the bars come back it keeps its height until they have arrived, so nothing shows through behind them
  const still = first || (old && (changed || turning || old.browser !== s.browser)) || calm(), p = a.page, typing = (field || !ask.hidden) && s.keys && phone.at === 'app', board = typing ? Math.min(tall(d, s.turned), a.H * .72) : 0, up = typing && field && !s.error ? Math.min(lift, Math.max(0, p.y + p.h - (a.H - board))) : 0;
  if (site) {
    const size = height => { site.style.width = `${p.w}px`; site.style.height = `${height}px`; }; site.style.left = `${p.x}px`; site.style.transition = still ? 'none' : 'top 220ms cubic-bezier(.25, .1, .25, 1)'; site.style.top = `${p.y - up}px`;
    clearTimeout(small); const tallNow = parseFloat(site.style.height) || 0; if (!still && p.h < tallNow && p.w === parseFloat(site.style.width)) small = setTimeout(() => size(p.h), 300); else size(p.h);
    site.classList.toggle('away', !!s.error);
  }
  screen.classList.toggle('dark', s.dark); const sorry = $('#sorry'); sorry.hidden = !s.error;
  if (s.error) { Object.assign(sorry.style, { left: `${p.x}px`, top: `${p.y}px`, width: `${p.w}px`, height: `${p.h}px` }); if (sorry.dataset.text !== s.error) { sorry.dataset.text = s.error; sorry.replaceChildren(h('b', {}, 'This page did not open'), h('span', {}, s.error), h('button', { onclick: () => tell('do', 'reload') }, 'Try again')); } } else delete sorry.dataset.text;
  bars.draw({ d, b, a, now: now(), dark: s.dark }); phone.draw({ d, b, a, s, off: { x: X, y: Y }, name: BROWSERS[b] });
  if (typing) { const f = ask.hidden ? field : { kind: 'url', enter: 'go' }; keys.draw({ d, turned: s.turned, dark: s.dark, field: f, height: board }); const from = a.H - board - p.y; if (f === field && field.from !== from) { field.from = from; try { site.send('covered', from); } catch {} } } else keys.hide();
  if (!ask.hidden) seat(a, d, b, board);
  tools(d, b);
  // The app needs to know where the page is, for Select UI and pictures, and which parts of the window are solid
  const sx = X + p.x, sy = Y + p.y - up, place = { x: left + sx * k, y: HEAD + sy * k, w: p.w, h: p.h, scale: k, body: { x: left, y: HEAD, width: W * k, height: H * k } }, stamp = JSON.stringify(place);
  if (stamp !== sent) { sent = stamp; tell('place', place); }
  solids(d, m, W, H, left); if (!shown && site) { shown = true; tell('drawn'); if (!calm()) document.body.animate([{ opacity: 0, transform: 'translateY(8px)' }, { opacity: 1, transform: 'none' }], { duration: 220, easing: 'ease-out' }); }
}
function solids(d, m, W, H, left) {
  const round = Math.min(...[m.round].flat()) * k, list = [{ x: (innerWidth - s.bar) / 2, y: 0, w: s.bar, h: 44, r: 14 }, { x: left, y: HEAD, w: W * k, h: H * k, r: round }, ...knobs(d, s.turned).filter(b => b.side !== 'round').map(b => ({ x: left + b.x * k, y: HEAD + b.y * k, w: b.w * k, h: b.h * k, r: 0 }))];
  if (!shelf.hidden) { const r = shelf.getBoundingClientRect(); list.push({ x: r.x, y: r.y, w: r.width, h: r.height, r: 14 }); }
  const now = JSON.stringify(list); if (now !== solid) { solid = now; tell('solid', list); }
}
addEventListener('resize', () => draw()); setInterval(() => { bars.tick(); phone.tick(); }, 5000);
// Typing goes to the page unless something on the phone needs it. Not in the middle of a press, though: the mouse would go with it.
let pressed = false; const hand = () => { if (!pressed && document.activeElement === document.body && shelf.hidden && ask.hidden && phone.at === 'app') site?.focus(); }; addEventListener('focus', hand);
// A press that starts on the phone belongs to the phone until you let go, also when the mouse is over the page by then. The page would keep the release to itself, so it cannot be hit meanwhile, and if it still gets one, the app sends it back as `loose`.
const pressing = on => { if (pressed === on) return; pressed = on; document.documentElement.classList.toggle('pressing', on); tell('held', on); if (!on) setTimeout(hand); };
addEventListener('pointerdown', () => pressing(true), true); for (const e of ['pointerup', 'pointercancel']) addEventListener(e, () => pressing(false), true);
window.device.on('loose', lost => { phone.loose(lost); pressing(false); });

// ---- folding ----
// One half swings around the hinge and shows its other side on the way. The other half only makes room. A book fold opens to the left; the Flip opens upwards; a fold held on its side opens downwards.
function unfold(old, was, to) {
  const opening = device(s.model).note === 'open', now = { d: to.d, W: to.W, H: to.H, t: s.turned, k }, then = { d: device(old.model), W: was.W, H: was.H, t: old.turned, k: old.k }, [open, shut] = opening ? [now, then] : [then, now], flat = (open.d.crease === 'across') !== open.t;
  if (flat && open.d.duo) { rig.animate([{ opacity: 0, transform: `scale(${k * .97})` }, { opacity: 1, transform: `scale(${k})` }], { duration: 240, easing: 'ease-out' }); return; } // held on its side, the Duo turns as it opens
  const way = flat ? (open.d.flip ? 'up' : 'down') : 'left', w = open.W * open.k, ht = open.H * open.k, long = flat ? ht : w, half = long / 2, thick = (flat ? shut.H : shut.W) * shut.k, first = way === 'down', swing = { left: 'rotateY(-180deg)', up: 'rotateX(180deg)', down: 'rotateX(-180deg)' }[way];
  const art = (o, at) => { const e = h('div', { class: 'art' }); e.innerHTML = drawBack(o.d, s.metal, o.t) + drawFront(o.d, o.t); for (const v of e.children) { v.style.width = `${o.W + 16}px`; v.style.height = `${o.H + 16}px`; } e.firstChild.after(light(o)); e.style.transform = `scale(${o.k})`; e.style[flat ? 'top' : 'left'] = `${at}px`; return e; };
  // The screen you leave goes dark and the other one comes on, in the colour of the page, while the phone is moving.
  const lit = [], light = o => { const m = measure(o.d), e = h('div', { class: `lit ${phone.at === 'app' ? '' : phone.at === 'off' || phone.at === 'camera' ? 'dark' : 'night'}` }); Object.assign(e.style, { left: `${o.t ? m.t : m.l}px`, top: `${o.t ? m.r : m.t}px`, width: `${o.t ? o.d.h : o.d.w}px`, height: `${o.t ? o.d.w : o.d.h}px`, borderRadius: corners(o.d.corner, o.t) }); if (phone.at === 'app') { e.style.backgroundColor = s.dark ? '#121214' : '#fff'; if (look.ground) e.style.backgroundColor = look.ground; } lit.push([e, o === open]); return e; };
  const box = (e, from, size, side = 0) => Object.assign(e.style, flat ? { top: `${from}px`, height: `${size}px`, left: `${side}px`, width: `${w}px` } : { left: `${from}px`, width: `${size}px`, top: `${side}px`, height: `${ht}px` });
  const cut = (end, r = 0) => { const c = ['-12px', '-12px', '-12px', '-12px'], edge = flat ? (end ? 0 : 2) : end ? 3 : 1, q = [0, 0, 0, 0]; c[edge] = '0px'; q[edge] = q[(edge + 1) % 4] = r; return `inset(${c.join(' ')} round ${q.map(v => `${v}px`).join(' ')})`; }; // buttons stand out a little, so only the side at the hinge is cut
  const rest = h('div', {}, art(open, first ? 0 : -half)), inner = h('div', { class: 'side' }, art(open, first ? -half : 0)), outer = h('div', { class: 'side' }, art(shut, 0)), flap = h('div', { class: 'flap' }, inner, outer), stage = h('div', { id: 'swing' }, rest, flap); $('#swing')?.remove(); // pressed again half way
  Object.assign(stage.style, { left: `${(innerWidth - w) / 2}px`, top: `${HEAD}px`, width: `${w}px`, height: `${ht}px` }); box(rest, first ? 0 : half, half);  box(flap, first ? 0 : half, half); flap.style.transformOrigin = { left: '0 50%', up: '50% 0', down: '50% 100%' }[way];
  box(inner, 0, half); inner.style.transform = flat ? 'rotateX(180deg)' : 'rotateY(180deg)'; inner.style.clipPath = cut(first); box(outer, first ? 0 : half - thick, thick, flat ? (w - shut.W * shut.k) / 2 : (ht - shut.H * shut.k) / 2);
  stage.style.perspective = flat ? '3600px' : '5200px'; document.body.append(stage); rig.style.opacity = '0'; rig.style.pointerEvents = 'none'; const o = { duration: 560, easing: opening ? 'cubic-bezier(.5, 0, .2, 1)' : 'cubic-bezier(.8, 0, .5, 1)', fill: 'both', direction: opening ? 'normal' : 'reverse' };
  // Shut, the phone stands where the open one will. So the half that stays put moves out of the way, a little ahead of the other half, which then never swings over the bar on top.
  const by = { left: thick / 2 - half, up: thick - long, down: 0 }[way], path = Array.from({ length: 13 }, (_, i) => ({ transform: `translate${flat ? 'Y' : 'X'}(${by * (1 - Math.sin(Math.PI * i / 24))}px)` }));
  for (const [e, inside] of lit) e.animate(inside ? [{ opacity: 0 }, { opacity: 0, offset: .35 }, { opacity: 1, offset: .9 }, { opacity: 1 }] : [{ opacity: 1 }, { opacity: 0, offset: .3 }, { opacity: 0 }], o);
  rest.animate([{ clipPath: cut(!first, [measure(shut.d).round].flat()[0] * shut.k) }, { clipPath: cut(!first), offset: .4 }, { clipPath: cut(!first) }], o); // its corners must not show behind the round ones of the shut phone
  // Each side is there only while it faces you. WebKit shows the back of a side anyway when something inside it is animated.
  const seen = (a, b) => [{ opacity: a }, { opacity: a, offset: .5 }, { opacity: b, offset: .5 }, { opacity: b }]; outer.animate(seen(1, 0), o); inner.animate(seen(0, 1), o);
  stage.animate(path, o); flap.animate([{ transform: swing.replace(/-?180/, '0') }, { transform: swing }], o).finished.catch(() => {}).then(() => { if (!stage.isConnected) return; rig.style.opacity = rig.style.pointerEvents = ''; return stage.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 180, easing: 'ease-out', fill: 'forwards' }).finished; }).catch(() => {}).then(() => stage.remove());
}

// ---- an address, typed on the phone ----
const line = h('input', { type: 'text', spellcheck: 'false', autocomplete: 'off', autocapitalize: 'off', 'aria-label': 'Address or search', placeholder: 'Search or enter an address' }); ask.append(h('span', { class: 'way' }, line), h('button', { type: 'button', class: 'no', onclick: () => { shutAsk(); site?.focus(); } }, 'Cancel'));
function enquire(fresh) { shutShelf(); field = null; ask.hidden = false; line.value = fresh ? '' : s.url; draw(); line.focus(); line.select(); }
function shutAsk() { if (ask.hidden) return; ask.hidden = true; draw(); }
function typed(key) { if (key === 'done') return shutAsk(); if (key === 'Enter') return ask.requestSubmit(); const [a, b] = [line.selectionStart, line.selectionEnd]; if (key === 'Backspace') line.setRangeText('', a === b ? Math.max(0, a - 1) : a, b, 'end'); else line.setRangeText(key, a, b, 'end'); }
const seat = (a, d, b, board) => { const low = b === 'safari' && d.kind === 'phone' && !s.turned; ask.className = `${low ? 'low' : 'high'} ${d.os === 'android' ? 'droid' : ''}`; Object.assign(ask.style, { paddingTop: `${low ? 0 : (a.status || 0) + 8}px`, paddingBottom: `${low ? Math.max(board + 8, 40) : 0}px`, paddingRight: a.side > 0 ? '90px' : '', paddingLeft: a.side === 0 && s.turned ? '90px' : '' }); };
ask.addEventListener('submit', e => { e.preventDefault(); const to = line.value.trim(); shutAsk(); if (to) tell('go', to); site?.focus(); }); ask.addEventListener('keydown', e => { if (e.key === 'Escape') { e.preventDefault(); shutAsk(); site?.focus(); } }); ask.addEventListener('pointerdown', e => { if (e.target === ask) { shutAsk(); site?.focus(); } });

// ---- the bar on top ----
const set = d => tell('set', d), dims = d => (s.turned ? `${d.h} × ${d.w}` : `${d.w} × ${d.h}`);
for (const [id, name] of [['#link', 'link'], ['#goback', 'back'], ['#gohome', 'home'], ['#turn', 'turn'], ['#shot', 'camera'], ['#more', 'dots']]) $(id).append(icon(name));
$('#model').append(icon('down')); $('#link').onclick = () => { tell('do', 'link'); phone.note(s.link ? 'On its own now' : 'In step with the tab', 'globe'); }; $('#goback').onclick = () => (phone.at === 'app' ? tell('do', 'back') : phone.go('app')); $('#gohome').onclick = () => phone.press('home'); $('#turn').onclick = () => set({ turned: !s.turned }); $('#fold').onclick = () => tell('do', 'fold'); $('#shot').onclick = () => tell('shot'); $('#more').onclick = () => tell('more');
let drawn = '';
function tools(d, b) {
  const stamp = JSON.stringify([d.id, b, s.turned, s.link, s.back, s.folds]); if (stamp === drawn) return; drawn = stamp;
  $('#model b').textContent = d.name; $('#model small').textContent = `${BROWSERS[b]}, ${dims(d)}`; $('#model').title = d.est ? 'Choose a device or browser. Some of this one’s sizes are estimates' : 'Choose a device or browser';
  $('#link').setAttribute('aria-pressed', String(s.link)); $('#link').title = s.link ? 'In step: this phone and the tab open the same pages. Click to use the phone on its own' : 'On its own. Click to keep it in step with the tab again';
  $('#goback').hidden = d.os !== 'android'; $('#goback').disabled = !s.back; const f = $('#fold'), open = d.note === 'open'; f.hidden = !s.folds; if (s.folds) { f.title = open ? 'Fold' : 'Unfold'; f.setAttribute('aria-label', f.title); f.replaceChildren(icon(open ? 'shut' : 'unfold')); f.classList.toggle('across', !!d.flip); }
}

// ---- choosing a device, a browser and a colour ----
$('#model').onclick = () => (shelf.hidden ? openShelf() : shutShelf());
function shutShelf() { if (shelf.hidden) return; shelf.hidden = true; $('#model').setAttribute('aria-expanded', 'false'); draw(); }
function openShelf() { shutAsk(); fill(); shelf.hidden = false; $('#model').setAttribute('aria-expanded', 'true'); draw(); const on = shelf.querySelector('.card[aria-current=true]'); shelf.scrollTop = 0; on?.focus({ preventScroll: true }); }
function fill() {
  const mine = device(s.model), b = suited(mine, s.browser), pick = d => () => { set({ model: d.id }); shutShelf(); site?.focus(); };
  const card = d => { const mm = d.mm[1], svg = h('span', { 'aria-hidden': 'true' }); svg.innerHTML = drawMini(d, Math.round(mm * (d.kind === 'phone' || d.fold || d.duo ? .37 : .225))); return h('button', { class: 'card', 'data-model': d.id, 'aria-current': String(d.id === mine.id), title: d.est ? 'Some sizes are estimates' : '', onclick: pick(d) }, svg, h('b', {}, d.name), h('small', {}, d.note ? `${d.note}, ${d.w} × ${d.h}` : `${d.w} × ${d.h}`)); };
  const press = e => { for (const x of e.currentTarget.parentNode.children) x.setAttribute('aria-pressed', String(x === e.currentTarget)); }, toggle = (label, key) => h('button', { class: 'chip', 'data-set': key, 'aria-pressed': String(s[key]), onclick: e => { const on = !s[key]; e.currentTarget.setAttribute('aria-pressed', String(on)); set({ [key]: on }); } }, label);
  const browsers = h('div', { id: 'browsers', role: 'group', 'aria-label': 'Browser' }, Object.entries(BROWSERS).map(([id, name]) => { const can = offers(mine).includes(id); return h('button', { 'data-id': id, disabled: !can, title: can ? '' : 'Safari runs only on Apple devices', 'aria-pressed': String(id === b), onclick: e => { press(e); set({ browser: id }); } }, name); }));
  const zoom = h('select', { id: 'zoom', 'aria-label': 'Size on your screen', onchange: e => { const v = e.target.value; set({ zoom: /^[\d.]+$/.test(v) ? +v : v }); } }, [['fit', 'Fit the screen'], ...(s.real ? [['real', 'Real size']] : []), [.5, '50%'], [.75, '75%'], [1, '100%'], ...(['fit', 'real', .5, .75, 1].includes(s.zoom) ? [] : [[s.zoom, `${Math.round(s.zoom * 100)}%`]])].map(([v, t]) => h('option', { value: v, selected: v === s.zoom }, t)));
  const label = h('span', { class: 'soft' }, metal(s.metal)[0]), colours = h('div', { class: 'swatches', role: 'group', 'aria-label': 'Colour' }, mine.metals.map(id => { const [name, main, light, dark] = metal(id); return h('button', { class: 'swatch', title: name, 'aria-label': name, 'aria-pressed': String(id === s.metal), style: { background: `linear-gradient(145deg, ${light}, ${main} 45%, ${dark})` }, onclick: e => { press(e); label.textContent = name; set({ metal: id }); } }); }));
  shelf.replaceChildren(h('div', { class: 'choices' }, browsers, toggle('Dark mode', 'dark'), toggle('Keyboard', 'keys'), zoom, h('div', { class: 'finish' }, colours, label)), ...GROUPS.flatMap(([name, list]) => [h('h2', {}, name), h('div', { class: 'grid' }, list.map(card))]), h('p', { class: 'truth' }, 'Sizes and bars follow the real device. The page itself is drawn by WebKit, as on a real iPhone or iPad, so fonts, form controls and a few features can look or work differently in real Chrome on Android. Touch is imitated.'));
}
document.addEventListener('pointerdown', e => { if (!shelf.contains(e.target) && !$('#model').contains(e.target)) shutShelf(); }); addEventListener('blur', () => { if (document.activeElement?.id !== 'site') shutShelf(); });
addEventListener('keydown', e => { if (e.key === 'Escape' && !shelf.hidden) { shutShelf(); $('#model').focus(); } });

tell('ready');
