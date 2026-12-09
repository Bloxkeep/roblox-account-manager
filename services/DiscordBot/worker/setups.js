// Game stats setups players share (the app's Game stats › Community): what to track in a game that Bloxkeep's own
// finding missed, by where each number sits, with the name and kind its maker gave it. A setup is data alone (paths,
// names, kinds), never code. Each PC has at most one per game (sharing again replaces it). Others take one (counted once
// a PC), like it, or report it (hidden after REPORTS_HIDE PCs did). "Works" counts the PCs whose numbers came in
// through it in the last day, so one a game update broke sinks by itself.

export const MOST_STATS = 24, MOST_HIDDEN = 64, MOST_PATH = 300, MOST_NAME = 32;
export const MOST_TITLE = 60, MOST_NOTE = 200, MOST_GAME = 60, MOST_DATA = 12_000;
export const KINDS = ['number', 'currency', 'progress', 'text'];
/** A maker's name: 2 to 20 letters, digits, spaces, dots, dashes, underscores, starting with a letter or digit. */
export const AUTHOR = /^[\p{L}\p{N}][\p{L}\p{N} ._-]{1,19}$/u;
export const REPORTS_HIDE = 3, SHARES_PER_DAY = 10, LISTED = 50, GAMES_LISTED = 24;
const DAY = 86_400_000;

// Words a title, note, name or stat may not hold, whole (English and Vietnamese).
const BAD = ['fuck', 'fucking', 'shit', 'bitch', 'cunt', 'nigger', 'nigga', 'faggot', 'retard', 'whore', 'slut', 'porn',
  'dick', 'pussy', 'địt', 'đụ', 'lồn', 'buồi', 'cặc', 'đéo', 'đĩ', 'óc chó', 'vcl', 'vkl', 'clm', 'đm', 'dm', 'dmm', 'đmm'];
const plainOf = t => ` ${t.normalize('NFC').toLowerCase().replace(/[^\p{L}\p{N}]+/gu, ' ').trim()} `;
export const clean = t => { const p = plainOf(t); return !BAD.some(w => p.includes(` ${w} `)); };

const text = v => (typeof v === 'string' ? v.normalize('NFC').replace(/\s+/g, ' ').trim() : '');
const pathOk = p => typeof p === 'string' && p.startsWith('Player/') && p.length <= MOST_PATH && !/[\n\r]/.test(p);
const len = s => [...s].length;

/** The setup itself, checked (the collector checks it again): { placeId, stats: [{ path, name, kind? }], hide, auto } or null. */
export function readData(d, place) {
  if (!d || typeof d !== 'object' || d.placeId !== place || !Array.isArray(d.stats) || d.stats.length > MOST_STATS)
    return null;
  const hide = Array.isArray(d.hide) ? d.hide : [];
  if (hide.length > MOST_HIDDEN || !hide.every(pathOk))
    return null;
  const stats = [];
  for (const s of d.stats) {
    const name = text(s?.name);
    if (!pathOk(s?.path) || !name || len(name) > MOST_NAME || !clean(name) || (s.kind != null && !KINDS.includes(s.kind)))
      return null;
    stats.push(s.kind ? { path: s.path, name, kind: s.kind } : { path: s.path, name });
  }
  if (!stats.length && !hide.length)
    return null;
  const out = { placeId: place, stats, hide: [...new Set(hide)], auto: d.auto !== false };
  return JSON.stringify(out).length <= MOST_DATA ? out : null;
}

export const pcOf = b => (typeof b?.pc === 'string' && /^[0-9a-f]{32}$/.test(b.pc.toLowerCase()) ? b.pc.toLowerCase() : null);

/** A share from an app, checked: { pc, place, game, title, note, author, data }, or { error }. */
export function readShare(b) {
  const pc = pcOf(b);
  const place = Number.isSafeInteger(b?.place) && b.place > 0 ? b.place : 0;
  const title = text(b?.title), note = text(b?.note), game = text(b?.game), author = text(b?.author);
  if (!pc || !place)
    return { error: 'bad' };
  if (!title || len(title) > MOST_TITLE || len(note) > MOST_NOTE || len(game) > MOST_GAME)
    return { error: 'length' };
  if (!AUTHOR.test(author))
    return { error: 'author' };
  if (![title, note, author].every(clean))
    return { error: 'words' };
  const data = readData(b?.data, place);
  if (!data)
    return { error: 'data' };
  return { pc, place, game: game || null, title, note: note || null, author, data };
}

/** The tables (in the bot's object). */
export function makeTables(sql) {
  sql.exec(`CREATE TABLE IF NOT EXISTS setups (id INTEGER PRIMARY KEY AUTOINCREMENT, pc TEXT NOT NULL, place INTEGER NOT NULL,
    game TEXT, title TEXT NOT NULL, note TEXT, author TEXT NOT NULL, data TEXT NOT NULL, at INTEGER NOT NULL, made INTEGER NOT NULL,
    taken INTEGER NOT NULL DEFAULT 0, likes INTEGER NOT NULL DEFAULT 0, dislikes INTEGER NOT NULL DEFAULT 0,
    reports INTEGER NOT NULL DEFAULT 0, UNIQUE (pc, place))`);
  // (A table made before dislikes.)
  if (![...sql.exec('PRAGMA table_info(setups)')].some(c => c.name === 'dislikes'))
    sql.exec('ALTER TABLE setups ADD COLUMN dislikes INTEGER NOT NULL DEFAULT 0');
  sql.exec('CREATE INDEX IF NOT EXISTS setups_place ON setups (place)');
  // What each PC did to each (once): took it, liked or disliked it, reported it; when numbers last came in through it.
  sql.exec(`CREATE TABLE IF NOT EXISTS setup_marks (setup INTEGER NOT NULL, pc TEXT NOT NULL, kind TEXT NOT NULL, at INTEGER NOT NULL,
    PRIMARY KEY (setup, pc, kind))`);
}

const shown = (r, pc) => ({
  id: r.id, place: r.place, game: r.game, title: r.title, note: r.note, author: r.author, at: r.at,
  stats: JSON.parse(r.data).stats.map(s => s.name), taken: r.taken, likes: r.likes, dislikes: r.dislikes ?? 0,
  works: r.works ?? 0, liked: r.vote === 'like', disliked: r.vote === 'dislike', mine: pc != null && r.pc === pc,
});

const WITH_MARKS = `SELECT s.*, (SELECT COUNT(*) FROM setup_marks m WHERE m.setup = s.id AND m.kind = 'works' AND m.at >= ?) AS works,
  (SELECT m.kind FROM setup_marks m WHERE m.setup = s.id AND m.kind IN ('like', 'dislike') AND m.pc = ?) AS vote FROM setups s`;

/** The setups for a game (place), or of all games: working in the last day first, then likes less dislikes, then taken (or newest). */
export function list(sql, { place, pc, sort }, now = Date.now()) {
  const order = sort === 'new' ? 's.at DESC' : 'works DESC, s.likes - s.dislikes DESC, s.taken DESC, s.at DESC';
  const args = [now - DAY, pc ?? '', REPORTS_HIDE, ...(place ? [place] : []), LISTED];
  return [...sql.exec(`${WITH_MARKS} WHERE s.reports < ? ${place ? 'AND s.place = ?' : ''} ORDER BY ${order} LIMIT ?`, ...args)]
    .map(r => shown(r, pc));
}

/** One setup whole, to use. */
export function one(sql, id, pc, now = Date.now()) {
  const r = [...sql.exec(`${WITH_MARKS} WHERE s.id = ? AND s.reports < ?`, now - DAY, pc ?? '', id, REPORTS_HIDE)][0];
  return r ? { ...shown(r, pc), data: JSON.parse(r.data) } : null;
}

/** The games with setups or tracked now, most tracked first (tracking: place → PCs tracking it now). */
export function games(sql, tracking) {
  const by = new Map([...sql.exec('SELECT place, MAX(game) AS game, COUNT(*) AS n FROM setups WHERE reports < ? GROUP BY place', REPORTS_HIDE)]
    .map(r => [r.place, { place: r.place, game: r.game, setups: r.n, tracking: 0 }]));
  for (const [place, n] of tracking) {
    const g = by.get(place) ?? { place, game: null, setups: 0, tracking: 0 };
    g.tracking = n;
    by.set(place, g);
  }
  return [...by.values()].sort((a, b) => b.tracking - a.tracking || b.setups - a.setups || a.place - b.place).slice(0, GAMES_LISTED);
}

/** Shares this PC's setup for the game, or replaces the one it shared before (its likes and takes stay). */
export function share(sql, s, now = Date.now()) {
  const today = [...sql.exec('SELECT COUNT(*) AS n FROM setups WHERE pc = ? AND at >= ?', s.pc, now - DAY)][0].n;
  if (today >= SHARES_PER_DAY)
    return { error: 'many' };
  const was = [...sql.exec('SELECT id FROM setups WHERE pc = ? AND place = ?', s.pc, s.place)][0];
  const data = JSON.stringify(s.data);
  if (was) {
    sql.exec('UPDATE setups SET game = ?, title = ?, note = ?, author = ?, data = ?, at = ? WHERE id = ?', s.game, s.title, s.note, s.author, data, now, was.id);
    return { id: was.id };
  }
  sql.exec('INSERT INTO setups (pc, place, game, title, note, author, data, at, made) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)',
    s.pc, s.place, s.game, s.title, s.note, s.author, data, now, now);
  return { id: [...sql.exec('SELECT last_insert_rowid() AS id')][0].id };
}

const COLUMN = { take: 'taken', like: 'likes', dislike: 'dislikes', report: 'reports' };

/** take | like | unlike | dislike | undislike | report | works | remove, by a PC. A like takes back the PC's dislike, and
 * the other way round. */
export function mark(sql, id, pc, what, now = Date.now()) {
  const s = [...sql.exec('SELECT id, pc FROM setups WHERE id = ?', id)][0];
  if (!s)
    return { error: 'gone' };
  if (what === 'remove') {
    if (s.pc !== pc)
      return { error: 'not yours' };
    sql.exec('DELETE FROM setups WHERE id = ?', id);
    sql.exec('DELETE FROM setup_marks WHERE setup = ?', id);
    return {};
  }
  const takeBack = kind => {
    if ([...sql.exec('SELECT 1 FROM setup_marks WHERE setup = ? AND pc = ? AND kind = ?', id, pc, kind)].length) {
      sql.exec('DELETE FROM setup_marks WHERE setup = ? AND pc = ? AND kind = ?', id, pc, kind);
      sql.exec(`UPDATE setups SET ${COLUMN[kind]} = MAX(${COLUMN[kind]} - 1, 0) WHERE id = ?`, id);
    }
  };
  if (what === 'unlike' || what === 'undislike') {
    takeBack(what.slice(2));
    return {};
  }
  if (!['take', 'like', 'dislike', 'report', 'works'].includes(what) || (what === 'report' && s.pc === pc))
    return { error: 'bad' };
  if (what === 'like' || what === 'dislike')
    takeBack(what === 'like' ? 'dislike' : 'like');
  const had = [...sql.exec('SELECT 1 FROM setup_marks WHERE setup = ? AND pc = ? AND kind = ?', id, pc, what)].length > 0;
  sql.exec(`INSERT INTO setup_marks (setup, pc, kind, at) VALUES (?, ?, ?, ?)
    ON CONFLICT (setup, pc, kind) DO UPDATE SET at = excluded.at`, id, pc, what, now);
  if (!had && COLUMN[what])
    sql.exec(`UPDATE setups SET ${COLUMN[what]} = ${COLUMN[what]} + 1 WHERE id = ?`, id);
  return {};
}
