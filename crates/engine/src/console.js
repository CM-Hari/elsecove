// Tells the app about errors and warnings, before any script of the page runs. A page can tell it something false: its messages count as the page's own words.
(() => {
  const out = window.webkit.messageHandlers.log, send = out.postMessage.bind(out), { apply } = Reflect, { stringify } = JSON, text = String;
  const say = v => { try { return v instanceof Error ? `${v.name}: ${v.message}` : typeof v === 'object' && v ? stringify(v) ?? text(v) : text(v); } catch { return 'something that cannot be shown'; } };
  const tell = (level, words) => { try { send(`${level} ${words.slice(0, 4000)}`); } catch {} };
  const where = () => { const at = new Error().stack?.split('\n').slice(2).find(l => /https?:/.test(l))?.match(/(https?:\/\/.*):(\d+):\d+\)?$/); return at ? ` (${at[1]}:${at[2]})` : ''; };
  for (const [name, level] of [['error', 'error'], ['warn', 'warning'], ['assert', 'error']]) {
    const own = console[name];
    console[name] = { [name](...a) { if (name !== 'assert') tell(level, a.map(say).join(' ') + where()); else if (!a[0]) tell(level, `Assertion failed: ${a.slice(1).map(say).join(' ')}${where()}`); return apply(own, console, a); } }[name];
  }
  addEventListener('error', e => {
    if (e instanceof ErrorEvent) return tell('error', `Uncaught ${e.message}${e.filename ? ` (${e.filename}:${e.lineno})` : ''}`);
    const from = e.target?.currentSrc || e.target?.src || e.target?.href; if (typeof from === 'string' && from) tell('error', `Failed to load resource (${from})`);
  }, true);
  addEventListener('unhandledrejection', e => tell('error', `Uncaught (in promise) ${say(e.reason)}`), true);
})();
// With this name the developer tools leave it out, and show the page's own line for each message.
//# sourceURL=__InjectedScript_console.js
