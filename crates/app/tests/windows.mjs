// Every way to close a phone has to take its window off the screen, with the round buttons in it. Out of sight, with settings of its own and one small page made here.
// node crates/app/tests/windows.mjs <new empty folder>
import { spawn } from 'node:child_process'; import fs from 'node:fs'; import http from 'node:http'; import path from 'node:path';
import { fileURLToPath } from 'node:url';
const here = path.dirname(fileURLToPath(import.meta.url)); // import.meta.dirname needs a newer Node than some Linux systems have

const to = path.resolve(process.argv[2]), top = path.join(here, '../../..'), program = path.resolve(top, process.env.CARGO_TARGET_DIR ?? 'target', 'debug/app');
const key = `${fs.readFileSync(path.join(top, 'Cargo.toml'), 'utf8').match(/^id = "(.*)"/m)[1].toUpperCase().replace(/[^A-Z0-9]/g, '_')}_`;
const site = http.createServer((q, r) => { r.setHeader('content-type', 'text/html'); r.end('<title>Shop</title><h1>Small shop</h1>'); }); await new Promise(ok => site.listen(0, '127.0.0.1', ok));
const at = `localhost:${site.address().port}/`, wait = n => ['wait', n], open = [['device', {}], wait(process.platform === 'darwin' ? 1500 : 3000), ['windows'], wait(100)], gone = [wait(700), ['windows'], wait(100)];
const ways = [['the red button', ['red-button']], ['its menu', ['phoneSays', ['do', 'closed']]], ['the phone button', ['device', {}]], ['the red button while it folds', ['red-button'], [['phoneSays', ['set', { model: 'galaxy-z-flip8' }]], wait(900), ['phoneSays', ['do', 'fold']], wait(120)]], ['closing its tab', ['closeTab', 1]]];
const steps = [wait(1000), ['go', at], wait(1200), ['windows'], wait(100), ...ways.flatMap(([, way, first = []]) => [...open, ...first, way, ...gone])];
fs.mkdirSync(to, { recursive: true });
const app = spawn(program, ['--picture', path.join(to, 'shot'), '--do', JSON.stringify(steps)], { env: { ...process.env, ZDOTDIR: to, SHELL_SESSIONS_DISABLE: '1', [`${key}DATA`]: to }, stdio: ['ignore', 'pipe', 'inherit'] });
let text = ''; app.stdout.on('data', d => { text += d; }); const late = setTimeout(() => app.kill(), 60000);
app.on('exit', () => {
  clearTimeout(late); const seen = [...text.matchAll(/^windows: \[(.*)\]$/gm)].map(m => (m[1].match(/\(/g) ?? []).length); let wrong = seen[0] === 1 && seen.length === 1 + 2 * ways.length ? 0 : 1;
  if (wrong) console.log('WRONG start:', seen);
  ways.forEach(([name], i) => { const [on, off] = [seen[1 + 2 * i], seen[2 + 2 * i]], ok = on === 2 && off === 1; if (!ok) wrong++; console.log(`${ok ? 'right' : 'WRONG'}: ${name}: ${on} windows with the phone, ${off} after`); });
  process.exit(wrong ? 1 : 0);
});
