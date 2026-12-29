// Draws the body of a phone or tablet from its real measurements: metal, buttons, black border, camera. All of it is our own drawing. No maker's artwork is used.
import { edges, metal } from './devices.mjs';

const n = v => Math.round(v * 100) / 100;
// Apple's corners are not quarter circles: they start turning earlier and more gently. These are the well-known numbers for that curve.
const SOFT = [[1.52866498, 0], [1.08849296, 0], [.86840694, 0], [.63149379, .07491139], [.37282383, .16905956], [.16905956, .37282383], [.07491139, .63149379], [0, .86840694], [0, 1.08849296], [0, 1.52866498]];
// `r` is one radius, or four: top left, top right, bottom right, bottom left. Half an iPhone Duo is square where it folds.
const four = r => (Array.isArray(r) ? r : [r, r, r, r]), much = (r, f) => four(r).map(f), less = (r, by) => much(r, v => Math.max(0, v - by));
function shape(x, y, w, h, r, soft) {
  const R = much(r, v => Math.max(0, Math.min(v, w / 2, h / 2))), [a, b, c, d] = R, X = x + w, Y = y + h, most = Math.max(...R); if (most < .5) return `M${n(x)} ${n(y)}h${n(w)}v${n(h)}h${n(-w)}z`;
  const arc = (r, dx, dy) => `a${n(r)} ${n(r)} 0 0 1 ${n(dx * r)} ${n(dy * r)}`;
  if (!soft || most * 1.53 * 2 > Math.min(w, h)) return `M${n(x + a)} ${n(y)}H${n(X - b)}${arc(b, 1, 1)}V${n(Y - c)}${arc(c, -1, 1)}H${n(x + d)}${arc(d, -1, -1)}V${n(y + a)}${arc(a, 1, -1)}z`;
  const corner = (px, py, sx, sy, r, list) => list.map(([a, b]) => `${n(px + sx * a * r)} ${n(py + sy * b * r)}`), curve = p => `C${p[1]} ${p[2]} ${p[3]}C${p[4]} ${p[5]} ${p[6]}C${p[7]} ${p[8]} ${p[9]}`, back = SOFT.toReversed();
  return `M${n(x + 1.52866498 * a)} ${n(y)}${[corner(X, y, -1, 1, b, SOFT), corner(X, Y, -1, -1, c, back), corner(x, Y, 1, -1, d, SOFT), corner(x, y, 1, 1, a, back)].map(p => `L${p[0]}${curve(p)}`).join('')}z`;
}
export function measure(d) { const e = edges(d); return { ...e, w: d.w + e.l + e.r, h: d.h + e.t + e.b, round: d.round ?? d.corner + (e.l + Math.min(e.t, e.b)) / 2 }; }
// The same four corners for CSS, once the device lies on its side.
export const corners = (r, turned, k = 1) => { const [a, b, c, d] = much(r, v => `${n(v * k)}px`); return (turned ? [b, c, d, a] : [a, b, c, d]).join(' '); };
// Where to press each button: a comfortable strip over the metal, much larger than the sliver you see. A volume rocker is two buttons in one.
export function knobs(d, turned) {
  const m = measure(d), OUT = 11, list = [];
  for (const [i, [side, where, long, role]] of d.keys.entries()) {
    const c = where * d.per, L = Math.max(long * d.per + 6, 34), inn = Math.min(16, side === 'l' ? m.l : side === 'r' ? m.r : side === 't' ? m.t : m.b);
    for (const [part, from, len] of role === 'rocker' ? [['up', c - L / 2, L / 2], ['down', c, L / 2]] : [[role, c - L / 2, L]]) {
      const r = side === 'l' ? [-OUT, from, OUT + inn, len] : side === 'r' ? [m.w - inn, from, OUT + inn, len] : side === 't' ? [from, -OUT, len, OUT + inn] : [from, m.h - inn, len, OUT + inn];
      list.push({ i, role: part, side: turned ? { l: 'b', r: 't', t: 'l', b: 'r' }[side] : side, x: turned ? r[1] : r[0], y: turned ? m.w - r[0] - r[2] : r[1], w: turned ? r[3] : r[2], h: turned ? r[2] : r[3] });
    }
  }
  if (d.cut?.kind === 'home') { const x = m.l + d.w / 2, y = m.h - m.b / 2 + 1, R = 38; list.push({ i: -1, role: 'home', side: 'round', x: (turned ? y : x) - R, y: (turned ? m.w - x : y) - R, w: 2 * R, h: 2 * R }); }
  return list;
}

// Everything is drawn upright. Turned to the left, the same drawing is laid on its side.
const lay = (m, turned, defs, body) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${turned ? `-8 -8 ${n(m.h + 16)} ${n(m.w + 16)}` : `-8 -8 ${n(m.w + 16)} ${n(m.h + 16)}`}"><defs>${defs}</defs><g${turned ? ` transform="matrix(0 -1 1 0 0 ${n(m.w)})"` : ''}>${body}</g></svg>`;

// The black glass inside the metal. A phone that flips shut has its hinge along the top, so there the metal is wider.
function pane(d, m, i, soft) { const more = d.hinge ? (d.hinge - d.rim) * d.per : 0; return shape(i, i + more, m.w - 2 * i, m.h - 2 * i - more, less(m.round, i), soft); }

export function drawBack(d, colour, turned) {
  const m = measure(d), soft = d.os !== 'android', [, main, light, dark] = metal(colour) ?? metal(d.metals[0]), band = d.rim * d.per, out = .45 * d.per, at = v => v * d.per;
  // Each button is a group of its own, so that it can sink into the metal when you press it.
  const keys = d.keys.map(([side, where, long, role], i) => {
    const p = role === 'camera' ? .6 : out, len = at(long), c = at(where), r = Math.min(1.6, p), hw = inner => `<g class="hw ${side} ${role}" data-i="${i}">${inner}</g>`;
    if (side === 't' || side === 'b') return hw(`<rect x="${n(c - len / 2)}" y="${n(side === 't' ? -p : m.h - 4)}" width="${n(len)}" height="${n(p + 4)}" rx="${n(r)}" fill="url(#${side === 't' ? 'kv' : 'kw'})"/>`);
    const left = side === 'l'; return hw(`<rect x="${n(left ? -p : m.w - 4)}" y="${n(c - len / 2)}" width="${n(p + 4)}" height="${n(len)}" rx="${n(r)}" fill="url(#${left ? 'kl' : 'kr'})"/><path d="M${n(left ? -p + .3 : m.w + p - .3)} ${n(c - len / 2 + 1.6)}v${n(len - 3.2)}" stroke="${light}" stroke-opacity=".55" stroke-width=".5"/>${role === 'silent' ? `<rect class="orange" x="${n(-p)}" y="${n(c - len / 2 + 1)}" width="1.6" height="${n(len - 2)}" rx=".8" fill="#ff7a1a"/>` : ''}`);
  }).join('');
  // Thin breaks in the metal, where the antennas are.
  const gap = 1.1 * d.per, low = Math.max(...four(m.round)) * 1.62, breaks = d.kind === 'phone' && d.rim > 1 ? [[0, low, band, gap], [m.w - band, low, band, gap], [0, m.h - low - gap, band, gap], [m.w - band, m.h - low - gap, band, gap]].map(([x, y, w, h]) => `<rect x="${n(x)}" y="${n(y)}" width="${n(w)}" height="${n(h)}" fill="${dark}" fill-opacity=".34"/>`).join('') : '';
  const lin = (id, x2, y2, stops) => `<linearGradient id="${id}" x1="0" y1="0" x2="${x2}" y2="${y2}">${stops.map(([o, c, a]) => `<stop offset="${o}" stop-color="${c}"${a == null ? '' : ` stop-opacity="${a}"`}/>`).join('')}</linearGradient>`;
  const defs = lin('metal', 0, 1, [[0, light], [.035, main], [.3, main], [.52, light], [.74, main], [.965, main], [1, dark]]) + lin('side', 1, 0, [[0, '#fff', .34], [.02, '#fff', 0], [.985, '#000', 0], [1, '#000', .28]]) + lin('kl', 1, 0, [[0, dark], [.35, light], [1, main]]) + lin('kr', 1, 0, [[0, main], [.6, light], [1, dark]]) + lin('kv', 0, 1, [[0, dark], [.35, light], [1, main]]) + lin('kw', 0, 1, [[0, main], [.6, light], [1, dark]]) + lin('sheen', 1, 1, [[0, '#fff', .22], [.18, '#fff', .05], [.6, '#fff', .02], [1, '#fff', .12]]);
  const ring = i => shape(i, i, m.w - 2 * i, m.h - 2 * i, less(m.round, i), soft), glass = i => pane(d, m, i, soft), seam = d.hinge ? `<path d="M1 ${n(at(2.25))}H${n(m.w - 1)}" stroke="${dark}" stroke-width="1.6"/><path d="M1 ${n(at(2.25) + 1.3)}H${n(m.w - 1)}" stroke="${light}" stroke-opacity=".6" stroke-width=".7"/>` : '';
  return lay(m, turned, defs, `${keys}<path d="${ring(0)}" fill="url(#metal)"/><path d="${ring(0)}" fill="url(#side)"/>${breaks}<path d="${ring(.35)}" fill="none" stroke="${dark}" stroke-width=".7"/><path d="${ring(1.5)}" fill="none" stroke="${light}" stroke-opacity=".75" stroke-width=".8"/>`
    + `${seam}<path d="${glass(band - 1.1)}" fill="${dark}"/><path d="${glass(band)}" fill="#050506"/><path d="${glass(band + .5)}" fill="none" stroke="url(#sheen)" stroke-width="1"/>`);
}

// The black border lies over the page, so the page takes the exact shape of the real screen.
export function drawFront(d, turned) {
  const m = measure(d), soft = d.os !== 'android', band = d.rim * d.per, x = m.l, y = m.t, i = band + 1.4, c = d.cut ?? {}, mid = x + d.w / 2;
  const lens = (cx, cy, r) => `<circle cx="${n(cx)}" cy="${n(cy)}" r="${n(r)}" fill="#0a0b10"/><circle cx="${n(cx)}" cy="${n(cy)}" r="${n(r * .62)}" fill="url(#lens)"/><circle cx="${n(cx - r * .2)}" cy="${n(cy - r * .24)}" r="${n(r * .13)}" fill="#a9c1ff" fill-opacity=".55"/>`;
  const slit = (w, cy) => `<rect x="${n(mid - w / 2)}" y="${n(cy - 1.2)}" width="${w}" height="2.4" rx="1.2" fill="#1d1d20"/><rect x="${n(mid - w / 2)}" y="${n(cy + .5)}" width="${w}" height=".7" rx=".35" fill="#fff" fill-opacity=".08"/>`;
  let more = '';
  if (c.kind === 'island') more = `<rect x="${n(mid - c.w / 2)}" y="${n(y + c.y)}" width="${c.w}" height="${c.h}" rx="${n(c.h / 2)}" fill="#000"/>${lens(mid + c.w / 2 - c.h / 2, y + c.y + c.h / 2, 6.4)}`;
  if (c.kind === 'hole') more = `<circle cx="${n(x + (c.x ?? d.w / 2))}" cy="${n(y + c.y + c.h / 2)}" r="${n(c.h / 2)}" fill="#000"/>${lens(x + (c.x ?? d.w / 2), y + c.y + c.h / 2, c.h * .27)}`;
  if (c.kind === 'notch') { const w = c.w, h = c.h, s = 7, r = 20, L = mid - w / 2; more = `<path d="M${n(L - s)} ${n(y - 1)}q${s} 1 ${s} ${s + 1}V${n(y + h - r)}q0 ${r} ${r} ${r}h${n(w - 2 * r)}q${r} 0 ${r} ${-r}V${n(y + s)}q0 ${-s} ${s} ${-s - 1}z" fill="#000"/><rect x="${n(mid - 24)}" y="${n(y + 5)}" width="48" height="4.6" rx="2.3" fill="#17171a"/>${lens(mid + w / 2 - 32, y + 16, 5.2)}`; }
  if (c.kind === 'drop') more = `<path d="M${n(mid - c.w * .95)} ${n(y - 1)}q${n(c.w * .42)} 1 ${n(c.w * .47)} ${n(c.h * .45)}a${n(c.w * .48)} ${n(c.w * .48)} 0 0 0 ${n(c.w * .96)} 0q${n(c.w * .05)} ${n(-c.h * .45)} ${n(c.w * .47)} ${n(-c.h * .45)}z" fill="#000"/>${lens(mid, y + c.h * .42, 5)}`;
  if (c.kind === 'eye') more = lens(m.w - m.r / 2 - band / 4, m.h * c.at, Math.min(4.6, m.r * .1));
  if (c.kind === 'lenses') more = c.at.map(([cx, cy, r], i) => { const X = n(x + cx), Y = n(y + cy); return r < 20 ? `<circle cx="${X}" cy="${Y}" r="${r}" fill="#060607"/><circle cx="${X}" cy="${Y}" r="${n(r * .7)}" fill="#f4ecd2"/><circle cx="${X}" cy="${Y}" r="${n(r * .42)}" fill="#fffbe9"/>` : `<circle cx="${X}" cy="${Y}" r="${r}" fill="#060607"/><circle cx="${X}" cy="${Y}" r="${n(r - 1.6)}" fill="none" stroke="url(#ringed)" stroke-width="2.2"/><circle cx="${X}" cy="${Y}" r="${n(r * .74)}" fill="#0d0e13"/>${lens(x + cx, y + cy, r * .56)}`; }).join('');
  if (c.kind === 'home') { const cy = m.h - m.b / 2 + 1; more = `<circle cx="${n(mid)}" cy="${n(cy)}" r="35" fill="#08080a"/><circle cx="${n(mid)}" cy="${n(cy)}" r="35" fill="none" stroke="url(#ringed)" stroke-width="2"/>${lens(mid - 44, m.t * .52, 5)}<rect x="${n(mid - 26)}" y="${n(m.t * .52 - 3)}" width="52" height="6" rx="3" fill="#1b1b1e"/>`; }
  if (d.kind === 'phone' && !d.duo && !['home', 'notch', 'lenses'].includes(c.kind)) more += slit(d.os === 'android' ? 34 : 54, band + Math.min(3.4, (y - band) / 2));
  if (d.fold || d.crease) { const across = d.crease === 'across'; more += `<rect x="${n(across ? x : mid - 9)}" y="${n(across ? y + d.h / 2 - 9 : y)}" width="${across ? d.w : 18}" height="${across ? 18 : d.h}" fill="url(#${across ? 'foldv' : 'foldh'})"/>`; }
  const defs = `<radialGradient id="lens"><stop offset="0" stop-color="#2a3a63"/><stop offset=".6" stop-color="#10162a"/><stop offset="1" stop-color="#05060a"/></radialGradient><linearGradient id="ringed" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#6b6b70"/><stop offset=".5" stop-color="#2a2a2e"/><stop offset="1" stop-color="#77777c"/></linearGradient>`
    + ['foldh', 'foldv'].map((id, i) => `<linearGradient id="${id}" x1="0" y1="0" x2="${1 - i}" y2="${i}"><stop offset="0" stop-color="#000" stop-opacity="0"/><stop offset=".42" stop-color="#000" stop-opacity=".07"/><stop offset=".5" stop-color="#fff" stop-opacity=".1"/><stop offset=".6" stop-color="#000" stop-opacity=".05"/><stop offset="1" stop-color="#000" stop-opacity="0"/></linearGradient>`).join('');
  return lay(m, turned, defs, `<path fill-rule="evenodd" fill="#050506" d="${pane(d, m, i, soft)}${shape(x, y, d.w, d.h, d.corner, soft)}"/>${more}`);
}

// A small outline for the list of devices.
export function drawMini(d, tall) {
  const m = measure(d), k = tall / m.h, w = m.w * k, e = Math.max(1.4, m.l * k), c = d.cut ?? {}, sx = (m.w - 2 * e / k) / d.w, dark = 'currentColor';
  const cut = c.kind === 'lenses' ? c.at.slice(0, 2).map(([x, y, r]) => `<circle cx="${n(e + x * k * sx)}" cy="${n((m.t + y) * k)}" r="${n(r * k * .8)}" fill="${dark}"/>`).join('') : c.kind === 'island' ? `<rect x="${n(w / 2 - c.w * k / 2)}" y="${n(m.t * k + c.y * k)}" width="${n(c.w * k)}" height="${n(Math.max(1.6, c.h * k))}" rx="1.6" fill="${dark}"/>` : c.kind === 'hole' ? `<circle cx="${n(c.x ? e + c.x * k * sx : w / 2)}" cy="${n(m.t * k + (c.y + c.h / 2) * k)}" r="1.1" fill="${dark}"/>` : c.kind === 'notch' || c.kind === 'drop' ? `<rect x="${n(w / 2 - c.w * k / 2)}" y="${n(m.t * k - 1)}" width="${n(c.w * k)}" height="${n(c.h * k + 1)}" rx="1.5" fill="${dark}"/>` : c.kind === 'home' ? `<circle cx="${n(w / 2)}" cy="${n(tall - m.b * k / 2)}" r="${n(35 * k)}" fill="none" stroke="${dark}" stroke-width=".8"/>` : '';
  const t = Math.max(1.4, m.t * k), b = Math.max(1.4, m.b * k);
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${n(w)} ${n(tall)}" width="${n(w)}" height="${n(tall)}"><path fill="${dark}" fill-rule="evenodd" d="${shape(0, 0, w, tall, much(m.round, v => v * k))}${shape(e, t, w - 2 * e, tall - t - b, much(d.corner, v => Math.max(0, v * k - .4)))}"/>${cut}${d.fold || d.crease ? `<path d="${d.crease ? `M${n(e)} ${n(tall / 2)}H${n(w - e)}` : `M${n(w / 2)} ${n(t)}V${n(tall - b)}`}" stroke="${dark}" stroke-opacity=".35" stroke-width=".7"/>` : ''}</svg>`;
}
