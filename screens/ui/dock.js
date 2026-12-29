// The panel under or beside the page: developer tools, terminal, connections and comments.
// Developer tools and the terminal are views of their own that the main process lays over this pane. The other two are drawn here.
import { $, act, h, icon } from './dom.js';

const PANES = [['dev', 'code', 'Developer tools', '⌥⌘I'], ['term', 'port', 'Terminal', '⌃`'], ['net', 'swap', 'Connections', ''], ['notes', 'note', 'Comments', '']];

export function startDock({ panes }) {
  const box = $('#dock'), head = $('#dockhead'), pane = $('#dockpane'), pills = new Map();
  for (const [id, pic, name, keys] of PANES) { const b = h('button', { class: 'pill', role: 'tab', 'data-pane': id, title: keys ? `${name}  ${keys}` : name, onclick: () => act('pane', { name: id, stay: true }) }, icon(pic), h('span', { class: 'name' }, name), h('span', { class: 'count' })); pills.set(id, b); head.append(b); }
  const side = h('button', { class: 'icon', onclick: () => act('dockSide') }), more = h('button', { class: 'icon', title: 'New shell', 'aria-label': 'New shell', onclick: () => act('newShell') }, icon('plus'));
  const curl = h('button', { class: 'pill does-curl', title: 'Edit the request you clicked in the Network tab, then send it', onclick: () => act('curlDev') }, icon('send'), h('span', { class: 'name' }, 'Custom cURL'));
  // With a phone window open there are two pages to look into. This says which one, and switches.
  const which = h('div', { class: 'choice which', role: 'group', 'aria-label': 'Look inside' }, [['page', 'Page'], ['phone', 'Phone']].map(([id, name]) => h('button', { type: 'button', 'data-on': id, onclick: () => act('aim', id) }, name)));
  head.append(h('span', { class: 'gap' }), which, curl, more, side, h('button', { class: 'icon', title: 'Close  ⌘J', 'aria-label': 'Close the panel', onclick: () => act('dockShut') }, icon('close')));

  // Drag the empty part of its top edge, or the gap beside it, to make it larger or smaller.
  for (const g of [head, $('#dockgrip')]) {
    g.addEventListener('pointerdown', e => {
      if (e.button || e.target.closest('button')) return; const low = box.classList.contains('low'), from = low ? e.clientY : e.clientX, was = low ? box.offsetHeight : box.offsetWidth;
      g.setPointerCapture(e.pointerId); g.onpointermove = m => act('dockSize', was + from - (low ? m.clientY : m.clientX)); g.onpointerup = g.onpointercancel = () => { g.onpointermove = g.onpointerup = null; };
    });
  }

  let drawn = '';
  function draw(s) {
    const d = s.dock; box.hidden = !d.open; if (!d.open) { drawn = ''; pane.replaceChildren(); return; }
    box.classList.toggle('low', d.side === 'bottom');
    for (const [id, b] of pills) { b.classList.toggle('on', id === d.pane); b.setAttribute('aria-selected', String(id === d.pane)); }
    // Which machine a command would run on is always written out.
    pills.get('term').children[1].textContent = d.pane === 'term' ? `Terminal on ${s.here.local ? s.here.place : s.here.name}` : 'Terminal'; which.hidden = d.pane !== 'dev' || !d.phone; for (const b of which.children) b.setAttribute('aria-pressed', String(b.dataset.on === d.on)); which.lastChild.title = d.phone; curl.hidden = d.pane !== 'dev' || !d.live; more.hidden = d.pane !== 'term' || s.here.status !== 'up';
    pills.get('notes').lastChild.textContent = s.notes || '';
    if (side.dataset.at !== d.side) { side.dataset.at = d.side; const l = d.side === 'bottom' ? 'Move to the right' : 'Move to the bottom'; side.title = l; side.setAttribute('aria-label', l); side.replaceChildren(icon(d.side === 'bottom' ? 'beside' : 'below')); }
    const own = panes[d.pane]; if (own) { if (drawn !== d.pane) { pane.replaceChildren(); drawn = d.pane; } own(pane, s); return; }
    const word = d.live ? '' : d.pane === 'dev' ? (s.tabs.some(t => t.id === s.active && !t.error) ? 'Opening the developer tools…' : 'Open a page to look inside it.') : 'Starting the terminal…';
    if (drawn !== word || !word) { drawn = word; pane.replaceChildren(word ? h('p', { class: 'none' }, word) : ''); }
  }
  return { draw };
}
