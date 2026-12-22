// Puts the packs scripts/pack-effects.mjs made on the app's server (img.letanlex.id.vn/fx, the R2 bucket
// bloxkeep-itempics), before a build that names them is given out.
//   node scripts/upload-effects.mjs <packs folder>          says what the app's list names and checks each file; sends nothing
//   node scripts/upload-effects.mjs <packs folder> --put    puts up those that aren't there yet (wrangler signed in)
// Only packs named in ui-gpui/scenes/effects.json go up, each only when it is the size and hash the list says. A pack is
// named by its hash and never changes, so it may be kept for good; .bin is an ending Cloudflare keeps near its users.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

const HOST = 'https://img.letanlex.id.vn', BUCKET = 'bloxkeep-itempics';
const [packs, put] = process.argv.slice(2);
if (!packs || (put && put !== '--put')) {
  console.error('node scripts/upload-effects.mjs <packs folder> [--put]');
  process.exit(1);
}
const list = JSON.parse(fs.readFileSync(path.join(import.meta.dirname, '..', 'ui-gpui', 'scenes', 'effects.json'), 'utf8'));
const files = list.map(({ id, size, sha256 }) => {
  const name = `${id}-${sha256.slice(0, 16)}.bin`, file = path.resolve(packs, name);
  const body = fs.readFileSync(file);
  if (body.length !== size || createHash('sha256').update(body).digest('hex') !== sha256) throw Error(`${name} isn't what the list says`);
  return { name, file, size };
});
console.log(`${files.length} packs, ${(files.reduce((s, f) => s + f.size, 0) / 1e6).toFixed(1)} MB, each as the app's list says`);
if (!put) process.exit(0);

// (Asked past Cloudflare's copies: a "not there" it kept would be read by the first people who want the pack.)
const there = async name => {
  const r = await fetch(`${HOST}/fx/${name}?at=${Date.now()}`, { method: 'HEAD' });
  if (!r.ok && r.status !== 404) throw Error(`${name}: the server answers ${r.status}`);
  return r.ok && Number(r.headers.get('content-length'));
};
let sent = 0;
for (const { name, file, size } of files) {
  const had = await there(name);
  if (had === size) continue;
  if (had !== false) throw Error(`${name}: the server has ${had} bytes, not ${size}`);
  execFileSync('npx', ['--yes', 'wrangler@4', 'r2', 'object', 'put', `${BUCKET}/fx/${name}`, '--file', `"${file}"`, '--remote',
    '--content-type', 'application/octet-stream', '--cache-control', '"public,max-age=31536000,immutable"'], { stdio: ['ignore', 'ignore', 'inherit'], shell: true });
  if (await there(name) !== size) throw Error(`${name}: put, but the server doesn't have it whole`);
  console.log(`put ${name} (${(size / 1e6).toFixed(2)} MB)`);
  sent++;
}
console.log(`${sent} put, ${files.length - sent} already there`);
