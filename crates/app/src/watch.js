// Tells the app what a page asks for over connections that nobody else can look into. Runs in every frame before the page's own scripts, and gives them the same answers and the same errors as without it.
// It knows less than the gate: not the cookies, not what the browser adds, and of pictures, scripts and styles only when they came and how large they were.
(() => {
  'use strict';
  const KEY = 'THE KEY', PLAIN = 'PLAIN'; // PLAIN: also http, where no gate sees it
  const MOST = 5e6, { fetch: ask, XMLHttpRequest: X, Request: Q, Headers: H, URL: U, CustomEvent: E, TextEncoder: T, TextDecoder: D, performance: clock } = self;
  if (!ask || !X || !self.document) return;
  const { apply } = Reflect, { then } = Promise.prototype, send = EventTarget.prototype.dispatchEvent, hear = EventTarget.prototype.addEventListener, write = JSON.stringify, text = String, chars = String.fromCharCode, now = Date.now, b64 = btoa;
  let open = false, next = Math.floor(Math.random() * 2 ** 38);
  const tell = (...what) => { try { apply(send, self, [new E(KEY, { detail: write(what) })]); } catch {} };
  apply(hear, self, [`${KEY}.`, e => { open = e.detail === true; }]); // whether the person looks at Connections now: only then answers are read
  const wanted = url => (PLAIN ? /^https?:/ : /^https:/).test(url), full = url => new U(url, document.baseURI).href;
  const pairs = h => (h instanceof H || Array.isArray(h) ? [...h] : h && typeof h === 'object' ? Object.entries(h) : []).map(([k, v]) => [text(k), text(v)]);
  const packed = bytes => { let s = ''; for (let i = 0; i < bytes.length; i += 32768) s += apply(chars, null, bytes.subarray(i, i + 32768)); return b64(s); };
  // What is sent along, as text, or a word for why it is not here.
  const load = body => {
    if (body == null) return ['', ''];
    if (typeof body === 'string' || body instanceof URLSearchParams) { const t = text(body); return t.length > MOST ? ['', 'large'] : [t, '']; }
    if (body instanceof FormData) return ['', [...body.values()].some(v => typeof v !== 'string') ? 'file' : 'unseen'];
    if (body instanceof ArrayBuffer || ArrayBuffer.isView(body)) { if (body.byteLength > MOST) return ['', 'large']; try { return [new D('utf-8', { fatal: true }).decode(body), '']; } catch { return ['', 'binary']; } }
    return ['', body instanceof Blob ? 'file' : 'unseen'];
  };
  const readable = type => !/event-stream|^(audio|video)\//i.test(type ?? '');

  async function answered(id, r) {
    const headers = pairs(r.headers), at = now(), end = (body, error = '') => tell('end', id, body === null && !error ? at : now(), r.status, error, headers, body);
    if (!open || r.type === 'opaque' || !r.body || !readable(r.headers.get('content-type')) || +r.headers.get('content-length') > MOST) return end(null);
    let copy; try { copy = r.clone(); } catch { return end(null); } // before the page gets to read it
    const from = copy.body.getReader(), parts = []; let size = 0;
    try { for (;;) { const { done, value } = await from.read(); if (done) break; size += value.length; if (size > MOST) { from.cancel().catch(() => {}); return end(null); } parts.push(value); } } catch (e) { return end(null, e?.name === 'AbortError' ? 'ERR_ABORTED' : 'ERR_FAILED'); }
    const all = new Uint8Array(size); let n = 0; for (const p of parts) { all.set(p, n); n += p.length; } end(packed(all));
  }
  self.fetch = new Proxy(ask, { apply(to, me, args) {
    let id = 0;
    try {
      const [what, how] = args, q = what instanceof Q ? what : null, url = q ? q.url : typeof what === 'string' || what instanceof U ? full(text(what)) : '';
      if (wanted(url)) {
        const method = text(how?.method ?? q?.method ?? 'GET').toUpperCase(), given = how?.headers ?? q?.headers, own = given instanceof H || Array.isArray(given) || (given && !given[Symbol.iterator]);
        const [body, lost] = how?.body != null ? load(how.body) : ['', q && !/^(GET|HEAD)$/.test(method) ? 'unseen' : '']; id = ++next; tell('start', id, now(), method, url, 'xhr', own ? pairs(given) : [], body, lost);
      }
    } catch {}
    const got = apply(to, me, args); if (!id) return got;
    return apply(then, got, [r => { answered(id, r).catch(() => {}); return r; }, e => { tell('end', id, now(), 0, e?.name === 'AbortError' ? 'ERR_ABORTED' : 'ERR_FAILED', [], null); throw e; }]);
  } });

  const calls = new WeakMap(), P = X.prototype, wrap = (name, before) => { const old = P[name]; P[name] = new Proxy(old, { apply(to, me, args) { try { before(me, args); } catch {} return apply(to, me, args); } }); };
  wrap('open', (x, [method, url]) => { calls.set(x, { method: text(method).toUpperCase(), url: full(text(url)), headers: [] }); });
  wrap('setRequestHeader', (x, [k, v]) => { calls.get(x)?.headers.push([text(k), text(v)]); });
  wrap('send', (x, [body]) => {
    const c = calls.get(x); if (!c || !wanted(c.url)) return; const id = ++next, [b, lost] = body instanceof Document ? ['', 'unseen'] : load(body); let error = 'ERR_FAILED';
    tell('start', id, now(), c.method, c.url, 'xhr', c.headers, b, lost); const once = { once: true };
    apply(hear, x, ['abort', () => { error = 'ERR_ABORTED'; }, once]);
    apply(hear, x, ['loadend', () => {
      const headers = (x.getAllResponseHeaders() || '').split('\r\n').filter(Boolean).map(l => { const i = l.indexOf(':'); return [l.slice(0, i), l.slice(i + 1).trim()]; }), kind = x.responseType; let got = null;
      try { // the text has been decoded already, so it can only be told for the usual way of writing
        const usual = !/charset=(?!["']?utf-?8)/i.test(x.getResponseHeader('content-type') ?? '');
        if (open && x.status) got = kind === 'arraybuffer' && x.response?.byteLength <= MOST ? packed(new Uint8Array(x.response)) : (kind === '' || kind === 'text') && usual && x.responseText.length <= MOST ? packed(new T().encode(x.responseText)) : null;
      } catch {}
      tell('end', id, now(), x.status, x.status ? '' : error, headers, got);
    }, once]);
  });

  const KIND = { script: 'script', css: 'stylesheet', link: 'stylesheet', img: 'image', image: 'image', input: 'image', icon: 'image', video: 'media', audio: 'media', track: 'media', beacon: 'ping' };
  const byName = url => { const end = /\.(\w+)(?:[?#]|$)/.exec(new U(url).pathname)?.[1]?.toLowerCase() ?? ''; return /^(woff2?|ttf|otf)$/.test(end) ? 'font' : /^(png|jpe?g|gif|webp|avif|svg|ico)$/.test(end) ? 'image' : /^m?js$/.test(end) ? 'script' : end === 'css' ? 'stylesheet' : ''; };
  const seen = list => {
    const all = []; for (const e of list.getEntries()) {
      if (!wanted(e.name) || /^(fetch|xmlhttprequest|iframe|frame)$/.test(e.initiatorType)) continue; // the first two are known already, and a frame tells about itself
      const kind = e.entryType === 'navigation' ? (self === top ? 'mainFrame' : 'subFrame') : byName(e.name) || (KIND[e.initiatorType] ?? 'other');
      all.push([e.name, kind, clock.timeOrigin + e.startTime, Math.max(0, e.responseEnd - e.startTime), e.responseStatus ?? 0, e.encodedBodySize || 0, e.transferSize === 0 && e.decodedBodySize > 0]);
    }
    if (all.length) tell('seen', all.slice(0, 400));
  };
  for (const type of ['navigation', 'resource']) try { new PerformanceObserver(seen).observe({ type, buffered: true }); } catch {}
})();
