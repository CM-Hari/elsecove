// What fills the page area when no page is open: the start page of a space, and pages that did not load.
// The start page shows how the machine is doing, and then the places to go: its servers, its running apps and your recent pages.
import { NAME } from './brand.mjs';
import { $, act, ago, badge, calm, face, h, icon } from './dom.js';
import { startMachine } from './machine.js';

const FEW = 4, PORTS = 8; // servers and other open ports listed here. The Servers window has every server, and a button shows every port

export function startHome({ openCommand, openServers, openTools, go, state }) {
  const page = $('#page'), machine = startMachine();
  let drawn = '', scene = '', data = null, turn = 0, every = false;

  async function draw() {
    const s = state(), tab = s.tabs.find(t => t.id === s.active), kind = tab?.error ? 'error' : tab || s.extra?.on ? 'page' : 'start';
    const next = kind === 'page' ? 'page' : `${kind}|${s.space}|${kind === 'error' ? tab.id : s.here.status}`;
    const key = kind === 'page' ? next : JSON.stringify([next, tab?.error, kind !== 'error' && [s.homeRev, s.here, s.spaces, s.engine]]);
    if (key === drawn) return; drawn = key;
    const mine = ++turn, first = next !== scene; scene = next;
    if (kind === 'page') { page.replaceChildren(); return; }
    if (kind === 'error') { page.replaceChildren(problem(tab)); return; }
    if (first && data?.space !== s.space) { data = null; every = false; }
    const got = await act('startPage'); if (mine !== turn) return; data = { ...got, space: s.space };
    // The page is drawn again whenever something changes, so where you were on it is put back: the scroll, the open list, the focus and what you were typing.
    const top = first ? 0 : page.scrollTop, held = page.contains(document.activeElement) && document.activeElement.dataset?.key, caret = held === 'first server' && [typed.selectionStart, typed.selectionEnd];
    page.replaceChildren(start(state()));
    page.scrollTop = top; if (held) page.querySelector(`[data-key="${CSS.escape(held)}"]`)?.focus(); if (caret) typed.setSelectionRange(...caret);
    if (first && !calm()) page.firstElementChild.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 140, easing: 'ease-out' });
  }

  // ---- a page that did not open ----
  const problem = tab => h('div', { class: 'middle' }, h('span', { class: 'big' }, icon(tab.local ? 'port' : 'globe')), h('h1', {}, 'This page did not open'), h('p', { class: 'lead' }, tab.error.text), h('div', { class: 'row' }, h('button', { class: 'yes', onclick: () => act('reload') }, 'Try again'), h('button', { class: 'no', onclick: () => act('home') }, 'Go to the start page')));

  // ---- the start page ----
  function start(s) {
    const x = s.here, me = s.spaces.find(p => p.name === s.space), up = x.status === 'up';
    return h('div', { class: 'wide' },
      h('header', { class: 'hero' }, badge(me), h('h1', {}, x.label), up && h('p', { class: 'about' }, about(x)), h('span', { class: 'gap' }), up && !x.local && h('button', { class: 'no', 'data-key': 'disconnect', onclick: () => act('disconnect', x.name) }, 'Disconnect')),
      up ? [seek(s), busy(x)] : away(x),
      up && (x.local ? h('div', { class: 'split' }, h('div', {}, data.servers.length ? servers() : firstRun()), running(x)) : s.extra?.start ? h('div', { class: 'split' }, running(x), extra(s.extra)) : running(x)), recents());
  }
  // Without readings there is nothing to show, and that is so on servers that are not Linux. Until that is known, its place is kept.
  const busy = x => { if (x.apps && !x.health && !data.machine.beats.length) return false; machine.show(data.machine, x.health); return machine.el; };
  const span = t => (t >= 172800 ? `${Math.floor(t / 86400)} days` : t >= 7200 ? `${Math.floor(t / 3600)} h` : `${Math.max(1, Math.floor(t / 60))} min`);
  const about = x => x.health ? `${x.health.os || (x.local ? 'Running' : 'Connected')}, up ${span(x.health.up)}` : x.local ? '' : 'Connected over SSH';
  const seek = s => h('button', { class: 'seek', 'data-key': 'seek', onclick: () => openCommand({ fresh: true }) }, icon('search'), h('span', {}, `Search ${s.engine.name} or enter an address`), h('em', { class: 'route', title: s.here.route.hint }, s.here.route.text), h('kbd', {}, '⌘T'));
  // One line that leads somewhere else: what it is, what you find there, and its keys.
  const way = (cls, pic, name, more, keys, run) => h('button', { class: `way-in ${cls}`, 'data-key': cls, title: keys ? `${name}  ${keys}` : false, onclick: run }, icon(pic), h('span', { class: 'name' }, name), h('span', { class: 'more' }, more), keys ? h('kbd', {}, keys) : icon('right'));
  // An add-on, if one is installed, and what people reach for first in it.
  const extra = x => section('extra', x.name, 0, h('button', { class: 'no door', 'data-key': 'door', title: `Open ${x.name}  ${x.hint ?? ''}`.trim(), onclick: () => act('extra') }, 'Open'), h('div', { class: 'launch' }, x.start.map(({ id, name, picture }) => h('button', { 'data-key': `extra ${id}`, onclick: () => act('extra', id) }, h('img', { src: picture, alt: '' }), name))));

  // A server that is not connected, or not yet.
  const words = x => ({ connecting: 'Connecting over SSH…', down: 'The connection dropped. Reconnecting…' }[x.status] ?? (x.error || 'Connect to open its localhost and browse the web through it'));
  const away = x => {
    const busy = /connecting|down/.test(x.status), v = data.mine, waiting = state().tabs.filter(t => t.space === x.name && t.kind !== 'fav').length, fact = (name, value) => h('div', { class: 'meter' }, h('span', {}, name), h('b', {}, value));
    return h('section', { class: 'vitals away' },
      h('div', { class: 'load' }, h('div', { role: 'status' }, v?.at && h('p', { class: 'at' }, v.at), h('p', { class: x.error && x.status !== 'connecting' ? 'bad' : 'soft' }, words(x))),
        busy ? h('button', { class: 'no', 'data-key': 'connect', onclick: () => act('disconnect', x.name) }, 'Cancel') : h('button', { class: 'yes', 'data-key': 'connect', onclick: () => act('connect', x.name) }, x.error ? 'Try again' : 'Connect')),
      h('div', { class: 'meters' }, fact('Last used', v?.last ? ago(v.last) : 'never'), v && fact('Listed in', v.listed ? 'SSH config' : NAME), waiting > 0 && fact('Tabs waiting', waiting)));
  };

  const line = (cls, props, lead, name, under, ...more) => h('button', { class: `two ${cls}`, ...props }, lead, h('div', {}, h('div', { class: 'name' }, name), h('div', { class: 'sub' }, under)), ...more), offer = word => h('span', { class: 'do', 'aria-hidden': 'true' }, word); // two lines, and at the end what a click does
  const section = (cls, name, n, tool, ...rows) => h('section', { class: `table ${cls}` }, h('div', { class: 'title' }, h('h2', {}, name), n ? h('span', { class: 'n' }, n) : '', h('span', { class: 'gap' }), tool), ...rows);
  // Your servers, on this computer's page only. One click connects, and you stay here until the server answers.
  const says = v => ({ up: ['', 'Open'], connecting: ['Connecting…', ''], down: ['Reconnecting…', ''], failed: [v.error ? '' : 'Did not connect', 'Try again'] }[v.status] ?? [v.last ? ago(v.last) : 'never used', 'Connect']);
  // A disk that is nearly full matters more than the load, and there is room for one of them.
  const figures = v => h('span', { class: 'figs' }, v.disk >= 90 ? h('span', { class: 'bad' }, 'Disk ', h('b', {}, `${v.disk}%`)) : v.load != null && h('span', { class: 'less' }, 'Load ', h('b', {}, `${v.load}%`)), v.memory != null && h('span', { class: 'less' }, 'Memory ', h('b', {}, `${v.memory}%`)), v.apps != null && h('span', {}, h('b', {}, v.apps), v.apps === 1 ? ' app' : ' apps'), v.load == null && v.apps == null && 'Connected');
  const servers = () => section('servers', 'Servers', data.servers.length, data.servers.length > FEW && h('button', { class: 'no', 'data-key': 'all servers', onclick: () => openServers() }, 'Show all'),
    data.servers.slice(0, FEW).map(v => { const [is, does] = says(v), bad = v.status === 'failed' && v.error; return line(`stop ${v.status}`, { 'data-key': `server ${v.name}`, title: bad || v.at, onclick: () => v.status === 'up' ? go(v.name) : openServers(v.name) }, badge(v), v.name, bad ? h('span', { class: 'bad' }, bad) : v.at,
      v.status === 'up' ? figures(v) : h('span', { class: 'when' }, is), does ? offer(does) : h('span')); }),
    h('button', { class: 'two plus', 'data-key': 'add server', onclick: () => openServers() }, icon('plus'), h('span', {}, 'Add a server'), h('kbd', {}, '⌘K')));

  // Before the first server the same table has one row, and it is ready to be filled in.
  const typed = h('input', { type: 'text', 'data-key': 'first server', placeholder: 'user@host', 'aria-label': 'Server to connect to, as user@host', spellcheck: 'false', autocomplete: 'off', autocapitalize: 'off' });
  const firstRun = () => [section('servers', 'Servers', 0, '',
    h('form', { class: 'ask', onsubmit: e => { e.preventDefault(); const name = typed.value.trim(); if (name) openServers(name); else typed.focus(); } }, h('span', { class: 'mark off' }), typed, h('button', { class: 'yes' }, 'Connect')),
    h('p', { class: 'foot' }, 'Its localhost opens here over your own SSH login, with no port forwarding. Servers in your SSH config are listed by themselves.')),
  way('tool', 'plug', 'Connect an AI tool', 'For Claude Code, Codex or Cursor', '', () => openTools())];

  const held = n => (n >= 1e9 ? `${(n / 1e9).toFixed(1)} GB` : `${Math.max(1, Math.round(n / 1e6))} MB`);
  const detail = a => [a.folder && a.name, a.memory != null && held(a.memory), a.since != null && `up ${span((Date.now() - a.since) / 1000)}`].filter(Boolean).join(', ') || 'Open it';
  function running(x) {
    const apps = (x.apps ?? []).filter(a => a.likely), rest = (x.apps ?? []).filter(a => !a.likely), where = x.local ? 'this computer' : x.name, name = `Running on ${where}`;
    if (!x.apps && x.appsError) return section('running', name, 0, '', h('p', { class: 'foot bad' }, x.appsError));
    return section('running', name, apps.length, '',
      !x.apps ? h('div', { 'aria-busy': 'true', 'aria-label': 'Looking for running apps' }, [0, 1, 2].map(() => h('div', { class: 'two ghost-row' }, h('i'), h('i')))) :
      apps.length ? apps.map(a => line('app-row', { 'data-key': `port ${a.port}`, title: a.path, onclick: () => act('openPort', a.port) }, h('span', { class: 'port' }, a.port), a.folder || a.name, detail(a), icon('right'))) :
      h('p', { class: 'foot' }, `Nothing yet. Start a dev server on ${where}, for example with `, h('code', {}, 'npm run dev'), ', and it shows up here.'),
      rest.length > 0 && h('div', { class: 'others' }, h('h3', {}, 'Other open ports'), h('div', { class: 'ports' }, rest.slice(0, every ? undefined : PORTS).map(a => h('button', { 'data-key': `port ${a.port}`, title: a.name || 'Unknown program', onclick: () => act('openPort', a.port) }, a.port, a.name && h('small', {}, a.name))),
        rest.length > PORTS && !every && h('button', { class: 'rest', 'data-key': 'every port', onclick: () => { every = true; page.querySelector('.running').replaceWith(running(state().here)); page.querySelector(`[data-key="port ${rest[PORTS].port}"]`)?.focus(); } }, `${rest.length - PORTS} more`))));
  }

  const recents = () => data.recent.length > 0 && section('recents', 'Recent pages', 0, '', h('div', { class: 'tiles' }, data.recent.map(p => h('button', { class: 'tile', 'data-key': `page ${p.url}`, title: p.url, onclick: () => act('openUrl', p.url) },
    h('span', { class: 'pic' }, face({ icon: p.icon, site: p.shown.replace(/^www\./, ''), local: /^localhost/.test(p.shown) })), h('div', {}, h('div', { class: 'name' }, p.title || p.shown), h('div', { class: 'sub' }, h('span', {}, p.shown.split('/')[0].replace(/^www\./, '')), h('span', { class: 'when' }, ago(p.at))))))));

  // Typing anywhere on the start page searches.
  document.addEventListener('keydown', e => { if (e.key.length === 1 && e.key !== ' ' && !e.metaKey && !e.ctrlKey && !e.altKey && !/INPUT|TEXTAREA|SELECT/.test(document.activeElement?.tagName) && page.querySelector('.seek') && $('#command').hidden && !document.querySelector('dialog[open]')) { e.preventDefault(); openCommand({ fresh: true, text: e.key, select: false }); } });
  return { draw, pulse: r => { if (machine.el.isConnected) machine.add(r); else if (page.querySelector('.seek')) { drawn = ''; draw(); } } }; // the first reading of a server can come after its page was drawn
}
