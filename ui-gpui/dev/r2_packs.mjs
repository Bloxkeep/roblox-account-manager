// Before a build: puts the network logos' pack on img.letanlex.id.vn (R2 bucket bloxkeep-itempics), named by its
// sha256, unless it is there:
//   isp/<sha256>.bin  packs/isp_logos.bin as it is
// and stops when a pack scenes/effects.json names (fx/<id>-<16 hex>.bin) isn't up whole: scripts/upload-effects.mjs
// puts those up. So a build (scripts\build.bat, scripts\_alpha25.bat) never names a pack that isn't there. Needs
// wrangler signed in to the Cloudflare account.
//   node ui-gpui/dev/r2_packs.mjs
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync, mkdtempSync, rmSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { tmpdir } from 'node:os';
import { execFileSync } from 'node:child_process';

process.env.WRANGLER_HIDE_BANNER = 'true';
import { fileURLToPath } from 'node:url';

const ui = join(dirname(fileURLToPath(import.meta.url)), '..');
const HOST = 'https://img.letanlex.id.vn';
const BUCKET = 'bloxkeep-itempics';

// Whether a file is there and how large. A connection that drops is asked again; an answer, whatever it is, counts.
async function head(path) {
    for (let left = 4; ; left--) {
        try {
            return await fetch(`${HOST}/${path}`, { method: 'HEAD' });
        } catch (e) {
            if (!left) throw e;
            await new Promise((done) => setTimeout(done, 1500));
        }
    }
}

const packs = [];
packs.push({ what: 'network logos', folder: 'isp', bytes: readFileSync(join(ui, 'packs', 'isp_logos.bin')) });

const tmp = mkdtempSync(join(tmpdir(), 'r2-packs-'));
let put = 0;
try {
    for (const p of packs) {
        const sha = createHash('sha256').update(p.bytes).digest('hex');
        const key = `${p.folder}/${sha}.bin`;
        const there = await head(key);
        if (there.ok) continue;
        const file = join(tmp, `${sha}.bin`);
        writeFileSync(file, p.bytes);
        console.log(`put ${key} (${p.what}, ${(p.bytes.length / 1048576).toFixed(2)} MB)`);
        execFileSync(
            'npx',
            ['--yes', 'wrangler@4', 'r2', 'object', 'put', `${BUCKET}/${key}`, '--file', file, '--remote',
                '--content-type', 'application/octet-stream', '--cache-control', 'public,max-age=31536000,immutable'],
            { stdio: ['ignore', 'ignore', 'inherit'], shell: process.platform === 'win32' },
        );
        const now = await head(key);
        if (!now.ok) throw new Error(`${key} put but ${HOST} answers ${now.status}`);
        put++;
    }
} finally {
    rmSync(tmp, { recursive: true, force: true });
}
console.log(`${packs.length} packs, ${put} put, ${packs.length - put} already there`);

const effects = JSON.parse(readFileSync(join(ui, 'scenes', 'effects.json'), 'utf8'));
const missing = [];
// (Asked past Cloudflare's copies: a "not there" it kept would be read by the first people who want the pack.)
await Promise.all(effects.map(async ({ id, size, sha256 }) => {
    const name = `${id}-${sha256.slice(0, 16)}.bin`;
    const r = await head(`fx/${name}?at=${Date.now()}`);
    if (!r.ok || Number(r.headers.get('content-length')) !== size) missing.push(`${name} (${r.status})`);
}));
if (missing.length) {
    console.error(`${missing.length} of ${effects.length} effect packs aren't up; put them up with scripts/upload-effects.mjs:\n${missing.sort().join('\n')}`);
    process.exit(1);
}
console.log(`${effects.length} effect packs, all up`);
