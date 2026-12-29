// Custom cURL: one request, ready to change and send, with the answer beside it.
import { NAME } from './brand.mjs';
import { answerView } from './answer.js';
import { act, h, icon, size, time } from './dom.js';
import { countTree, fromTree, jsonProblem, tidyJson, toTree } from './json.js';
import { LOST } from './net.js';
import { tell } from './tell.mjs';

const METHODS = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS'], TYPES = [['string', 'String'], ['number', 'Number'], ['boolean', 'Boolean'], ['null', 'Null'], ['object', 'Object'], ['array', 'Array']];
const MANY = 1500; // more fields than this and the form would be slow, so JSON opens instead
const rows = list => list.map(([k, v]) => ({ on: true, k, v })), used = list => list.filter(p => p.on && (p.k || p.v));
const small = (label, run, more = {}) => h('button', { type: 'button', class: 'no', onclick: run, ...more }, label);

export function startCurl({ back }) {
  let d = null, hidden = false, root = null, runs = 0, el = {};
  const head = name => d.headers.find(p => p.on && p.k.toLowerCase() === name)?.v ?? '';
  const site = u => { try { return new URL(u).origin; } catch { return ''; } };
  const HARMLESS = /^(accept|accept-language|content-type|user-agent)$/i; // all that goes along to another site

  function open(q) {
    const isCookie = ([k]) => /^cookie$/i.test(k), jar = q.headers.filter(isCookie).map(([, v]) => v).join('; ');
    d = { space: q.space, place: q.place, profile: q.profile, method: q.method, url: q.url, headers: rows(q.headers.filter(x => !isCookie(x))), cookies: rows(split(jar)), query: [], lost: q.lost, reply: q.reply, mine: false, busy: false, failed: '', view: 'body', tab: 'payload' };
    hidden = false; runs++; load(q.body); ask(); if (d.kind === 'empty' && /^(GET|HEAD|DELETE|OPTIONS)$/.test(d.method)) d.tab = d.query.length ? 'query' : 'headers';
    build(); back();
  }
  const split = jar => jar.split(/;\s*/).filter(Boolean).map(c => { const i = c.indexOf('='); return i < 0 ? ['', c] : [c.slice(0, i), c.slice(i + 1)]; });
  const ask = () => { try { d.query = rows([...new URL(d.url).searchParams]); } catch { d.query = []; } };
  function load(text) {
    d.body = text; d.tree = null; d.fields = null;
    if (!text.trim()) { d.kind = 'empty'; d.mode = 'json'; }
    else if (/x-www-form-urlencoded/i.test(head('content-type'))) { d.kind = 'pairs'; d.mode = 'form'; d.fields = rows([...new URLSearchParams(text)]); }
    else { try { if (!/json/i.test(head('content-type')) && !/^\s*[{[]/.test(text)) throw 0; d.tree = toTree(text); d.body = tidyJson(text); d.kind = 'json'; d.mode = countTree(d.tree) > MANY ? 'json' : 'form'; } catch { d.kind = 'text'; d.mode = 'text'; } }
  }
  // Said in the Headers tab, never added behind your back.
  function needType(type) { if (!d.headers.some(p => p.k.toLowerCase() === 'content-type')) { d.headers.push({ on: true, k: 'Content-Type', v: type }); tabs(); } }
  const request = () => { const jar = used(d.cookies).map(p => (p.k ? `${p.k}=${p.v}` : p.v)).join('; '); return { space: d.space, profile: d.profile, method: d.method, url: d.url, headers: [...used(d.headers).map(p => [p.k.trim(), p.v]), ...(jar ? [['Cookie', jar]] : [])], body: d.fields && d.mode === 'form' ? new URLSearchParams(used(d.fields).map(p => [p.k, p.v])).toString() : d.body }; };

  // ---- the frame
  function build() {
    const method = h('select', { 'aria-label': 'Method', onchange: e => { d.method = e.target.value; say(); } }, [...new Set([...METHODS, d.method])].map(m => h('option', { value: m }, m))); method.value = d.method;
    el = { url: h('input', { type: 'text', value: d.url, 'aria-label': 'Address', placeholder: 'https://', spellcheck: 'false', oninput: e => { d.url = e.target.value; ask(); if (d.tab === 'query') part(); tabs(); say(); } }), go: h('button', { class: 'yes', title: 'Send  ⌘↩' }, 'Send'), note: h('p', { class: 'at' }), tabs: h('div', { class: 'subtabs', role: 'tablist', 'aria-label': 'Request' }), part: h('div', { class: 'part' }), out: h('section', { class: 'answer', 'aria-label': 'Response' }) };
    root = h('form', { class: 'curl', onsubmit: e => { e.preventDefault(); send(); } }, h('div', { class: 'panebar' }, h('button', { type: 'button', class: 'no back', onclick: () => { hidden = true; back(); } }, icon('left'), 'All requests'), h('span', { class: 'gap' }), small('Copy as cURL', () => act('curlCopy', request()), { title: 'The same request as a command for any terminal' })),
      h('div', { class: 'where' }, method, el.url, el.go), el.note, h('div', { class: 'halves' }, h('section', { class: 'request', 'aria-label': 'Request' }, el.tabs, el.part), el.out));
    root.addEventListener('keydown', e => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) { e.preventDefault(); if (!d.busy) send(); } else if (e.key === 'Enter' && e.target.matches('input, select') && e.target !== el.url) e.preventDefault(); }); // Enter in a field must not send anything
    tabs(); part(); answer(); say();
  }
  function say() { el.note.textContent = `Goes out from ${d.out && !/^https?:\/\/(localhost|127\.|\[::1)/i.test(d.url.trim()) ? d.out : d.place}.${/^(GET|HEAD|OPTIONS)$/.test(d.method) ? '' : ` ${d.method} can change real data each time you send it.`}`; }
  function tabs() {
    const n = { payload: 0, query: used(d.query).length, headers: used(d.headers).length, cookies: used(d.cookies).length };
    el.tabs.replaceChildren(...[['payload', 'Payload'], ['query', 'Query'], ['headers', 'Headers'], ['cookies', 'Cookies']].map(([id, name]) => h('button', { type: 'button', role: 'tab', 'data-tab': id, 'aria-selected': String(d.tab === id), onclick: () => { d.tab = id; tabs(); part(); } }, name, n[id] > 0 && h('span', { class: 'count' }, n[id]))));
  }

  // ---- the request
  function part() {
    const p = d.tab === 'payload' ? payload() : d.tab === 'query' ? pairs(d.query, () => { try { const u = new URL(d.url); u.search = new URLSearchParams(used(d.query).map(p => [p.k, p.v])).toString(); d.url = el.url.value = u.href; } catch {} tabs(); }, 'Name', 'Add to the query')
      : d.tab === 'headers' ? pairs(d.headers, tabs, 'Header', 'Add a header')
      : [h('div', { class: 'tools' }, small('Use the browser’s current cookies', async () => { const now = await act('curlCookies', { space: d.space, profile: d.profile, url: d.url }); d.cookies = rows(now); tabs(); part(); }, { title: 'Replaces these with what the browser has saved for this address right now' })), pairs(d.cookies, tabs, 'Cookie', 'Add a cookie')];
    el.part.replaceChildren(...[p].flat());
  }
  function pairs(list, changed, names, add) {
    const row = p => {
      const e = h('div', { class: `pair${p.on ? '' : ' off'}` }, h('input', { type: 'checkbox', checked: p.on, 'aria-label': 'Send this one', onchange: x => { p.on = x.target.checked; e.classList.toggle('off', !p.on); changed(); } }), h('input', { type: 'text', class: 'k', value: p.k, placeholder: names, 'aria-label': names, spellcheck: 'false', oninput: x => { p.k = x.target.value; changed(); } }), h('input', { type: 'text', class: 'v', value: p.v, placeholder: 'Value', 'aria-label': `Value of ${p.k || 'the new one'}`, spellcheck: 'false', oninput: x => { p.v = x.target.value; changed(); } }),
        h('button', { type: 'button', class: 'icon', title: 'Remove', 'aria-label': `Remove ${p.k || 'this one'}`, onclick: () => { list.splice(list.indexOf(p), 1); e.remove(); changed(); } }, icon('close'))); return e;
    };
    const more = small(add, () => { const p = { on: true, k: '', v: '' }, e = row(p); list.push(p); more.before(e); e.querySelector('.k').focus(); }, { class: 'no add' }); return h('div', { class: 'pairs' }, h('div', { class: 'pair-head', 'aria-hidden': 'true' }, h('span'), h('span', {}, names), h('span', {}, 'Value')), list.map(row), more);
  }

  function payload() {
    const modes = { empty: [['form', 'Form'], ['json', 'JSON'], ['text', 'Text']], json: [['form', 'Form'], ['json', 'JSON']], pairs: [['form', 'Form'], ['text', 'Text']], text: [] }[d.kind], wrong = h('p', { class: 'wrong' }), check = () => { wrong.textContent = d.mode === 'json' && d.body.trim() && jsonProblem(d.body) ? `${jsonProblem(d.body)} It would be sent as it is.` : ''; };
    const turn = to => {
      if (d.kind === 'empty') { if (to === 'form') { d.kind = 'json'; d.tree = { t: 'object', kids: [] }; d.body = '{}'; needType('application/json'); } }
      else if (d.kind === 'json' && to === 'form') { const bad = jsonProblem(d.body); if (bad) { wrong.textContent = `${bad} Fix it to use the form.`; return; } try { d.tree = toTree(d.body); } catch { wrong.textContent = 'This payload is nested too deeply for the form. Edit it as JSON.'; return; } if (countTree(d.tree) > MANY) { wrong.textContent = 'This payload has too many fields for the form. Edit it as JSON.'; return; } }
      else if (d.kind === 'pairs') { if (to === 'form') d.fields = rows([...new URLSearchParams(d.body)]); else d.body = request().body; }
      d.mode = to; part();
    };
    const bar = h('div', { class: 'tools' }, modes.length > 0 && h('div', { class: 'either', role: 'group', 'aria-label': 'Edit as' }, modes.map(([id, name]) => h('button', { type: 'button', class: 'toggle', 'aria-pressed': String(d.mode === id), onclick: () => { if (d.mode !== id) turn(id); } }, name))), h('span', { class: 'gap' }), d.mode === 'json' && small('Tidy up', () => { try { d.body = tidyJson(d.body); part(); } catch { check(); } }));
    if (d.mode === 'form') return [bar, d.kind === 'pairs' ? pairs(d.fields, () => {}, 'Field', 'Add a field') : h('div', { class: 'tree' }, node({ k: '', n: d.tree }, null)), wrong];
    const box = h('textarea', { class: 'code', spellcheck: 'false', 'aria-label': 'Payload', placeholder: d.mode === 'json' ? '{ "name": "value" }' : 'Nothing is sent as the payload', oninput: () => { d.body = box.value; if (box.value.trim()) needType(d.mode === 'json' ? 'application/json' : 'text/plain'); check(); } }); box.value = d.body; check();
    box.addEventListener('keydown', e => { if (e.key === 'Tab' && !e.shiftKey && !e.metaKey && d.mode === 'json' && box.selectionStart !== box.selectionEnd) return; if (e.key === 'Escape') box.blur(); });
    return [bar, d.lost && !d.body && h('p', { class: 'at' }, LOST[d.lost]), box, wrong].filter(Boolean);
  }

  // One value of the form, and everything inside it.
  const keep = () => { d.body = fromTree(d.tree); };
  function node(kid, list, at) {
    const n = kid.n, group = !!n.kids, inList = list?.t === 'array', name = inList ? `Item ${at + 1}` : kid.k;
    const again = () => { keep(); const fresh = node(kid, list, at); e.replaceWith(fresh); return fresh; };
    const control = n.t === 'string' ? h(/\n/.test(n.v) || n.v.length > 60 ? 'textarea' : 'input', { ...(/\n/.test(n.v) || n.v.length > 60 ? { rows: Math.min(8, Math.max(2, Math.ceil(n.v.length / 50))) } : { type: 'text', value: n.v }), class: 'v', 'aria-label': `Value of ${name}`, spellcheck: 'false', oninput: x => { n.v = x.target.value; keep(); } })
      : n.t === 'number' ? h('input', { type: 'text', inputmode: 'decimal', class: 'v', value: n.v, 'aria-label': `Value of ${name}`, oninput: x => { const v = x.target.value.trim(), ok = /^-?(0|[1-9]\d*)(\.\d+)?([eE][+-]?\d+)?$/.test(v); x.target.setAttribute('aria-invalid', String(!ok)); if (ok) { n.v = v; keep(); } } })
      : n.t === 'boolean' ? h('select', { class: 'v', 'aria-label': `Value of ${name}`, onchange: x => { n.v = x.target.value === 'true'; keep(); } }, ['true', 'false'].map(v => h('option', { value: v, selected: v === String(n.v) }, v)))
      : h('span', { class: 'v at' }, group ? (n.kids.length === 1 ? '1 entry' : `${n.kids.length} entries`) : 'null');
    if (control.tagName === 'TEXTAREA') control.value = n.v;
    const type = h('select', { class: 'type', 'aria-label': `Type of ${name || 'the payload'}`, onchange: x => { const to = x.target.value, was = n.kids ? '' : String(n.v ?? ''); delete n.v; delete n.kids; n.t = to; if (to === 'string') n.v = was; else if (to === 'number') n.v = /^-?(0|[1-9]\d*)(\.\d+)?$/.test(was) ? was : '0'; else if (to === 'boolean') n.v = was === 'true'; else if (to !== 'null') n.kids = []; again().querySelector('.type').focus(); } }, TYPES.map(([id, label]) => h('option', { value: id, selected: id === n.t }, label)));
    const e = h('div', { class: `node${group ? ' group' : ''}` });
    if (list || !group) e.append(h('div', { class: 'leaf' }, !list ? h('span', { class: 'k at' }, 'Payload') : inList ? h('span', { class: 'k at' }, name) : h('input', { type: 'text', class: 'k', value: kid.k, 'aria-label': 'Field name', placeholder: 'Name', spellcheck: 'false', oninput: x => { kid.k = x.target.value; keep(); } }), control, type, list && h('button', { type: 'button', class: 'icon', title: 'Remove', 'aria-label': `Remove ${name || 'this field'}`, onclick: () => { list.kids.splice(list.kids.indexOf(kid), 1); keep(); redraw(list, e); } }, icon('close'))));
    if (group) {
      const inner = h('div', { class: list ? 'kids' : 'kids top' }), fill = () => inner.replaceChildren(...n.kids.map((k, i) => node(k, n, i)), small(n.t === 'array' ? 'Add an item' : 'Add a field', () => { const last = n.kids.at(-1)?.n, fresh = { k: '', fresh: true, n: n.t === 'array' && last ? copyOf(last) : { t: 'string', v: '' } }; n.kids.push(fresh); keep(); fill(); inner.children[n.kids.length - 1].querySelector('.leaf :is(input, textarea)')?.focus(); }, { class: 'no add' }));
      inner.fill = fill; fill(); e.append(inner);
    }
    return e;
  }
  const redraw = (_, e) => e.parentElement.fill?.(), copyOf = n => structuredClone(n);

  // ---- the answer
  async function send() {
    if (d.busy) { act('curlStop'); return; }
    const mine = ++runs; d.busy = true; d.failed = ''; answer(); const r = await act('curlSend', request()).catch(() => ({ failed: 'The request could not be sent' })); if (mine !== runs) return;
    d.busy = false; if (r.failed) d.failed = r.failed; else if (!r.stopped) { d.reply = r; d.mine = true; } answer();
  }
  function answer() {
    el.go.textContent = d.busy ? 'Stop' : 'Send'; el.go.classList.toggle('quiet', d.busy); const r = d.reply, good = r && r.status < 400;
    if (d.busy) return el.out.replaceChildren(h('p', { class: 'none wait', role: 'status' }, 'Waiting for the answer…'));
    if (d.failed) return el.out.replaceChildren(h('p', { class: 'none bad', role: 'alert' }, d.failed));
    if (!r) return el.out.replaceChildren(h('p', { class: 'none' }, 'Press Send to see the response here'));
    const tab = (id, name, n) => h('button', { type: 'button', role: 'tab', 'aria-selected': String(d.view === id), onclick: () => { d.view = id; answer(); } }, name, n > 0 && h('span', { class: 'count' }, n));
    el.out.replaceChildren(h('div', { class: 'result', role: 'status' }, h('b', { class: good ? 'good' : 'bad' }, `${r.status} ${r.word}`.trim()), r.ms != null && h('span', { class: 'num' }, time(r.ms)), h('span', { class: 'num' }, size(r.size)), !d.mine && h('span', { class: 'at' }, 'From the page'), h('span', { class: 'gap' }), r.text && small('Copy', () => act('curlCopyAnswer', r.id)), r.size > 0 && small('Save response', () => act('curlSave', r.id), { title: 'As a JSON file when the response is JSON' })),
      h('div', { class: 'subtabs', role: 'tablist', 'aria-label': 'Response' }, tab('body', 'Response'), tab('headers', 'Headers', r.headers.length)),
      h('div', { class: 'part' }, r.to && h('div', { class: 'moved' }, h('p', {}, `The server points to ${tell(r.to)}. ${NAME} does not follow by itself, so your cookies are not handed on.`), small('Use that address', () => { if (site(r.to) !== site(d.url)) { d.cookies = []; d.headers = d.headers.filter(p => HARMLESS.test(p.k)); } if (r.status < 307 && d.method !== 'HEAD') { d.method = 'GET'; load(''); } d.url = r.to; d.reply = null; ask(); d.tab = 'headers'; build(); back(); })), r.skipped?.length > 0 && h('p', { class: 'at' }, `Not sent, because the browser does not allow it: ${r.skipped.join(', ')}`), d.view === 'body' ? !r.to && answerView(r) : h('dl', {}, r.headers.map(([k, v]) => [h('dt', {}, k), h('dd', {}, v)]))));
  }

  return {
    open, has: space => d?.space === space, show: () => { hidden = false; },
    // Takes the pane over while a request is open. Says so by returning true.
    draw(box, s) { if (!d || hidden || d.space !== s.space) return false; const out = s.here.local ? s.exit.name : ''; if (d.out !== out) { d.out = out; say(); } if (!root.isConnected || root.parentElement !== box) box.replaceChildren(root); return true; },
  };
}
