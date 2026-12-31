// The opening film of the welcome. The name is a line of code: four lines run like in a debugger, the condition is not met, and the branch that runs instead is cut into the logo.
// Every movement is set up at the start and runs on one clock, so the film can be drawn again at any moment when the window changes its size.
import { h } from './dom.js';

const SIZE = [2280.2, 1320.4];
// The letters of the logo, each with the box around it.
const LETTERS = [
  ['e', [-0.2, 258.1, 510.4, 520.1], 'M240.2 262 C354.2 242 474.2 298 492.2 438 C396.2 476 294.2 506 194.2 544 C154.2 562 156.2 610 194.2 634 C266.2 676 384.2 656 510.2 552 C504.2 688 414.2 774 262.2 778 C114.2 782 12.2 708 0.2 542 C-7.8 392 96.2 286 240.2 262 Z M164.2 450 C172.2 496 276.2 438 326.2 414 C354.2 400 362.2 372 342.2 360 C232.2 366 158.2 404 164.2 450 Z'],
  ['l', [534.2, 0, 180, 774], 'M534.2 24 C592.2 14 652.2 6 712.2 0 C704.2 256 704.2 526 714.2 768 C652.2 776 594.2 776 534.2 768 C544.2 528 544.2 268 534.2 24 Z'],
  ['s', [742.2, 255.7, 434, 522.5], 'M962.2 256 C1058.2 252 1140.2 292 1162.2 370 C1090.2 384 1008.2 366 952.2 392 C912.2 412 914.2 454 954.2 464 C1040.2 480 1178.2 494 1176.2 618 C1174.2 728 1068.2 782 944.2 778 C840.2 774 760.2 732 742.2 652 C814.2 638 890.2 664 950.2 640 C990.2 622 988.2 582 948.2 572 C856.2 554 740.2 532 742.2 412 C744.2 310 842.2 260 962.2 256 Z'],
  ['e', [1194, 256.1, 502.2, 521.9], 'M1438.2 258 C1560.2 244 1672.2 308 1688.2 442 C1596.2 476 1486.2 512 1392.2 552 C1352.2 570 1350.2 614 1388.2 638 C1456.2 678 1574.2 664 1696.2 564 C1688.2 698 1600.2 776 1450.2 778 C1302.2 780 1202.2 704 1194.2 538 C1188.2 388 1296.2 278 1438.2 258 Z M1364.2 454 C1374.2 500 1466.2 442 1518.2 420 C1548.2 406 1558.2 374 1534.2 362 C1434.2 364 1356.2 406 1364.2 454 Z'],
  ['c', [260.1, 797.8, 466.1, 522.4], 'M510.2 798 C604.2 794 694.2 848 720.2 948 C654.2 964 568.2 938 502.2 972 C440.2 1004 432.2 1098 488.2 1132 C552.2 1170 648.2 1146 726.2 1134 C710.2 1252 616.2 1324 500.2 1320 C346.2 1315 256.2 1204 260.2 1056 C264.2 906 360.2 802 510.2 798 Z'],
  ['o', [742.1, 797.9, 506.2, 522.2], 'M1000.2 798 C1156.2 794 1252.2 906 1248.2 1058 C1244.2 1214 1144.2 1324 992.2 1320 C834.2 1316 738.2 1204 742.2 1054 C746.2 904 844.2 802 1000.2 798 Z M1030.2 938 C994.2 932 958.2 984 938.2 1048 C918.2 1112 922.2 1172 960.2 1178 C996.2 1184 1032.2 1136 1052.2 1070 C1072.2 1004 1068.2 944 1030.2 938 Z'],
  ['v', [1244.2, 800.8, 508, 519.6], 'M1244.2 810 C1318.2 799 1396.2 799 1472.2 804 C1470.2 890 1476.2 980 1490.2 1060 C1497.2 1098 1531.2 1098 1539.2 1060 C1554.2 980 1564.2 890 1568.2 806 C1632.2 801 1694.2 803 1752.2 812 C1720.2 990 1664.2 1160 1594.2 1312 C1540.2 1323 1470.2 1323 1414.2 1313 C1338.2 1158 1280.2 988 1244.2 810 Z'],
  ['e', [1743.8, 798.3, 536.4, 521.8], 'M1986.2 802 C2104.2 782 2224.2 842 2242.2 980 C2146.2 1022 2042.2 1048 1940.2 1088 C1898.2 1106 1900.2 1156 1940.2 1180 C2016.2 1224 2144.2 1206 2280.2 1088 C2266.2 1234 2162.2 1318 2006.2 1320 C1856.2 1322 1754.2 1248 1744.2 1082 C1736.2 932 1842.2 824 1986.2 802 Z M1910.2 990 C1920.2 1036 2020.2 980 2072.2 958 C2102.2 944 2112.2 914 2094.2 900 C1980.2 904 1904.2 942 1910.2 990 Z'],
];
export const DOTS = {
  red: [[1723, 286, 167.9, 163.9], 'M1723 317.7 C1770.8 295.9 1821.2 290 1871.8 286 C1886.4 333 1892 381.4 1890.7 430.8 C1845.7 445.1 1795.5 452 1747.9 449.4 C1731 406.9 1724.4 358.6 1723 317.7 Z'],
  blue: [[1721.4, 618.6, 164.4, 158.9], 'M1733.5 622.4 C1785.4 613.8 1835.6 621.1 1885.5 630.3 C1887.3 680.1 1880.2 729 1866.1 777.1 C1818.9 779.2 1768.6 772.9 1723.3 758.1 C1718.1 712 1724.2 663 1733.5 622.4 Z'],
};
const CODE = ['if app.runs_here:', '    open("localhost:3000")', 'else:', '    cove'];
// When things happen, in milliseconds.
const KEYS = [[450, 46], [1450, 30], [2300, 62], [2760, 70]], BREAK = 3250, RUN = 3750, FALSE = 4200, HOP = 4850, INTO = 5450, CUT = 6000, TAG = 7150, AWAY = 8900, END = 9900;
export const DOT = 17; // how large the dots are beside their names
export const GLIDE = 'cubic-bezier(.65, 0, .2, 1)', OUT = 'cubic-bezier(.22, 1, .36, 1)';

const NS = 'http://www.w3.org/2000/svg';
export function piece([[x, y, w, t], d], cls) {
  const s = document.createElementNS(NS, 'svg'), p = document.createElementNS(NS, 'path');
  s.setAttribute('viewBox', `${x} ${y} ${w} ${t}`); s.setAttribute('class', cls); s.setAttribute('aria-hidden', 'true'); s.setAttribute('preserveAspectRatio', 'none'); p.setAttribute('d', d); s.append(p); return s;
}
export const at = (x, y, s = 1, r = 0) => `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px) rotate(${r}deg) scale(${s.toFixed(4)})`;
// How large the logo is in a window, and with it the dots. They are drawn at this size and only ever made smaller, so they stay sharp.
let most = 620; export const upTo = n => { most = n; };
export const logoSize = () => Math.min(innerWidth * .44, innerHeight * .74, most) / SIZE[0];

// The outline of a dot, this many times its size in the drawing, around a point.
const SHAPES = Object.fromEntries(Object.entries(DOTS).map(([w, [[x, y, a, b], d]]) => [w, d.split(/(-?[\d.]+)/).map((v, i) => (i % 2 ? +v - ((i - 1) / 2 % 2 ? y + b / 2 : x + a / 2) : v))]));
export const outline = (w, s, x, y) => SHAPES[w].map((v, i) => (i % 2 ? (v * s + ((i - 1) / 2 % 2 ? y : x)).toFixed(1) : v)).join('');

export function fit(dots) { const k = logoSize(); for (const w of ['red', 'blue']) { dots[w].style.width = `${DOTS[w][0][2] * k}px`; dots[w].style.height = `${DOTS[w][0][3] * k}px`; } }

// `dots` are the two dots of the logo. The film borrows them, and leaves them where `rest()` says. Over the whole screen `spread` lets the dark grow out of them while they go there.
export function startFilm(box, dots, rest, done, spread) {
  let running = [], began = performance.now(), over = false; const DIM = spread ? .45 : .3; // what is on the screen shines through

  // One element, one movement: a list of [when, what, curve to the next].
  const move = (el, steps) => {
    const frames = steps.map(([when, what, easing = 'linear']) => ({ offset: when / END, easing, ...what }));
    if (frames[0].offset > 0) frames.unshift({ ...frames[0], offset: 0 }); if (frames.at(-1).offset < 1) frames.push({ ...frames.at(-1), offset: 1 });
    running.push(el.animate(frames, { duration: END, fill: 'both' }));
  };

  function build() {
    for (const a of running) a.cancel(); running = [];
    const lines = CODE.map((text, i) => h('p', {}, h('i', {}, i + 1), h('b', {}, [...text].map(c => h('span', {}, c))))), no = h('em', {}, 'False'), cursor = h('u'), code = h('div', { class: 'code' }, lines, cursor);
    lines[0].append(no); box.replaceChildren(code); fit(dots);
    const W = innerWidth, H = innerHeight, k = logoSize(), left = (W - SIZE[0] * k) / 2, top = H * .44 - SIZE[1] * k / 2, F = parseFloat(getComputedStyle(code).fontSize), rect = e => e.getBoundingClientRect();

    // ---- typing ----
    const seen = lines.map(l => [...l.querySelectorAll('span')]), trail = [];
    seen.forEach((chars, n) => { let k = 0; chars.forEach((c, i) => {
      const indent = CODE[n].slice(0, i + 1).trim() === '', when = KEYS[n][0] + (indent ? 0 : KEYS[n][1] * (k++ + (i * 7 % 5 - 2) * .14)); // a person does not type like a clock
      move(c, [[0, { opacity: 0 }], [when, { opacity: 0 }], [when, { opacity: 1 }]]); trail.push([when, rect(c)]);
    }); });
    const first = rect(seen[0][0]), home = rect(code), spot = r => ({ transform: `translate(${r.x}px, ${r.y - home.y}px)` });
    move(cursor, [[0, { ...spot({ x: first.x - home.x, y: first.y }), opacity: 1 }], ...trail.flatMap(([when, r], i) => { const was = i ? trail[i - 1][1] : { right: first.x, y: first.y }; return [[when, spot({ x: was.right - home.x, y: was.y })], [when, spot({ x: r.right - home.x, y: r.y })]]; }), [BREAK - 60, { opacity: 1 }], [BREAK - 60, { opacity: 0 }]].map(([w, f]) => [w, { opacity: 1, ...f }]));

    // ---- running: the line that runs is lit, the others wait in the dark ----
    const lit = (n, ...when) => move(lines[n].querySelector('b'), [[0, { opacity: 1 }], [RUN - 250, { opacity: 1 }], ...when.map(([w, o]) => [w, { opacity: o }]), ...(n < 2 ? [[CUT - 100, { opacity: when.at(-1)[1] }], [CUT + 250, { opacity: 0 }]] : [])]);
    lit(0, [RUN, 1], [HOP, 1], [HOP + 200, DIM]); lit(1, [RUN, DIM]); lit(2, [RUN, DIM], [HOP + 220, DIM], [HOP + 400, 1]); lit(3, [RUN, DIM], [INTO + 60, DIM], [INTO + 220, 1]);
    move(no, [[FALSE, { opacity: 0, transform: 'translateX(-6px)' }, OUT], [FALSE + 220, { opacity: 1, transform: 'none' }], [CUT - 100, { opacity: 1, transform: 'none' }], [CUT + 150, { opacity: 0, transform: 'none' }]]);
    lines.forEach((l, n) => { const gone = n ? CUT - 100 : BREAK; move(l.querySelector('i'), [[0, { opacity: 0 }], [KEYS[n][0] - 60, { opacity: 0 }], [KEYS[n][0], { opacity: 1 }], [gone, { opacity: 1 }], [gone + (n ? 250 : 80), { opacity: 0 }]]); }); // the breakpoint takes the place of its number

    // ---- the cut: the typed letters grow to the size of the logo, and a slanted blade leaves the cut ones behind ----
    const pen = document.createElement('canvas').getContext('2d'); pen.font = `500 100px ${getComputedStyle(code).fontFamily}`;
    const ink = c => { const m = pen.measureText(c), a = m.fontBoundingBoxAscent / 100, d = m.fontBoundingBoxDescent / 100; return { base: (1 - a - d) / 2 + a, up: a, x: (m.actualBoundingBoxRight - m.actualBoundingBoxLeft) / 200, y: (m.actualBoundingBoxDescent - m.actualBoundingBoxAscent) / 200, h: (m.actualBoundingBoxAscent + m.actualBoundingBoxDescent) / 100 }; };
    const NONE = 'polygon(-40% 0, -40% 0, -70% 100%, -70% 100%)', ALL = 'polygon(-40% 0, 140% 0, 110% 100%, -70% 100%)', PAST = 'polygon(140% 0, 140% 0, 110% 100%, 110% 100%)';
    const typed = [...seen[2].slice(0, 4), ...seen[3].slice(4)];
    LETTERS.forEach(([c, [x, y, w, t], d], i) => {
      const big = h('span', { class: 'big' }, c), cut = piece([[x, y, w, t], d], 'cut'), m = ink(c), small = rect(typed[i]), size = t * k / m.h, cx = left + (x + w / 2) * k, cy = top + (y + t / 2) * k, blade = CUT + 640 + i * 55;
      big.style.fontSize = `${size}px`; cut.style.width = `${w * k}px`; cut.style.height = `${t * k}px`; box.append(big, cut);
      const from = at(small.x, small.y + (m.up - m.base) * F, F / size), to = at(cx - m.x * size, cy - (m.base + m.y) * size);
      move(typed[i], [[CUT, { visibility: 'visible' }], [CUT, { visibility: 'hidden' }]]);
      move(big, [[CUT, { opacity: 0, transform: from }], [CUT, { opacity: 1, transform: from }, GLIDE], [CUT + 760, { opacity: 1, transform: to }]]);
      running.push(big.animate([{ clipPath: ALL }, { clipPath: PAST }], { delay: blade, duration: 260, easing: GLIDE, fill: 'both' }));
      const placed = (r, up) => at(left + x * k, top + y * k + up, 1, r);
      move(cut, [[blade, { transform: placed(-3, 5), clipPath: NONE }, GLIDE], [blade + 260, { transform: placed(-3, 5), clipPath: ALL }, OUT], [blade + 480, { transform: placed(0, 0), clipPath: ALL }], [AWAY + i * 28, { transform: placed(0, 0), clipPath: ALL }, GLIDE], [AWAY + 260 + i * 28, { transform: placed(0, 0), clipPath: PAST }]]);
    });
    move(seen[2][4], [[CUT, { visibility: 'visible' }], [CUT, { visibility: 'hidden' }]]);

    // ---- the dots: a breakpoint, the line that runs, the colon of the name, and then this computer and the place your app is on ----
    const dot = w => [DOTS[w][0][2] * k, DOTS[w][0][3] * k], line = n => { const r = rect(lines[n].querySelector('b')); return r.y + r.height / 2; }, gutter = home.x, small = F * .4 / dot('red')[1];
    const put = (w, x, y, s, r) => at(x - dot(w)[0] / 2, y - dot(w)[1] / 2, s, r), name = w => { const [x, y, a, b] = DOTS[w][0]; return [left + (x + a / 2) * k, top + (y + b / 2) * k]; }, [red, blue, end] = rest();
    const gone = [CUT + 60, CUT + 860];
    move(dots.red, [[BREAK, { opacity: 0, transform: put('red', gutter - F * .9, line(0), 0) }], [BREAK, { opacity: 1, transform: put('red', gutter - F * .9, line(0), 0) }, OUT], [BREAK + 260, { opacity: 1, transform: put('red', gutter - F * .9, line(0), small, -8) }], [gone[0], { opacity: 1, transform: put('red', gutter - F * .9, line(0), small, -8) }, GLIDE], [gone[1], { opacity: 1, transform: put('red', ...name('red'), 1) }], [AWAY + 120, { opacity: 1, transform: put('red', ...name('red'), 1) }, GLIDE], [END, { opacity: 1, transform: put('red', ...red, end, -4) }]]);
    const run = (n, s = small, r = 6, out = 0) => put('blue', gutter - F * (.28 + out), line(n), s, r);
    move(dots.blue, [[RUN, { opacity: 0, transform: run(0, 0) }], [RUN, { opacity: 1, transform: run(0, 0) }, OUT], [RUN + 260, { opacity: 1, transform: run(0) }], [HOP, { opacity: 1, transform: run(0) }, 'ease-in'], [HOP + 180, { opacity: 1, transform: run(1, small, -20, .5) }, OUT], [HOP + 460, { opacity: 1, transform: run(2) }], [INTO, { opacity: 1, transform: run(2) }, GLIDE], [INTO + 260, { opacity: 1, transform: run(3) }], [gone[0], { opacity: 1, transform: run(3) }, GLIDE], [gone[1] + 60, { opacity: 1, transform: put('blue', ...name('blue'), 1) }], [AWAY + 120, { opacity: 1, transform: put('blue', ...name('blue'), 1) }, GLIDE], [END, { opacity: 1, transform: put('blue', ...blue, end, 4) }]]); spread?.({ move, name, from: AWAY + 60, to: END });

    const tag = h('p', { class: 'tag' }, 'A browser for the apps on your server'.split(' ').map(w => h('span', {}, w))); tag.style.top = `${top + SIZE[1] * k + Math.max(28, H * .06)}px`; box.append(tag);
    [...tag.children].forEach((w, i) => move(w, [[TAG + i * 60, { opacity: 0, transform: 'translateY(8px)' }, OUT], [TAG + i * 60 + 420, { opacity: 1, transform: 'none' }], [AWAY - 60, { opacity: 1, transform: 'none' }], [AWAY + 160, { opacity: 0, transform: 'none' }]]));
    const mine = running, last = running[0]; for (const a of running) a.currentTime = performance.now() - began; last.onfinish = () => { if (running === mine) stop(); };
  }

  // Also when it is skipped: then the dots go straight to their places.
  function stop() {
    if (over) return; over = true; removeEventListener('resize', build);
    const now = [dots.red, dots.blue].map(d => { const c = getComputedStyle(d); return { transform: c.transform === 'none' ? '' : c.transform, opacity: c.opacity }; });
    for (const a of running) a.cancel(); running = []; box.replaceChildren(); done(now);
  }
  addEventListener('resize', build); build();
  return { stop, seek: ms => { for (const a of running) { a.pause(); a.currentTime = ms; } } };
}
