// Puts the packs the app fetches on img.letanlex.id.vn (R2 bucket bloxkeep-itempics), each named by its sha256:
//   fx/<sha256>.bin   one profile effect's sprite strips laid end to end in name order (as build.rs pack_effects)
//   isp/<sha256>.bin  packs/isp_logos.bin as it is
// A pack already there is skipped, so this runs before every build (scripts\build.bat, scripts\_alpha25.bat) and a
// build never names a pack that isn't up. Needs wrangler signed in to the Cloudflare account.
//   node ui-gpui/dev/r2_packs.mjs
import { createHash } from 'node:crypto';
import { readdirSync, readFileSync, statSync, writeFileSync, mkdtempSync, rmSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { tmpdir } from 'node:os';
import { execFileSync } from 'node:child_process';

process.env.WRANGLER_HIDE_BANNER = 'true';
import { fileURLToPath } from 'node:url';

const ui = join(dirname(fileURLToPath(import.meta.url)), '..');
const HOST = 'https://img.letanlex.id.vn';
const BUCKET = 'bloxkeep-itempics';

const packs = [];
const fx = join(ui, 'scenes', 'effects');
for (const id of readdirSync(fx).sort()) {
    const dir = join(fx, id);
    if (!statSync(dir).isDirectory()) continue;
    const names = readdirSync(dir)
        .filter((n) => n.endsWith('.png') && n !== 'thumb.png' && !n.startsWith('preview'))
        .sort();
    packs.push({ what: `effect ${id}`, folder: 'fx', bytes: Buffer.concat(names.map((n) => readFileSync(join(dir, n)))) });
}
packs.push({ what: 'network logos', folder: 'isp', bytes: readFileSync(join(ui, 'packs', 'isp_logos.bin')) });

const tmp = mkdtempSync(join(tmpdir(), 'r2-packs-'));
let put = 0;
try {
    for (const p of packs) {
        const sha = createHash('sha256').update(p.bytes).digest('hex');
        const key = `${p.folder}/${sha}.bin`;
        const there = await fetch(`${HOST}/${key}`, { method: 'HEAD' });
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
        const now = await fetch(`${HOST}/${key}`, { method: 'HEAD' });
        if (!now.ok) throw new Error(`${key} put but ${HOST} answers ${now.status}`);
        put++;
    }
} finally {
    rmSync(tmp, { recursive: true, force: true });
}
console.log(`${packs.length} packs, ${put} put, ${packs.length - put} already there`);
