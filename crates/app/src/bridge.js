// What the screens find as `window.bridge`: the same three calls as in the original app.
(() => {
  const states = [], events = [], app = webkit.messageHandlers.app, say = (...what) => app.postMessage(JSON.stringify(what));
  window.bridge = Object.freeze({
    act: async (type, data) => { const answer = await say(type, data); return answer ? JSON.parse(answer) : undefined; }, // an empty answer is `undefined`, which the screens tell apart from null
    onState: f => { states.push(f); },
    onEvent: f => { events.push(f); },
  });
  Object.defineProperty(window, 'hear', { value: Object.freeze({ state: s => { for (const f of states) f(s); }, event: (name, data) => { for (const f of events) f(name, data); } }) });
  for (const kind of ['error', 'unhandledrejection']) addEventListener(kind, e => { say('trouble', String(e.reason?.stack ?? e.reason ?? `${e.message} ${e.filename}:${e.lineno}`)); });

  // The style sheets say where the window can be moved with `-webkit-app-region`, which WebKit does not know. The app reads those rules out and gives them here as [selector, drags].
  const rules = DRAGS;
  addEventListener('mousedown', e => {
    if (e.button || !(e.target instanceof Element)) return;
    for (let at = e.target; at; at = at.parentElement) {
      const rule = rules.filter(([s]) => at.matches(s)).sort((a, b) => b[0].length - a[0].length)[0]; // the longer one is the more exact one
      if (rule) { if (rule[1]) { e.preventDefault(); say(e.detail === 2 ? 'zoom' : 'drag'); } return; }
    }
  }, true);
})();
