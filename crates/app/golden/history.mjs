// Runs the original's history on made-up visits and keeps its answers. node history.mjs <folder of the original> > history.json
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
const { History } = await import(path.resolve(process.argv[2], 'app/history.mjs'));
const NOW = 1_790_000_000_000, HOUR = 36e5; let now = NOW; Date.now = () => now;
const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'history-')), 'h.json'), h = new History(file), steps = [];
const visit = (space, url, title, ago) => { now = NOW - ago * HOUR; steps.push({ space, url, title, at: now }); h.visit(space, url, title); };
visit('This Mac', 'https://www.github.com/rust-lang/rust', 'The Rust repository', 50); visit('This Mac', 'https://doc.rust-lang.org/std/', 'std - Rust', 30);
visit('This Mac', 'https://doc.rust-lang.org/std/', 'std - Rust', 3); visit('This Mac', 'https://news.ycombinator.com/', 'Hacker News', 1); visit('This Mac', 'https://news.ycombinator.com/news', 'Hacker News', 2);
visit('This Mac', 'ftp://example.com/', 'no', 1); visit('This Mac', 'https://shop.example/a?__cf_chl_tk=abc&x=1', 'Just a moment...', 5); visit('server', 'http://localhost:3000/', 'My app', 1); visit('This Mac', 'https://münchen.example/ü?q=1', 'Über uns', 200);
now = NOW; const names = [['This Mac', 'https://shop.example/a?x=1', 'Just a moment...'], ['This Mac', 'https://shop.example/a?x=1', 'The shop'], ['server', 'http://localhost:3000/', '']]; for (const n of names) h.name(...n);
const ask = ['rust', 'RUST std', 'git', 'news', 'hacker', 'über', 'shop', 'zzz', '', 'example'];
const plain = l => l.map(({ url, title, at, n }) => ({ url, title, at, n }));
console.log(JSON.stringify({ now: NOW, steps, names, recent: { 'This Mac': plain(h.recent('This Mac')), server: plain(h.recent('server')), none: h.recent('none') }, find: ask.map(q => ({ q, got: plain(h.find('This Mac', q)) })), kept: { spaces: h.spaces, icons: h.icons } }, null, 1));
clearTimeout(h.timer);
