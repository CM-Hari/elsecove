// What the drawn phone finds as `window.device`, and what stands in for the frame it puts the page in. The page itself lies behind this drawing, so the drawing gets a hole there.
(() => {
  const on = {}, tell = (what, data) => { bridge.act(what, data); }, make = document.createElement.bind(document);
  // `open`: the page itself can be seen. `held`: a picture stands in for it while it gets its next shape, and `after` shows it in that shape. `come`: when the last picture was there.
  let site = null, still = null, after = null, sent = '', queued = 0, until = 0, open = false, wanted = false, held = false, come = 0, waits = null;
  window.device = Object.freeze({ send: tell, on: (name, f) => { on[name] = f; } });
  bridge.onEvent((name, data) => {
    if (name === 'guest') { const [what, value] = data, e = new Event('ipc-message'); e.channel = what; e.args = [value]; site?.dispatchEvent(e); }
    else if (name === 'came') site?.dispatchEvent(new Event('did-navigate'));
    else if (name === 'focus') site?.dispatchEvent(new Event('focus'));
    else if (name === 'still') picture(data);
    else if (name === 'shown') { if (wanted && !open) { open = true; look(); } }
    else if (name === 'hold') hold(data);
    else { if (name === 'device' || name === 'page') { if (after) { still = after; paint(); } held = false; after = waits = null; } on[name]?.(data); }
    watch();
  });

  // The drawing makes a <webview> and talks to it. Here it is an empty box that passes everything on.
  document.createElement = (name, ...more) => {
    const e = make(name, ...more); if (name !== 'webview') return e;
    e.send = (what, value) => tell('guest', [what, value]); e.focus = () => tell('front', 'page'); e.blur = () => tell('front', 'none'); still = null; open = false;
    return site = e;
  };
  const rules = new CSSStyleSheet();
  // The glass behind the screen, and the colour of the screen itself, leave out the place where the page shows through.
  rules.replaceSync(`#screen, #screen.dark, #app { background: none; } #hold { background: #fff; } #screen.dark #hold { background: #121214; } #site { background: none; } #site img { position: absolute; inset: 0; width: 100%; height: 100%; } #screen:not(.apart) #site img { visibility: hidden; }`);
  addEventListener('DOMContentLoaded', () => { document.adoptedStyleSheets = [rules]; new MutationObserver(watch).observe(document.body, { subtree: true, childList: true, attributes: true }); watch(); });
  const paint = () => { if (site) site.replaceChildren(...(still ? [still] : [])); };
  // Two pictures later, what was drawn just now is on the screen for sure.
  const soon = f => { let done = false; const go = () => { if (!done) { done = true; f(); } }; requestAnimationFrame(() => requestAnimationFrame(go)); setTimeout(go, 90); };

  // A picture is used once it can be drawn at once, or there would be a gap.
  async function picture({ src, nth, next }) {
    const img = new Image(), of = site; img.decoding = 'sync'; img.src = src; try { await img.decode(); } catch { return tell('pictured', nth); }
    if (of !== site) return;
    if (next) { after = img; return tell('pictured', nth); }
    still = img; paint(); come = performance.now(); if (waits) { const go = waits; waits = null; go(); } else tell('pictured', nth);
  }
  // The phone is about to turn or to become another one. Covers the page with a picture of how it is now, so that it can take its next shape unseen.
  function hold(fresh) {
    const cover = () => { held = true; look(); soon(() => { if (held) tell('covered'); }); };
    after = null; if (!site) return tell('covered'); if (fresh && still && performance.now() - come < 1500) cover(); else waits = cover;
  }

  // Looks again on every picture for as long as something may be moving.
  function watch() { until = performance.now() + 700; if (!queued) next(); }
  const next = () => { queued = 1; let done = false; const go = () => { if (done) return; done = true; queued = 0; look(); if (performance.now() < until || moving()) next(); }; requestAnimationFrame(go); setTimeout(go, 60); };
  const moving = () => document.getAnimations().some(a => a.playState === 'running' && a.effect?.getComputedTiming().endTime !== Infinity);
  const flat = e => { const t = getComputedStyle(e); return t.transform === 'none' && t.opacity === '1' && t.translate === 'none'; };
  const own = '#bars button, #keys, #ask, #sorry, #shelf, #bar, .edge, .knob';
  function look() {
    const $ = s => document.querySelector(s), rig = $('#rig'), screen = $('#screen'), app = $('#app'), hold = $('#hold'), sys = $('#sys'), back = $('#back'); if (!rig || !site?.isConnected || !screen.style.width) return;
    const m = /^matrix\(([\d.e-]+), 0, 0, ([\d.e-]+), 0, 0\)$/.exec(getComputedStyle(rig).transform), k = getComputedStyle(rig).transform === 'none' ? 1 : m && m[1] === m[2] ? +m[1] : 0, want = +(/scale\(([\d.]+)\)/.exec(rig.style.transform)?.[1] ?? 1);
    // While the phone turns, folds or shrinks into its icon, the page cannot follow. A picture of it does that.
    wanted = !held && Math.abs(k - want) < 1e-4 && getComputedStyle(rig).opacity === '1' && flat(app) && flat(document.body) && sys.dataset.at === 'app' && !site.classList.contains('away');
    if (!wanted) open = false; // and back again only when the app says that the page is there
    const seen = open;
    if (screen.classList.contains('apart') === seen) screen.classList.toggle('apart', !seen);
    const w = parseFloat(screen.style.width), h = parseFloat(screen.style.height), x = parseFloat(screen.style.left), y = parseFloat(screen.style.top), radius = getComputedStyle(screen), r = ['TopLeft', 'TopRight', 'BottomRight', 'BottomLeft'].map(c => (parseFloat(radius[`border${c}Radius`]) || 0));
    const box = (l, t, rr, b, c = [0, 0, 0, 0]) => `M${l + c[0]} ${t}H${rr - c[1]}A${c[1]} ${c[1]} 0 0 1 ${rr} ${t + c[1]}V${b - c[2]}A${c[2]} ${c[2]} 0 0 1 ${rr - c[2]} ${b}H${l + c[3]}A${c[3]} ${c[3]} 0 0 1 ${l} ${b - c[3]}V${t + c[0]}A${c[0]} ${c[0]} 0 0 1 ${l + c[0]} ${t}Z`;
    const put = (e, v) => { if (e.dataset.cut !== v) { e.dataset.cut = v; e.style.clipPath = v; } }, at = getComputedStyle(site), sx = parseFloat(at.left) || 0, sy = parseFloat(at.top) || 0, sw = parseFloat(at.width) || 0, sh = parseFloat(at.height) || 0;
    put(back, seen ? `path(evenodd, "${box(-300, -300, w + 900, h + 900)}${box(x, y, x + w, y + h, r)}")` : 'none');
    put(hold, seen ? `path(evenodd, "${box(-9, -9, w + 9, h + 9)}${box(Math.max(0, sx), Math.max(0, sy), Math.min(w, sx + sw), Math.min(h, sy + sh))}")` : 'none');
    const o = rig.getBoundingClientRect(), place = { x: o.x + (x + sx) * want, y: o.y + (y + sy) * want, w: sw, h: sh, k: want, seen: wanted, glass: { x: o.x + x * want, y: o.y + y * want, w: w * want, h: h * want, r: Math.min(...r) * want }, covers: [] };
    if (held) return;
    if (!wanted) { const stamp = JSON.stringify([sw, sh, want]); if (stamp !== sent) { sent = stamp; soon(() => { if (sent === stamp && !wanted && !held) tell('hole', place); }); } return; }
    for (const e of document.querySelectorAll(own)) { const c = getComputedStyle(e); if (e.hidden || c.pointerEvents === 'none' || c.visibility === 'hidden') continue; const b = e.getBoundingClientRect(); if (b.width && b.height) place.covers.push([b.x, b.y, b.width, b.height].map(n => Math.round(n * 10) / 10)); }
    const stamp = JSON.stringify(place); if (stamp !== sent) { sent = stamp; tell('hole', place); }
  }

  // Before something moves, the app takes a picture of the page. Whatever types in the drawing itself needs the keyboard first.
  addEventListener('pointerdown', () => tell('picture'), true);
  addEventListener('focusin', e => { if (e.target instanceof Element && e.target.closest('#ask input, #shelf')) tell('front', 'drawing'); }, true);
})();
