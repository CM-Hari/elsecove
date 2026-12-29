// The exact commands that are sent to a machine.
import { EventEmitter } from 'node:events';

export default async ({ load, save }) => {
  const { listApps } = await load('core/apps.mjs'), { health } = await load('core/health.mjs'), { connections } = await load('core/traffic.mjs'), { facts, watch } = await load('core/pulse.mjs');
  const said = {}, run = name => ({ run: async c => { said[name] = c; return { code: 0, out: '==' }; } }), exec = name => ({ mux: { exec: async c => { said[name] = c; const s = new EventEmitter(); return Object.assign(s, { exit: Promise.resolve(0), destroyed: true, end() {}, stop() {}, destroy() {} }); } } });
  await listApps(run('apps')); await health(run('health')); await connections(run('connections')); await facts(exec('facts')); await watch(exec('watch'), () => {}); await watch(exec('watch 5'), () => {}, 5);
  save('commands.json', Object.entries(said));
};
