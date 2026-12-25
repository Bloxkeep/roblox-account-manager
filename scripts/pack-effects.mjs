// Packs the profile effects, the painted rooms and the themes' paintings for the app and its server. The drawings themselves aren't in this repository: the app
// carries each effect's name, still picture and hash, and gets the rest when someone picks it (bk-base's packs.rs).
//   node scripts/pack-effects.mjs <drawings folder> <packs folder>
// The drawings folder has a folder per effect (effect.json, its PNG strips, thumb.webp) and per room (room.json,
// back.webp, its PNG strips, thumb.webp); a theme's painting is a room's folder with theme.json, named theme<its id>. Each becomes one pack in the
// packs folder, named by its hash (what is there already is never changed or taken away: older versions of the app still
// ask for it), and ui-gpui/scenes/effects.json and ui-gpui/scenes/effects/<id>.webp are written anew.
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

const [art, packs] = process.argv.slice(2);
if (!art || !packs) {
  console.error('node scripts/pack-effects.mjs <drawings folder> <packs folder>');
  process.exit(1);
}
const scenes = path.join(import.meta.dirname, '..', 'ui-gpui', 'scenes');
const long = n => { const b = Buffer.alloc(4); b.writeUInt32LE(n); return b; };
const sheet = id => ['effect.json', 'room.json', 'theme.json'].find(f => fs.existsSync(path.join(art, id, f)));
const ids = fs.readdirSync(art).filter(id => sheet(id)).sort();
if (!ids.length) throw Error(`no effects in ${art}`);

const stills = path.join(scenes, 'effects');
/** Writes a file whole beside its place and moves it in; tries again while a compiler or a virus scan holds the old one. */
function put(to, body) {
  fs.writeFileSync(`${to}.new`, body);
  for (let i = 0; ; i++) {
    try { return fs.renameSync(`${to}.new`, to); } catch (e) {
      if (i > 40) throw e;
      Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 250);
    }
  }
}

fs.rmSync(stills, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
fs.mkdirSync(stills, { recursive: true });
fs.mkdirSync(packs, { recursive: true });
let added = 0;
const list = ids.map(id => {
  if (!/^[a-z0-9]+$/.test(id)) throw Error(`${id}: small letters and digits only`);
  const dir = path.join(art, id), main = sheet(id), room = main !== 'effect.json', theme = main === 'theme.json', json = JSON.parse(fs.readFileSync(path.join(dir, main), 'utf8'));
  const names = [main, ...(room ? ['back.webp'] : []), ...new Set([...(room && fs.existsSync(path.join(dir, 'wind.png')) ? ['wind.png'] : []), ...(room ? json.parts : Object.values(json.sprites)).map(s => s.file)])];
  const body = Buffer.concat([Buffer.from('BKFX'), long(names.length), ...names.flatMap(n => {
    const name = Buffer.from(n), file = fs.readFileSync(path.join(dir, n));
    return [long(name.length), name, long(file.length), file];
  })]);
  const sha256 = createHash('sha256').update(body).digest('hex'), file = `${id}-${sha256.slice(0, 16)}.bin`, to = path.join(packs, file);
  if (!fs.existsSync(to)) { fs.writeFileSync(to, body); added++; }
  fs.copyFileSync(path.join(dir, 'thumb.webp'), path.join(stills, `${id}.webp`));
  // (The first theme of a new PC: its whole picture is built in, effect.rs whole_still.)
  if (id === 'themesunset') {
    const from = fs.readFileSync(path.join(dir, 'back.webp')), first = path.join(scenes, 'first.webp');
    // Written only when it changed: a compiler or editor may be holding the file.
    if (!fs.existsSync(first) || !from.equals(fs.readFileSync(first))) put(first, from);
  }
  if (theme !== id.startsWith('theme')) throw Error(`${id}: a theme's painting is named theme<id>, nothing else is`);
  return { id, ...(theme ? { theme } : room && { room }), en: json.name.en, vi: json.name.vi, size: body.length, sha256 };
});
put(path.join(scenes, 'effects.json'), `[\n${list.map(e => '  ' + JSON.stringify(e)).join(',\n')}\n]\n`);
console.log(`${list.filter(e => !e.room && !e.theme).length} effects, ${list.filter(e => e.room).length} rooms and ${list.filter(e => e.theme).length} themes, ${(list.reduce((s, e) => s + e.size, 0) / 1e6).toFixed(1)} MB in all, ${added} new packs`);
