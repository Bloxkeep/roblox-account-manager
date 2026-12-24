// The shared choice of numbers per game (services/DiscordBot/rust/src/statpicks.rs), run by wrangler dev with its own
// stores: one PC's say is not enough, three agreeing are; a PC saying again replaces its say; a number more PCs took
// away than track stays out; a path holding a user id, a bad word or a wrong PC id is refused. In this folder: npm
// install, then node statpicks.mjs (about half a minute).
import { spawn, execSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const WORKER = path.join(HERE, '..', 'rust'); // built into rust/build first: worker-build --release in there
const WRANGLER = path.join(HERE, 'node_modules', 'wrangler', 'bin', 'wrangler.js');
const PERSIST = path.join(process.env.TEMP || HERE, 'bksp');
const DEV = 8798;
fs.rmSync(PERSIST, { recursive: true, force: true });
fs.mkdirSync(PERSIST, { recursive: true });

const sleep = ms => new Promise(r => setTimeout(r, ms));
let failures = 0;
const check = (name, ok, detail = '') => { console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${ok ? '' : `  [${String(detail).slice(0, 300)}]`}`); if (!ok) failures++; };

const out = fs.openSync(path.join(PERSIST, 'wrangler-dev.log'), 'a');
const dev = spawn(process.execPath, [WRANGLER, 'dev', '--local', '--ip', '127.0.0.1', '--port', String(DEV), '--persist-to', PERSIST,
  '--var', 'OBJECT_NAME:bot-test', '--var', 'GATEWAY_URL:ws://127.0.0.1:9', '--var', 'DISCORD_API:http://127.0.0.1:9', '--show-interactive-dev-session=false'],
{ cwd: WORKER, stdio: ['ignore', out, out], env: { ...process.env, WRANGLER_SEND_METRICS: 'false', CI: '1' } });
const base = `http://127.0.0.1:${DEV}`;
const pc = n => n.toString(16).padStart(32, '0');
const say = async body => {
  const res = await fetch(`${base}/statpicks`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
  return { status: res.status, body: await res.json().catch(() => null) };
};
const status = async () => (await (await fetch(`${base}/status`)).json()).statPicks;

try {
  let up = false;
  for (let i = 0; i < 120 && !up; i++) { try { up = (await fetch(`${base}/status`)).ok; } catch {} if (!up) await sleep(500); }
  check('wrangler dev serves the worker', up);

  const U = 4242;
  const gems = { path: 'Player/PlayerGui/HUD/Gems/Amount', name: 'Gems', kind: 'currency' };
  const level = { path: 'Player/leaderstats/Level', name: 'Level' };
  const one = await say({ pc: pc(1), universe: U, stats: [gems, level], hide: [] });
  check("one PC's say is kept but shared by no one", one.status === 200 && one.body?.shared === 0, JSON.stringify(one));
  await say({ pc: pc(2), universe: U, stats: [{ ...gems, name: 'Diamonds' }], hide: [] });
  const three = await say({ pc: pc(3), universe: U, stats: [gems], hide: ['Player/PlayerGui/HUD/FPS'] });
  check('three PCs tracking one number: it is the game\'s shared choice (Level, tracked by one, is not)', three.body?.shared === 1, JSON.stringify(three));
  const again = await say({ pc: pc(3), universe: U, stats: [], hide: [] });
  check('a PC saying again replaces its say: back to two, nothing shared', again.body?.shared === 0, JSON.stringify(again));
  await say({ pc: pc(3), universe: U, stats: [gems], hide: [] });
  for (const n of [4, 5, 6, 7])
    await say({ pc: pc(n), universe: U, stats: [], hide: [gems.path] });
  const outvoted = await say({ pc: pc(8), universe: U, stats: [], hide: [gems.path] });
  check('taken away by more PCs than track it: out again', outvoted.body?.shared === 0, JSON.stringify(outvoted));

  const refused = await Promise.all([
    say({ pc: pc(9), universe: U, stats: [{ path: 'Player/PlayerGui/MineNameplate_1234567890/Value', name: 'Power' }], hide: [] }),
    say({ pc: pc(9), universe: U, stats: [{ path: 'Player/leaderstats/Cash', name: 'đéo' }], hide: [] }),
    say({ pc: 'not-an-id', universe: U, stats: [gems], hide: [] }),
    say({ pc: pc(9), universe: U, stats: [{ path: 'Workspace/x', name: 'X' }], hide: [] }),
    say({ pc: pc(9), universe: -1, stats: [gems], hide: [] }),
  ]);
  check('a user id in a path, a bad word, a wrong PC id, a path outside the player, a wrong game: all refused',
    refused.every(r => r.status === 400), refused.map(r => r.status).join(','));

  const s = await status();
  // (Gems, taken away by five, is now hidden for everyone: a shared choice of its own.)
  check("/status counts games, PCs and games with a shared choice", s?.games === 1 && s?.pcs === 8 && s?.shared === 1, JSON.stringify(s));
} finally {
  try { execSync(`taskkill /pid ${dev.pid} /t /f`, { stdio: 'ignore' }); } catch {}
}
console.log(failures ? `${failures} check(s) failed` : 'All checks passed');
process.exit(failures ? 1 : 0);
