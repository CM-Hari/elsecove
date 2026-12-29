/* The engine never sends ws://localhost to a proxy, but it does send ws://lo--localhost.invalid. So this gives such sockets another name, which the gate turns back.
   It runs in every page before the page's own scripts, and in front of every worker. There the lines are joined to one, so that the worker keeps its line numbers:
   comments have to be of this kind, and every statement has to end in a semicolon. It is not a wall: a page that gets around it finds that the engine refuses the real name. */
(function own() {
  'use strict';
  const g = globalThis, here = Symbol.for('own.sockets');
  if (!g.WebSocket || g[here]) return;
  const define = Object.defineProperty, look = Object.getOwnPropertyDescriptor, { construct } = Reflect;
  define(g, here, { value: true });

  const there = address => {
    let u;
    try { u = new URL(address, g.document ? g.document.baseURI : g.location.href); } catch { return address; }
    const host = u.hostname.replace(/\.$/, '');
    if (!/^(ws|http):$/.test(u.protocol) || !/^(localhost|127(\.\d+){3}|\[::1\])$/.test(host)) return address;
    u.hostname = `lo--${host === '[::1]' ? 'v6' : host.replace(/\./g, '-')}.invalid`;
    return u.href;
  };
  const back = text => String(text).replace(/^(ws:\/\/(?:[^/?#]*@)?)lo--([\w-]+)\.invalid(?=[:/?#]|$)/, (_, front, name) => front + (name === 'v6' ? '[::1]' : name.replace(/-/g, '.')));

  /* The page sees the address it asked for. */
  const mend = (kind, name) => {
    const old = kind && look(kind.prototype, name);
    if (old && old.get) define(kind.prototype, name, { ...old, get() { return back(old.get.call(this)); } });
  };
  mend(g.WebSocket, 'url');
  mend(g.MessageEvent, 'origin');

  /* A stand-in that is the original in every way, except for the first thing it is given. */
  const swap = (name, change) => {
    const real = g[name];
    if (!real) return;
    const mine = new Proxy(real, { construct: (_, given, as) => construct(real, given.length ? [change(...given), ...given.slice(1)] : given, as === mine ? real : as) });
    define(g, name, { value: mine, writable: true, enumerable: false, configurable: true });
    define(real.prototype, 'constructor', { value: mine, writable: true, enumerable: false, configurable: true });
  };
  swap('WebSocket', address => there(String(address)));

  /* Workers from blob: and data: addresses never pass the gate, so they get this script here. Only on pages of localhost, because no other page may open such a socket. */
  if (!g.Blob || !URL.createObjectURL || !/^https?:\/\/([^:/]+\.)?(localhost|127(\.\d+){3}|\[::1\])(:|$)/.test(g.origin)) return;
  const { Blob } = g, make = URL.createObjectURL, drop = URL.revokeObjectURL, blobs = new Map(), dressed = new Map();
  /* A module runs what it imports before its own first line, so there this has to be the first import. */
  const front = module => module ? `import"data:text/javascript,${encodeURIComponent(`(${own})()`)}";` : `(${own})();`;
  URL.createObjectURL = function createObjectURL(thing) {
    const address = make.apply(URL, arguments);
    if (thing instanceof Blob) blobs.set(address, thing);
    return address;
  };
  URL.revokeObjectURL = function revokeObjectURL(address) {
    const old = dressed.get(String(address));
    blobs.delete(String(address));
    dressed.delete(String(address));
    /* Pages do this right after starting a worker, which may not have read it yet. */
    if (old) setTimeout(() => drop.call(URL, old), 30000);
    return drop.apply(URL, arguments);
  };
  const dress = (given, options) => {
    const address = String(given), blob = blobs.get(address), data = /^data:[^,]*,/i.exec(address), module = !!options && options.type === 'module';
    if (blob) {
      /* The same address has to stay the same shared worker. */
      if (!dressed.has(address)) dressed.set(address, make.call(URL, new Blob([front(module), blob], { type: blob.type })));
      return dressed.get(address);
    }
    if (!data) return given;
    const text = front(module), first = /;\s*base64\s*,$/i.test(data[0]) ? btoa(text + ' '.repeat((3 - text.length % 3) % 3)) : encodeURIComponent(text);
    return data[0] + first + address.slice(data[0].length);
  };
  swap('Worker', dress);
  swap('SharedWorker', dress);
})();
