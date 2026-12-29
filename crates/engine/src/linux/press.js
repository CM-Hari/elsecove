// A click at a place of the page, as far as a script can make one: every event a mouse would cause, in the same order, and then what the click does.
let root = document, frame = window, px = x, py = y, el = root.elementFromPoint(px, py);
for (;;) {
  if (el?.shadowRoot) { const inner = el.shadowRoot.elementFromPoint(px, py); if (inner && inner !== el) { el = inner; continue; } }
  // Frames of the same site only: nobody can reach into the others.
  if (el?.tagName === 'IFRAME') { let doc = null; try { doc = el.contentDocument; } catch {} if (doc) { const r = el.getBoundingClientRect(); px -= r.left + el.clientLeft; py -= r.top + el.clientTop; root = doc; frame = el.contentWindow; const inner = doc.elementFromPoint(px, py); if (inner) { el = inner; continue; } } }
  break;
}
if (!el) return 'nothing';
const common = { bubbles: true, cancelable: true, composed: true, view: frame, clientX: px, clientY: py, screenX: px, screenY: py };
const send = (kind, more) => el.dispatchEvent(new (kind.startsWith('pointer') ? frame.PointerEvent : frame.MouseEvent)(kind, { ...common, ...(kind.startsWith('pointer') ? { pointerId: 1, pointerType: 'mouse', isPrimary: true } : {}), ...more }));
for (const kind of ['pointerover', 'pointerenter', 'mouseover', 'mouseenter', 'pointermove', 'mousemove']) send(kind, { button: kind.startsWith('pointer') ? -1 : 0 });
if (!click) return 'moved';
send('pointerdown', { buttons: 1, detail: 1 });
const goes = send('mousedown', { buttons: 1, detail: 1 });
if (goes) {
  const takes = el.closest('a[href], button, input, select, textarea, summary, [tabindex], [contenteditable=""], [contenteditable="true"]') ?? el.closest('label')?.control;
  if (takes) takes.focus({ preventScroll: true }); else root.activeElement?.blur?.();
  const at = root.caretRangeFromPoint?.(px, py);
  if (at && el.isContentEditable) { const s = frame.getSelection(); s.removeAllRanges(); s.addRange(at); }
}
send('pointerup', { detail: 1 }); send('mouseup', { detail: 1 });
if (el.isConnected) send('click', { detail: 1 });
return 'clicked';
