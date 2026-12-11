// What players pick in Game stats › Customize, put together for everyone: when enough PCs (MIN_PCS) track the same
// number in a game, by where it sits, it becomes that game's shared choice, and Bloxkeep reads it for every player of
// the game who has set nothing up. A PC sends only what it changed from what it was given (numbers it added or
// renamed, numbers it took away or hid), with the game's universe and the id it is counted online under; nothing about
// an account. Each PC has one say per game: sending again replaces it. The game's shared choice is written as
// s/<universe>.json in the pictures' bucket (itempics.js), which the apps read from img.letanlex.id.vn, so reading it
// never calls the worker.
//
// Nothing here names a game: the same rule holds for every one.

import { DurableObject } from 'cloudflare:workers';

/** PCs that must agree on a number before it is everyone's. */
export const MIN_PCS = 3;
export const MOST_STATS = 24, MOST_HIDDEN = 64, MOST_PATH = 300, MOST_NAME = 32;
export const KINDS = ['number', 'currency', 'progress', 'text'];
/** R2 writes a day at most for these lists (the pictures keep their own count). */
const WRITES_PER_DAY = 1000;

// Words a name may not hold, whole (English and Vietnamese).
const BAD = ['fuck', 'fucking', 'shit', 'bitch', 'cunt', 'nigger', 'nigga', 'faggot', 'retard', 'whore', 'slut', 'porn',
  'dick', 'pussy', 'địt', 'đụ', 'lồn', 'buồi', 'cặc', 'đéo', 'đĩ', 'óc chó', 'vcl', 'vkl', 'clm', 'đm', 'dm', 'dmm', 'đmm'];
const plainOf = t => ` ${t.normalize('NFC').toLowerCase().replace(/[^\p{L}\p{N}]+/gu, ' ').trim()} `;
export const clean = t => { const p = plainOf(t); return !BAD.some(w => p.includes(` ${w} `)); };

const text = v => (typeof v === 'string' ? v.normalize('NFC').replace(/\s+/g, ' ').trim() : '');
const len = s => [...s].length;
/**
 * A path the apps may send: under the player, short, one line, and with no long run of digits in it (a frame named
 * after the player's own user id, MineNameplate_1234567890, is theirs alone and would say who they are).
 */
export const pathOk = p => typeof p === 'string' && p.startsWith('Player/') && p.length <= MOST_PATH && !/[\n\r]/.test(p) && !/\d{7,}/.test(p);
export const pcOf = v => (typeof v === 'string' && /^[0-9a-f]{32}$/.test(v.toLowerCase()) ? v.toLowerCase() : null);

/** A PC's say for a game, checked: { pc, universe, stats: [{ path, name, kind }], hide: [path] }, or null. */
export function readVote(b) {
  const pc = pcOf(b?.pc);
  const universe = Number(b?.universe);
  if (!pc || !Number.isSafeInteger(universe) || universe <= 0 || !Array.isArray(b?.stats) || b.stats.length > MOST_STATS)
    return null;
  const hide = Array.isArray(b?.hide) ? b.hide : [];
  if (hide.length > MOST_HIDDEN || !hide.every(pathOk))
    return null;
  const stats = [], seen = new Set();
  for (const s of b.stats) {
    const name = text(s?.name);
    if (!pathOk(s?.path) || !name || len(name) > MOST_NAME || !clean(name) || (s.kind != null && !KINDS.includes(s.kind)))
      return null;
    if (seen.has(s.path))
      continue;
    seen.add(s.path);
    stats.push({ path: s.path, name, kind: s.kind ?? null });
  }
  return { pc, universe, stats, hide: [...new Set(hide)].filter(p => !seen.has(p)) };
}

/**
 * A game's shared choice from every PC's say (rows of { path, name, kind, pick }: pick 1 tracks it, 0 takes it away):
 * a number goes in once `min` or more PCs track it and more track it than take it away, named as most of them named it
 * (the first such name on a tie) and of the kind most gave it; it is hidden once `min` or more PCs took it away and
 * fewer tracked it. Most tracked first, MOST_STATS at most; two numbers given one name, the one more PCs track keeps it.
 */
export function shared(rows, min = MIN_PCS) {
  const by = new Map();
  for (const r of rows) {
    const p = by.get(r.path) ?? { path: r.path, picks: 0, hides: 0, names: new Map(), kinds: new Map(), first: by.size };
    if (r.pick) {
      p.picks++;
      p.names.set(r.name, (p.names.get(r.name) ?? 0) + 1);
      if (r.kind)
        p.kinds.set(r.kind, (p.kinds.get(r.kind) ?? 0) + 1);
    } else
      p.hides++;
    by.set(r.path, p);
  }
  const most = m => [...m].reduce((a, b) => (b[1] > a[1] ? b : a), ['', 0])[0];
  const all = [...by.values()];
  const names = new Set();
  const stats = all.filter(p => p.picks >= min && p.picks > p.hides)
    .sort((a, b) => b.picks - a.picks || a.first - b.first)
    .map(p => ({ path: p.path, name: most(p.names), ...(p.kinds.size ? { kind: most(p.kinds) } : {}) }))
    .filter(s => !names.has(s.name.toLowerCase()) && names.add(s.name.toLowerCase()))
    .slice(0, MOST_STATS);
  const hide = all.filter(p => p.hides >= min && p.hides > p.picks).map(p => p.path).slice(0, MOST_HIDDEN);
  return { stats, hide };
}

const today = now => new Date(now).toISOString().slice(0, 10);

/** The object that keeps every PC's say and writes each game's shared choice to R2. One for all games. */
export class StatPicks extends DurableObject {
  constructor(ctx, env) {
    super(ctx, env);
    this.sql = ctx.storage.sql;
    ctx.blockConcurrencyWhile(async () => {
      this.sql.exec(`CREATE TABLE IF NOT EXISTS says (universe INTEGER NOT NULL, pc TEXT NOT NULL, path TEXT NOT NULL,
        name TEXT NOT NULL, kind TEXT, pick INTEGER NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (universe, pc, path))`);
      this.sql.exec('CREATE INDEX IF NOT EXISTS says_universe ON says (universe)');
      // What was written for each game last, so a say that changes nothing writes nothing.
      this.sql.exec('CREATE TABLE IF NOT EXISTS lists (universe INTEGER PRIMARY KEY, body TEXT NOT NULL, at INTEGER NOT NULL)');
      this.sql.exec('CREATE TABLE IF NOT EXISTS days (day TEXT PRIMARY KEY, writes INTEGER NOT NULL)');
    });
  }

  /** Replaces a PC's say for a game, then writes the game's shared choice when it changed. */
  async say(v, now = Date.now()) {
    this.sql.exec('DELETE FROM says WHERE universe = ? AND pc = ?', v.universe, v.pc);
    for (const s of v.stats)
      this.sql.exec('INSERT INTO says (universe, pc, path, name, kind, pick, at) VALUES (?, ?, ?, ?, ?, 1, ?)', v.universe, v.pc, s.path, s.name, s.kind, now);
    for (const p of v.hide)
      this.sql.exec("INSERT INTO says (universe, pc, path, name, kind, pick, at) VALUES (?, ?, ?, '', NULL, 0, ?)", v.universe, v.pc, p, now);
    const min = Number(this.env.STATPICKS_MIN) || MIN_PCS;
    const choice = shared(this.sql.exec('SELECT path, name, kind, pick FROM says WHERE universe = ? ORDER BY at, path', v.universe).toArray(), min);
    const empty = !choice.stats.length && !choice.hide.length;
    const body = empty ? '' : JSON.stringify({ universe: v.universe, stats: choice.stats, hide: choice.hide });
    const was = this.sql.exec('SELECT body FROM lists WHERE universe = ?', v.universe).toArray()[0]?.body ?? '';
    if (body === was || !this.env.ITEMPICS)
      return { shared: choice.stats.length };
    const d = today(now);
    const writes = this.sql.exec('SELECT writes FROM days WHERE day = ?', d).toArray()[0]?.writes ?? 0;
    if (writes >= WRITES_PER_DAY)
      return { shared: choice.stats.length, later: true };
    if (empty)
      await this.env.ITEMPICS.delete(`s/${v.universe}.json`);
    else
      await this.env.ITEMPICS.put(`s/${v.universe}.json`, body, { httpMetadata: { contentType: 'application/json', cacheControl: 'public, max-age=600' } });
    this.sql.exec('INSERT INTO lists (universe, body, at) VALUES (?, ?, ?) ON CONFLICT (universe) DO UPDATE SET body = excluded.body, at = excluded.at', v.universe, body, now);
    this.sql.exec('INSERT INTO days (day, writes) VALUES (?, 1) ON CONFLICT (day) DO UPDATE SET writes = writes + 1', d);
    this.sql.exec('DELETE FROM days WHERE day < ?', today(now - 40 * 86_400_000));
    return { shared: choice.stats.length };
  }

  /** Counts for /status. */
  status() {
    const n = q => this.sql.exec(q).one().n;
    return {
      games: n('SELECT COUNT(DISTINCT universe) AS n FROM says'),
      pcs: n('SELECT COUNT(DISTINCT pc) AS n FROM says'),
      shared: n("SELECT COUNT(*) AS n FROM lists WHERE body != ''"),
    };
  }
}

const store = env => env.STATPICK_STORE.get(env.STATPICK_STORE.idFromName('statpicks'));

/** POST /statpicks from an app. */
export async function sayPicks(request, env) {
  if (!env.STATPICK_STORE)
    return Response.json({ error: 'off' }, { status: 503 });
  if (env.PING_LIMITER && !(await env.PING_LIMITER.limit({ key: `picks:${request.headers.get('CF-Connecting-IP') || 'unknown'}` })).success)
    return Response.json({ error: 'rate' }, { status: 429 });
  const raw = await request.text();
  if (raw.length > 40_000)
    return Response.json({ error: 'too large' }, { status: 413 });
  let vote;
  try {
    vote = readVote(JSON.parse(raw));
  } catch {
    vote = null;
  }
  if (!vote)
    return Response.json({ error: 'bad request' }, { status: 400 });
  try {
    return Response.json(await store(env).say(vote));
  } catch {
    return Response.json({ error: 'busy' }, { status: 503 });
  }
}

/** For /status. */
export const picksStatus = env => env.STATPICK_STORE ? store(env).status() : Promise.resolve(null);
