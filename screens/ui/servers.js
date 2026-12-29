// The Servers window: every server you know, and the only place that adds a new one.
// You stay on the page you were on until a server answers, and a server that does not answer says why in its own row.
import { $, act, ago, badge, h, hint, icon } from './dom.js';

const looksLikeOne = t => /^(?:[\w.+-]+@)?(?:[a-z0-9_](?:[\w.-]*[a-z0-9_])?|\[[0-9a-f:]+\])(?::\d{1,5})?$/i.test(t);

export function startServers({ go, toast, before, here }) {
  const box = $('#servers'), wrong = h('p', { class: 'wrong', role: 'alert' }), list = h('div', { class: 'racks' });
  const field = h('input', { type: 'text', placeholder: 'Find a server, or type user@host', spellcheck: 'false', autocomplete: 'off', autocapitalize: 'off', 'aria-label': 'Find a server, or type user@host' });
  let all = [], drawn = '', turn = 0, waiting = new Set(), problems = new Map();

  box.append(h('header', {}, h('label', { class: 'finder' }, icon('search'), field), h('button', { class: 'icon', 'aria-label': 'Close', title: 'Close', onclick: () => shut() }, icon('close'))), wrong, list,
    h('footer', {}, hint(['↵'], 'Open'), hint(['↑', '↓'], 'Move'), hint(['esc'], 'Close'), h('span', { class: 'gap' }), h('span', {}, 'Uses your SSH keys. Nothing is installed on the server.')));

  async function connect(name) {
    wrong.textContent = ''; problems.delete(name); waiting.add(name); show();
    const { failed: why } = await act('join', name); waiting.delete(name);
    if (why) { if (all.some(x => x.name === name)) problems.set(name, why); else wrong.textContent = why; }
    else if (why === undefined && box.open) { shut({ stay: true }); act('raise', false); go(name); return; }
    else if (why === undefined) toast(here().name === name ? { text: `Connected to ${name}` } : { text: `Connected to ${name}. You are still on ${here().label}.`, action: { label: 'Open', act: 'space', data: name }, stay: true }); // or you would go on here and take it for the server
    draw();
  }
  const enter = x => { if (x.status === 'up') { shut({ stay: true }); act('raise', false); go(x.name); } else if (!busy(x)) connect(x.name); };
  const busy = x => waiting.has(x.name) || x.status === 'connecting' || x.status === 'down';

  function row(x) {
    const on = busy(x), why = on || x.status === 'up' ? '' : problems.get(x.name) ?? (x.status === 'failed' ? x.error : '');
    const says = x.status === 'down' ? 'Reconnecting' : on ? 'Connecting' : x.status === 'up' ? 'Connected' : x.last ? ago(x.last) : '';
    return h('div', { class: `rack ${on ? 'busy' : why ? 'failed' : x.status}`, 'data-name': x.name },
      h('button', { class: 'open', 'aria-label': `${x.status === 'up' ? 'Open' : 'Connect to'} ${x.name}`, onclick: () => enter(x) },
        badge({ ...x, status: on ? 'connecting' : x.status }), h('span', { class: 'name' }, x.name), h('span', { class: 'mono' }, x.at), h('span', { class: 'says' }, says), why && h('span', { class: 'why' }, why)),
      on ? h('button', { class: 'no', onclick: () => act('disconnect', x.name) }, 'Cancel') : x.status === 'up' ? h('button', { class: 'no', onclick: () => act('disconnect', x.name) }, 'Disconnect') : h('button', { class: 'no', tabindex: -1, 'aria-hidden': 'true', onclick: () => enter(x) }, why ? 'Try again' : 'Connect'));
  }

  function show() {
    const text = field.value.trim(), low = text.toLowerCase(), hits = all.filter(x => !low || `${x.name} ${x.at}`.toLowerCase().includes(low));
    const fresh = text && looksLikeOne(text) && !all.some(x => x.name.toLowerCase() === low) && (/[@.:]/.test(text) || !hits.length);
    const stamp = JSON.stringify([hits, text, fresh, [...waiting], [...problems]]); if (stamp === drawn) return; drawn = stamp;
    const was = document.activeElement?.closest?.('.rack')?.dataset.name, top = list.scrollTop;
    const group = (title, xs) => xs.length ? h('section', {}, h('h3', {}, title), xs.map(row)) : '';
    list.replaceChildren(...[
      fresh ? h('section', {}, h('div', { class: 'rack new' }, h('button', { class: 'open', onclick: () => connect(text) }, icon('plus'), h('span', { class: 'name' }, `Connect to ${text}`), h('span', { class: 'says' }, 'New server')))) : '',
      group('Yours', hits.filter(x => x.mine)), group('From your SSH config', hits.filter(x => !x.mine)),
      !hits.length && !fresh ? h('p', { class: 'none' }, text ? `No server matches “${text}”. To add one, type it as user@host.` : 'No servers yet. Type one above as user@host, the same as you would after ssh.') : '',
    ].filter(Boolean));
    list.classList.toggle('aimed', !!text); list.scrollTop = top; if (was) list.querySelector(`[data-name="${CSS.escape(was)}"] .open`)?.focus();
  }
  async function draw() { if (!box.open) return; const mine = ++turn, got = await act('serverList'); if (mine !== turn || !box.open) return; all = got; show(); }

  // With a name it connects at once: to a server you know, or to one you have just typed somewhere else.
  async function open(name) {
    if (!box.open) { before(); act('raise', 'focus'); field.value = ''; wrong.textContent = ''; drawn = ''; box.showModal(); field.focus(); await draw(); }
    if (typeof name !== 'string') return; const x = all.find(x => x.name === name); if (x) return enter(x);
    field.value = name; show(); connect(name);
  }
  function shut({ stay } = {}) { if (!box.open) return; box.close(); turn++; if (!stay) act('raise', false); }

  field.oninput = () => { wrong.textContent = ''; show(); };
  box.addEventListener('keydown', e => {
    const stops = [field, ...list.querySelectorAll('.open')], at = stops.indexOf(document.activeElement);
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); stops[(Math.max(0, at) + (e.key === 'ArrowDown' ? 1 : -1) + stops.length) % stops.length].focus(); }
    else if (e.key === 'Enter' && document.activeElement === field && !e.isComposing) { e.preventDefault(); if (field.value.trim() && stops[1]) stops[1].click(); }
    else if (e.key.length === 1 && !e.metaKey && !e.ctrlKey && !e.altKey && e.key !== ' ' && document.activeElement !== field) field.focus();
  });
  box.addEventListener('cancel', e => { e.preventDefault(); shut(); });
  box.addEventListener('mousedown', e => { if (e.target === box) shut(); }); // the area around the window
  return { open, shut, draw, isOpen: () => box.open };
}
