// Small helpers shared by every part of the interface.
export const $ = s => document.querySelector(s);
export const act = (type, data) => window.bridge.act(type, data);
export const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
export const EASE = 'cubic-bezier(0.23, 1, 0.32, 1)';

export const h = (tag, props = {}, ...kids) => {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k === 'class') e.className = v; else if (k === 'style') for (const [a, b] of Object.entries(v)) e.style.setProperty(a, b);
    else if (k.startsWith('on')) e.addEventListener(k.slice(2), v); else if (v === true) e.setAttribute(k, ''); else if (v !== false && v != null) e.setAttribute(k, v);
  }
  e.append(...kids.flat(2).filter(k => k != null && k !== false)); return e;
};

export const size = n => (n == null ? '' : n < 1000 ? `${n} B` : n < 1e6 ? `${Math.round(n / 1e3)} kB` : `${(n / 1e6).toFixed(1)} MB`), time = ms => (ms == null ? 'waiting' : ms < 1000 ? `${ms} ms` : `${(ms / 1000).toFixed(1)} s`);

const PATHS = {
  send: 'M13.5 2.5 2.5 7l4.6 1.9L9 13.5zM7.1 8.9l3.2-3.2', left: 'M10 3.5 5.5 8l4.5 4.5', right: 'M6 3.5 10.500 8 6 12.500',
  swap: 'M3 5.5h9M9.5 3 12 5.5 9.5 8M13 10.5H4M6.5 8 4 10.5 6.5 13', note: 'M3 3.5h10v7H8.5L5.5 13v-2.5H3z', pick: 'M6.5 6.5l6.5 2.4-2.9 1.2L8.9 13zM2.8 5V3.8a1 1 0 0 1 1-1H5M7.5 2.8H9M11.4 2.8h.8a1 1 0 0 1 1 1V5M2.8 7.5V9M2.8 11.4v.8a1 1 0 0 0 1 1H5',
  beside: 'M2.5 3.5h11v9h-11zM9.7 3.5v9', below: 'M2.5 3.5h11v9h-11zM2.5 9.2h11', tick: 'm3.5 8.5 3 3 6-7',
  search: 'M7 11.5a4.5 4.5 0 1 0 0-9 4.5 4.5 0 0 0 0 9ZM10.4 10.4 13.5 13.5', close: 'm4.5 4.5 7 7M11.5 4.5l-7 7', plus: 'M8 3.5v9M3.5 8h9',
  globe: 'M8 13.5a5.5 5.5 0 1 0 0-11 5.5 5.5 0 0 0 0 11ZM2.7 8h10.6M8 2.5c1.6 1.5 2.3 3.4 2.3 5.5S9.6 12 8 13.5C6.4 12 5.7 10.1 5.7 8S6.4 4 8 2.5Z',
  lock: 'M4.5 7.5h7v5h-7zM6 7.5V5.6a2 2 0 0 1 4 0v1.9', port: 'M2.5 4.5h11v7h-11zM5 7l1.5 1L5 9M8 9.5h2.5', clock: 'M8 13.5a5.5 5.5 0 1 0 0-11 5.5 5.5 0 0 0 0 11ZM8 5v3.2l2 1.3',
  link: 'M6.8 9.2a2.4 2.4 0 0 0 3.4 0l2-2a2.4 2.4 0 0 0-3.4-3.4l-.8.8M9.2 6.8a2.4 2.4 0 0 0-3.4 0l-2 2a2.4 2.4 0 0 0 3.4 3.4l.8-.8',
  side: 'M2.5 3.5h11v9h-11zM6.3 3.5v9', plug: 'M5.7 2.5v3M10.3 2.5v3M4 5.500h8v2a4 4 0 0 1-8 0zM8 11.500v2', pin: 'M6 2.8h4l-.6 4 2.1 2.2H4.5l2.1-2.2zM8 9v4.2',
  extra: 'M3.5 2.8h9a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1h-9a1 1 0 0 1-1-1v-6a1 1 0 0 1 1-1ZM8 10.800v2.4M5.200 13.200h5.600',
  rack: 'M2.5 3h11v4.2h-11zM2.5 8.8h11V13h-11zM5 5.1h.01M5 10.9h.01M8.5 5.1h2.5M8.5 10.9h2.5', keys: 'M2 4.5h12v7H2zM4.5 7h.01M7 7h.01M9.5 7h.01M11.8 7h.01M5.5 9.3h5',
  phone: 'M5 2.3h6a1.2 1.2 0 0 1 1.2 1.2v9a1.2 1.2 0 0 1-1.2 1.2H5a1.2 1.2 0 0 1-1.2-1.2v-9A1.2 1.2 0 0 1 5 2.3ZM7.2 11.7h1.6', turn: 'M6.3 5.5H4A1.2 1.2 0 0 0 2.8 6.7V12A1.2 1.2 0 0 0 4 13.2h5.3A1.2 1.2 0 0 0 10.5 12V9.7M7 2.8c3.3-.3 5.7 1.7 6 5M7 2.8l1.7-1.5M7 2.8l1.5 1.7', unfold: 'M2.5 4.2 7 2.8v10.4l-4.5-1.4zM9 2.8l4.5 1.4v7.6L9 13.2z', shut: 'M5 2.8h6.5v10.4H5zM5 2.8 3.2 4v8L5 13.2', moon: 'M13 9.6A5.3 5.3 0 0 1 6.4 3a5.3 5.3 0 1 0 6.6 6.6Z', camera: 'M2.5 5h2.7l1-1.7h3.6l1 1.7h2.7v7.5h-11zM8 10.7a2.1 2.1 0 1 0 0-4.2 2.1 2.1 0 0 0 0 4.2Z',
  rocket: 'M5.800 8.200C7 5 9.600 2.800 13.300 2.700c-.1 3.700-2.300 6.300-5.500 7.500zM5.800 8.200l-2.600.4 1.700-2.600h2M7.800 10.200l-.4 2.600 2.600-1.700v-2M3 13l1.600-1.600', wrench: 'M10.900 2.900a3.200 3.200 0 0 0-4 4l-4 4a1.560 1.560 0 0 0 2.200 2.200l4-4a3.200 3.200 0 0 0 4-4l-1.900 1.900-1.900-.3-.3-1.900z', flask: 'M6 2.500h4M7 2.500v3.700L3.600 12a1 1 0 0 0 .9 1.500h7a1 1 0 0 0 .9-1.500L9 6.200V2.500M5.200 9.800h5.600', box: 'M8 2.500 13 5v6l-5 2.500L3 11V5zM3 5l5 2.500L13 5M8 7.500v6', data: 'M3.500 4.300c0-1 2-1.800 4.500-1.800s4.500.8 4.500 1.800-2 1.800-4.500 1.800-4.500-.8-4.500-1.800ZM3.500 4.300v7.400c0 1 2 1.800 4.500 1.800s4.500-.8 4.500-1.800V4.300M3.500 8c0 1 2 1.800 4.500 1.800s4.500-.8 4.500-1.800',
  leaf: 'M3 13c.5-2.500 2-4.500 5-6M4.600 10.700C3.700 6.700 6.500 3 13 3c.2 6-2.500 9.300-6.500 9.300-.8 0-1.500-.2-2-.6', brush: 'M8 2.500a5.500 5.500 0 1 0 0 11c1 0 1.400-.7 1.100-1.500-.4-1 .2-1.900 1.200-1.900h1.400a1.800 1.800 0 0 0 1.800-1.900C13.400 5 11 2.500 8 2.500ZM5.500 7h.01M8 5.300h.01M10.500 7h.01', chart: 'M3 3v10h10M6 10.500V8M8.700 10.500v-5M11.400 10.500V7', bolt: 'M8.800 2.500 4 9h3.500l-.4 4.500L12 7H8.400z',
  toleft: 'M3 4.5h10M3 8h6M3 11.5h8', tocenter: 'M3 4.5h10M5 8h6M4 11.5h8', toright: 'M3 4.5h10M7 8h6M5 11.5h8',
  tab: 'M2.5 4h11v8.5h-11zM2.5 6.5h11', broom: 'M4 5h8M5 5l.6 7.5h4.8L11 5M6.7 3h2.6', back: 'M6.5 4 3 7.5 6.5 11M3 7.5h6.5a3.5 3.5 0 0 1 3.5 3.5v1',
  dots: 'M3.8 8h.01M8 8h.01M12.2 8h.01', down: 'm5 6.5 3 3 3-3', up: 'm5 9.5 3-3 3 3', home: 'M3 7.5 8 3l5 4.5M4.3 6.5V13h7.4V6.5', code: 'M6 5 3 8l3 3M10 5l3 3-3 3', reload: 'M12.7 6.2A5 5 0 1 0 13 8.6M13 3.2v3.2H9.8', copy: 'M5.5 5.5v-2h7v7h-2M3.5 5.5h7v7h-7z',
};
// What a space can wear: its plain colour, or one of these. The colour always comes along.
export const SPACE_ICONS = [['', 'Plain colour'], ['rocket', 'Rocket'], ['wrench', 'Wrench'], ['flask', 'Flask'], ['box', 'Box'], ['globe', 'Globe'], ['home', 'Home'], ['bolt', 'Bolt'], ['leaf', 'Leaf'], ['brush', 'Palette'], ['chart', 'Chart'], ['data', 'Database']];
// The mark of a space: a dot in its colour, or the icon you gave it. Filled means connected, hollow means not, and it turns while it connects. This computer is a square, and always there.
const standing = x => (x.local || !x.status || x.status === 'up' ? '' : /connecting|down/.test(x.status) ? ' wait' : ' off');
export const badge = (x, own = x.icon) => { const how = standing(x), pic = how !== ' wait' && own && PATHS[own]; return h('span', { class: `mark${pic ? ' pic' : x.local ? ' mac' : ''}${how}`, style: { '--h': x.hue, '--t': x.tone } }, pic && icon(own)); };
// A key as it looks on the keyboard, for the hints at the foot of a window.
export const hint = (keys, what) => h('span', { class: 'hint' }, keys.map(k => h('kbd', { class: 'key' }, k)), what);
export const icon = name => {
  const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg'), p = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  s.setAttribute('viewBox', '0 0 16 16'); s.setAttribute('aria-hidden', 'true'); p.setAttribute('d', PATHS[name]); s.append(p); return s;
};
// A site's own icon, or a tile with its first letter. Anything on localhost gets the port glyph.
export const face = ({ icon: src, site = '', local }) => src ? h('img', { class: 'face', src, alt: '' }) : local ? h('span', { class: 'face made' }, icon('port')) : h('span', { class: 'face made' }, (site.replace(/^https?:\/\//, '')[0] ?? '?').toUpperCase());
export const ago = at => { const m = (Date.now() - at) / 6e4; return m < 1 ? 'just now' : m < 60 ? `${Math.floor(m)} min ago` : m < 1440 ? `${Math.floor(m / 60)} h ago` : m < 2880 ? 'yesterday' : `${Math.floor(m / 1440)} days ago`; };
