// Runs inside a page, out of reach of the page's own scripts. Finds what is under the mouse, holds on to what you picked, and tries changes on it.
(() => {
  const S = globalThis.__pick ??= { held: null, below: [], was: new Map(), text: null };
  const frame = d => { try { return d.defaultView?.frameElement ?? null; } catch { return null; } }; // of another site: out of reach, so it is picked as a whole
  const inside = e => { try { return e.shadowRoot ?? (/^i?frame$/.test(e.localName) ? e.contentDocument : null); } catch { return null; } };
  const corner = e => { let x = 0, y = 0; for (let f = frame(e.ownerDocument); f; f = frame(f.ownerDocument)) { const r = f.getBoundingClientRect(); x += r.left + f.clientLeft; y += r.top + f.clientTop; } return { x, y }; };
  const under = (x, y) => {
    let e = document.elementFromPoint(x, y);
    for (let i = 0; e && i < 100; i++) {
      const root = inside(e); if (!root) break;
      const c = corner(root.nodeType === 9 ? root.documentElement ?? e : e), next = root.elementFromPoint(x - c.x, y - c.y); if (!next || next === e) break; e = next;
    }
    return e;
  };
  const box = e => {
    const r = e.getBoundingClientRect(), c = corner(e), s = e.ownerDocument.defaultView.getComputedStyle(e), sides = (a, b = '') => ['Top', 'Right', 'Bottom', 'Left'].map(d => parseFloat(s[a + d + b]) || 0), n = v => Math.abs(v - Math.round(v)) < .02 ? Math.round(v) : Math.round(v * 100) / 100;
    const name = `${e.localName}${e.id ? `#${e.id}` : ''}${[...e.classList].map(x => `.${x}`).join('')}`;
    return { x: r.x + c.x, y: r.y + c.y, width: r.width, height: r.height, border: sides('border', 'Width'), padding: sides('padding'), name: name.length > 60 ? `${name.slice(0, 59)}…` : name, size: `${n(r.width)} × ${n(r.height)}` };
  };
  // The way from the page's top to an element. The page's own world cannot be handed the element itself, but it can walk there.
  const way = e => {
    const steps = [];
    for (let x = e; x;) {
      const up = x.parentElement ?? x.getRootNode(); steps.unshift([...up.children].indexOf(x)); if (up.nodeType === 1) { x = up; continue; }
      if (up.host) { steps.unshift('shadow'); x = up.host; } else { x = frame(up); if (x) steps.unshift('frame'); }
    }
    return steps;
  };
  const hold = (e, below) => { S.held = e; S.below = below; S.was.clear(); S.text = null; return { way: way(e), below: below.length }; };
  S.look = (x, y) => { const e = under(x, y); return e && box(e); };
  S.take = (x, y) => { const e = under(x, y); return e && hold(e, []); };
  S.move = to => {
    if (to === 'down') { const b = [...S.below], e = b.pop(); return e ? hold(e, b) : null; }
    const p = S.held?.parentElement ?? S.held?.getRootNode().host; return p && p !== p.ownerDocument.documentElement ? hold(p, [...S.below, S.held]) : null;
  };
  S.now = () => (S.held?.isConnected ? box(S.held) : null);
  const put = (k, [v, how]) => { if (v) S.held.style.setProperty(k, v, how); else S.held.style.removeProperty(k); };
  // Nothing as a value means: as it was.
  S.set = list => { for (const [k, v] of list) { const s = S.held.style; if (!S.was.has(k)) S.was.set(k, [s.getPropertyValue(k), s.getPropertyPriority(k)]); put(k, v === null ? S.was.get(k) : [v, 'important']); } return true; };
  S.say = t => { const f = S.held.firstChild; if (f) { S.text ??= f.data; f.data = t ?? S.text; } return true; };
  S.undo = () => {
    if (!S.held) return true; for (const [k, was] of S.was) put(k, was); if (S.was.size && !S.held.getAttribute('style')) S.held.removeAttribute('style');
    if (S.text !== null && S.held.firstChild) S.held.firstChild.data = S.text; S.was.clear(); S.text = null; return true;
  };
  S.drop = () => { S.held = null; S.below = []; return true; };
  S.find = sel => { const e = document.querySelector(sel); e?.scrollIntoView({ block: 'center', behavior: 'instant' }); return e && box(e); };
  return true;
})();
