// Pictures for the things in a game's inventory (Game stats › Inventory) that the game gave no public picture for. An app
// sends the names it has no picture for (POST /itempics/want: the game's universe and name, the things' names, nothing
// about the account); the bot looks each one up on the web (Exa, the worker's EXA_API_KEY) a few a day, keeps a
// picture only when the page found is about that thing in that game, and stores it once for everyone: the file in R2
// (bucket bloxkeep-itempics, named by the hash of its bytes, so one picture is never kept twice), and the game's list of
// names → files as u/<universe>.json in the same bucket. The apps read both from img.letanlex.id.vn (the bucket's own
// address, behind Cloudflare's cache), so showing a picture never calls the worker.
//
// Nothing here names a game: the same rules hold for every one. A thing whose name isn't found stays without a picture.

import { DurableObject } from 'cloudflare:workers';

export const PICS_HOST = 'https://img.letanlex.id.vn';
/** Web searches a day (UTC) at most, so the bot's chat keeps most of the month's Exa searches. */
export const SEARCHES_PER_DAY = 12;
/** Searches per tick of the bot's minute clock. */
const SEARCHES_PER_TICK = 1;
/** R2 writes a day at most (R2 gives a million a month), and the bucket's size at most (10 GB are free). */
const WRITES_PER_DAY = 2000, BUCKET_MAX = 8 * 1024 ** 3;
/** A name looked up and not found is tried again after this long, at most this many times. */
const RETRY_AFTER = 7 * 24 * 3600_000, TRIES_MAX = 3;
/** What one call may send, and what a picture may weigh. */
const NAMES_MAX = 300, NAME_MAX = 80, GAME_MAX = 120, PICTURE_MAX = 1024 * 1024, PICTURE_MIN_SIDE = 48;
/** Sites whose terms forbid fetching their content with a bot. */
const NO_BOTS = ['rblxguide.com'];
const EXA_API = 'https://api.exa.ai/search';
const UA = 'Bloxkeep-bot/1.0 (+https://bloxkeep.github.io/roblox-account-manager)';

/** A name as compared: lower case, letters and digits only, single spaces. */
export const norm = s => String(s ?? '').toLowerCase().replace(/[^\p{L}\p{N}]+/gu, ' ').trim();
/** A thing's name without what tells copies apart: a trailing number (#12) or a bracket ([X1], (Shiny)). */
export const bare = s => String(s ?? '').replace(/\s*(#\d+|\[[^\]]*\]|\([^)]*\))\s*$/u, '').trim();

/**
 * The names to search a title for, in order: the whole name, then the name without its first word ("Rainbow Mantaris"
 * is a Mantaris, the first word saying which kind of it), when it has two words or more.
 */
export function namesToFind(name) {
  const whole = norm(bare(name));
  const words = whole.split(' ');
  return words.length >= 2 ? [whole, words.slice(1).join(' ')] : [whole];
}

/** The shortest name a thing is found by: two things with the same one may share a picture (a kind of it and it). */
export const baseOf = name => namesToFind(name).at(-1);

/** Whether a page's title is about `key` (whole words). */
export const titleHas = (title, key) => !!key && ` ${norm(title)} `.includes(` ${key} `);

/**
 * A game's name as people search for it: without what its page adds for a while ("[UPD 21.5]", "(FREE GIFT)", emoji),
 * e.g. "[🩷UPD 21.5⛩️] Anime Adventures" is Anime Adventures.
 */
export const searchName = s => String(s ?? '').replace(/\[[^\]]*\]|\([^)]*\)/gu, ' ').replace(/[^\p{L}\p{N}'!&.: -]+/gu, ' ')
  .replace(/\s+/g, ' ').trim();

/** Width and height of a PNG, JPEG, GIF or WebP from its bytes, with its type; null for anything else. */
export function pictureSize(bytes) {
  const b = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  const u16 = i => (b[i] << 8) | b[i + 1], le16 = i => b[i] | (b[i + 1] << 8), le24 = i => b[i] | (b[i + 1] << 8) | (b[i + 2] << 16);
  const u32 = i => ((b[i] << 24) | (b[i + 1] << 16) | (b[i + 2] << 8) | b[i + 3]) >>> 0;
  const at = (i, s) => [...s].every((c, k) => b[i + k] === c.charCodeAt(0));
  if (b.length > 24 && b[0] === 0x89 && at(1, 'PNG') && at(12, 'IHDR'))
    return { type: 'png', width: u32(16), height: u32(20) };
  if (b.length > 10 && at(0, 'GIF8'))
    return { type: 'gif', width: le16(6), height: le16(8) };
  if (b.length > 30 && at(0, 'RIFF') && at(8, 'WEBP')) {
    if (at(12, 'VP8 ') && b[23] === 0x9d && b[24] === 0x01 && b[25] === 0x2a)
      return { type: 'webp', width: le16(26) & 0x3fff, height: le16(28) & 0x3fff };
    if (at(12, 'VP8L') && b[20] === 0x2f) {
      const v = b[21] | (b[22] << 8) | (b[23] << 16) | (b[24] << 24);
      return { type: 'webp', width: (v & 0x3fff) + 1, height: ((v >>> 14) & 0x3fff) + 1 };
    }
    if (at(12, 'VP8X'))
      return { type: 'webp', width: le24(24) + 1, height: le24(27) + 1 };
    return null;
  }
  if (b.length > 4 && b[0] === 0xff && b[1] === 0xd8) {
    let i = 2;
    while (i + 9 < b.length) {
      if (b[i] !== 0xff) {
        i++;
        continue;
      }
      const m = b[i + 1];
      if (m === 0xd8 || m === 0x01 || (m >= 0xd0 && m <= 0xd7)) {
        i += 2;
        continue;
      }
      if ((m >= 0xc0 && m <= 0xcf) && m !== 0xc4 && m !== 0xc8 && m !== 0xcc)
        return { type: 'jpeg', width: u16(i + 7), height: u16(i + 5) };
      i += 2 + u16(i + 2);
    }
  }
  return null;
}

/**
 * Whether a picture can stand for one thing: an item's picture is about square, while a site's card or a video's
 * frame (the same picture for every page of a site) is wide, about 1.9 : 1.
 */
export const looksLikeAThing = size => !!size && Math.min(size.width, size.height) >= PICTURE_MIN_SIDE
  && size.width / size.height >= 0.7 && size.width / size.height <= 1.4;

/**
 * The results worth fetching a picture from, best first, for the thing `name`: a page whose title has its name (the
 * whole name before the shorter one), with a picture, on a site that lets bots in. `used` maps the pictures the game's
 * other things already have to their baseOf, so a site's one picture for every page is not taken for a second thing,
 * while "Rainbow Mantaris" may have Mantaris' picture. The page must also be about the game `game`: its name in the title
 * or in the address (a site of its own, stealanegg-wiki.com; a game's page, /games/steal-an-egg/), so a thing of the
 * same name sold in Roblox's avatar shop, or in another game, is not taken.
 */
export function candidates(results, name, used = new Map(), game = '') {
  const out = [];
  const gameKey = norm(searchName(game) || game), gameCompact = gameKey.replace(/ /g, '');
  const aboutGame = r => !gameKey || titleHas(r?.title, gameKey) || norm(decodeURIComponent(String(r?.url ?? ''))).replace(/ /g, '').includes(gameCompact);
  for (const key of namesToFind(name))
    for (const r of results ?? []) {
      const image = String(r?.image ?? '');
      let host = '';
      try {
        host = new URL(String(r?.url ?? '')).hostname.replace(/^www\./, '');
      } catch {
        continue;
      }
      if (!/^https:\/\//.test(image) || (used.has(image) && used.get(image) !== baseOf(name)) || NO_BOTS.some(h => host === h || host.endsWith(`.${h}`)))
        continue;
      if (titleHas(r.title, key) && aboutGame(r) && !out.some(c => c.image === image))
        out.push({ image: smaller(image), page: r.url, host, matched: key });
    }
  return out;
}

/** A Fandom picture asked for at 256 px wide rather than as uploaded (often several hundred KB). */
export function smaller(url) {
  return /^https:\/\/static\.wikia\.nocookie\.net\/.*\/revision\/latest(\?|$)/.test(url) && !url.includes('/scale-to-width')
    ? url.replace('/revision/latest', '/revision/latest/scale-to-width-down/256')
    : url;
}

/** The names an app's call asks for, cleaned: at most NAMES_MAX, each one once. */
export function readWant(body) {
  const universe = Number(body?.universe);
  const game = String(body?.game ?? '').trim().slice(0, GAME_MAX);
  if (!Number.isSafeInteger(universe) || universe <= 0 || !game || !Array.isArray(body?.names))
    return null;
  const seen = new Set(), names = [];
  for (const n of body.names) {
    const name = bare(String(n ?? '')).trim();
    const key = norm(name);
    if (!key || name.length > NAME_MAX || seen.has(key))
      continue;
    seen.add(key);
    names.push(name);
    if (names.length >= NAMES_MAX)
      break;
  }
  return names.length ? { universe, game, names } : null;
}

const hex = buf => [...new Uint8Array(buf)].map(x => x.toString(16).padStart(2, '0')).join('');
const today = now => new Date(now).toISOString().slice(0, 10);

/** Exa's results for a search (title, page, the page's picture); throws when it can't. */
async function searchWeb(env, query) {
  const res = await fetch(env.EXA_URL || EXA_API, {
    method: 'POST',
    headers: { 'x-api-key': env.EXA_API_KEY, 'Content-Type': 'application/json' },
    body: JSON.stringify({ query, type: 'auto', numResults: 6, contents: { text: { maxCharacters: 1 } } }),
    signal: AbortSignal.timeout(15_000),
  });
  if (!res.ok)
    throw new Error(`Exa HTTP ${res.status}`);
  return (await res.json())?.results ?? [];
}

/** A picture's bytes, when it is one and not too big; null otherwise. */
async function fetchPicture(url) {
  try {
    const res = await fetch(url, { headers: { 'User-Agent': UA }, redirect: 'follow', signal: AbortSignal.timeout(15_000) });
    if (!res.ok || Number(res.headers.get('content-length') ?? 0) > PICTURE_MAX)
      return null;
    const bytes = new Uint8Array(await res.arrayBuffer());
    return bytes.length && bytes.length <= PICTURE_MAX ? bytes : null;
  } catch {
    return null;
  }
}

/** The object that keeps what is wanted and found (SQLite), and writes the pictures to R2. One for all games. */
export class ItemPics extends DurableObject {
  constructor(ctx, env) {
    super(ctx, env);
    this.sql = ctx.storage.sql;
    ctx.blockConcurrencyWhile(async () => {
      this.sql.exec(`CREATE TABLE IF NOT EXISTS pics (universe INTEGER NOT NULL, name TEXT NOT NULL, shown TEXT NOT NULL,
        file TEXT NOT NULL, image TEXT NOT NULL, page TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (universe, name))`);
      this.sql.exec(`CREATE TABLE IF NOT EXISTS wants (universe INTEGER NOT NULL, name TEXT NOT NULL, shown TEXT NOT NULL,
        game TEXT NOT NULL, asked INTEGER NOT NULL, tries INTEGER NOT NULL DEFAULT 0, last INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (universe, name))`);
      this.sql.exec('CREATE TABLE IF NOT EXISTS files (file TEXT PRIMARY KEY, bytes INTEGER NOT NULL)');
      this.sql.exec('CREATE TABLE IF NOT EXISTS days (day TEXT PRIMARY KEY, searches INTEGER NOT NULL, writes INTEGER NOT NULL)');
    });
  }

  /** Puts the names not found or waiting yet in the line; says how many went in. */
  want({ universe, game, names }) {
    const now = Date.now();
    let queued = 0;
    for (const shown of names) {
      const name = norm(shown);
      if (this.sql.exec('SELECT 1 FROM pics WHERE universe = ? AND name = ?', universe, name).toArray().length)
        continue;
      const before = this.sql.exec('SELECT tries FROM wants WHERE universe = ? AND name = ?', universe, name).toArray();
      if (before.length) {
        this.sql.exec('UPDATE wants SET game = ? WHERE universe = ? AND name = ?', game, universe, name);
        continue;
      }
      this.sql.exec('INSERT INTO wants (universe, name, shown, game, asked) VALUES (?, ?, ?, ?, ?)', universe, name, shown, game, now);
      queued++;
    }
    return { queued };
  }

  day(now) {
    const d = today(now);
    const row = this.sql.exec('SELECT searches, writes FROM days WHERE day = ?', d).toArray()[0];
    if (!row)
      this.sql.exec('INSERT INTO days (day, searches, writes) VALUES (?, 0, 0)', d);
    this.sql.exec('DELETE FROM days WHERE day < ?', today(now - 40 * 24 * 3600_000));
    return { d, searches: row?.searches ?? 0, writes: row?.writes ?? 0 };
  }

  count(d, what, n = 1) {
    this.sql.exec(`UPDATE days SET ${what === 'searches' ? 'searches = searches' : 'writes = writes'} + ? WHERE day = ?`, n, d);
  }

  /** One tick: looks up the oldest waiting names, within the day's searches and writes. */
  async work() {
    if (!this.env.EXA_API_KEY || !this.env.ITEMPICS)
      return { searched: 0 };
    const now = Date.now();
    let searched = 0, found = 0;
    const perDay = Number(this.env.PICS_SEARCHES_PER_DAY) || SEARCHES_PER_DAY, perTick = Number(this.env.PICS_PER_TICK) || SEARCHES_PER_TICK;
    for (let k = 0; k < perTick; k++) {
      const day = this.day(now);
      if (day.searches >= perDay || day.writes + 2 > WRITES_PER_DAY)
        break;
      const next = this.sql.exec(`SELECT universe, name, shown, game, tries FROM wants WHERE tries < ? AND (last = 0 OR last < ?)
        ORDER BY tries, asked LIMIT 1`, TRIES_MAX, now - RETRY_AFTER).toArray()[0];
      if (!next)
        break;
      this.count(day.d, 'searches');
      searched++;
      let results;
      try {
        results = await searchWeb(this.env, `${searchName(next.game) || next.game} roblox ${next.shown}`);
      } catch {
        this.sql.exec('UPDATE wants SET last = ? WHERE universe = ? AND name = ?', now, next.universe, next.name);
        break; // Exa out of searches or down: try later
      }
      if (await this.take(next, results, day.d))
        found++;
      else
        this.sql.exec('UPDATE wants SET tries = tries + 1, last = ? WHERE universe = ? AND name = ?', now, next.universe, next.name);
    }
    return { searched, found };
  }

  /** Keeps the first candidate picture that is a thing's picture; true when one was kept. */
  async take(want, results, d) {
    const used = new Map(this.sql.exec('SELECT image, shown FROM pics WHERE universe = ?', want.universe).toArray().map(r => [r.image, baseOf(r.shown)]));
    for (const c of candidates(results, want.shown, used, want.game)) {
      const bytes = await fetchPicture(c.image);
      const size = bytes && pictureSize(bytes);
      if (!looksLikeAThing(size))
        continue;
      const file = `p/${hex(await crypto.subtle.digest('SHA-256', bytes))}.${size.type}`;
      const kept = this.sql.exec('SELECT 1 FROM files WHERE file = ?', file).toArray().length;
      if (!kept) {
        const total = this.sql.exec('SELECT COALESCE(SUM(bytes), 0) AS n FROM files').one().n;
        if (total + bytes.length > BUCKET_MAX)
          return false;
        await this.env.ITEMPICS.put(file, bytes, {
          httpMetadata: { contentType: `image/${size.type}`, cacheControl: 'public, max-age=31536000, immutable' },
          customMetadata: { page: c.page },
        });
        this.sql.exec('INSERT INTO files (file, bytes) VALUES (?, ?)', file, bytes.length);
        this.count(d, 'writes');
      }
      this.sql.exec('INSERT OR REPLACE INTO pics (universe, name, shown, file, image, page, at) VALUES (?, ?, ?, ?, ?, ?, ?)',
        want.universe, want.name, want.shown, file, c.image, c.page, Date.now());
      this.sql.exec('DELETE FROM wants WHERE universe = ? AND name = ?', want.universe, want.name);
      await this.writeList(want.universe);
      this.count(d, 'writes');
      return true;
    }
    return false;
  }

  /** The game's list for the apps: names (as compared) → file, and the page each one came from (CC BY-SA asks it). */
  async writeList(universe) {
    const pics = {};
    for (const r of this.sql.exec('SELECT name, file, page FROM pics WHERE universe = ? ORDER BY name', universe))
      pics[r.name] = { file: r.file, page: r.page };
    await this.env.ITEMPICS.put(`u/${universe}.json`, JSON.stringify({ universe, pics }), {
      httpMetadata: { contentType: 'application/json', cacheControl: 'public, max-age=600' },
    });
  }

  /** Counts for /status: waiting, found, files and their size, today's searches. */
  status() {
    const n = q => this.sql.exec(q).one().n;
    const day = this.day(Date.now());
    return {
      waiting: n('SELECT COUNT(*) AS n FROM wants WHERE tries < 3'),
      notFound: n('SELECT COUNT(*) AS n FROM wants WHERE tries >= 3'),
      found: n('SELECT COUNT(*) AS n FROM pics'),
      files: n('SELECT COUNT(*) AS n FROM files'),
      bytes: n('SELECT COALESCE(SUM(bytes), 0) AS n FROM files'),
      searchesToday: day.searches,
    };
  }
}

const store = env => env.ITEMPIC_STORE.get(env.ITEMPIC_STORE.idFromName('itempics'));

/** POST /itempics/want from an app. */
export async function wantPictures(request, env) {
  if (!env.ITEMPIC_STORE)
    return Response.json({ error: 'off' }, { status: 503 });
  if (env.PING_LIMITER && !(await env.PING_LIMITER.limit({ key: `pics:${request.headers.get('CF-Connecting-IP') || 'unknown'}` })).success)
    return Response.json({ error: 'rate' }, { status: 429 });
  const raw = await request.text();
  if (raw.length > 40_000)
    return Response.json({ error: 'too large' }, { status: 413 });
  let want;
  try {
    want = readWant(JSON.parse(raw));
  } catch {
    want = null;
  }
  if (!want)
    return Response.json({ error: 'bad request' }, { status: 400 });
  try {
    return Response.json(await store(env).want(want));
  } catch {
    return Response.json({ error: 'busy' }, { status: 503 });
  }
}

/** The bot's minute clock: one look-up when there is one waiting. */
export const workPictures = env => env.ITEMPIC_STORE ? store(env).work() : Promise.resolve(null);
/** For /status. */
export const picturesStatus = env => env.ITEMPIC_STORE ? store(env).status() : Promise.resolve(null);
