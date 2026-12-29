// The sidebar: address, favourites, pinned tabs, apps running on the server, today's tabs, and the row of spaces.
import { tell } from './tell.mjs';
import { $, act, badge, calm, EASE, face, h, icon, SPACE_ICONS } from './dom.js';

const MOST = 5, FEW = 3; // running apps listed here (FEW in the collapsed strip), so they never push your tabs out of sight; the start page has them all

const KIT = [['device', 'phone', 'Phone and tablet window', '⇧⌘M', () => act('device')], ['pick', 'pick', 'Select UI', '⌥⌘C', () => act('pick')], ['dev', 'code', 'Developer tools', '⌥⌘I', () => act('pane', { name: 'dev' })], ['term', 'port', 'Terminal', '⌃`', () => act('pane', { name: 'term' })], ['net', 'swap', 'Connections', '', () => act('pane', { name: 'net' })], ['notes', 'note', 'Comments', '', () => act('pane', { name: 'notes' })]];

export function startSide({ openCommand, openServers, openTools }) {
  const rows = new Map();
  let s = null, order = '', shownSpace = null, slideTo = 0, dragged = null, foldApps = false;

  // ---- tabs ----
  // Rows are kept and updated, never rebuilt, so a tab that moves can glide to its new place.
  function row(t) {
    const e = h('div', { class: 'tab', role: 'tab', draggable: 'true', 'data-id': t.id,
      onmousedown: ev => { if (ev.button === 1) { ev.preventDefault(); act('closeTab', t.id); } }, onclick: ev => { if (!ev.target.closest('.shut')) act('selectTab', t.id); },
      onkeydown: ev => { if (ev.key === 'Enter' || ev.key === ' ') { ev.preventDefault(); act('selectTab', t.id); } }, oncontextmenu: ev => { ev.preventDefault(); act('tabMenu', t.id); },
      ondragstart: ev => { dragged = t.id; ev.dataTransfer.effectAllowed = 'move'; ev.dataTransfer.setData('text/plain', t.url); requestAnimationFrame(() => { if (dragged != null) document.body.classList.add('dragging'); }); },
      ondragend: () => { dragged = null; document.body.classList.remove('dragging'); unmark(); } },
    h('span', { class: 'pic' }), h('span', { class: 'name' }), h('button', { class: 'icon shut', onclick: () => act('closeTab', t.id) }, icon('close')));
    return e;
  }
  function fill(e, t) {
    const on = t.id === s.active, look = `${t.icon}|${t.loading}|${t.site}|${t.local}`;
    e.className = `tab${on ? ' on' : ''}${t.asleep ? ' asleep' : ''}${t.ai ? ' driven' : ''}`;
    e.setAttribute('aria-selected', String(on)); e.tabIndex = on ? 0 : -1; e.title = t.title === t.shown ? t.title : `${t.title}\n${t.shown}`;
    if (e.dataset.look !== look) { e.dataset.look = look; e.firstChild.replaceChildren(t.loading ? h('span', { class: 'spin' }) : face(t)); }
    const name = e.children[1]; if (name.textContent !== t.title) name.textContent = t.title;
    e.lastChild.setAttribute('aria-label', `Close ${t.title}`);
  }
  function drawTabs() {
    const mine = s.tabs.filter(t => t.space === s.space && t.kind !== 'fav'), now = mine.map(t => t.id + t.kind).join(), moved = now !== order, still = shownSpace === s.space && !calm();
    const before = moved && still ? new Map([...rows].map(([id, e]) => [id, e.getBoundingClientRect().top])) : null;
    for (const [id, e] of rows) if (!mine.some(t => t.id === id)) { e.remove(); rows.delete(id); }
    const fresh = [];
    for (const kind of ['pin', 'today']) {
      const box = $(kind === 'pin' ? '#pins' : '#today'); let at = box.firstElementChild;
      for (const t of mine.filter(t => t.kind === kind)) {
        let e = rows.get(t.id); if (!e) { e = row(t); rows.set(t.id, e); fresh.push(e); }
        fill(e, t); if (at === e) at = at.nextElementSibling; else box.insertBefore(e, at);
      }
    }
    order = now;
    if (before) {
      for (const [id, e] of rows) { const was = before.get(id); if (was == null) continue; for (const a of e.getAnimations()) if (a.id === 'move') a.cancel(); const d = was - e.getBoundingClientRect().top; if (Math.abs(d) > 1) e.animate([{ transform: `translateY(${d}px)` }, { transform: 'none' }], { duration: 180, easing: EASE, id: 'move' }); }
      for (const e of fresh) e.animate([{ opacity: 0, transform: 'scale(.97)' }, { opacity: 1, transform: 'none' }], { duration: 160, easing: EASE });
    }
    if (moved && s.active) rows.get(s.active)?.scrollIntoView({ block: 'nearest' });
    $('#rule').classList.toggle('some', mine.some(t => t.kind === 'today'));
  }

  // ---- drag to reorder, pin or make a favourite ----
  const unmark = () => { for (const e of document.querySelectorAll('.before, .last, .into')) e.classList.remove('before', 'last', 'into'); };
  const spot = (box, y) => [...box.children].find(e => { const r = e.getBoundingClientRect(); return y < r.top + r.height / 2; });
  for (const id of ['#pins', '#today', '#favs']) {
    const box = $(id), kind = id === '#pins' ? 'pin' : id === '#today' ? 'today' : 'fav';
    box.addEventListener('dragover', e => { if (dragged == null) return; e.preventDefault(); unmark(); if (kind === 'fav') return box.classList.add('into'); const at = spot(box, e.clientY); if (at) at.classList.add('before'); else box.classList.add('last'); });
    box.addEventListener('drop', e => { if (dragged == null) return; e.preventDefault(); const at = kind === 'fav' ? null : spot(box, e.clientY); act('moveTab', { id: dragged, kind, before: at ? +at.dataset.id : undefined }); dragged = null; document.body.classList.remove('dragging'); unmark(); });
  }

  // ---- apps running on this machine ----
  function drawRunning() {
    const apps = (s.here.apps ?? []).filter(a => a.likely), open = new Map(s.tabs.filter(t => t.space === s.space && t.local).map(t => [+(t.site.split(':')[1] ?? 80), t])), box = $('#running'), most = s.side ? MOST : FEW;
    const stamp = JSON.stringify([apps, foldApps, [...open.keys()], s.space, most]); if (box.dataset.stamp === stamp) return; box.dataset.stamp = stamp;
    if (!apps.length) return box.replaceChildren();
    box.replaceChildren(h('button', { class: 'fold', 'aria-expanded': String(!foldApps), onclick: () => { foldApps = !foldApps; drawRunning(); } }, 'Running', h('span', { class: 'count' }, String(apps.length)), icon('down')),
      h('div', { class: `pleat${foldApps ? ' shut' : ''}` }, h('div', {}, apps.slice(0, most).map(a => h('button', { class: `line app${open.has(a.port) ? ' has' : ''}`, tabindex: foldApps ? -1 : 0, title: `${a.path || a.name}\nlocalhost:${a.port}`, onclick: () => act('openPort', a.port) }, h('span', { class: 'port' }, String(a.port)), h('span', { class: 'name' }, a.folder || a.name))),
        apps.length > most ? h('button', { class: 'line app rest', tabindex: foldApps ? -1 : 0, title: 'See every running app on the start page', onclick: () => act('home') }, h('span', { class: 'port' }, `+${apps.length - most}`), h('span', { class: 'name' }, 'more')) : '')));
  }

  // ---- the rest ----
  function drawFavs() {
    const box = $('#favs'), on = s.tabs.find(t => t.id === s.active)?.fav, awake = new Set(s.tabs.filter(t => t.space === s.space && t.fav && !t.asleep).map(t => t.fav)), stamp = JSON.stringify([s.favs, on, [...awake]]);
    if (box.dataset.stamp === stamp) return; box.dataset.stamp = stamp;
    box.replaceChildren(...s.favs.map(f => h('button', { class: `fav${f.url === on ? ' on' : ''}${awake.has(f.url) ? ' awake' : ''}`, title: f.title, 'aria-label': f.title, onclick: () => act('openFav', f.url), oncontextmenu: e => { e.preventDefault(); act('favMenu', f.url); } }, face({ icon: f.icon, site: f.title, local: /^https?:\/\/(localhost|127\.|\[::1)/.test(f.url) }))));
  }
  function drawPill(tab) {
    const a = $('#address'), text = tab ? tab.shown : 'Search or enter address', way = tab?.local ? null : s.here.route, stamp = JSON.stringify([text, tab?.local, tab?.secure, tab?.going, tab?.url, way]);
    if (a.dataset.stamp !== stamp) { a.dataset.stamp = stamp; a.className = tab ? '' : 'none'; const cut = tab ? text.search(/\/|$/) : -1; a.title = `${tab?.url ? tell(tab.url) : 'Search or enter address  ⌘L'}${way ? `\n${way.hint}` : ''}`; a.replaceChildren(icon(!tab ? 'search' : tab.going ? 'globe' : tab.local ? 'port' : tab.secure ? 'lock' : 'globe'), h('span', {}, tab?.going ? h('i', {}, `Opening ${tab.going}`) : cut < 0 ? h('i', {}, text) : [h('b', {}, h('bdi', { dir: 'ltr' }, text.slice(0, cut))), h('i', {}, text.slice(cut))]), ...(way ? [h('em', { class: 'route' }, way.text)] : [])); }
    $('#copylink').hidden = !tab;
  }
  function drawHead() {
    const me = s.spaces.find(x => x.name === s.space), st = s.here.status, way = s.here.route, stamp = JSON.stringify([me, st, way]), b = $('#spacename'); if (b.dataset.stamp === stamp) return; b.dataset.stamp = stamp;
    b.title = me.local ? 'Change name, colour and icon' : 'Change colour and icon'; b.replaceChildren(badge(me), h('span', { class: 'name' }, me.label), h('span', { class: `state ${st}`, title: st === 'up' ? way.hint : false }, { connecting: 'Connecting', down: 'Reconnecting', failed: 'Not connected', idle: 'Not connected' }[st] ?? way.text)); // connected, it says what matters then: where websites see you
  }
  function drawSpaces() {
    const box = $('#spaces'), stamp = JSON.stringify([s.spaces, s.space]); if (box.dataset.stamp === stamp) return; box.dataset.stamp = stamp;
    box.replaceChildren(...s.spaces.map((x, i) => { const name = x.label + ({ idle: ', not connected', failed: ', not connected', connecting: ', connecting', down: ', reconnecting' }[x.status] ?? ''); return h('button', { class: `space ${x.status}${x.name === s.space ? ' on' : ''}`, role: 'tab', 'aria-selected': String(x.name === s.space), 'aria-label': name, title: `${name}${i < 9 ? `  ⌃${i + 1}` : ''}`, onclick: () => go(x.name), oncontextmenu: e => { e.preventDefault(); act('spaceMenu', x.name); } }, badge(x)); }));
    keepShown();
  }
  const keepShown = () => $('#spaces .on')?.scrollIntoView({ inline: 'nearest', block: 'nearest' }); new ResizeObserver(keepShown).observe($('#spaces')); // also after the sidebar changes its width
  new ResizeObserver(() => $('#scroll .tab.on')?.scrollIntoView({ block: 'nearest' })).observe($('#scroll')); // the open tab stays in sight when its list gets shorter

  // Moving between spaces with the mouse or trackpad slides the lists the same way. With the keyboard it is instant.
  function go(name) { const at = n => { const i = s.spaces.findIndex(x => x.name === n); return i < 0 ? s.spaces.length : i; }, d = Math.sign(at(name) - at(s.space)); if (d) { slideTo = d; act('space', name); } else act('home'); }
  // The plus makes a new space on this computer. Only the Servers window connects anywhere.
  function add() { slideTo = 1; act('newSpace'); }
  function slide() {
    const box = $('#slide'), dir = slideTo; slideTo = 0; if (!dir || calm()) return null;
    const old = box.cloneNode(true); old.inert = true; old.classList.add('ghost'); old.style.top = box.offsetTop + 'px'; old.style.height = box.offsetHeight + 'px';
    return () => {
      box.after(old); const o = { duration: 240, easing: EASE };
      old.animate([{ transform: 'none', opacity: 1 }, { transform: `translateX(${-dir * 40}%)`, opacity: 0 }], o).onfinish = () => old.remove();
      box.animate([{ transform: `translateX(${dir * 40}%)`, opacity: 0 }, { transform: 'none', opacity: 1 }], o);
    };
  }
  let pulled = 0, rest = 0;
  $('#side').addEventListener('wheel', e => {
    if (Math.abs(e.deltaX) <= Math.abs(e.deltaY) * 1.5 || e.target.closest('#spaces')) return;
    const now = Date.now(); if (now - rest < 60 && pulled === Infinity) { rest = now; return; } if (now - rest > 250) pulled = 0; rest = now;
    pulled += e.deltaX; if (Math.abs(pulled) < 70) return;
    const to = s.spaces[s.spaces.findIndex(x => x.name === s.space) + Math.sign(pulled)]; pulled = Infinity; if (to) go(to.name);
  }, { passive: true });

  // ---- name, colour and icon of a space ----
  // The card hangs under the name of the space. In the collapsed strip it opens beside the space's icon, over the page.
  const look = $('#look'); let over = false;
  const owner = name => s.side ? $('#spacename') : $('#spaces').children[s.spaces.findIndex(x => x.name === name)];
  function openLook(name = s.space) {
    const x = s.spaces.find(x => x.name === name); if (!x) return;
    const set = d => act('setLook', { name, ...d });
    const slider = (label, cls, min, max, step, value, f) => h('label', {}, label, h('input', { type: 'range', class: cls, min, max, step, value, oninput: e => f(+e.target.value) }));
    const done = () => { shutLook(); owner(name)?.focus(); }, title = x.local && h('input', { type: 'text', value: x.label, maxlength: 40, spellcheck: 'false', autocomplete: 'off', oninput: e => set({ title: e.target.value }), onkeydown: e => { if (e.key === 'Enter') { e.preventDefault(); done(); } } });
    look.replaceChildren(title ? h('label', {}, 'Name', title) : '', slider('Colour', 'hues', 0, 360, 1, x.hue, hue => set({ hue })), slider('Strength', 'tones', 0, 1.6, .05, x.tone, tone => set({ tone })),
      h('div', { class: 'marks', role: 'group', 'aria-label': 'Icon' }, SPACE_ICONS.map(([id, name]) => h('button', { 'aria-pressed': String(x.icon === id), 'aria-label': name, title: name, onclick: ev => { set({ icon: id }); for (const b of look.querySelectorAll('.marks button')) b.setAttribute('aria-pressed', String(b === ev.currentTarget)); } }, badge({ ...x, status: '' }, id)))),
      x.local ? h('div', { class: 'ends' }, x.main ? '' : h('button', { class: 'no', onclick: () => act('forget', name) }, 'Delete space'), h('button', { class: 'yes', onclick: done }, 'Done')) : '');
    look.hidden = false; const at = owner(name).getBoundingClientRect(); look.style.top = Math.max(8, Math.min(s.side ? at.bottom + 4 : at.top, innerHeight - look.offsetHeight - 8)) + 'px'; if (!s.side && !over) { over = true; act('raise', 'over'); } const first = look.querySelector('input'); first.focus(); if (title) first.select();
  }
  const shutLook = () => { if (look.hidden) return; look.hidden = true; if (over) { over = false; act('raise', false); } };
  document.addEventListener('mousedown', e => { if (!look.hidden && !look.contains(e.target) && !e.target.closest('#spacename')) shutLook(); });
  look.addEventListener('keydown', e => { if (e.key === 'Escape') { e.stopPropagation(); shutLook(); owner(s.space)?.focus(); } });

  // ---- messages that come and go ----
  let gone, held = null; const rise = () => { $('#toast').style.bottom = s.side ? innerHeight - $('#foot').getBoundingClientRect().top + 4 + 'px' : ''; }; // just above the row of spaces, or in the top bar when collapsed
  // One with `stay` is there until you answer it, or until it is no longer true. A short message in between does not take it away.
  function toast(m) {
    const { text, action, stay } = m, box = $('#toast'), shut = () => { if (stay) held = null; if (held) toast(held); else box.classList.remove('up'); }; clearTimeout(gone); if (stay) held = m;
    box.classList.toggle('stay', !!stay); box.classList.toggle('long', !!action && text.length > 40); box.replaceChildren(h('span', {}, text), action ? h('button', { onclick: () => { act(action.act, action.data); shut(); } }, action.label) : '', stay ? h('button', { class: 'icon', 'aria-label': 'Dismiss', title: 'Dismiss', onclick: shut }, icon('close')) : '');
    rise(); box.classList.add('up'); if (!stay) gone = setTimeout(shut, action ? 6000 : 2200);
  }
  // You went to that server, it is gone again, or websites have a way out again.
  function settle() {
    const a = held?.action; if (!a) return; const over = a.act === 'space' ? s.space === a.data || !/up|down/.test(s.spaces.find(x => x.name === a.data)?.status) : a.act === 'exit' && (s.exit.up || !s.exit.name); if (!over) return;
    held = null; if ($('#toast').classList.contains('stay')) $('#toast').classList.remove('up');
  }

  // ---- width ----
  $('#grip').onpointerdown = e => { const g = e.currentTarget; g.setPointerCapture(e.pointerId); g.onpointermove = m => act('width', m.clientX); g.onpointerup = () => { g.onpointermove = g.onpointerup = null; }; };
  $('#grip').ondblclick = () => act('width', 248);

  // ---- buttons ----
  for (const [id, name] of [['#hide', 'side'], ['#copylink', 'link'], ['#more', 'dots'], ['#ai', 'plug'], ['#rack', 'rack'], ['#add', 'plus']]) $(id).append(icon(name));
  for (const [id, pic, label, keys, run] of KIT) $('#kit').append(h('button', { class: 'icon', 'data-kit': id, title: keys ? `${label}  ${keys}` : label, 'aria-label': label, onclick: run }, icon(pic), h('span', { class: 'count' })));
  $('#new').append(icon('plus'), h('span', { class: 'name' }, 'New tab'), h('kbd', {}, '⌘T')); $('#new').onclick = () => openCommand({ fresh: true });
  $('#extra').onclick = () => act('extra');
  $('#hide').onclick = () => act('side');
  $('#back').onclick = () => act('back'); $('#forward').onclick = () => act('forward'); $('#reload').onclick = () => act(document.body.classList.contains('loading-page') ? 'stop' : 'reload');
  $('#address').onclick = () => { const t = s.tabs.find(t => t.id === s.active); openCommand({ fresh: !t, text: t?.url ?? '' }); };
  $('#copylink').onclick = () => act('copyLink'); $('#more').onclick = () => act('spaceMenu', s.space); $('#spacename').onclick = () => look.hidden ? openLook() : shutLook(); $('#spacename').oncontextmenu = e => { e.preventDefault(); act('spaceMenu', s.space); };
  $('#clear').onclick = () => act('clearToday'); $('#ai').onclick = () => openTools(); $('#rack').onclick = () => openServers(); $('#add').onclick = add;

  // An add-on, if one is installed. It belongs to a connected server.
  let named = '';
  function drawExtra() {
    const e = $('#extra'), x = s.extra; e.hidden = !x || s.here.local || s.here.status !== 'up'; if (!x) return;
    if (named !== x.name) { named = x.name; e.replaceChildren(icon('extra'), h('span', { class: 'name' }, x.name), h('kbd', {}, x.hint ?? '')); e.title = `${x.name}  ${x.hint ?? ''}`.trim(); e.setAttribute('aria-label', x.name); }
    e.classList.toggle('on', x.on); e.setAttribute('aria-pressed', String(x.on));
  }
  function draw(next) {
    s = next; const tab = s.tabs.find(t => t.id === s.active), changed = shownSpace !== null && shownSpace !== s.space, folded = $('#hide').getAttribute('aria-expanded') !== String(s.side), play = changed ? slide() : null;
    if (folded) { shutLook(); const l = s.side ? 'Collapse sidebar' : 'Expand sidebar'; $('#hide').title = `${l}  ⌘S`; $('#hide').setAttribute('aria-label', l); $('#hide').setAttribute('aria-expanded', String(s.side)); }
    if (changed) { shutLook(); for (const e of rows.values()) e.remove(); rows.clear(); order = ''; }
    drawPill(tab); drawFavs(); drawHead(); drawTabs(); drawRunning(); drawExtra(); drawSpaces(); play?.();
    shownSpace = s.space;
    settle(); rise();
    $('#back').disabled = !tab?.back; $('#forward').disabled = !tab?.forward; const l = tab?.loading ? 'Stop' : 'Reload'; $('#reload').title = `${l}  ⌘R`; $('#reload').setAttribute('aria-label', l);
    for (const b of $('#kit').children) { const on = b.dataset.kit === 'pick' ? !!s.pick : b.dataset.kit === 'device' ? !!tab?.phone : s.dock.open && s.dock.pane === b.dataset.kit; b.classList.toggle('on', on); b.setAttribute('aria-pressed', String(on)); if (b.dataset.kit === 'notes') b.lastChild.textContent = s.notes || ''; }
    $('#ai').classList.toggle('busy', s.tools.length > 0); $('#ai').title = s.tools.length ? `AI tools, ${s.tools.map(t => t.name).join(', ')} connected` : 'AI tools';
  }
  return { draw, go, toast, openLook };
}
