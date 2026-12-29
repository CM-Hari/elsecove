// The phones and tablets of the device view, and how much of their screen each browser keeps for itself. Data and sums only, so that the app, the drawing and the tests agree.
// Sizes are in CSS pixels, the way the device is held upright. Body sizes are the makers' own, in millimetres. Where each number comes from is in docs/devices.md.
const METAL = { // the edge of the body: main colour, highlight, dark line. Sampled by eye, so close and not exact
  black: ['Black', '#211f21', '#726f72', '#141314'], silver: ['Silver', '#bdbdbd', '#f4f4f4', '#808080'], glacier: ['Glacier', '#b1bed1', '#e9f1fc', '#818ea2'], burgundy: ['Burgundy', '#4b2c31', '#a17078', '#381f23'],
  star: ['Star White', '#d0cec7', '#f1efe9', '#514e47'], night: ['Night Sky', '#4d5b74', '#8ba3c6', '#1f2635'], cloud: ['Cloud White', '#d8d7d7', '#ffffff', '#6c6b6b'], space: ['Space Black', '#1a1a1e', '#8d8d90', '#050506'], gold: ['Light Gold', '#dcd0b7', '#fffff9', '#8d8168'], sky: ['Sky Blue', '#c6d4df', '#f7ffff', '#6d7c86'],
  orange: ['Cosmic Orange', '#ee834d', '#fed0a6', '#c4562a'], deep: ['Deep Blue', '#434a5d', '#8e95ac', '#292e3c'], white: ['White', '#cdcccb', '#ededed', '#727170'], graphite: ['Black', '#2b2b2b', '#5a5a5a', '#1a1a1a'], pink: ['Soft Pink', '#e4cccf', '#f1dfe2', '#b0979a'],
  gray: ['Space Gray', '#747275', '#9a999b', '#5d5b5e'], blue: ['Blue', '#aac2c4', '#ccddde', '#83999a'], purple: ['Purple', '#cfc7d4', '#e4dde5', '#a89fae'], starlight: ['Starlight', '#d0c9be', '#e4ded7', '#a69e92'], midnight: ['Midnight', '#31363a', '#9da2a6', '#1e2022'], frost: ['Frost', '#babbd0', '#e3e4f2', '#83849a'], pistachio: ['Pistachio', '#aba978', '#d3d1a4', '#74724a'], hibiscus: ['Hibiscus', '#d2186d', '#f277ab', '#8d0c47'], obsidian: ['Obsidian', '#2b2b2b', '#6a6a6c', '#161616'], canyon: ['Canyon', '#bf695d', '#f6a593', '#81413a'], olive: ['Olive', '#8c9178', '#bbc0a6', '#5b5f4b'], fog: ['Fog', '#d1dad6', '#f1f7f5', '#97a19d'], berry: ['Berry', '#f34656', '#ff98a1', '#a92733'], lavender: ['Lavender', '#c9d1f8', '#eef1ff', '#8f98c4'],
  violet: ['Cobalt Violet', '#5b5a7c', '#9b9abf', '#38374f'], navy: ['Navy', '#2d3446', '#6c7690', '#1a1f2c'], cream: ['Cream', '#dcd6c8', '#f7f3ea', '#9f998b'],
  yellow: ['Yellow', '#ddcc63', '#fef095', '#b89a24'], rose: ['Pink', '#fb8697', '#ffc2cc', '#d9465a'],
};
// The buttons: which edge, how far their middle is from the top (or from the left, on the top and bottom edge), how long they are, all in mm, and what they do. A rocker is one piece of metal for both volumes, louder at the top.
const PRO = [['l', 34.3, 6.9, 'action'], ['l', 48.4, 11.2, 'up'], ['l', 62.6, 11.2, 'down'], ['r', 55.5, 17.7, 'power'], ['r', 98.4, 17.1, 'camera']], PLAIN = PRO.map(([s, at, ...r]) => [s, at - .2, ...r]);
const E = [['l', 31.1, 6.9, 'action'], ['l', 45.2, 11.2, 'up'], ['l', 59.4, 11.2, 'down'], ['r', 52.3, 17.6, 'power']], MUTE = [['l', 32.1, 5.5, 'silent'], ['l', 45.5, 11.1, 'up'], ['l', 59.6, 11.1, 'down'], ['r', 52.5, 17.7, 'power']];
const PAD = (x, len, a, b) => [['t', x, len, 'power'], ['r', a, 10, 'up'], ['r', b, 10, 'down']];
const island = (w, y) => ({ kind: 'island', w, h: 36.7, y }), NOTCH = { kind: 'notch', w: 162, h: 34 }, PADEYE = { kind: 'eye', edge: 'r', at: .48 };
const ios = d => ({ os: 'ios', kind: 'phone', dpr: 3, rim: 1.2, low: 34, ...d }), pad = d => ({ os: 'ipados', kind: 'tablet', dpr: 2, rim: .9, top: 24, low: 20, cut: PADEYE, ...d });

const APPLE = [
  ios({ id: 'iphone-18-pro', name: 'iPhone 18 Pro', w: 402, h: 874, mm: [71.9, 150], corner: 62, top: 62, cut: island(94.7, 14), keys: PRO, metals: ['silver', 'black', 'glacier', 'burgundy'] }),
  ios({ id: 'iphone-18-pro-max', name: 'iPhone 18 Pro Max', w: 440, h: 956, mm: [78, 163.4], corner: 62, top: 62, cut: island(94.7, 14), keys: PRO, metals: ['silver', 'black', 'glacier', 'burgundy'] }),
  // Folded shut, the hinge is on the left: a wider border there, and almost square corners. Opened, it is wider than tall, so unfolding also turns it. `duo` marks Safari's own layout for it, which no other iPhone has.
  ios({ id: 'iphone-duo', name: 'iPhone Duo', note: 'closed', duo: 'outer', w: 466, h: 678, mm: [84.1, 117.8], lean: .71, corner: [8, 59, 59, 8], round: [17, 75, 75, 17], top: 0, cut: { kind: 'hole', w: 36.7, h: 36.7, y: 29.5, x: 418.2 }, keys: [['t', 57.7, 10.9, 'up'], ['t', 44.4, 10.9, 'down'], ['r', 42.9, 18.7, 'power'], ['r', 85, 17.1, 'camera']], metals: ['night', 'star'], est: true }),
  ios({ id: 'iphone-duo-open', name: 'iPhone Duo', note: 'open', duo: 'inner', kind: 'tablet', w: 669, h: 951, mm: [117.8, 164.6], rim: .9, corner: 55, round: 75, top: 31, crease: 'across', keys: [['r', 138.2, 10.9, 'up'], ['r', 124.9, 10.9, 'down'], ['b', 74.9, 18.7, 'power'], ['b', 32.8, 17.1, 'camera']], metals: ['night', 'star'], est: true }),
  ios({ id: 'iphone-air', name: 'iPhone Air', w: 420, h: 912, mm: [74.7, 156.2], corner: 62, top: 68, cut: island(125.2, 20), keys: PLAIN, metals: ['cloud', 'space', 'gold', 'sky'] }),
  ios({ id: 'iphone-17-pro', name: 'iPhone 17 Pro', w: 402, h: 874, mm: [71.9, 150], corner: 62, top: 62, cut: island(125.2, 14), keys: PRO, metals: ['orange', 'deep', 'silver'] }),
  ios({ id: 'iphone-17', name: 'iPhone 17', w: 402, h: 874, mm: [71.5, 149.6], corner: 62, top: 62, cut: island(125.2, 14), keys: PLAIN, metals: ['white', 'graphite'] }),
  ios({ id: 'iphone-17e', name: 'iPhone 17e', w: 390, h: 844, mm: [71.5, 146.7], corner: 47.33, top: 47, cut: NOTCH, keys: E, metals: ['graphite', 'white', 'pink'] }),
  ios({ id: 'iphone-16', name: 'iPhone 16', w: 393, h: 852, mm: [71.6, 147.6], corner: 55, top: 59, cut: island(125, 11), keys: PLAIN, metals: ['graphite', 'white', 'rose'] }),
  ios({ id: 'iphone-15', name: 'iPhone 15', w: 393, h: 852, mm: [71.6, 147.6], corner: 55, top: 59, cut: island(125, 11), keys: MUTE, metals: ['graphite', 'pink', 'blue'] }),
  ios({ id: 'iphone-14', name: 'iPhone 14', w: 390, h: 844, mm: [71.5, 146.7], corner: 47.33, top: 47, cut: NOTCH, keys: MUTE, metals: ['midnight', 'starlight'] }),
  ios({ id: 'iphone-13-mini', name: 'iPhone 13 mini', w: 375, h: 812, mm: [64.2, 131.5], corner: 44, top: 50, cut: { kind: 'notch', w: 174, h: 38 }, keys: MUTE.map(([s, at, ...r]) => [s, at - 3, ...r]), metals: ['midnight', 'starlight'] }),
  ios({ id: 'iphone-se', name: 'iPhone SE', w: 375, h: 667, dpr: 2, mm: [67.3, 138.4], corner: 0, round: 64, top: 20, low: 0, cut: { kind: 'home' }, keys: [['l', 20.2, 5.5, 'silent'], ['l', 34.1, 10.1, 'up'], ['l', 46.6, 10.1, 'down'], ['r', 34.1, 10.1, 'power']], metals: ['midnight', 'starlight'] }),
  pad({ id: 'ipad-pro-13', name: 'iPad Pro 13-inch', w: 1032, h: 1376, mm: [215.5, 281.6], corner: 30, keys: PAD(195.5, 12, 24.1, 36), metals: ['space', 'silver'] }),
  pad({ id: 'ipad-pro-11', name: 'iPad Pro 11-inch', w: 834, h: 1210, mm: [177.5, 249.7], corner: 30, keys: PAD(157.5, 12, 24.1, 36), metals: ['space', 'silver'] }),
  pad({ id: 'ipad-air-13', name: 'iPad Air 13-inch', w: 1024, h: 1366, mm: [214.9, 280.6], corner: 18, keys: PAD(193.7, 17.2, 24.5, 36.6), metals: ['gray', 'blue', 'purple', 'starlight'] }),
  pad({ id: 'ipad-air-11', name: 'iPad Air 11-inch', w: 820, h: 1180, mm: [178.5, 247.6], corner: 18, keys: PAD(157.3, 17.2, 24.5, 36.6), metals: ['blue', 'gray', 'purple', 'starlight'] }),
  pad({ id: 'ipad', name: 'iPad', w: 820, h: 1180, mm: [179.5, 248.6], corner: 25, keys: PAD(155.7, 17.1, 28, 40), metals: ['silver', 'blue', 'rose', 'yellow'] }),
  pad({ id: 'ipad-mini', name: 'iPad mini', w: 756, h: 1158, mm: [132.6, 195.3], corner: 47, keys: [['t', 108.8, 18.5, 'power'], ['t', 31.5, 10, 'up'], ['t', 19.5, 10, 'down']], metals: ['midnight', 'starlight'] }),
];
const hole = (d, y, x) => ({ kind: 'hole', w: d, h: d, y: y - d / 2, x }), DROP = { kind: 'drop', w: 30, h: 27 };
const RIGHT = (power, up, len = 21) => [['r', power, 11, 'power'], ['r', up, len, 'rocker']], SAMSUNG = [['r', 41, 20, 'rocker'], ['r', 63.5, 10.5, 'power']]; // where these sit is judged from photos
// Android browsers lay out by the width they get, so an open foldable counts as a tablet. `per` is CSS pixels to a millimetre.
const and = ({ side, ...d }) => ({ os: 'android', kind: 'phone', rim: 1.3, low: 24, v: '17.0.0', keys: SAMSUNG, per: d.w / (d.mm[0] - 2 * side), ...d }), tab = d => and({ kind: 'tablet', top: 24, cut: PADEYE, keys: [['r', 38, 12, 'power'], ['r', 62, 22, 'rocker']], ...d });
const GOOGLE = [
  and({ id: 'pixel-11', name: 'Pixel 11', model: 'Pixel 11', w: 412, h: 924, dpr: 2.625, mm: [72, 152.8], side: 3.5, corner: 52.6, top: 66, cut: hole(32, 32.8), keys: RIGHT(47, 69), metals: ['frost', 'obsidian', 'hibiscus', 'pistachio'] }),
  and({ id: 'pixel-11-pro', name: 'Pixel 11 Pro', model: 'Pixel 11 Pro', w: 427, h: 952, dpr: 3, mm: [71.9, 152.7], side: 3.1, corner: 52.3, top: 68, cut: hole(32.7, 34), keys: RIGHT(47, 69), metals: ['fog', 'obsidian', 'canyon', 'olive'] }),
  and({ id: 'pixel-11-pro-xl', name: 'Pixel 11 Pro XL', model: 'Pixel 11 Pro XL', w: 448, h: 998, dpr: 3, mm: [76.5, 162.7], side: 3.1, corner: 51, top: 67, cut: hole(32, 33.4), keys: RIGHT(50, 73), metals: ['fog', 'obsidian', 'canyon', 'olive'] }),
  and({ id: 'pixel-10a', name: 'Pixel 10a', model: 'Pixel 10a', w: 412, h: 924, dpr: 2.625, mm: [73, 153.9], side: 4, corner: 43.8, top: 58, cut: hole(31.6, 32.8), keys: RIGHT(47, 69), metals: ['obsidian', 'lavender', 'berry', 'fog'] }),
  and({ id: 'pixel-11-pro-fold', name: 'Pixel 11 Pro Fold', note: 'closed', model: 'Pixel 11 Pro Fold', w: 444, h: 961, dpr: 2.4375, mm: [76, 155.2], side: 3.6, corner: 47.2, top: 65, cut: hole(30.8, 32.6), keys: RIGHT(56, 78), metals: ['obsidian', 'olive'], est: true }),
  tab({ id: 'pixel-11-pro-fold-open', name: 'Pixel 11 Pro Fold', note: 'open', model: 'Pixel 11 Pro Fold', w: 852, h: 883, dpr: 2.4375, mm: [150.4, 155.2], side: 4.3, corner: 34.9, top: 65, cut: hole(32.4, 32.8, 815.4), keys: RIGHT(56, 78), fold: true, metals: ['obsidian', 'olive'], est: true }),
];
const GALAXY = [
  and({ id: 'galaxy-s26', name: 'Galaxy S26', model: 'SM-S942B', v: '16.0.0', w: 360, h: 780, dpr: 3, mm: [71.7, 149.6], side: 2.5, corner: 30, top: 34, cut: hole(19, 19), metals: ['black', 'violet', 'sky', 'white'], est: true }),
  and({ id: 'galaxy-s26-ultra', name: 'Galaxy S26 Ultra', model: '', v: '16.0.0', w: 384, h: 832, dpr: 2.8125, mm: [78.1, 163.6], side: 2.4, corner: 26, top: 34, cut: hole(20, 19), metals: ['black', 'violet', 'sky', 'white'], est: true }),
  and({ id: 'galaxy-a57', name: 'Galaxy A57', model: '', v: '16.0.0', w: 384, h: 832, dpr: 2.8125, mm: [76.8, 161.5], side: 2.7, corner: 30, top: 34, cut: hole(20, 19), chin: .4, metals: ['navy', 'lavender', 'gray'], est: true }),
  and({ id: 'galaxy-a17', name: 'Galaxy A17 5G', model: '', v: '16.0.0', w: 384, h: 832, dpr: 2.8125, mm: [77.9, 164.4], side: 3.5, corner: 24, top: 30, cut: DROP, chin: 1.5, metals: ['graphite', 'gray'], est: true }),
  and({ id: 'galaxy-a07', name: 'Galaxy A07', model: '', v: '16.0.0', w: 360, h: 800, dpr: 2, mm: [77.4, 167.4], side: 3.6, corner: 22, top: 28, cut: DROP, chin: 1.6, metals: ['graphite', 'gray', 'lavender'], est: true }),
  // Folded shut, the hinge is on top and the two cameras look out through the lower right corner of the cover screen. Pages run under them. Where the lenses sit is measured from Samsung's own picture, in CSS pixels: across, down, radius. The last one is the light.
  and({ id: 'galaxy-z-flip8-closed', name: 'Galaxy Z Flip8', note: 'closed', model: '', w: 474, h: 524, dpr: 2, mm: [75.4, 85.7], side: 2.77, chin: -1.47, hinge: 4.2, corner: [7, 7, 28, 28], round: [12, 12, 46, 46], top: 28, cut: { kind: 'lenses', at: [[422, 472, 45], [325, 472, 45], [244, 470, 15]] }, keys: [['r', 44.7, 20, 'rocker'], ['r', 22.2, 10.5, 'power']], flip: true, metals: ['graphite', 'cream', 'pink'], est: true }),
  and({ id: 'galaxy-z-flip8', name: 'Galaxy Z Flip8', note: 'open', model: '', w: 360, h: 840, dpr: 3, mm: [75.4, 166.9], side: 3.2, corner: 24, top: 34, cut: hole(18, 18), crease: 'across', flip: true, metals: ['graphite', 'cream', 'pink'], est: true }),
  and({ id: 'galaxy-z-fold8-ultra', name: 'Galaxy Z Fold8 Ultra', note: 'closed', model: '', w: 412, h: 960, dpr: 2.625, mm: [72.8, 158.4], side: 3.9, corner: 10, round: 22, top: 34, cut: hole(20, 20), metals: ['graphite', 'cream', 'violet'], est: true }),
  tab({ id: 'galaxy-z-fold8-ultra-open', name: 'Galaxy Z Fold8 Ultra', note: 'open', model: '', w: 860, h: 954, dpr: 2.625, mm: [143.2, 158.4], side: 3.6, corner: 10, round: 26, top: 34, cut: hole(20, 20, 645), keys: SAMSUNG, fold: true, metals: ['graphite', 'cream', 'violet'], est: true }),
];
const OTHER = [and({ id: 'redmi-note-15-pro', name: 'Redmi Note 15 Pro', model: '', v: '15.0.0', w: 393, h: 870, dpr: 2.75, mm: [76.3, 163.2], side: 3.2, corner: 28, top: 36, cut: hole(20, 20), keys: [['r', 62, 11, 'power'], ['r', 43, 19, 'rocker']], metals: ['graphite', 'blue', 'gold'], est: true })];
const TABLETS = [
  tab({ id: 'pixel-tablet', name: 'Pixel Tablet', model: 'Pixel Tablet', w: 800, h: 1280, dpr: 2, mm: [169, 258], side: 11, corner: 14, round: 72, top: 36, roomy: true, metals: ['fog', 'obsidian'] }),
  tab({ id: 'galaxy-tab-s12-ultra', name: 'Galaxy Tab S12 Ultra', model: '', w: 924, h: 1480, dpr: 2, mm: [208.5, 326.3], side: 6, corner: 12, round: 42, roomy: true, metals: ['gray', 'silver'], est: true }),
  tab({ id: 'galaxy-tab-s11', name: 'Galaxy Tab S11', model: '', w: 800, h: 1280, dpr: 2, mm: [165.3, 253.8], side: 8.5, corner: 12, round: 50, roomy: true, metals: ['gray', 'silver'], est: true }),
  tab({ id: 'galaxy-tab-a11-plus', name: 'Galaxy Tab A11+', model: '', v: '16.0.0', w: 800, h: 1280, dpr: 1.5, mm: [168.7, 257.1], side: 10.2, corner: 10, round: 50, metals: ['gray', 'silver'], est: true }),
];
const PER = { 'iphone-13-mini': 6.506, 'iphone-se': 6.418, 'ipad-mini': 6.418 }; for (const d of APPLE) d.per = PER[d.id] ?? (d.os === 'ios' ? 6.0367 : 5.1975);
export const GROUPS = [['iPhone', APPLE.filter(d => d.os === 'ios')], ['iPad', APPLE.filter(d => d.os === 'ipados')], ['Google Pixel', GOOGLE], ['Samsung Galaxy', GALAXY], ['Xiaomi', OTHER], ['Android tablets', TABLETS]];
export const DEVICES = GROUPS.flatMap(([, l]) => l), FIRST = 'iphone-18-pro';
export const device = id => DEVICES.find(d => d.id === id) ?? DEVICES.find(d => d.id === FIRST);
export const metal = id => METAL[id];
// The same phone folded the other way, if it folds. Opening an iPhone Duo leaves you holding it on its side; the Android ones stay upright.
export const folded = d => (d.note ? DEVICES.find(x => x.name === d.name && x.id !== d.id) ?? null : null), tips = d => !!d.duo;
// How thick the black and metal around the screen is, in CSS pixels.
export function edges(d) { const x = (d.mm[0] * d.per - d.w) / 2, y = (d.mm[1] * d.per - d.h) / 2, chin = (d.chin ?? 0) * d.per, lean = (d.lean ?? 0) * d.per; return { l: x + lean, r: x - lean, t: y - chin, b: y + chin }; }

// ---- browsers ----
export const BROWSERS = { safari: 'Safari', chrome: 'Chrome', brave: 'Brave' };
export const offers = d => (d.os === 'android' ? ['chrome', 'brave'] : ['safari', 'chrome', 'brave']);
export const suited = (d, b) => (offers(d).includes(b) ? b : 'chrome');

// Where the page sits on the screen, with the browser's bars open or shrunk after scrolling down. `cover` is a page that asked for the whole screen with viewport-fit=cover.
export function arrange(d, b, { turned = false, folded = false, cover = false } = {}) {
  const W = turned ? d.h : d.w, H = turned ? d.w : d.h, phone = d.kind === 'phone', none = { top: 0, right: 0, bottom: 0, left: 0 };
  const make = (open, shut, { x = 0, w = W, safe = none, max = safe, ...rest } = {}) => { const at = folded ? shut : open; return { W, H, page: { x, y: at.y, w, h: at.h }, open, shut, difference: shut.h - open.h, safe, max, turned, folded, ...rest }; };
  // The iPhone Duo. Closed, the camera, the clock and Safari's buttons share a column beside the page. Open, they share one bar on top. Safari's sizes are the ones WebKit gives; Chrome and Brave are estimates.
  if (d.duo === 'outer') {
    const at = { x: turned ? 84 : 0, w: W - 84, status: 0, side: turned ? 0 : W - 84 };
    if (b === 'safari') return make({ y: 0, h: H - 98 }, { y: 0, h: H - 60 }, { ...at, bar: 'bottom' });
    if (turned) { const [open, shut] = b === 'chrome' ? [62, 40] : [44, 0]; return make({ y: open, h: H - open }, { y: shut, h: H - shut }, { ...at, bar: 'top' }); }
    const [head, foot, small] = b === 'chrome' ? [54, 68, 32] : [54, 78, 22]; return make({ y: head, h: H - head - foot }, { y: small, h: H - small }, { ...at, bar: 'both', head, foot, small });
  }
  if (d.duo && b === 'safari') return make({ y: 84, h: H - 84 }, { y: 49, h: H - 49 }, { safe: cover ? { ...none, bottom: 34 } : none, status: 0, bar: 'top' });
  if (d.os !== 'android') {
    const T = d.top, home = d.low > 0, side = phone && turned && home ? T : 0, wide = { x: cover ? 0 : side, w: cover ? W : W - 2 * side, safe: cover && side ? { top: 0, right: side, bottom: 20, left: side } : none };
    if (!phone) { // iPad
      const [open, shut] = b === 'safari' ? [T + 62, T + 33] : b === 'chrome' ? [T + 106, T + 64] : [T + 52, T + 20];
      return make({ y: open, h: H - open }, { y: shut, h: H - shut }, { safe: b === 'safari' && cover ? { ...none, bottom: 20 } : none, status: T, bar: 'top' });
    }
    if (turned) { const [open, shut] = b === 'safari' ? [64, 0] : b === 'chrome' ? [62, 40] : [44, 0]; return make({ y: open, h: H - open }, { y: shut, h: H - shut }, { ...wide, status: 0, bar: 'top' }); }
    if (b === 'safari') { const less = home ? 0 : 6; return make({ y: T, h: H - T - 98 + less }, { y: T, h: H - T - 58 + less }, { status: T, bar: 'bottom' }); }
    const [top, foot, small] = b === 'chrome' ? [54, home ? 68 : 49, 32] : [54, 44 + d.low, 22];
    return make({ y: T + top, h: H - T - top - foot }, { y: T + small, h: H - T - small }, { status: T, bar: 'both', head: top, foot, small });
  }
  if (!phone) { const T = turned && d.fold ? 24 : d.top, bar = 98; return make({ y: T + bar, h: H - T - bar - d.low }, { y: T, h: H - T - d.low }, { status: T, bar: 'top', head: bar, gesture: d.low }); }
  const T = turned ? 24 : d.top, side = turned && d.cut?.kind !== 'lenses' ? d.top : 0; // turned on its side, the camera takes a strip of the page's width
  const max = { ...none, bottom: d.low }; return make({ y: T + 56, h: H - T - 56 - d.low }, { y: T, h: H - T }, { x: side, w: W - side, safe: cover && folded ? max : none, max, status: T, bar: 'top', head: 56, gesture: d.low });
}

// ---- what each browser says about itself ----
// Safari no longer names the real version of iOS, and Chrome on Android names neither the phone nor its version, unless a site asks through client hints. These numbers need a new look a few times a year.
export const VERSIONS = { ios: '27.3', chrome: '159', build: '159.0.8154.107', checked: '2026-12-25' };
const { ios: IOS, chrome: CH, build: BUILD } = VERSIONS, KIT = 'AppleWebKit/605.1.15 (KHTML, like Gecko)';
export function agent(d, b) {
  b = suited(d, b);
  if (d.os !== 'android') {
    const pad = d.os === 'ipados', os = IOS.replace('.', '_'), end = b === 'brave' ? ' Brave' : '';
    if (b === 'chrome') return { ua: `Mozilla/5.0 (${pad ? 'iPad; CPU OS' : 'iPhone; CPU iPhone OS'} ${os} like Mac OS X) ${KIT} CriOS/${BUILD} Mobile/15E148 Safari/604.1`, platform: pad ? 'iPad' : 'iPhone', hints: null };
    return pad ? { ua: `Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) ${KIT} Version/${IOS} Safari/605.1.15${end}`, platform: 'MacIntel', hints: null }
      : { ua: `Mozilla/5.0 (iPhone; CPU iPhone OS 18_7 like Mac OS X) ${KIT} Version/${IOS} Mobile/15E148 Safari/604.1${end}`, platform: 'iPhone', hints: null };
  }
  const desk = !!d.roomy, mobile = !desk && d.kind === 'phone', name = b === 'brave' ? 'Brave' : 'Google Chrome', full = b === 'brave' ? `${CH}.0.0.0` : BUILD; // big tablets with enough memory ask for desktop sites
  const list = v => [{ brand: name, version: v }, { brand: 'Not/A)Brand', version: v === CH ? '8' : '8.0.0.0' }, { brand: 'Chromium', version: v }];
  return { ua: `Mozilla/5.0 (${desk ? 'X11; Linux x86_64' : 'Linux; Android 10; K'}) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/${CH}.0.0.0 ${mobile ? 'Mobile ' : ''}Safari/537.36`, platform: desk ? 'Linux x86_64' : 'Linux armv81',
    hints: { brands: list(CH), fullVersionList: list(full), platform: desk ? 'Linux' : 'Android', platformVersion: desk ? '' : d.v, architecture: '', bitness: '', model: desk || b === 'brave' ? '' : d.model, mobile, wow64: false } };
}
