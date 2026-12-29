// Asks the original guard who may go where, and saves its answers.
// node crates/gate/tests/golden/home.mjs <folder of the original>
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const from = process.argv[2]; if (!from) { console.error('Where is the original?'); process.exit(2); }
const { Guard } = await import(pathToFileURL(path.join(from, 'app/guard.mjs')).href);
const save = (name, rows) => { fs.writeFileSync(path.join(import.meta.dirname, name), `[\n${rows.map(r => JSON.stringify(r)).join(',\n')}\n]\n`); console.log(`${name}: ${rows.length}`); };
let seed = 7; const rnd = n => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return (seed >> 8) % n; }, pick = l => l[rnd(l.length)];

const NAMES = { 'pub.test': ['93.184.216.34'], 'six.test': ['2606:4700::1111'], 'nas.test': ['192.168.1.5'], 'loop.test': ['127.0.0.1'], 'both.test': ['93.184.216.34', '192.168.1.5'], 'odd.test': ['::ffff:10.0.0.1'], 'none.test': [], 'flip.test': ['93.184.216.34'] };
const FLIPS = [['93.184.216.34'], ['192.168.1.5'], ['127.0.0.1'], []];
const places = ['http://localhost:3000/', 'http://localhost:4000/', 'http://app.localhost:3000/', 'http://127.0.0.1:3000/', 'http://[::1]:3000/', 'http://[::ffff:127.0.0.1]:3000/', 'http://0.0.0.0:3000/', 'http://169.254.169.254/', 'http://192.168.1.5/', 'http://192.168.1.5:8080/', 'http://10.0.0.1/', 'http://100.64.0.1/', 'http://[fd12::1]/', 'http://8.8.8.8/', ...Object.keys(NAMES).flatMap(n => [`http://${n}/`, `http://${n}:3000/`])].map(u => new URL(u).href);
const hosts = [...new Set(places.map(p => new URL(p).hostname.replace(/^\[|\]$/g, '')))];

// ---- one request, by what the engine wrote on it ----
const said = [undefined, 'null', 'http://localhost:3000', 'http://127.0.0.1:9', 'http://192.168.1.9', 'http://nas.test', 'http://loop.test', 'http://pub.test', 'http://both.test', 'https://none.test', 'http://flip.test', 'about:blank', 'garbage'], sites = [undefined, 'none', 'same-origin', 'same-site', 'cross-site'], rows = [];
for (const url of places) for (const origin of said) for (const referer of [undefined, 'http://localhost:3000/a', 'http://192.168.1.5/', 'http://pub.test/x']) for (const site of sites) {
  const g = new Guard({ lookup: async n => NAMES[n] ?? [] }), h = Object.fromEntries(Object.entries({ Origin: origin, Referer: referer, 'Sec-Fetch-Site': site }).filter(e => e[1] !== undefined)), d = { id: 1, url, method: 'GET', resourceType: 'xhr', requestHeaders: h };
  rows.push([url, origin ?? null, referer ?? null, site ?? null, !(await g.before(d) || await g.last(d))]);
}
save('home-asks.json', rows);

// ---- tabs, one step after another ----
const runs = [];
for (let n = 0; n < 300; n++) {
  const names = { ...NAMES }, g = new Guard({ lookup: async h => names[h] ?? [], granted: p => p === 3000 }), steps = []; let id = 0;
  const on = {};
  for (let i = 0; i < 12; i++) {
    if (!rnd(5)) { names['flip.test'] = pick(FLIPS); steps.push({ flip: names['flip.test'] }); }
    const tab = 1 + rnd(2), url = pick(places), dev = !!rnd(2), method = rnd(5) ? 'GET' : 'POST', how = pick(['typed', 'sent', 'page', 'page', 'again']), by = pick(['', ...hosts]);
    if (how === 'typed') g.sends(tab, url, undefined); if (how === 'sent') g.sends(tab, url, by);
    const shows = on[tab] ?? '';
    g.starts(tab, url, how === 'page' ? { origin: by ? `http://${by.includes(':') ? `[${by}]` : by}` : 'null', url: '' } : null, shows);
    const d = { id: ++id, webContentsId: tab, url, method, resourceType: 'mainFrame', requestHeaders: {} }; let no = await g.before(d, dev);
    steps.push({ tab, url, how, by, shows, dev, method, ok: !no });
    for (let hops = rnd(3), last = url; hops && !no; hops--) { const next = pick(places); no = await g.before({ ...d, url: next }, dev); steps.push({ tab, url: next, how: 'hop', by: new URL(last).hostname, dev, method, ok: !no }); last = next; if (!no) on[tab] = new URL(next).hostname.replace(/^\[|\]$/g, ''); }
    if (!no && !steps.at(-1).how.startsWith('hop')) on[tab] = new URL(url).hostname.replace(/^\[|\]$/g, '');
  }
  runs.push(steps);
}
save('home-tabs.json', runs);
