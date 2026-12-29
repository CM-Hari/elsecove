// The glass in the app's pictures was drawn in sea green. This turns it to the colour of a space and leaves greys, light and shade alone: it keeps the grey axis and turns the plane of colours around it.
const linear = (L, C, H) => { const r = H * Math.PI / 180, a = C * Math.cos(r), b = C * Math.sin(r), l = (L + .3963377774 * a + .2158037573 * b) ** 3, m = (L - .1055613458 * a - .0638541728 * b) ** 3, s = (L - .0894841775 * a - 1.291485548 * b) ** 3; return [4.0767416621 * l - 3.3077115913 * m + .2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - .3413193965 * s, -.0041960863 * l - .7034186147 * m + 1.707614701 * s]; };
const tint = (h, k = 1) => { const c = linear(.7, .08, h), y = .2126 * c[0] + .7152 * c[1] + .0722 * c[2]; return c.map(v => (v - y) * k); }; // the colour without its light
const inverse = ([[a, b, c], [d, e, f], [g, i, j]]) => { const D = a * (e * j - f * i) - b * (d * j - f * g) + c * (d * i - e * g); return [[e * j - f * i, c * i - b * j, b * f - c * e], [f * g - d * j, a * j - c * g, c * d - a * f], [d * i - e * g, b * g - a * i, a * e - b * d]].map(r => r.map(v => v / D)); };
const beside = (...cols) => [0, 1, 2].map(r => cols.map(c => c[r]));
export const DRAWN = 172;
export function matrix(hue, tone = 1) { const from = inverse(beside([1, 1, 1], tint(DRAWN), tint(DRAWN + 90))), to = beside([1, 1, 1], tint(hue, tone), tint(hue + 90, tone)); return to.map(r => [0, 1, 2].map(c => r[0] * from[0][c] + r[1] * from[1][c] + r[2] * from[2][c])); }
const NS = 'http://www.w3.org/2000/svg', make = (n, at) => { const e = document.createElementNS(NS, n); for (const [k, v] of Object.entries(at)) e.setAttribute(k, v); return e; };
// Sets the filter called id to a colour, and gives back what to write in CSS.
export function dye(id, hue, tone) {
  let m = document.querySelector(`#${id} feColorMatrix`);
  if (!m) { const s = make('svg', { width: 0, height: 0, 'aria-hidden': 'true' }), f = make('filter', { id, x: 0, y: 0, width: 1, height: 1 }); s.style.position = 'absolute'; m = make('feColorMatrix', { type: 'matrix' }); f.append(m); s.append(f); document.body.append(s); }
  m.setAttribute('values', [...matrix(hue, tone).map(r => [...r.map(v => v.toFixed(4)), 0, 0].join(' ')), '0 0 0 1 0'].join(' ')); return `url(#${id})`;
}
