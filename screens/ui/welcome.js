// What a new install shows first: a short film, and then four steps in a small window that works like the real one. Every step does something real: it connects, it finds your app, it hands over the command.
// The red dot is this computer and the blue one is the place your app runs on. With every step they come closer, until they are the colon in its address, and the browser opens through them.
import { NAME } from './brand.mjs';
import { $, act, ago, badge, calm, h, icon } from './dom.js';
import { at, DOT, DOTS, fit, GLIDE, logoSize, OUT, outline, piece, startFilm } from './film.js';
import { startSample } from './sample.js';

const looksLikeOne = t => /^(?:[\w.+-]+@)?(?:[a-z0-9_](?:[\w.-]*[a-z0-9_])?|\[[0-9a-f:]+\])(?::\d{1,5})?$/i.test(t);
const WAYS = [['claude', 'Claude Code'], ['codex', 'Codex'], ['json', 'Cursor and others']], KEYS = [['phone', '⇧⌘M', 'Phone', { code: 'KeyM', shift: true }], ['comment', '⌥⌘C', 'Comment', { code: 'KeyC', alt: true }], ['shell', '⌃`', 'Terminal', { code: 'Backquote', ctrl: true }]];
const mac = KEYS[0][1].length === 3, caps = combo => (mac ? [...combo] : combo.split('+')); // elsewhere the keys have names, which the app puts in here
const LAST = 4; // how many steps there are

export function startWelcome({ state }) {
  const box = $('#welcome'), dots = { red: piece(DOTS.red, 'dot red'), blue: piece(DOTS.blue, 'dot blue') };
  const film = h('div', { class: 'film' }), skip = h('button', { class: 'skip', onclick: () => (playing ? playing.stop() : end()) }), doors = [h('div', { class: 'door' }), h('div', { class: 'door low' })], panes = [h('div', { class: 'pane' }), h('div', { class: 'pane low' })];
  const near = h('span', { class: 'near' }), far = h('span', { class: 'far' }), beam = h('i'), wire = h('div', { class: 'wire' }, beam), rail = h('div', { class: 'rail' }, wire, near, far);
  const title = h('h1', { tabindex: '-1' }), under = h('p', { role: 'status' }), back = h('button', { class: 'no', onclick: () => go(step - 1) }, 'Back'), mid = h('div', { class: 'mid' }), next = h('button', { class: 'yes', onclick: () => (step < LAST ? go(step + 1) : end()) });
  const side = h('div', { class: 'aside' }), view = h('div', { class: 'view' }), tint = h('div', { class: 'wash' }), win = h('div', { class: 'win' }, tint, side, view), stage = h('div', { class: 'stage' }, win);
  const setup = h('div', { class: 'setup-steps' }, rail, h('div', { class: 'head' }, title, under), stage, h('div', { class: 'below' }, back, mid, next)), address = h('div', { class: 'address', 'aria-hidden': 'true' }, h('b', {}, 'localhost'), h('i'));
  const sample = startSample({ place: () => { const x = where(); return { at: x.local ? '' : x.name, folder: picked?.folder ? `~/${picked.folder}` : '~/clock', port: port() }; } });
  let playing = null, step = 0, picked = null, chosen = '', servers = [], waiting = '', wrong = '', drawn = '', way = 'claude', copied = false, ended = false, pressed = { at: 0 }, turn = 0, tried = new Set();
  const field = h('input', { type: 'text', placeholder: 'user@host', spellcheck: 'false', autocomplete: 'off', autocapitalize: 'off', 'aria-label': 'Server to connect to, as user@host' }), number = h('input', { type: 'text', inputmode: 'numeric', maxlength: 5, value: '3000', 'aria-label': 'Port' });

  box.tabIndex = -1; box.append(...panes, ...doors, film, setup, address, dots.red, dots.blue, h('div', { class: 'sky' }), skip);

  const spaces = () => state().spaces, home = () => spaces().find(x => x.main) ?? spaces()[0], port = () => picked?.port ?? 3000;
  const where = () => (chosen && chosen !== home().name && (spaces().find(x => x.name === chosen) ?? servers.find(x => x.name === chosen))) || home();

  // ---- the two dots, and what is between them ----
  const middle = () => { const r = rail.getBoundingClientRect(); return { x: r.x, y: r.y + r.height / 2, w: r.width }; };
  const put = (w, x, y, s, r) => at(x - DOTS[w][0][2] * logoSize() / 2, y - DOTS[w][0][3] * logoSize() / 2, s, r), small = () => DOT / (DOTS.red[0][3] * logoSize());
  function draft(hint) {
    const m = middle(), names = [home().label, hint || (chosen && !where().local ? where().label ?? where().name : 'Your app')]; near.textContent = names[0]; far.textContent = names[1];
    const [a, b] = [near.offsetWidth, far.offsetWidth], gap = 12, all = DOT * 2 + gap * 4 + a + b, least = all + 72, wide = m.w - (m.w - least) * [0, 0, .45, .75, 1][step], inset = Math.max(0, (m.w - wide) / 2);
    dots.red.style.transform = put('red', m.x + inset + DOT / 2, m.y, small(), -4); dots.blue.style.transform = put('blue', m.x + m.w - inset - DOT / 2, m.y, small(), 4);
    near.style.transform = `translate(${inset + DOT + gap}px, -50%)`; far.style.transform = `translate(${-(inset + DOT + gap)}px, -50%)`;
    const from = inset + DOT + gap * 2 + a, to = m.w - (inset + DOT + gap * 2 + b); wire.style.transform = `translateX(${from}px) scaleX(${(to - from) / m.w})`;
    const x = where(), on = chosen && (x.local || x.status === 'up'); rail.className = `rail${waiting ? ' trying' : on ? ' joined' : wrong ? ' broken' : ''}`; dots.blue.classList.toggle('hollow', !on);
  }

  // ---- the small window ----
  function colour(x) {
    if (tint.dataset.of === x.name) return; const old = tint.cloneNode(); tint.dataset.of = x.name; tint.style.setProperty('--hue', x.hue); tint.style.setProperty('--tone', x.tone); win.style.setProperty('--hue', x.hue); win.style.setProperty('--tone', x.tone);
    if (old.dataset.of && !calm()) { tint.after(old); old.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 500, easing: 'ease-out' }).onfinish = () => old.remove(); }
  }
  function drawSide() {
    const x = where(), apps = (state().here.name === x.name ? state().here.apps ?? [] : []).filter(a => a.likely).slice(0, 5), open = step > 2;
    const all = chosen && !x.local ? [home(), x] : [home()]; colour(x);
    side.replaceChildren(h('div', { class: 'lights' }, h('i'), h('i'), h('i')), h('div', { class: 'addr' }, icon(open ? 'port' : 'search'), h('span', {}, open ? `localhost:${port()}` : 'Search or enter address')),
      h('div', { class: 'of' }, badge(x), h('b', {}, x.label ?? x.name), h('span', {}, x.local ? '' : 'Through the server')), ...(step > 1 ? apps.map(a => h('div', { class: 'item' }, h('span', { class: 'port' }, a.port), a.folder || a.name)) : []),
      h('div', { class: 'seam' }), h('div', { class: 'item soft' }, icon('plus'), 'New tab'), open ? h('div', { class: 'item on' }, icon('port'), 'Clock') : '', h('span', { class: 'gap' }), h('div', { class: 'marks-row' }, all.map(s => h('span', { class: `mark-box${s.name === x.name ? ' on' : ''}` }, badge(s)))));
  }
  const show = (...kids) => { view.replaceChildren(...kids); if (!calm()) view.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 240, easing: 'ease-out' }); };
  const row = (cls, props, ...kids) => h('button', { class: `pick ${cls}`, ...props }, ...kids);

  // ---- 1: the server ----
  async function join(name) {
    if (waiting) return; if (name === home().name) { chosen = name; wrong = ''; act('space', name); return go(2); }
    waiting = name; chosen = ''; wrong = ''; drawn = ''; list(); draft(name); const { failed: why } = await act('join', name); if (waiting !== name || ended) return; waiting = '';
    if (why !== undefined) { wrong = why || ''; drawn = ''; servers = await act('serverList'); field.value = servers.some(x => x.name === name) ? '' : name; list(); draft(name); return; }
    chosen = name; servers = await act('serverList'); act('space', name); colour(where()); drawSide(); drawn = ''; list(); draft(); await new Promise(r => setTimeout(r, calm() ? 0 : 900)); if (step === 1) go(2);
  }
  function list() {
    if (step !== 1) return; const stamp = JSON.stringify([servers, waiting, chosen, wrong]); if (stamp === drawn) return; drawn = stamp;
    const held = view.contains(document.activeElement) && document.activeElement.dataset?.key, top = view.querySelector('.scroller')?.scrollTop ?? 0;
    const known = x => { const busy = waiting === x.name, up = x.status === 'up', bad = !busy && !up && wrong && field.value === '' && x.error === wrong; return row(busy ? 'busy' : '', { 'data-key': x.name, onclick: () => join(x.name), onpointerenter: () => peek(x.name), onfocus: () => peek(x.name), onpointerleave: () => peek(), onblur: () => peek() },
      badge({ ...x, icon: '', status: busy ? 'connecting' : x.status }), h('b', {}, x.name), h('span', { class: 'mono' }, x.at), h('span', { class: 'says' }, busy ? 'Connecting' : up ? 'Connected' : x.last ? ago(x.last) : ''), bad && h('span', { class: 'why' }, wrong)); };
    const own = servers.filter(x => x.mine), config = servers.filter(x => !x.mine), group = (name, xs) => (xs.length ? [h('h2', {}, name), xs.map(known)] : []), typedWrong = wrong && !servers.some(x => x.error === wrong);
    const rows = h('div', { class: 'scroller' }, group('Yours', own), group('From your SSH config', config), h('h2', {}, servers.length ? 'Another server' : 'On a server'),
      h('form', { class: `pick typed${waiting && !servers.some(x => x.name === waiting) ? ' busy' : ''}`, onsubmit: e => { e.preventDefault(); const t = field.value.trim(); if (looksLikeOne(t)) join(t); else field.focus(); } }, h('span', { class: `mark ${waiting && field.value.trim() === waiting ? 'wait' : 'off'}` }), field, h('button', { class: 'yes quiet' }, 'Connect'), typedWrong && h('span', { class: 'why' }, wrong)),
      h('h2', {}, 'No server'), row('', { 'data-key': 'home', onclick: () => join(home().name), onpointerenter: () => peek(home().label), onpointerleave: () => peek() }, badge(home()), h('b', {}, `On ${home().label === 'This Mac' ? 'this Mac' : 'this computer'}`)));
    if (view.querySelector('.scroller')) view.replaceChildren(rows); else show(rows); rows.scrollTop = top; if (held) view.querySelector(`[data-key="${CSS.escape(held)}"]`)?.focus();
  }
  const peek = name => { if (step === 1 && !waiting && !chosen && !wrong) draft(name); };

  // ---- 2: the app on it ----
  const span = t => (t >= 172800 ? `${Math.floor(t / 86400)} days` : t >= 7200 ? `${Math.floor(t / 3600)} h` : `${Math.max(1, Math.floor(t / 60))} min`);
  function apps() {
    if (step !== 2) return; const s = state(), x = where(), here = s.here.name === x.name ? s.here : { apps: null }, found = here.apps?.filter(a => a.likely) ?? null, stamp = JSON.stringify([x.name, found, here.appsError]); if (stamp === drawn) return; drawn = stamp;
    const held = document.activeElement === number, name = x.local ? home().label.replace(/^This/, 'this') : x.name; title.textContent = `Running on ${name}`; under.textContent = !found && !here.appsError ? 'Looking for your apps' : found?.length ? 'Pick the one to open first' : 'Nothing yet. Which port will your app use?';
    const other = h('form', { class: 'pick typed', onsubmit: e => { e.preventDefault(); const n = +number.value; if (n > 0 && n < 65536) { picked = { port: n }; go(3); } else number.focus(); } }, h('span', { class: 'mono' }, 'localhost:'), number, h('button', { class: 'yes quiet' }, 'Use this port'));
    show(h('div', { class: 'scroller' }, !found && !here.appsError ? [0, 1, 2].map(() => h('div', { class: 'pick bones' }, h('i'), h('i'))) : [(found ?? []).map(a => row('app', { onclick: () => { picked = a; go(3); } }, h('span', { class: 'port' }, a.port), h('b', {}, a.folder || a.name), h('span', { class: 'says' }, [a.folder && a.name, a.since != null && `up ${span((Date.now() - a.since) / 1000)}`].filter(Boolean).join(', ')), icon('right'))), found?.length ? h('h2', {}, 'Another port') : '', other]));
    drawSide(); if (held || (found && !found.length)) number.focus();
  }

  // ---- 3: the keys ----
  const SAID = { phone: 'The same page on a phone. There are 35 phones and tablets to choose from', comment: 'Leave a comment on any part of a page', shell: () => `A terminal on ${where().local ? home().label.replace(/^This/, 'this') : where().name}` };
  function press(what) {
    if (step !== 3 || performance.now() - pressed.at < 250) return; pressed = { at: performance.now() }; const b = mid.querySelector(`[data-what=${what}]`); b.classList.add('down'); setTimeout(() => b.classList.remove('down'), 160); tried.add(what); b.classList.add('tried');
    const said = SAID[what]; under.textContent = typeof said === 'function' ? said() : said; if (what === 'phone') sample.togglePhone(); else if (what === 'shell') sample.toggleShell(); else sample.comment();
  }
  const keys = () => KEYS.map(([what, combo, name]) => h('button', { class: `keys${tried.has(what) ? ' tried' : ''}`, 'data-what': what, title: combo, onclick: () => press(what) }, caps(combo).map(k => h('kbd', {}, k)), h('span', {}, name)));

  // ---- 4: the AI tool ----
  const text = h('pre', { tabindex: '0', 'aria-label': 'Setup' }), copy = h('button', { class: 'no', onclick: async () => { if (!await act('copySetup', way)) return; copied = true; tool(); setTimeout(() => { copied = false; tool(); }, 2500); } }), tabs = h('div', { class: 'subtabs', role: 'tablist', 'aria-label': 'Tool' }), linked = h('p');
  async function choose(kind) { way = kind; copied = false; tool(); const t = await act('setup', kind); if (way === kind) text.textContent = t ?? ''; }
  function tool() {
    if (step !== 4) return; tabs.replaceChildren(...WAYS.map(([kind, name]) => h('button', { role: 'tab', 'aria-selected': String(kind === way), onclick: () => choose(kind) }, name))); copy.textContent = copied ? 'Copied' : 'Copy';
    const on = state().tools ?? []; linked.replaceChildren(...(on.length ? [h('span', { class: 'lamp' }), `${on.map(t => t.name).join(', ')} connected`] : [way === 'json' ? 'Add this to the MCP settings of the tool' : 'Run this in a terminal']));
  }

  // ---- from one step to the next ----
  function go(n) {
    if (n < 1 || n > LAST || ended) return; const was = step; step = n; drawn = ''; if (n === 1) { chosen = ''; wrong = ''; picked = null; servers.length || refresh(); } if (n === 2) picked = null;
    box.dataset.step = n; back.hidden = n === 1; next.hidden = n === 1; skip.textContent = 'Skip setup'; mid.replaceChildren(...(n === 3 ? keys() : [])); next.className = n === 2 ? 'no' : 'yes'; next.textContent = n === 2 ? 'Not now' : n < LAST ? 'Next' : picked ? `Open localhost:${picked.port}` : `Open ${NAME}`;
    if (n === 3 || n === 4) { if (!view.contains(sample.el)) show(sample.el); if (!stage.contains(sample.phone)) stage.append(sample.phone); sample.start(port()); sample.calmDown(); }
    if (n === 4) { sample.redden(); sample.el.append(h('div', { class: 'veil' }, h('div', { class: 'sheetlet' }, tabs, text, h('footer', {}, linked, copy)))); choose(way); } else sample.el.querySelector('.veil')?.remove();
    title.textContent = [, 'Where does your app run?', title.textContent, 'Three keys to try', 'Connect your AI tool'][n]; under.textContent = [, '', '', '', 'It reads the comments you leave on a page and changes the code'][n];
    if (n === 1) list(); else if (n === 2) apps(); drawSide(); draft(); const mine = ++turn;
    if (was && !calm()) for (const e of [title, under]) e.animate([{ opacity: 0, transform: 'translateY(8px)' }, { opacity: 1, transform: 'none' }], { duration: 420, delay: e === under ? 50 : 0, easing: OUT, fill: 'backwards' });
    setTimeout(() => { if (mine === turn && !box.querySelector('input:focus')) (n === 4 ? next : title).focus({ preventScroll: true }); }, 60);
  }
  async function refresh() { servers = await act('serverList') ?? []; drawn = ''; list(); }

  // ---- the end: the dots are the colon of the address, and grow into two openings with the browser behind them ----
  async function end() {
    if (ended) return; ended = true; sample.stop(); const open = picked?.port, quiet = calm(); box.classList.add('ending'); skip.hidden = true;
    const F = Math.min(innerWidth * .078, 104), W = innerWidth, H = innerHeight, k = logoSize(), size = F * .235 / (DOTS.red[0][3] * k), up = F * .175, mid = W / 2 + (open ? F * .6 * (9 - String(open).length) / 2 : 0); // the colon stands where the address has it, not in the middle
    address.style.fontSize = `${F}px`; address.style.left = `${mid}px`; address.lastChild.textContent = open ?? ''; dots.blue.classList.remove('hollow'); act('welcomed'); if (open) act('openPort', open);
    const spots = { red: [mid, H / 2 - up], blue: [mid, H / 2 + up] };
    for (const w of ['red', 'blue']) dots[w].style.transform = put(w, ...spots[w], size, 0); await rest(quiet ? 0 : 760);
    if (open) { address.classList.add('on'); await rest(quiet ? 300 : 1000); }
    if (!quiet) await part(spots, size * k); shut();
  }
  const rest = ms => new Promise(r => setTimeout(r, ms));
  // Each half of the dark has one opening, in the shape of its dot.
  function part(spots, k) {
    const LONG = 1050, began = performance.now(), W = innerWidth, half = innerHeight / 2, far = Math.hypot(W, innerHeight) / (150 * k) * 1.5; address.classList.remove('on');
    const hole = (w, s, dy) => outline(w, k * s, spots[w][0], spots[w][1] - dy);
    for (const e of panes) { e.style.visibility = 'visible'; e.animate([{ opacity: 1 }, { opacity: 1, offset: .3 }, { opacity: 0, offset: .72 }, { opacity: 0 }], { duration: LONG, fill: 'forwards' }); }
    return new Promise(done => { setTimeout(done, LONG + 1200); const frame = now => { // out of sight nothing is drawn, and it still has to end
      const t = Math.min(1, Math.max(0, now - began) / LONG), e = t < .5 ? 4 * t ** 3 : 1 - (2 - 2 * t) ** 3 / 2, s = far ** e;
      doors[0].style.clipPath = `path(evenodd, "M0 0H${W}V${half}H0Z ${hole('red', s, 0)}")`; doors[1].style.clipPath = `path(evenodd, "M0 0H${W}V${half + 1}H0Z ${hole('blue', s, half)}")`;
      dots.red.style.opacity = dots.blue.style.opacity = 0; if (t < 1) requestAnimationFrame(frame); else done();
    }; requestAnimationFrame(frame); });
  }
  function shut() { box.close(); act('raise', false); for (const d of doors) d.style.clipPath = ''; for (const e of panes) { e.style.visibility = ''; e.getAnimations().forEach(a => a.cancel()); } }

  // ---- in and out ----
  // `filmed` says that the film has played over the whole screen already, and that it still covers this window.
  function open(filmed) {
    if (box.open) return; ended = false; step = 0; picked = null; chosen = ''; waiting = ''; wrong = ''; tried.clear(); box.className = 'filming'; address.classList.remove('on'); skip.hidden = false; skip.textContent = 'Skip'; for (const w of ['red', 'blue']) { dots[w].getAnimations().forEach(a => a.cancel()); dots[w].style.opacity = ''; dots[w].classList.remove('hollow'); }
    act('raise', 'focus'); box.showModal(); fit(dots); servers = []; refresh();
    const spots = () => { const m = middle(); return [[m.x + DOT / 2, m.y], [m.x + m.w - DOT / 2, m.y], small()]; };
    const settled = from => { playing = null; box.className = 'sizing'; go(1); void box.offsetWidth; box.classList.remove('sizing'); if (!calm()) { for (const [w, f] of [['red', from[0]], ['blue', from[1]]]) if (f.transform && +f.opacity) dots[w].animate([{ transform: f.transform, opacity: f.opacity }, { transform: dots[w].style.transform, opacity: 1 }], { duration: 700, easing: GLIDE }); setup.classList.add('fresh'); setTimeout(() => setup.classList.remove('fresh'), 1400); } };
    if (filmed) return follow(settled); if (calm()) settled([{}, {}]); else playing = startFilm(film, dots, spots, settled);
    if (playing) box.focus({ preventScroll: true });
  }
  // Everything stands where the film has left it before it goes.
  async function follow(settled) {
    box.className = 'sizing held'; step = 1; draft(); dots.blue.classList.remove('hollow'); await Promise.race([new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))), rest(400)]);
    act('shown'); await rest(140); if (!ended) settled([{}, {}]);
  }
  addEventListener('resize', () => { if (!box.open || playing || ended) return; fit(dots); box.classList.add('sizing'); draft(); void box.offsetWidth; box.classList.remove('sizing'); });
  box.addEventListener('cancel', e => e.preventDefault());
  box.addEventListener('keydown', e => {
    if (e.key === 'Escape') { e.preventDefault(); if (playing) playing.stop(); return; }
    if (step === 3) for (const [what, , , k] of KEYS) if (e.code === k.code && e.shiftKey === !!k.shift && e.altKey === !!k.alt && (mac ? e.ctrlKey === !!k.ctrl && e.metaKey === !k.ctrl : e.ctrlKey)) { e.preventDefault(); return press(what); }
    if (e.key === 'Enter' && !e.isComposing && !/BUTTON|INPUT|PRE/.test(document.activeElement?.tagName) && !next.hidden && step !== 2) { e.preventDefault(); next.click(); }
    if (/^Arrow(Up|Down)$/.test(e.key) && step < 3) { const all = [...view.querySelectorAll('button.pick, .typed input')], i = all.indexOf(document.activeElement); if (all.length) { e.preventDefault(); all[(i + (e.key === 'ArrowDown' ? 1 : i < 0 ? 0 : -1) + all.length) % all.length].focus(); } }
  });
  // The menu bar hears some keys before the page does, and says them here.
  const key = id => { const what = { 'shift+cmd+m': 'phone', 'alt+cmd+c': 'comment', 'ctrl+`': 'shell' }[id]; if (what) press(what); };
  function draw(old) { if (!box.open) { if (state().welcome && !old?.welcome) open(state().welcome === 'filmed'); return; } if (ended || playing) return; if (step === 1 && !chosen) refreshSoon(); else if (step === 2) apps(); else if (step === 4) tool(); drawSide(); }
  let soon; const refreshSoon = () => { clearTimeout(soon); soon = setTimeout(async () => { if (step === 1 && !chosen) { servers = await act('serverList') ?? []; if (waiting === field.value.trim() && servers.some(x => x.name === waiting)) field.value = ''; list(); } }, 120); };
  return { open, draw, key, isOpen: () => box.open, seek: ms => playing?.seek(ms) };
}
