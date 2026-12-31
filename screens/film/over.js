// The film of the welcome over the whole screen. At its end the dark spreads from the two dots, in their shapes, until it is as large as the app's window, and that window takes over from it.
import { act, calm, h } from './dom.js';
import { DOT, DOTS, logoSize, outline, piece, startFilm, upTo } from './film.js';

const box = document.querySelector('#welcome'), dots = { red: piece(DOTS.red, 'dot red'), blue: piece(DOTS.blue, 'dot blue') }, film = h('div', { class: 'film' });
const doors = { red: h('div', { class: 'door' }), blue: h('div', { class: 'door' }) }, rail = h('div', { class: 'rail' }), frame = h('div', { class: 'frame' }, doors.red, doors.blue, h('div', { class: 'setup-steps' }, rail)), skip = h('button', { class: 'skip', onclick: () => leave() }, 'Skip');
let playing = null, over = false;
box.append(h('div', { class: 'dim' }), frame, film, dots.red, dots.blue, skip); upTo(860);

// Where the dots stand in the first step. The frame lays it out like the window itself does.
const spots = () => { const r = rail.getBoundingClientRect(), y = r.y + r.height / 2; return [[r.x + DOT / 2, y], [r.right - DOT / 2, y], DOT / (DOTS.red[0][3] * logoSize())]; };
function spread({ move, name, from, to }) {
  const r = frame.getBoundingClientRect(), k = logoSize(), far = Math.hypot(r.width, r.height) / (150 * k) * 2.4, STEPS = 24;
  for (const w of ['red', 'blue']) {
    const [x, y] = name(w), at = t => ({ clipPath: `path("${outline(w, k * far ** (t < .5 ? 2 * t * t : 1 - (2 - 2 * t) ** 2 / 2), x - r.x, y - r.y)}")` });
    move(doors[w], [[from, { opacity: 0, ...at(0) }], [from, { opacity: 1, ...at(0) }], ...Array.from({ length: STEPS }, (_, i) => [from + (to - from) * (i + 1) / STEPS, { opacity: 1, ...at((i + 1) / STEPS) }])]);
  }
}

// Also when it is skipped: then the dark is simply there.
function ended() {
  if (over) return; over = true; for (const w in doors) doors[w].style.opacity = 1; const [red, blue, s] = spots(), k = logoSize();
  for (const [w, [x, y], r] of [['red', red, -4], ['blue', blue, 4]]) { dots[w].style.transition = 'none'; dots[w].style.transform = `translate(${x - DOTS[w][0][2] * k / 2}px, ${y - DOTS[w][0][3] * k / 2}px) rotate(${r}deg) scale(${s})`; }
  act('filmed');
}
function leave() {
  if (over || !playing) return; const quick = { duration: 260, easing: 'ease', fill: 'both' }, seen = [film, dots.red, dots.blue].map(e => e.animate([{ opacity: getComputedStyle(e).opacity }, { opacity: 0 }], quick));
  seen[0].onfinish = () => { playing.stop(); for (const a of seen.slice(1)) a.cancel(); for (const e of [frame, dots.red, dots.blue]) e.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 260, easing: 'ease' }); };
}
window.bridge.onEvent((name, r) => {
  if (name === 'frame') {
    for (const [k, v] of [['left', r.x], ['top', r.y], ['width', r.width], ['height', r.height]]) frame.style[k] = `${v}px`;
    if (playing || over) return; if (calm()) return ended(); box.classList.add('on'); playing = startFilm(film, dots, spots, ended, spread); box.focus({ preventScroll: true });
  } else if (name === 'leave') { box.classList.add('leaving'); setTimeout(() => act('left'), 640); }
});
addEventListener('keydown', e => { if (e.key === 'Escape') { e.preventDefault(); leave(); } });
act('ready');
