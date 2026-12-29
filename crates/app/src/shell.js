// What the terminal's page finds as `window.shell`: the same calls as in the original app. Only this page has them.
(() => {
  const app = webkit.messageHandlers.app, on = [], send = (...a) => { app.postMessage(JSON.stringify(a)); };
  window.shell = Object.freeze({
    ready: () => send('ready'), start: () => send('start'), type: (id, text) => send('type', id, String(text)), seen: (id, n) => send('seen', id, n), size: (id, cols, rows) => send('size', id, cols, rows),
    front: id => send('front', id), title: (id, t) => send('title', id, String(t)), close: id => send('close', id), again: id => send('again', id), link: (id, url) => send('link', id, String(url)),
    on: f => { on.push(f); },
  });
  Object.defineProperty(window, 'hear', { value: (...a) => { for (const f of on) f(...a); } });
  for (const kind of ['error', 'unhandledrejection']) addEventListener(kind, e => { send('trouble', String(e.reason?.stack ?? e.reason ?? `${e.message} ${e.filename}:${e.lineno}`)); });
})();
