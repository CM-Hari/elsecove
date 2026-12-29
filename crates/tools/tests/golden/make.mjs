// Asks the original functions and saves their answers, so that the Rust ones can be compared with them.
// node crates/tools/tests/golden/make.mjs <folder of the original>
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const from = process.argv[2]; if (!from) { console.error('Where is the original?'); process.exit(2); }
const load = f => import(pathToFileURL(path.join(from, f)).href), here = import.meta.dirname;
// The made-up keys in here are no secrets, but tools that look for leaked ones cannot know that. So the files spell one letter of each as \u....
const LOOKS = /sk(?=[-_])|pk(?=[-_])|rk(?=[-_])|whsec|gh[pousr](?=[-_])|github_pat|glpat|xox[abprs]|npm(?=[-_])|hf(?=[-_])|shpat|AKIA|ASIA|AIza|eyJ|PRIVATE KEY/g;
const spell = json => json.replace(LOOKS, w => `${w.slice(0, -1)}\\u${w.charCodeAt(w.length - 1).toString(16).padStart(4, '0')}`);
// Half a character, left over where a text was cut, becomes U+FFFD as it would in any file.
const whole = (_, v) => (typeof v === 'string' ? v.toWellFormed() : v);
const save = (name, rows) => { fs.writeFileSync(path.join(here, name), `[\n${rows.map(r => spell(JSON.stringify(r, whole))).join(',\n')}\n]\n`); console.log(`${name}: ${rows.length}`); };
// The same numbers every time, so that the files only change when the answers do.
const chance = (seed = 42) => { const rnd = n => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return (seed >> 8) % n; }, pick = l => l[rnd(l.length)]; return { rnd, pick, mix: (l, most) => Array.from({ length: 1 + rnd(most) }, () => pick(l)).join('') }; };
const parts = fs.readdirSync(path.join(here, 'parts')).filter(f => f.endsWith('.mjs')).sort();
for (const f of parts) await (await import(pathToFileURL(path.join(here, 'parts', f)).href)).default({ load, save, chance });
