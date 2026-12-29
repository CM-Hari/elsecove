// Makes a page believe it is on a phone. It runs before the page's own scripts and the page can see what it changes, as on any device.
((facts) => {
  'use strict';
  const g = window, key = Symbol.for('own.phone');
  if (g[key]) return g[key](facts);
  let now = facts;
  const { defineProperty } = Object, put = (on, name, get) => { try { defineProperty(on, name, { get, configurable: true, enumerable: true }); } catch {} }, fix = (on, name, value) => { try { defineProperty(on, name, { value, configurable: true, writable: true }); } catch {} };
  defineProperty(g, key, { value: next => { const other = next.turned !== now.turned; now = next; if (other) { g.dispatchEvent(new Event('orientationchange')); g.screen.orientation?.dispatchEvent(new Event('change')); } } });

  // ---- what it is ----
  for (const [name, get] of Object.entries({ width: () => now.w, height: () => now.h, availWidth: () => now.w, availHeight: () => now.h, availLeft: () => 0, availTop: () => 0 })) put(Screen.prototype, name, get);
  put(g, 'devicePixelRatio', () => now.ratio);
  if (g.ScreenOrientation) { put(ScreenOrientation.prototype, 'type', () => (now.turned ? 'landscape-primary' : 'portrait-primary')); put(ScreenOrientation.prototype, 'angle', () => (now.turned ? 90 : 0)); }
  put(g, 'orientation', () => (now.turned ? 90 : 0));
  const N = Navigator.prototype; put(N, 'platform', () => now.platform); put(N, 'maxTouchPoints', () => 5); put(N, 'vendor', () => (now.apple ? 'Apple Computer, Inc.' : 'Google Inc.'));
  if (now.apple) { put(N, 'standalone', () => false); defineProperty(HTMLMediaElement.prototype, 'volume', { get: () => 1, set() {}, configurable: true, enumerable: true }); } // there only the buttons change how loud it is
  else {
    try { delete N.standalone; } catch {}
    if (now.hints && g.isSecureContext) { const h = now.hints, brands = h.brands, low = { brands, mobile: h.mobile, platform: h.platform }; put(N, 'userAgentData', () => ({ ...low, toJSON: () => low, getHighEntropyValues: async want => ({ ...low, ...Object.fromEntries(want.filter(k => k in h).map(k => [k, h[k]])) }) })); }
  }
  // Nothing on a phone can be bigger than its screen.
  for (const k of ['fullscreenEnabled', 'webkitFullscreenEnabled']) put(Document.prototype, k, () => false);
  for (const k of ['requestFullscreen', 'webkitRequestFullscreen', 'webkitRequestFullScreen']) fix(Element.prototype, k, () => Promise.reject(new TypeError('Full screen is not available')));
  const ask = g.matchMedia; fix(g, 'matchMedia', function matchMedia(q) { return ask.call(g, TURN(String(q), now)); });

  // ---- touch, which WebKit does not have on a Mac ----
  class Touch { constructor(d) { Object.assign(this, { identifier: 0, target: null, clientX: 0, clientY: 0, pageX: 0, pageY: 0, screenX: 0, screenY: 0, radiusX: 9, radiusY: 9, rotationAngle: 0, force: 1 }, d); } }
  class TouchList extends Array { item(i) { return this[i] ?? null; } }
  class TouchEvent extends UIEvent { constructor(type, d = {}) { super(type, d); for (const k of ['touches', 'targetTouches', 'changedTouches']) defineProperty(this, k, { value: TouchList.from(d[k] ?? []), enumerable: true }); for (const k of ['altKey', 'metaKey', 'ctrlKey', 'shiftKey']) defineProperty(this, k, { value: !!d[k], enumerable: true }); if (now.apple) { defineProperty(this, 'scale', { value: 1 }); defineProperty(this, 'rotation', { value: 0 }); } } }
  for (const [name, c] of Object.entries({ Touch, TouchList, TouchEvent })) if (!g[name]) fix(g, name, c);
  for (const kind of ['touchstart', 'touchmove', 'touchend', 'touchcancel']) for (const on of [g, Document.prototype, HTMLElement.prototype]) {
    const set = new WeakMap(), name = `on${kind}`; if (name in on) continue;
    defineProperty(on, name, { configurable: true, enumerable: true, get() { return set.get(this ?? g)?.[0] ?? null; }, set(f) { const me = this ?? g, old = set.get(me); if (old) me.removeEventListener(kind, old[1]); set.delete(me); if (typeof f === 'function') { const run = e => { if (f.call(me, e) === false) e.preventDefault(); }; set.set(me, [f, run]); me.addEventListener(kind, run); } } });
  }
  const create = Document.prototype.createEvent; fix(Document.prototype, 'createEvent', function createEvent(k) { return /^touchevents?$/i.test(k) ? new TouchEvent('') : create.call(this, k); });

  // ---- the mouse as a finger ----
  // Every press of the left button is a touch. The page gets the events a finger makes, in the order a phone sends them. The click at the end is the real one, so it may do what only a real click may.
  const SLOP = 10, quiet = e => { e.stopImmediatePropagation(); }, no = e => { e.stopImmediatePropagation(); e.preventDefault(); };
  let f = null, glide = 0, mute = 0, held = null;
  const grab = Element.prototype.setPointerCapture, drop = Element.prototype.releasePointerCapture;
  fix(Element.prototype, 'setPointerCapture', function setPointerCapture(id) { grab.call(this, id); if (f && !f.done) held = this; }); fix(Element.prototype, 'releasePointerCapture', function releasePointerCapture(id) { drop.call(this, id); if (held === this) held = null; });
  const finger = e => !e.isTrusted ? false : (e.pointerType === undefined || e.pointerType === 'mouse' || e.pointerType === '');
  const pointer = (type, e, more = {}) => { const over = !/enter|leave/.test(type); return (held ?? f.target).dispatchEvent(new PointerEvent(type, { bubbles: over, cancelable: over && type !== 'pointercancel', composed: true, view: g, clientX: e.clientX, clientY: e.clientY, screenX: e.screenX, screenY: e.screenY, pointerId: f.id, pointerType: 'touch', isPrimary: true, width: 18, height: 18, pressure: /down|move/.test(type) ? .5 : 0, button: type === 'pointermove' ? -1 : 0, buttons: /down|move/.test(type) ? 1 : 0, ...more })); };
  const touch = (type, e, cancelable = true) => { const t = new Touch({ identifier: f.id, target: f.target, clientX: e.clientX, clientY: e.clientY, pageX: e.clientX + scrollX, pageY: e.clientY + scrollY, screenX: e.screenX, screenY: e.screenY }), up = /end|cancel/.test(type); return f.target.dispatchEvent(new TouchEvent(type, { bubbles: true, cancelable, composed: true, view: g, touches: up ? [] : [t], targetTouches: up ? [] : [t], changedTouches: [t] })); };
  const mouse = (type, e) => f.target.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, composed: true, view: g, detail: type === 'mousemove' ? 0 : 1, clientX: e.clientX, clientY: e.clientY, screenX: e.screenX, screenY: e.screenY, button: 0, buttons: type === 'mousedown' ? 1 : 0 }));
  const up = e => e.parentElement ?? e.getRootNode?.().host ?? null;
  const field = e => e.closest?.('input:not([type=checkbox], [type=radio], [type=button], [type=submit], [type=reset], [type=range], [type=color], [type=file], [type=image]), textarea, [contenteditable]:not([contenteditable=false])');
  const native = e => e.closest?.('select, input[type=range], input[type=color], input[type=date], input[type=time], input[type=month], input[type=week], input[type=datetime-local], video[controls], audio[controls]');

  // What moves under the finger: the first thing around it that can go that way, and then only that one until you let go.
  function mover(from, x, y) {
    const across = Math.abs(x) > Math.abs(y), root = document.scrollingElement; let may = true;
    for (let e = from; e; e = up(e)) {
      const s = getComputedStyle(e), t = s.touchAction; if (t === 'none' || (across ? /^pan-(y|up|down)$|^pan-y pinch-zoom$/ : /^pan-(x|left|right)$|^pan-x pinch-zoom$/).test(t)) may = false; if (!may) return null;
      if (e === root || e === document.body && root === document.documentElement) continue;
      if (!/auto|scroll/.test(across ? s.overflowX : s.overflowY)) continue; const size = across ? e.scrollWidth - e.clientWidth : e.scrollHeight - e.clientHeight, at = across ? e.scrollLeft : e.scrollTop;
      if (size > 0 && (across ? (x > 0 ? s.direction === 'rtl' ? at > -size : at > 0 : s.direction === 'rtl' ? at < 0 : at < size - 1) : (y > 0 ? at > 0 : at < size - 1))) return e;
    }
    if (!root) return null; const s = [document.documentElement, document.body].filter(Boolean).map(getComputedStyle); return s.some(v => /hidden|clip/.test(across ? v.overflowX : v.overflowY)) ? null : root;
  }
  const by = (e, x, y) => e.scrollBy({ left: x, top: y, behavior: 'instant' });
  const free = e => { const s = getComputedStyle(e).scrollSnapType, was = e.style.scrollSnapType; if (!s || s === 'none') return () => {}; e.style.scrollSnapType = 'none'; return () => { e.style.scrollSnapType = was; e.scrollTo({ left: e.scrollLeft, top: e.scrollTop, behavior: 'smooth' }); }; };
  // It slows down as on a phone, and stops at the end of what can move. Positions are whole points, so what is left over goes into the next step.
  function fling(e, vx, vy, end) {
    let last = performance.now(), x = 0, y = 0; const stop = () => { glide = 0; end(); };
    const step = t => {
      const d = Math.max(0, Math.min(40, t - last)), slow = .998 ** d; last = t; x -= vx * d; y -= vy * d; vx *= slow; vy *= slow; const ax = Math.trunc(x), ay = Math.trunc(y), l = e.scrollLeft, u = e.scrollTop; x -= ax; y -= ay;
      if (ax || ay) { by(e, ax, ay); if (e.scrollLeft === l && e.scrollTop === u) return stop(); }
      if (Math.hypot(vx, vy) > .03) glide = requestAnimationFrame(step); else stop();
    };
    if (Math.hypot(vx, vy) > .05) glide = requestAnimationFrame(step); else stop();
  }

  function begin(e) {
    cancelAnimationFrame(glide); const stopped = glide !== 0; glide = 0; held = null; const target = e.composedPath()[0]; if (!(target instanceof Element)) return;
    f = { id: e.pointerId ?? 1, target, x: e.clientX, y: e.clientY, lastX: e.clientX, lastY: e.clientY, trail: [[e.timeStamp, e.clientX, e.clientY]], moved: false, tap: !stopped, way: null, scrolls: null, loose: null, done: false };
    pointer('pointerover', e); pointer('pointerenter', e); f.calm = pointer('pointerdown', e); if (!touch('touchstart', e)) { f.way = 'page'; f.tap = false; }
  }
  function move(e) {
    if (!f || f.done) return; const dx = e.clientX - f.x, dy = e.clientY - f.y; if (!f.moved && Math.hypot(dx, dy) < SLOP) return; const first = !f.moved; f.moved = true; f.tap = false;
    if (f.way !== 'scroll') pointer('pointermove', e); const mine = !touch('touchmove', e, f.way !== 'scroll');
    if (first && f.way === null) { if (mine) f.way = 'page'; else { f.scrolls = native(f.target) ? null : mover(f.target, dx, dy); f.way = f.scrolls ? 'scroll' : 'page'; if (f.scrolls) { pointer('pointercancel', e); pointer('pointerout', e); pointer('pointerleave', e); f.loose = free(f.scrolls); f.lastX = f.x; f.lastY = f.y; } } }
    if (f.way === 'scroll') by(f.scrolls, f.lastX - e.clientX, f.lastY - e.clientY);
    f.lastX = e.clientX; f.lastY = e.clientY; f.trail.push([e.timeStamp, e.clientX, e.clientY]); if (f.trail.length > 12) f.trail.shift();
  }
  function end(e, broken) {
    if (!f || f.done) return; f.done = true; const scrolled = f.way === 'scroll';
    if (!scrolled) { pointer(broken ? 'pointercancel' : 'pointerup', e); pointer('pointerout', e); pointer('pointerleave', e); }
    if (!touch(broken ? 'touchcancel' : 'touchend', e)) f.tap = false; held = null;
    if (scrolled) { const near = f.trail.filter(p => e.timeStamp - p[0] < 100), a = near[0], ms = a ? e.timeStamp - a[0] : 0; fling(f.scrolls, ms > 8 ? (e.clientX - a[1]) / ms : 0, ms > 8 ? (e.clientY - a[2]) / ms : 0, f.loose); }
    if (!f.tap || broken) { mute = performance.now() + 400; return; }
    if (f.calm) { mouse('mousemove', e); f.keep = mouse('mousedown', e); mouse('mouseup', e); }
    if (f.keep === false) return; const to = field(f.target), on = f.target.closest?.(now.apple ? '[tabindex]' : 'a[href], button, [tabindex], summary');
    if (to && to !== document.activeElement) { to.focus({ preventScroll: true }); try { if (to.isContentEditable) { const r = document.caretRangeFromPoint(e.clientX, e.clientY); if (r) { getSelection().removeAllRanges(); getSelection().addRange(r); } } else to.setSelectionRange(to.value.length, to.value.length); } catch {} } else if (!to && !native(f.target)) { if (on) on.focus({ preventScroll: true }); else document.activeElement?.blur?.(); }
  }
  const plain = e => finger(e) && !e.ctrlKey, listen = (kinds, run) => { for (const k of kinds.split(' ')) g.addEventListener(k, run, { capture: true, passive: false }); };
  listen('pointerdown', e => { if (e.button === 0 && plain(e)) { quiet(e); begin(e); } }); listen('pointermove', e => { if (!finger(e)) return; quiet(e); move(e); }); listen('pointerup', e => { if (finger(e) && f && !f.done) { quiet(e); end(e); } }); listen('pointercancel', e => { if (finger(e) && f && !f.done) { quiet(e); end(e, true); } });
  listen('mousedown', e => { if (e.button !== 0 || !plain(e) || !f) return; quiet(e); const to = field(f.target); if (!(native(f.target) || (to && to === document.activeElement))) e.preventDefault(); });
  listen('mousemove mouseup mouseover mouseout mouseenter mouseleave pointerover pointerout pointerenter pointerleave', e => { if (finger(e) && e.button <= 0) quiet(e); });
  listen('click', e => { if (!e.isTrusted || !e.detail) return; if (performance.now() < mute) { mute = 0; no(e); } else for (const [k, value] of [['pointerType', 'touch'], ['pointerId', f?.id ?? 1]]) defineProperty(e, k, { value, configurable: true }); }); listen('dblclick', e => { if (e.isTrusted) quiet(e); }); listen('dragstart', e => { if (e.isTrusted) no(e); }); listen('selectstart', e => { if (f && !f.done && (f.moved || !field(f.target))) e.preventDefault(); });
  listen('contextmenu', () => { if (f && !f.done) end({ clientX: f.lastX, clientY: f.lastY, screenX: 0, screenY: 0, timeStamp: performance.now() }, true); }); g.addEventListener('blur', e => { if (e.isTrusted && e.target === g && f && !f.done) end({ clientX: f.lastX, clientY: f.lastY, screenX: 0, screenY: 0, timeStamp: performance.now() }, true); }, true);
})
