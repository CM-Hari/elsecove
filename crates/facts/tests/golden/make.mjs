// Asks the original functions and saves their answers, so that the Rust ones can be compared with them.
// node crates/facts/tests/golden/make.mjs <folder of the original> [part]
// Every name, user, address and path in here is made up.
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const from = process.argv[2]; if (!from) { console.error('Where is the original?'); process.exit(2); }
const load = f => import(pathToFileURL(path.join(from, f)).href), here = import.meta.dirname;
const save = (name, rows) => { fs.writeFileSync(path.join(here, name), `[\n${rows.map(r => JSON.stringify(r)).join(',\n')}\n]\n`); console.log(`${name}: ${rows.length}`); };

// The same numbers every time, so that the files only change when the answers do.
let seed = 42; const rnd = n => { seed = (seed + 0x6d2b79f5) | 0; let t = Math.imul(seed ^ (seed >>> 15), seed | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) % n; }, pick = l => l[rnd(l.length)];
const ODD = ['\0', '\x01', '\r', '\t', '\v', '\x1b[31m', '\x85', '\xa0', '\u1680', '\u2003', '\u2028', '\u2029', '\u3000', '\ufeff', '\ufffd', 'é', 'ß', '😀', '用户', '\u212a', '\u017f', '\u0130', '٣', '', ' ', '  ', '\n', '\n\n', '%', '%eth0', '[', ']', '"', '\\', "'", '(', '@', ':', '/', '//', '/.', '->', '=', '==', '\n==\n', '*', '.', '-', '+', ',', 'x', 'nan', 'inf'];
const NUMBERS = ['0', '-0', '00', '1', '-1', '+1', '007', '1.5', '.5', '5.', '1e3', '1E3', '1e-3', '1e', '0x1F', '0XfF', '0x', '0b101', '0o17', '08', '1_000', '1,5', 'NaN', 'nan', 'Infinity', '-Infinity', '+Infinity', 'inf', '65535', '65536', '99999', '4294967296', '9007199254740993', '18446744073709551616', '123456789012345678901', '1234567890123456789012', '99999999999999999999999', '9'.repeat(400), '0'.repeat(30) + '7', '1e400', '1e-400', '-1e309', '5e-324', '0.1', '0.30000000000000004', '٣'];
// A text a machine really gives, with something wrong in it.
function bend(text) {
  let t = text; for (let n = 1 + rnd(3); n > 0; n--) {
    const lines = t.split('\n'), i = rnd(lines.length), at = rnd(t.length + 1);
    switch (rnd(9)) {
      case 0: lines.splice(i, 1); t = lines.join('\n'); break;
      case 1: lines.splice(i, 0, lines[i]); t = lines.join('\n'); break;
      case 2: { const j = rnd(lines.length); [lines[i], lines[j]] = [lines[j], lines[i]]; t = lines.join('\n'); break; }
      case 3: if (rnd(4) === 0) t = t.slice(0, at); break;
      case 4: t = t.slice(0, at) + pick(ODD) + t.slice(at); break;
      case 5: lines[i] = (rnd(2) ? pick(ODD) + lines[i] : lines[i] + pick(ODD)); t = lines.join('\n'); break;
      case 6: { const w = lines[i].split(' '); w[rnd(w.length)] = pick(rnd(2) ? NUMBERS : ODD); lines[i] = w.join(' '); t = lines.join('\n'); break; }
      case 7: { let n = rnd(1 + (t.match(/\d+/g)?.length ?? 0)); const by = pick(NUMBERS); t = t.replace(/\d+/g, d => (n-- === 0 ? by : d)); break; }
      case 8: if (rnd(3) === 0) t = t.replaceAll('\n', '\r\n'); break;
    }
  }
  return t.toWellFormed(); // half an emoji cannot arrive: what a machine says is read as UTF-8 first
}
// What the original does, or that it fell over.
const calm = f => { try { return { got: f() }; } catch (e) { return { threw: e.message }; } };
const parts = fs.readdirSync(path.join(here, 'parts')).filter(f => f.endsWith('.mjs') && (!process.argv[3] || f === `${process.argv[3]}.mjs`)).sort();
for (const f of parts) { seed = 42; await (await import(pathToFileURL(path.join(here, 'parts', f)).href)).default({ load, save, rnd, pick, bend, calm, ODD, NUMBERS }); }
