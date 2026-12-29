// The command bar: one place to search the web, open an address or port, switch tabs and run commands.
// It opens and closes without animation on purpose. It is used all day from the keyboard, where motion only feels like waiting.
import { $, act, face, h, icon } from './dom.js';

const plain = u => u.replace(/^https?:\/\/(www\.)?/, '').replace(/\/$/, '');

const GROUPS = { tab: 'Tabs', app: 'Running', guess: 'Suggestions', page: 'Recent pages', command: 'Commands' }; // the best match comes first and needs no heading

export function startCommand({ state, openServers, openTools }) {
  const veil = $('#command'), box = $('#box'), field = $('#query'), hits = $('#hits');
  let fresh = true, found = null, guesses = [], at = 0, rows = [], lines = [], turn = 0, later, trouble = ''; // trouble: why what you asked for could not be done
  $('#glass').append(icon('search'));

  const COMMANDS = () => {
    const s = state(), tab = s.tabs.find(t => t.id === s.active);
    return [
      ['side', s.side ? 'Collapse the sidebar' : 'Expand the sidebar', '⌘S', 'side', undefined, 'hide show'],
      ['rack', 'Connect to a server', '⌘K', 'servers', undefined, 'ssh add host space'],
      ['plug', 'Connect an AI tool', '', 'tools', undefined, 'mcp claude codex cursor assistant'],
      ['plus', 'New space', '⌘N', 'newSpace', undefined, 'add create'],
      ...s.spaces.filter(x => x.name !== s.space).map(x => ['tab', `Go to ${x.label}`, '', 'space', x.name, 'space server switch']),
      s.here.local && ['globe', 'Open websites from this computer or a server', '', 'exitMenu', undefined, 'exit way out route through proxy vpn ip address location origin leave mac'],
      ['home', `Start page of ${s.here.label}`, '⇧⌘H', 'home', undefined, 'apps running home'],
      tab && ['pin', tab.kind === 'pin' ? 'Unpin this tab' : 'Pin this tab', '⌘D', 'pin', tab.id],
      tab && ['link', 'Copy link', '⇧⌘C', 'copyLink', undefined, 'url address'],
      tab && ['search', 'Find in page', '⌘F', 'findOpen'],
      ['pick', 'Select UI', '⌥⌘C', 'pick', null, 'comment element pick annotate change style feedback'],
      ['code', 'Developer tools', '⌥⌘I', 'pane', { name: 'dev' }, 'inspect console network elements debug'],
      ['port', 'Terminal', '⌃`', 'pane', { name: 'term' }, 'shell command line console bash zsh ssh'],
      ['swap', 'Connections', '', 'pane', { name: 'net' }, 'traffic inbound outbound network ports'],
      ['note', 'Comments', '', 'pane', { name: 'notes' }, 'notes feedback select ui'],
      ['back', 'Reopen closed tab', '⇧⌘T', 'reopen', undefined, 'undo restore'],
      ['broom', 'Clear tabs', '', 'clearToday', undefined, 'close all'],
    ].filter(Boolean).map(([i, title, keys, name, data, more = '']) => ({ kind: 'command', pic: icon(i), title, keys, run: () => name === 'servers' ? openServers() : name === 'tools' ? openTools() : act(name, data), words: `${title} ${more}`.toLowerCase() }));
  };

  function build() {
    const text = field.value.trim(), words = text.toLowerCase().split(/\s+/).filter(Boolean), out = [], go = t => act('go', { text: t, fresh });
    if (!found) return out;
    const { first } = found;
    if (first) out.push({ kind: 'first', pic: icon(first.search ? 'search' : 'globe'), title: first.search ? first.text : first.url, side: first.search ? `Search ${found.engine}` : 'Open', run: () => go(first.text) });
    for (const t of found.tabs) out.push({ kind: 'tab', pic: face({ icon: t.icon, site: t.site, local: /^localhost/.test(t.site) }), title: t.title, more: t.space ?? plain(t.site), side: 'Switch to tab', run: () => act('selectTab', t.id) });
    for (const a of found.apps) out.push({ kind: 'app', pic: face({ local: true }), title: a.title, more: `localhost:${a.port}`, run: () => act('openPort', a.port) });
    for (const g of guesses) if (g.toLowerCase() !== text.toLowerCase()) out.push({ kind: 'guess', pic: icon('search'), title: g, run: () => go(g) });
    for (const p of found.pages) out.push({ kind: 'page', pic: face({ icon: p.icon, site: p.site, local: /^localhost/.test(p.site) }), title: p.title, more: plain(p.site), run: () => go(p.url) });
    const all = COMMANDS(); out.push(...(words.length ? all.filter(c => words.every(w => c.words.includes(w))).slice(0, 3) : all.slice(0, Math.max(2, 7 - out.length))));
    return out;
  }
  function draw() {
    rows = build(); at = Math.min(at, Math.max(0, rows.length - 1));
    lines = rows.map((r, i) => h('div', { class: `hit ${r.kind}${i === at ? ' on' : ''}`, id: `hit${i}`, role: 'option', 'aria-selected': String(i === at), onmousemove: () => { if (at !== i) { at = i; mark(); } }, onclick: () => pick(i) },
      h('span', { class: 'pic' }, r.pic), h('span', { class: 'what' }, r.title), r.more ? h('span', { class: 'more' }, r.more) : '', h('span', { class: 'gap' }), r.keys ? h('kbd', {}, r.keys) : r.side ? h('span', { class: 'aside' }, r.side) : ''));
    const parts = []; rows.forEach((r, i) => { let p = parts.at(-1); if (p?.kind !== r.kind) parts.push(p = { kind: r.kind, lines: [] }); p.lines.push(lines[i]); });
    hits.replaceChildren(trouble && h('p', { class: 'wrong', role: 'alert' }, trouble), ...parts.map(p => { const name = GROUPS[p.kind]; return h('div', { role: 'group', 'aria-label': name }, name && h('p', { class: 'kind', 'aria-hidden': 'true' }, name), p.lines); }));
    mark();
  }
  function mark() { lines.forEach((e, i) => { e.classList.toggle('on', i === at); e.setAttribute('aria-selected', String(i === at)); }); field.setAttribute('aria-activedescendant', rows.length ? `hit${at}` : ''); if (at === 0) hits.scrollTop = 0; else lines[at]?.scrollIntoView({ block: 'nearest' }); }

  async function look() {
    const mine = ++turn, text = field.value; at = 0; clearTimeout(later);
    const typed = text.trim(); guesses = typed ? guesses.filter(g => g.toLowerCase().startsWith(typed.toLowerCase())) : [];
    const r = await act('look', text); if (mine !== turn) return; found = r; draw();
    if (r.first?.search) later = setTimeout(async () => { const g = await act('guess', text); if (mine === turn && g.length) { guesses = g; const kept = rows[at]; draw(); const i = rows.findIndex(x => x.kind === kept?.kind && x.title === kept?.title); if (i >= 0) { at = i; mark(); } } }, 90);
  }

  function open(o = {}) {
    fresh = o.fresh ?? true; trouble = o.trouble ?? ''; field.value = o.text ?? ''; field.placeholder = `Search ${state()?.engine.name ?? 'the web'} or enter an address`; guesses = []; found = null; rows = []; lines = []; hits.replaceChildren();
    // On the start page it opens over the search field there with the text in the same place, so the field seems to unfold. Elsewhere it sits near the top of the page.
    const from = $('#page .seek')?.getBoundingClientRect(), frame = $('#frame').getBoundingClientRect(), w = Math.min(640, innerWidth - 32), live = from && from.width > 320 && from.top > 0;
    const width = live ? from.width + 8 : w, left = live ? from.left - 4 : Math.max(16, frame.left + (frame.width - w) / 2);
    box.style.width = width + 'px'; box.style.left = Math.min(left, innerWidth - width - 16) + 'px'; box.style.top = (live ? from.top - 4 : Math.round(innerHeight * .16)) + 'px';
    veil.hidden = false; document.body.classList.add('commanding'); field.focus(); if (o.select !== false) field.select(); look();
  }
  function shut({ stay } = {}) { if (veil.hidden) return; veil.hidden = true; document.body.classList.remove('commanding'); clearTimeout(later); turn++; if (!stay) act('raise', false); }
  async function pick(i) {
    const r = rows[i]; if (!r) return; shut(); const wrong = await r.run();
    if (typeof wrong === 'string' && r.kind === 'first') { act('raise', 'focus'); open({ fresh, text: field.value, select: false, trouble: wrong }); }
  }

  field.oninput = () => { trouble = ''; look(); };
  field.onkeydown = e => {
    if (e.isComposing) return;
    const by = e.key === 'ArrowDown' || (e.ctrlKey && e.key === 'n') || (e.key === 'Tab' && !e.shiftKey) ? 1 : e.key === 'ArrowUp' || (e.ctrlKey && e.key === 'p') || e.key === 'Tab' ? -1 : 0;
    if (by) { e.preventDefault(); if (rows.length) { at = (at + by + rows.length) % rows.length; mark(); } }
    else if (e.key === 'Enter') { e.preventDefault(); const text = field.value; if (at === 0 && found?.first && found.first.text !== text.trim()) { shut(); act('go', { text, fresh }); } else if (rows.length) pick(at); else if (text.trim()) { shut(); act('go', { text, fresh }); } }
    else if (e.key === 'Escape') { e.preventDefault(); shut(); }
  };
  veil.onmousedown = e => { if (e.target === veil) shut(); };
  return { open: o => { act('raise', 'focus'); open(o); }, opened: open, shut, isOpen: () => !veil.hidden };
}
