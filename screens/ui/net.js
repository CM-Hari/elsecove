// The Connections pane: every request your pages make, and what the machine itself has open, in both directions.
import { NAME } from './brand.mjs';
import { startCurl } from './curl.js';
import { act, h, size, time } from './dom.js';
import { answerView, code } from './answer.js';

const KIND = { mainFrame: 'page', subFrame: 'frame', stylesheet: 'style', xhr: 'fetch', webSocket: 'socket', cspReport: 'report' };

export const LOST = { file: `It carried a file. ${NAME} cannot send files again.`, binary: 'It is not text, so it cannot be shown or edited here', large: 'It is larger than 5 MB, so it was not kept', old: 'It is no longer kept, to save memory', unseen: 'The page sent it in a form that cannot be shown here' };
const LESS = 'The page itself told this, not the connection, so cookies and some headers are missing.', SEALED = 'This connection is encrypted. Only where it goes, how much came back and how long it took can be seen.';

export function startNet() {
  let root = null, run = 0, rev = -1, list = [], machine, seek = '', only = false, calls = false, chosen = 0, space = '', status = ''; const rows = new Map(); let say, body, empty, sides, resume; const full = new Map(), curl = startCurl({ back: () => act('ready') }); // full: what is inside the requests you opened

  const toggle = (label, title, on, flip) => h('button', { class: 'toggle', 'aria-pressed': String(on), title, onclick: e => { e.currentTarget.setAttribute('aria-pressed', String(flip())); draw(); } }, label);
  function build(box, s) {
    rows.clear(); full.clear(); rev = -1; list = []; machine = undefined; chosen = 0; say = h('p', { class: 'totals' }); body = h('div', { class: 'reqs', role: 'list', 'aria-label': 'Requests, newest first' }); empty = h('p', { class: 'none' }); sides = h('div', { class: 'machine' });
    root = h('div', { class: 'net' }, h('section', {}, h('div', { class: 'panebar' }, h('input', { type: 'text', value: seek, placeholder: 'Filter by URL or status', 'aria-label': 'Filter by URL or status', spellcheck: false, oninput: e => { seek = e.target.value; draw(); } }), toggle('Failed', 'Only requests that failed or were stopped', only, () => (only = !only)), toggle('API only', 'Hide pages, scripts, styles and pictures', calls, () => (calls = !calls)), h('span', { class: 'gap' }), resume = h('button', { class: 'no', hidden: !curl.has(s.space), onclick: () => { curl.show(); act('ready'); } }, 'Back to your cURL'), h('button', { class: 'no', title: 'Write a request from scratch', onclick: () => act('curlNew') }, 'New cURL'), h('button', { class: 'no', onclick: async () => { await act('netClear'); list = []; draw(); } }, 'Clear')),
      h('div', { class: 'well' }, h('div', { class: 'cols', 'aria-hidden': 'true' }, ['Status', 'Method', 'URL', 'Type', 'Size', 'Time'].map((n, i) => h('span', { class: ['code', 'how', 'name', 'kind', 'num size', 'num'][i] }, n))), body, empty), say), sides);
    sides.append(h('p', { class: 'none' }, `Reading the connections of ${s.here.place}…`)); box.replaceChildren(root); draw(); const mine = ++run;
    // Two rounds of their own, so that a server that takes its time never holds up your own requests. Both look only while you do.
    const every = (ms, f) => { const tick = async () => { if (mine !== run || !root.isConnected) return; if (!document.hidden) try { await f(); } catch {} setTimeout(tick, ms); }; tick(); };
    every(1000, async () => { const d = await act('net', { rev }); if (mine === run && d.list) { list = d.list; rev = d.rev; draw(); } });
    every(4000, async () => { const d = await act('net', { machine: true }); if (mine === run && d.machine !== undefined) { machine = d.machine; drawMachine(s); } });
  }

  const failed = r => !!(r.error || r.status >= 400);
  function draw() {
    const q = seek.trim().toLowerCase(), shown = list.filter(r => (!calls || r.type === 'xhr' || r.mine) && (!only || failed(r)) && (!q || `${r.method} ${r.url} ${r.status} ${KIND[r.type] ?? r.type}`.toLowerCase().includes(q))).reverse(), keep = new Set(shown.map(r => r.id));
    const bad = shown.filter(failed).length, bytes = shown.reduce((n, r) => n + (r.cached ? 0 : r.size || 0), 0), n = x => (x === 1 ? '1 request' : `${x} requests`);
    say.replaceChildren(...[h('span', {}, shown.length === list.length ? n(list.length) : `${shown.length} of ${n(list.length)}`), bad > 0 && h('span', { class: 'bad' }, `${bad} failed`), bytes > 0 && h('span', {}, size(bytes))].filter(Boolean));
    empty.hidden = shown.length > 0; empty.textContent = list.length ? 'No request matches this filter' : 'Requests from your pages appear here as they happen';
    for (const [id, r] of rows) if (!keep.has(id)) { r.el.remove(); rows.delete(id); }
    shown.forEach((r, i) => {
      const stamp = JSON.stringify([r.status, r.error, r.ms, r.got, r.id === chosen]); let e = rows.get(r.id);
      if (!e || e.stamp !== stamp) { const el = line(r); e?.el.replaceWith(el); e = { el, stamp }; rows.set(r.id, e); }
      if (body.children[i] !== e.el) body.insertBefore(e.el, body.children[i] ?? null);
    });
  }
  const table = pairs => h('dl', {}, pairs.filter(([, v]) => v).map(([k, v]) => [h('dt', {}, k), h('dd', {}, v)]));
  function line(r) {
    const bad = failed(r), on = r.id === chosen, u = r.shown, from = u.indexOf('://'), cut = u.indexOf('/', from < 0 ? 0 : from + 3), host = cut < 0 ? u.length : cut;
    return h('div', { class: `req${bad ? ' bad' : ''}${on ? ' on' : ''}`, role: 'listitem' }, h('button', { class: 'cols', 'aria-expanded': String(on), title: `${r.method} ${r.url}`, onclick: () => { chosen = on ? 0 : r.id; draw(); } }, h('span', { class: 'code' }, r.error ? (r.why ? 'stopped' : 'failed') : r.status || ''), h('span', { class: 'how' }, r.method), h('span', { class: 'name' }, h('i', {}, u.slice(0, host)), u.slice(host)), h('span', { class: 'kind' }, r.mine ? 'you' : KIND[r.type] ?? r.type), h('span', { class: 'num size' }, r.cached ? 'cache' : size(r.size)), h('span', { class: 'num' }, r.error && r.ms == null ? '' : time(r.ms))),
      on && h('div', { class: 'full' }, r.why && h('p', { class: 'wrong' }, r.why), r.error && !r.why && h('p', { class: 'wrong' }, r.error), table([['URL', r.url], ['From', r.type === 'tunnel' ? '' : r.mine ? 'You, with Custom cURL' : r.tab ? `The tab “${r.tab}”` : 'Not an open tab'], ['Started', new Date(r.at).toLocaleTimeString()]]), r.less && h('p', { class: 'at' }, r.type === 'tunnel' ? SEALED : LESS), r.type !== 'tunnel' && /^https?:/.test(r.url) && inside(r)));
  }
  // Payload, response and headers of the request you opened. Fetched only now, because they can hold logins.
  function inside(r) {
    const box = h('div', { class: 'inside' }), old = full.get(r.id);
    const fill = f => {
      if (!f) return box.replaceChildren(h('p', { class: 'at' }, 'This request is no longer kept')); const d = f.draft, part = (name, ...x) => h('section', {}, h('h4', {}, name), ...x), all = (name, l) => l.length > 0 && h('details', {}, h('summary', {}, name, h('span', { class: 'n' }, l.length)), table(l.map(([k, v]) => [k, v || ' '])));
      box.replaceChildren(h('div', { class: 'acts' }, h('button', { class: 'yes', title: 'Edit this request and send it', onclick: () => curl.open(d) }, 'Custom cURL'), h('button', { class: 'no', onclick: () => act('curlCopy', d) }, 'Copy as cURL')),
        ...[(d.body || d.lost) && part('Payload', d.body ? code(d.body) : h('p', { class: 'at' }, LOST[d.lost])), part('Response', d.reply ? answerView(d.reply) : h('p', { class: 'at' }, r.ms == null ? 'Still waiting' : r.error ? 'There was none' : r.mine ? 'It was shown when you sent it' : `${NAME} reads responses of pages and API calls only while Connections is open. Reload the page, or send the request again.`)), all('Request headers', f.sent), all('Response headers', f.got)].filter(Boolean));
    };
    if (old?.got === r.got) fill(old.f); else act('netOne', r.id).then(f => { full.set(r.id, { got: r.got, f }); fill(f); }, () => fill(null)); return box;
  }
  function drawMachine(s) {
    const on = s.here.place; if (machine === null) return sides.replaceChildren(h('p', { class: 'none' }, s.here.status === 'up' ? 'The connections could not be read' : `Connect to ${on} to see its connections`));
    const label = c => c.service || c.name || `port ${c.port}`, live = way => machine.live.filter(c => c.way === way);
    const conn = c => h('div', { class: 'conn' }, h('b', {}, c.way === 'in' ? c.port : label(c)), h('span', { class: 'name' }, `${c.way === 'in' ? `${label(c)} from ` : 'to '}${c.peer || 'the same machine'}${c.way === 'out' && !c.service ? `, port ${c.port}` : ''}`), h('span', { class: 'at' }, [c.waiting && 'no answer yet', c.way === 'out' && c.name, c.count > 1 && `×${c.count}`].filter(Boolean).join(', ')));
    const port = p => h('div', { class: 'conn' }, h('b', { class: 'port' }, p.port), h('span', { class: 'name' }, p.service && p.name ? `${p.service} (${p.name})` : p.service || p.name || 'another account'), h('span', { class: `at${p.open ? ' open' : ''}`, title: p.open ? 'Other machines can reach this port unless a firewall stops them' : 'Only programs on this machine can reach this port' }, p.open ? 'network' : 'local only'));
    const part = (name, all, none) => h('section', {}, h('h3', {}, name, all.length > 0 && h('span', { class: 'n' }, all.length)), all.length ? all.slice(0, 60) : h('p', { class: 'at' }, none));
    const top = sides.scrollTop; sides.replaceChildren(part(`Listening on ${on}`, machine.ports.map(port), 'Nothing is listening'), part(`Coming in to ${on}`, live('in').map(conn), 'Nobody is connected'), part(`Going out from ${on}`, live('out').map(conn), 'Nothing is connected')); sides.scrollTop = top;
  }

  const pane = (box, s) => { if (curl.draw(box, s)) return; if (!root?.isConnected || space !== s.space || status !== s.here.status) { space = s.space; status = s.here.status; build(box, s); } };
  return Object.assign(pane, { curl: d => { curl.open(d); } });
}
