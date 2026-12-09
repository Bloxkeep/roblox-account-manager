// How many people have Bloxkeep open right now. While open, the app beats POST /online/ping every minute (further apart
// when many have it open) with an id made from that PC (scrambled so it leads back to nothing, the same after a
// reinstall), its version and language, and says goodbye as it closes. Online = a beat within 1.5 gaps and a minute;
// the id is forgotten once they aren't. No IP address and no history of who was online when: only each day's peak, and
// how many different PCs had it open (ids scrambled with a key made for that day; the list and the key go with the day).
// Seen with /online (worker.js), its dashboard (dashboardPage), and as a count in the bot's status (texts.js presenceLines).

/** How often the app says it's open while few have it open (the app does what each answer says: changed here alone). */
export const BEAT_SECONDS = 60;
// Beats a day the bot takes at most: with more online they come further apart (beatEvery), so they and the bot's own work
// stay within Cloudflare's free plan (100,000 requests, and as many rows written, a day for the whole account). Past that,
// the bot itself would stop answering (slash commands, the app's Discord button) until the next day.
export const BEAT_BUDGET = 40_000;
/** The longest the app is told to wait between beats (about 10,000 online); it never waits longer, whatever it's told. */
export const MAX_BEAT_SECONDS = 6 * 3600;
/** Online until one and a half gaps and a minute after a beat: one that comes late, or once tried again, still counts. */
export const GRACE = 1.5;
export const GRACE_SLACK_SECONDS = 60;

/** Seconds between beats with this many online: a minute up to about 27 online, then further apart. */
export const beatEvery = (online, budget = BEAT_BUDGET) => Math.min(MAX_BEAT_SECONDS, Math.max(BEAT_SECONDS, Math.ceil(online * 86_400 / budget)));
/** Days run on Vietnam's time (UTC+7, no summer time), the developer's. */
const DAY_OFFSET = 7 * 3600_000;
export const DAYS_SHOWN = 30;

export const dayOf = ms => new Date(ms + DAY_OFFSET).toISOString().slice(0, 10);

/** An id scrambled with the day's key (HMAC-SHA-256, 32 hex digits): the same all day, nothing to go back from. */
export async function scramble(key, id) {
  const k = await crypto.subtle.importKey('raw', new TextEncoder().encode(key), { name: 'HMAC', hash: 'SHA-256' }, false, ['sign']);
  const mac = new Uint8Array(await crypto.subtle.sign('HMAC', k, new TextEncoder().encode(id)));
  return [...mac.slice(0, 16)].map(b => b.toString(16).padStart(2, '0')).join('');
}

/** How long a PC has had Bloxkeep, as the app says it (its data folder's age): a day, a week, longer. */
export const AGES = ['new', 'week', 'old'];
/** The app's languages (ui-gpui/src/lang.rs ALL), each named in its own words on the dashboard; anything else counts as English. */
export const LANGS = { en: 'English', vi: 'Tiếng Việt', es: 'Español', pt: 'Português (Brasil)', id: 'Bahasa Indonesia', fr: 'Français',
  de: 'Deutsch', ru: 'Русский', ja: '日本語', ko: '한국어', tr: 'Türkçe', pl: 'Polski', th: 'ไทย', lo: 'ລາວ', fil: 'Filipino', ms: 'Bahasa Melayu' };
/** How long they'd had it, in the developers' /online lines. */
const AGE_WORDS = { new: 'had it a day', week: 'a week', old: 'longer' };
/** Why someone removed Bloxkeep, as its uninstaller's buttons say it: after "It didn't work", what didn't (signin,
 * launch, antivirus; "Something else" there, or an uninstaller before 1.0.18, says broken). */
export const WHY = ['broken', 'signin', 'launch', 'antivirus', 'unneeded', 'hard', 'other'];

// What a beat may also say of the PC's play (Settings › Privacy, with the online count; app 1.0.19 on): the games its
// accounts are in now (Roblox universes), how many of its accounts are running, its accounts dropped out since the last
// beat and why, and, only if it joined the alts board, its name there. Never an account. Kept in memory alone: what's
// shown is the sums ("Playing now", the radar, the board), none of it written down.
/** Why an account dropped out, for the radar: kicked by the game, connection lost, server shut down, couldn't join. */
export const DROPS = ['kick', 'lost', 'shutdown', 'join'];
/** A name on the alts board: 2 to 20 letters, digits, spaces, dots, dashes, underscores, starting with a letter or digit. */
export const BOARD_NAME = /^[\p{L}\p{N}][\p{L}\p{N} ._-]{1,19}$/u;
export const GAMES_MAX = 20, DROPS_MAX = 20, ALTS_MAX = 500;
/** A game shows with at least this many PCs on it, a radar line with this many PCs dropped there the same way (fewer
 * would point at someone); the radar looks this far back. */
export const GAME_MIN = 3, RADAR_MIN = 3, RADAR_MINUTES = 15;
/** A game shows as tracked with at least this many PCs tracking it. */
export const TRACK_MIN = 2;
export const GAMES_SHOWN = 12, BOARD_SHOWN = 10;
/** The theme the app is in (app 1.0.21 on), for "Popular" in its theme picker: one of Bloxkeep's own by id; a custom
 * theme or "follow Windows" isn't sent. Shown with at least THEME_MIN PCs in it, the THEMES_SHOWN most used. */
export const THEME_ID = /^[a-z][a-z0-9-]{0,39}$/;
export const THEME_MIN = 2, THEMES_SHOWN = 8;

const ids = (list, max) => Array.isArray(list)
  ? [...new Set(list.filter(n => Number.isSafeInteger(n) && n > 0))].slice(0, max) : [];

// Where the app's own updating stands (app 1.1.5 on), so an old version on the board says whether it stays by choice
// or is stuck: up to date by its last check, checking or downloading, downloaded and waiting for a quiet moment (and
// what holds it), automatic updates off, GitHub's hourly limit for its network used up, offline, another check or
// download error, an install that failed (tried again a day later), or a copy that can't update itself.
export const UPDATES = ['current', 'getting', 'waiting', 'off', 'limit', 'offline', 'error', 'failed', 'none'];
/** What holds a downloaded update: Bloxkeep in use, Roblox opening or rejoining (a restart, a macro, a schedule due),
 * something in the app under way, another Bloxkeep window open, the installer. */
export const HELD = ['inuse', 'roblox', 'app', 'window', 'installer'];
/** The words for each, in /online. */
export const UPDATE_WORDS = { current: 'says up to date', getting: 'checking', waiting: 'waiting', off: 'updates off', limit: 'GitHub limit',
  offline: 'offline', error: 'check failed', failed: 'install failed', none: "can't update", 'waiting-inuse': 'waits: in use',
  'waiting-roblox': 'waits: Roblox busy', 'waiting-app': 'waits: app busy', 'waiting-window': 'waits: other window', 'waiting-installer': 'waits: installer' };

/** A version as the app (or its uninstaller) says it: 1.0.23 or 1.0.23-alpha.4. */
const versionOf = v => typeof v === 'string' && /^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/.test(v) && v.length <= 30 ? v : null;

/** What the app sent, checked: { id, app, lang, first, age, games, alts, drops, name, theme, update, held } or { id, gone: true, removed,
 * why, age, app }; null for anything else. first: a new install's first beat; removed: its uninstaller saying so, with
 * how long the PC had Bloxkeep and the version removed (uninstallers from 1.0.23 on; null before). */
export function readBeat(body) {
  const id = typeof body?.id === 'string' ? body.id.toLowerCase() : '';
  if (!/^[0-9a-f]{32}$/.test(id))
    return null;
  if (body.gone === true) {
    const removed = body.removed === true;
    return { id, gone: true, removed, why: removed && WHY.includes(body.why) ? body.why : null,
      age: removed && AGES.includes(body.age) ? body.age : null, app: removed ? versionOf(body.app) : null };
  }
  const app = versionOf(body.app);
  if (!app)
    return null;
  const name = typeof body.board === 'string' ? body.board.normalize('NFC').replace(/\s+/g, ' ').trim() : '';
  return {
    id, app, lang: Object.hasOwn(LANGS, body.language) ? body.language : 'en', first: body.first === true, age: AGES.includes(body.age) ? body.age : null,
    games: ids(body.games, GAMES_MAX),
    alts: Number.isSafeInteger(body.alts) ? Math.min(Math.max(body.alts, 0), ALTS_MAX) : 0,
    drops: (Array.isArray(body.drops) ? body.drops : []).filter(d => Number.isSafeInteger(d?.game) && d.game > 0 && DROPS.includes(d.why))
      .slice(0, DROPS_MAX).map(d => ({ game: d.game, why: d.why })),
    name: BOARD_NAME.test(name) ? name : null,
    theme: typeof body.theme === 'string' && THEME_ID.test(body.theme) && body.theme !== 'custom' && body.theme !== 'system' ? body.theme : null,
    update: UPDATES.includes(body.update) ? body.update : null,
    held: body.update === 'waiting' && HELD.includes(body.held) ? body.held : null,
    // Watch remotely on (its private link is up): counted; the link itself is never sent.
    watching: body.watching === true,
    // The games (Roblox places) whose numbers Game stats is taking in now (app 1.1.11 on): counted, for its Community.
    tracking: ids(body.tracking, GAMES_MAX),
  };
}

const newer = (a, b) => String(a).localeCompare(String(b), 'en', { numeric: true }) > 0;

/**
 * Online now by version, most first, each with where its updating stands: [{ name, n, why: [{ state, n }] }]. The newest
 * regular version online saying it's up to date is as it should be (not listed); checking says nothing yet (never
 * listed). An older one "up to date" found no newer release. here: id → { app, update, held }.
 */
export function versionsOf(here) {
  const by = new Map();
  for (const h of here.values()) {
    const v = by.get(h.app) ?? { name: h.app, n: 0, states: new Map() };
    v.n++;
    const state = h.update ? (h.held ? `${h.update}-${h.held}` : h.update) : null;
    if (state)
      v.states.set(state, (v.states.get(state) ?? 0) + 1);
    by.set(h.app, v);
  }
  const top = [...by.keys()].filter(v => v && !String(v).includes('-')).reduce((a, v) => (a == null || newer(v, a) ? v : a), null);
  return [...by.values()].sort((a, b) => b.n - a.n || String(a.name).localeCompare(String(b.name), 'en', { numeric: true }))
    .map(v => ({ name: v.name, n: v.n, why: [...v.states].filter(([s]) => s !== 'getting' && !(s === 'current' && v.name === top))
      .sort((a, b) => b[1] - a[1]).map(([state, n]) => ({ state, n })) }));
}

/**
 * What the apps are told back with each beat, and /online shows: the games Bloxkeep's users play now (with at least
 * GAME_MIN PCs on each), the radar (a game where RADAR_MIN PCs or more dropped out the same way in the last
 * RADAR_MINUTES), the PCs running the most accounts that joined the board, how many accounts run in all, and the themes
 * the apps are in (with at least THEME_MIN PCs in each, most first). here: id → { games, alts, name, theme }; drops: [{ id, game, why, at }]; names: universe → { name, place }.
 */
export function communityOf(here, drops, names, now, min = {}) {
  const gameMin = min.game ?? GAME_MIN, radarMin = min.radar ?? RADAR_MIN;
  const named = u => ({ game: u, name: names.get(u)?.name ?? null, place: names.get(u)?.place ?? null });
  const playing = new Map(), inTheme = new Map();
  let alts = 0;
  for (const h of here.values()) {
    alts += h.alts ?? 0;
    if (h.theme)
      inTheme.set(h.theme, (inTheme.get(h.theme) ?? 0) + 1);
    for (const u of h.games ?? [])
      playing.set(u, (playing.get(u) ?? 0) + 1);
  }
  const games = [...playing].filter(([, n]) => n >= gameMin).sort((a, b) => b[1] - a[1] || a[0] - b[0]).slice(0, GAMES_SHOWN)
    .map(([u, n]) => ({ ...named(u), pcs: n }));
  const since = now - RADAR_MINUTES * 60_000, hit = new Map();
  for (const d of drops)
    if (d.at >= since)
      hit.set(`${d.game}|${d.why}`, (hit.get(`${d.game}|${d.why}`) ?? new Set()).add(d.id));
  const radar = [...hit].filter(([, pcs]) => pcs.size >= radarMin).sort((a, b) => b[1].size - a[1].size)
    .map(([k, pcs]) => { const [u, why] = k.split('|'); return { ...named(Number(u)), why, pcs: pcs.size, minutes: RADAR_MINUTES }; });
  const board = [...here].filter(([, h]) => h.name && h.alts > 0).sort((a, b) => b[1].alts - a[1].alts || (a[1].since ?? 0) - (b[1].since ?? 0));
  const themes = [...inTheme].filter(([, n]) => n >= (min.theme ?? THEME_MIN)).sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1))
    .slice(0, THEMES_SHOWN).map(([id, n]) => ({ id, pcs: n }));
  const tracked = new Map();
  for (const h of here.values())
    for (const p of h.tracking ?? [])
      tracked.set(p, (tracked.get(p) ?? 0) + 1);
  const tracking = [...tracked].filter(([, n]) => n >= (min.track ?? TRACK_MIN));
  return { pcs: here.size, alts, games, radar, themes, tracking, board: board.slice(0, BOARD_SHOWN).map(([, h]) => ({ name: h.name, alts: h.alts })), ranked: board.map(([id]) => id) };
}

/** The dashboard's key, made from the bot's token: only the link /online gives opens it, and a new token changes it. */
export async function dashboardKey(token) {
  if (!token)
    return null;
  const key = await crypto.subtle.importKey('raw', new TextEncoder().encode(token), { name: 'HMAC', hash: 'SHA-256' }, false, ['sign']);
  const mac = new Uint8Array(await crypto.subtle.sign('HMAC', key, new TextEncoder().encode('bloxkeep-online')));
  return btoa(String.fromCharCode(...mac.slice(0, 18))).replace(/\+/g, '-').replace(/\//g, '_');
}

const WEEKDAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const WHY_WORDS = { broken: "didn't work", signin: "couldn't sign in", launch: "Roblox didn't open", antivirus: 'antivirus', unneeded: 'not needed', hard: 'too hard', other: 'other' };

// The last 7 days as a bar chart drawn by QuickChart (quickchart.io, Chart.js) from those numbers alone: each day's peak
// (darker bars) and its people (different PCs, brighter), each number over its bar, on Discord's dark grey.
export function weekChart(days, today) {
  const week = days.slice(-7);
  const label = d => (d.day === today ? 'Today' : `${WEEKDAYS[new Date(`${d.day}T00:00:00Z`).getUTCDay()]} ${Number(d.day.slice(8))}`);
  const chart = {
    type: 'bar',
    data: {
      labels: week.map(label),
      datasets: [
        { label: 'Most at once', data: week.map(d => d.peak), backgroundColor: '#3f6f52', borderRadius: 6, barPercentage: 0.8 },
        // A day from before people were counted has no bar.
        { label: 'People that day', data: week.map(d => d.people), backgroundColor: '#23a55a', borderRadius: 6, barPercentage: 0.8 },
      ],
    },
    options: {
      layout: { padding: { top: 26, left: 8, right: 8, bottom: 4 } },
      plugins: {
        legend: { display: true, position: 'bottom', labels: { color: '#b5bac1', boxWidth: 12, font: { size: 12 } } },
        datalabels: { anchor: 'end', align: 'end', color: '#f2f3f5', font: { size: 12, weight: 'bold' } },
      },
      scales: { x: { grid: { display: false }, border: { display: false }, ticks: { color: '#949ba4', font: { size: 12 } } }, y: { display: false, beginAtZero: true } },
    },
  };
  return `https://quickchart.io/chart?v=4&w=640&h=240&devicePixelRatio=2&bkg=${encodeURIComponent('#2b2d31')}&c=${encodeURIComponent(JSON.stringify(chart))}`;
}

const RADAR_WORDS = { kick: 'kicked by the game', lost: 'lost connection', shutdown: 'server shut down', join: "couldn't join" };
/** How many of each list /online shows. */
const LIST_SHOWN = 5;
/** /online's play, one block each: the games played most and the alts board as lists, a count in front of each line
 * (in a code span, so the board's names, which may end in a number, don't run into it), then the radar. */
export function communityBlocks(c) {
  if (!c?.pcs)
    return [];
  const game = g => clean(g.name ?? `game ${g.game}`);
  const blocks = [];
  if (c.games.length)
    blocks.push([`### Playing now`, ...c.games.slice(0, LIST_SHOWN).map(g => `\`${g.pcs}\` ${game(g)}`),
      `-# PCs on each game · **${c.alts}** ${c.alts === 1 ? 'account' : 'accounts'} running in all`].join('\n'));
  else
    blocks.push(`**${c.alts}** ${c.alts === 1 ? 'account' : 'accounts'} running now`);
  if (c.board.length)
    blocks.push([`### Most alts`, ...c.board.slice(0, LIST_SHOWN).map(b => `\`${b.alts}\` ${clean(b.name)}`)].join('\n'));
  if (c.radar.length)
    blocks.push([`### Radar`, ...c.radar.slice(0, 3).map(r => `${game(r)}: ${r.pcs} PCs ${RADAR_WORDS[r.why] ?? r.why} in the last ${r.minutes} min`)].join('\n'));
  return blocks;
}
/** Markdown in a name (a game's, a board name) shown as it is, not as formatting. */
const clean = s => s.replace(/[\\_*~`|>#-]/g, m => '\\' + m);

/** /online's card: online now with today's peak and the last 7 days as a chart, then what's played; for Bloxkeep's
 * developers (full) also, under a line, today's installs and removals, the versions in use, how far the bot reaches and
 * the dashboard link. */
export function onlineMessage(o, link, bot, full = true) {
  const time = at => `<t:${Math.floor(at / 1000)}:t>`;
  const text = content => ({ type: 10, content });
  const line = { type: 14, divider: true, spacing: 1 };
  const peak = o.today.peak ? `Peak today **${o.today.peak}** at ${time(o.today.at)} · **${o.today.people ?? 0}** ${o.today.people === 1 ? 'person' : 'people'} today`
    : 'Nobody yet today';
  const versions = o.apps.map(r => `${r.name} (**${r.n}**${r.why?.length ? `: ${r.why.map(w => `${UPDATE_WORDS[w.state] ?? w.state} ${w.n}`).join(', ')}` : ''})`).join(' · ');
  // Who stays: today's new installs and who removed it (and why), the people by how long they've had it.
  const t = o.today, ages = t.ages ?? {};
  const why = Object.entries(t.why ?? {}).filter(([k]) => k !== 'none').map(([k, n]) => `${WHY_WORDS[k] ?? k} ${n}`).join(', ');
  // Who removed it, as uninstallers from 1.0.23 on say: how long they'd had it, the version they had.
  const goneAges = AGES.filter(a => t.goneAges?.[a]).map(a => `${AGE_WORDS[a]} **${t.goneAges[a]}**`);
  const goneApps = Object.entries(t.goneApps ?? {}).sort((a, b) => b[1] - a[1]).map(([v, n]) => `${v} (**${n}**)`);
  const gone = [...goneAges, ...goneApps].join(' · ');
  const count = (n, one, many) => `**${n ?? '?'}** ${n === 1 ? one : many}`;
  const dev = full ? [
    `Today **${t.installs ?? 0}** new ${t.installs === 1 ? 'install' : 'installs'} · **${t.removed ?? 0}** removed${why ? ` (${why})` : ''}`,
    ...(gone ? [`Removed by: ${gone}`] : []),
    `Had it a day **${ages.new ?? 0}** · a week **${ages.week ?? 0}** · longer **${ages.old ?? 0}**`,
    ...(versions ? [`Versions ${versions}`] : []),
    `Watch remotely ${count(o.watching ?? 0, 'PC', 'PCs')} now · ${count(t.watchers ?? 0, 'PC', 'PCs')} today`,
    ...(bot ? [`Bot in ${count(bot.servers, 'server', 'servers')} · ${count(bot.installs, 'user install', 'user installs')} · ${count(bot.linked, 'PC linked', 'PCs linked')}`] : []),
    `-# Online: the app said it's open within ${o.forMinutes} minutes. People: different PCs that day.`,
  ].join('\n') : null;
  const play = communityBlocks(o.community);
  return {
    flags: 1 << 15,
    components: [{
      type: 17, accent_color: o.now ? 0x57F287 : 0x4E5058, components: [
        text(`## ${o.now} using Bloxkeep now\n${peak}`),
        // No chart of seven empty days.
        ...(o.days.slice(-7).some(d => d.peak)
          ? [{ type: 12, items: [{ media: { url: weekChart(o.days, o.today.day) }, description: "Each day's most at once and its people, the last 7 days" }] }] : []),
        ...(play.length ? [line, ...play.map(text)] : []),
        ...(dev ? [line, text(dev)] : []),
        ...(link ? [{ type: 1, components: [{ type: 2, style: 5, label: 'Dashboard', url: link }] }] : []),
      ],
    }],
  };
}

// The dashboard: online now, today's peak, the last 30 days' peaks, who is online by version and language. Reads
// /online.json with the same key every 30 seconds. English, or Vietnamese for a Vietnamese browser.
export function dashboardPage() {
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex">
<title>Bloxkeep online</title>
<style>
:root {
  color-scheme: light;
  --page: #f4f4f2; --surface: #fcfcfb; --line: #e3e2de; --grid: #ecebe7;
  --text: #0b0b0b; --text-2: #52514e; --muted: #7a7974; --series: #2a78d6; --tip: #0b0b0b; --tip-text: #f0efec;
}
@media (prefers-color-scheme: dark) {
  :root:not([data-theme="light"]) {
    color-scheme: dark;
    --page: #111110; --surface: #1a1a19; --line: #2e2d2b; --grid: #262624;
    --text: #f0efec; --text-2: #c3c2b7; --muted: #8f8e88; --series: #3987e5; --tip: #f0efec; --tip-text: #0b0b0b;
  }
}
:root[data-theme="dark"] {
  color-scheme: dark;
  --page: #111110; --surface: #1a1a19; --line: #2e2d2b; --grid: #262624;
  --text: #f0efec; --text-2: #c3c2b7; --muted: #8f8e88; --series: #3987e5; --tip: #f0efec; --tip-text: #0b0b0b;
}
* { box-sizing: border-box; }
body { margin: 0; background: var(--page); color: var(--text); font: 14px/1.45 "Segoe UI", system-ui, sans-serif; }
main { max-width: 880px; margin: 0 auto; padding: 24px 16px 40px; }
h1 { font-size: 15px; font-weight: 600; margin: 0 0 16px; color: var(--text-2); }
.tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: 12px; margin-bottom: 12px; }
.card { background: var(--surface); border: 1px solid var(--line); border-radius: 8px; padding: 16px; }
.label { color: var(--text-2); font-size: 13px; }
.big { font-size: 44px; font-weight: 600; line-height: 1.1; margin-top: 4px; font-variant-numeric: tabular-nums; }
.sub { color: var(--muted); font-size: 12px; margin-top: 2px; }
h2 { font-size: 13px; font-weight: 600; margin: 0 0 12px; color: var(--text-2); }
.chart { position: relative; height: 180px; margin-left: 28px; border-bottom: 1px solid var(--muted);
  display: flex; align-items: flex-end; gap: 2px; }
.gridline { position: absolute; left: 0; right: 0; border-top: 1px solid var(--grid); }
.tick { position: absolute; left: -28px; width: 22px; text-align: right; font-size: 11px; color: var(--muted); transform: translateY(-50%); }
.slot { flex: 1; height: 100%; display: flex; align-items: flex-end; justify-content: center; position: relative; }
.bars { display: flex; align-items: flex-end; justify-content: center; gap: 1px; width: 100%; height: 100%; }
.bar { width: 50%; max-width: 12px; background: var(--series); border-radius: 4px 4px 0 0; }
.bar.most { opacity: .45; }
.key { display: flex; gap: 14px; margin: 8px 0 0 28px; font-size: 12px; color: var(--muted); }
.key i { display: inline-block; width: 10px; height: 10px; border-radius: 2px; background: var(--series); margin-right: 5px; vertical-align: -1px; }
.key i.most { opacity: .45; }
.slot:hover .bar, .slot:focus .bar { opacity: .8; }
.slot:focus { outline: none; }
.xaxis { display: flex; justify-content: space-between; margin: 6px 0 0 28px; font-size: 11px; color: var(--muted); }
.tip { position: absolute; bottom: calc(100% + 6px); left: 50%; transform: translateX(-50%); background: var(--tip); color: var(--tip-text);
  font-size: 12px; padding: 4px 8px; border-radius: 6px; white-space: nowrap; pointer-events: none; display: none; z-index: 1; }
.slot:hover .tip, .slot:focus .tip { display: block; }
.slot:first-child .tip { left: 0; transform: none; }
.slot:last-child .tip { left: auto; right: 0; transform: none; }
.lists { display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); gap: 12px; margin-top: 12px; }
table { width: 100%; border-collapse: collapse; font-variant-numeric: tabular-nums; }
td { padding: 5px 0; border-top: 1px solid var(--grid); }
td:last-child { text-align: right; font-weight: 600; }
tr:first-child td { border-top: 0; }
.empty { color: var(--muted); }
.why { color: var(--text-2); font-size: 12px; margin-top: 2px; }
details { margin-top: 12px; color: var(--text-2); font-size: 13px; }
details table { margin-top: 8px; max-width: 320px; }
footer { color: var(--muted); font-size: 12px; margin-top: 16px; }
.error { color: var(--text-2); }
</style>
</head>
<body>
<main>
  <h1 id="title">Bloxkeep · online</h1>
  <div class="tiles">
    <div class="card"><div class="label" data-t="now">Online now</div><div class="big" id="now">–</div><div class="sub" id="nowSub"></div></div>
    <div class="card"><div class="label" data-t="peak">Peak today</div><div class="big" id="peak">–</div><div class="sub" id="peakSub"></div></div>
    <div class="card"><div class="label" data-t="people">People today</div><div class="big" id="people">–</div><div class="sub" data-t="peopleSub"></div></div>
  </div>
  <div class="tiles">
    <div class="card"><div class="label" data-t="installs">New installs today</div><div class="big" id="installs">–</div><div class="sub" data-t="installsSub"></div></div>
    <div class="card"><div class="label" data-t="ages">Today, they've had it</div><div class="big" id="ages">–</div><div class="sub" data-t="agesSub"></div></div>
    <div class="card"><div class="label" data-t="removed">Removed today</div><div class="big" id="removed">–</div><div class="sub" id="removedSub"></div></div>
  </div>
  <div class="card">
    <h2 data-t="days">Online, day by day</h2>
    <div class="chart" id="chart" role="img"></div>
    <div class="xaxis"><span id="from"></span><span id="to"></span></div>
    <div class="key"><span><i class="most"></i><span data-t="most">Most at once</span></span><span><i></i><span data-t="peopleDay">People that day</span></span></div>
    <details><summary data-t="table">As a table</summary><table id="dayTable"></table></details>
  </div>
  <div class="lists">
    <div class="card"><h2 data-t="byApp">Online now, by version</h2><table id="apps"></table></div>
    <div class="card"><h2 data-t="byLang">Online now, by language</h2><table id="langs"></table></div>
  </div>
  <footer id="foot"></footer>
</main>
<script>
const vi = (navigator.language || '').toLowerCase().startsWith('vi');
const T = vi ? {
  now: 'Đang online', peak: 'Cao nhất hôm nay', people: 'Người dùng hôm nay', peopleSub: 'Số máy khác nhau đã mở Bloxkeep', most: 'Cao nhất cùng lúc', peopleDay: 'Người dùng trong ngày', days: 'Số người online mỗi ngày', table: 'Xem dạng bảng', byApp: 'Đang online, theo phiên bản',
  installs: 'Cài mới hôm nay', installsSub: 'Máy mở Bloxkeep lần đầu', ages: 'Hôm nay, đã dùng', agesSub: '1 ngày / 1 tuần / lâu hơn', removed: 'Gỡ hôm nay',
  why: { broken: 'không dùng được', signin: 'không đăng nhập được', launch: 'Roblox không mở', antivirus: 'bị diệt virus chặn', unneeded: 'không cần nữa', hard: 'khó dùng', other: 'lý do khác', none: 'không nói' }, installsDay: 'Cài mới', removedDay: 'Gỡ',
  byLang: 'Đang online, theo ngôn ngữ', nobody: 'Chưa có ai', at: t => 'lúc ' + t, none: 'Chưa có ai trong hôm nay', day: 'Ngày',
  foot: m => 'Tính các app Bloxkeep đã báo đang mở trong ' + m + ' phút qua. Tự cập nhật mỗi 30 giây.', error: 'Không tải được số liệu. Thử lại sau ít phút.',
  langs: { ...${JSON.stringify(LANGS)}, vi: 'Tiếng Việt', en: 'Tiếng Anh' }, updated: t => 'Cập nhật lúc ' + t,
  upd: { current: 'báo đã mới nhất', waiting: 'đang chờ', off: 'tắt cập nhật', limit: 'GitHub chặn', offline: 'mất mạng', error: 'kiểm tra lỗi', failed: 'cài lỗi', none: 'không tự cập nhật được',
    'waiting-inuse': 'chờ: đang dùng', 'waiting-roblox': 'chờ: Roblox bận', 'waiting-app': 'chờ: app bận', 'waiting-window': 'chờ: cửa sổ khác', 'waiting-installer': 'chờ: trình cài' },
} : {
  now: 'Online now', peak: 'Peak today', people: 'People today', peopleSub: 'Different PCs that opened Bloxkeep', most: 'Most at once', peopleDay: 'People that day', days: 'Online, day by day', table: 'As a table', byApp: 'Online now, by version',
  installs: 'New installs today', installsSub: 'PCs that opened Bloxkeep for the first time', ages: "Today, they've had it", agesSub: 'a day / a week / longer', removed: 'Removed today',
  why: { broken: "didn't work", signin: "couldn't sign in", launch: "Roblox didn't open", antivirus: 'antivirus', unneeded: 'not needed', hard: 'too hard', other: 'other', none: 'no reason' }, installsDay: 'New installs', removedDay: 'Removed',
  byLang: 'Online now, by language', nobody: 'Nobody', at: t => 'at ' + t, none: 'Nobody today yet', day: 'Day',
  foot: m => "Counts the Bloxkeep apps that said they're open in the last " + m + ' minutes. Updates every 30 seconds.',
  error: "Couldn't load the numbers. Try again in a few minutes.", langs: { ...${JSON.stringify(LANGS)}, vi: 'Vietnamese', en: 'English' }, updated: t => 'Updated ' + t,
  upd: ${JSON.stringify(UPDATE_WORDS)},
};
if (vi) document.documentElement.lang = 'vi';
document.querySelectorAll('[data-t]').forEach(e => { e.textContent = T[e.dataset.t]; });
const $ = id => document.getElementById(id);
const clock = ms => new Date(ms).toLocaleTimeString(vi ? 'vi-VN' : 'en-GB', { hour: '2-digit', minute: '2-digit' });
const shortDay = d => new Date(d + 'T00:00:00Z').toLocaleDateString(vi ? 'vi-VN' : 'en-GB', { day: 'numeric', month: 'short', timeZone: 'UTC' });
const esc = s => String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
const rows = (list, name) => list.length ? list.map(r => '<tr><td>' + esc(name(r.name))
  + (r.why && r.why.length ? '<div class="why">' + esc(r.why.map(w => (T.upd[w.state] || w.state) + ' ' + w.n).join(' · ')) + '</div>' : '')
  + '</td><td>' + r.n + '</td></tr>').join('') : '<tr><td class="empty">' + T.nobody + '</td></tr>';
function draw(o) {
  $('now').textContent = o.now;
  $('nowSub').textContent = T.updated(clock(Date.parse(o.at)));
  $('peak').textContent = o.today.peak;
  $('peakSub').textContent = o.today.peak ? T.at(clock(o.today.at)) : T.none;
  $('people').textContent = o.today.people ?? 0;
  $('installs').textContent = o.today.installs ?? 0;
  const ages = o.today.ages || {};
  $('ages').textContent = (ages.new || 0) + ' / ' + (ages.week || 0) + ' / ' + (ages.old || 0);
  $('removed').textContent = o.today.removed ?? 0;
  $('removedSub').textContent = Object.entries(o.today.why || {}).map(([k, n]) => (T.why[k] || k) + ' ' + n).join(' · ');
  const max = Math.max(1, ...o.days.map(d => Math.max(d.peak, d.people ?? 0)));
  const step = max <= 5 ? 1 : Math.ceil(max / 4);
  const top = Math.ceil(max / step) * step;
  let html = '';
  for (let v = step; v <= top; v += step)
    html += '<div class="gridline" style="bottom:' + (v / top * 100) + '%"></div><div class="tick" style="bottom:' + (v / top * 100) + '%;transform:translateY(50%)">' + v + '</div>';
  html += '<div class="tick" style="bottom:0;transform:translateY(50%)">0</div>';
  html += o.days.map(d => '<div class="slot" tabindex="0"><div class="bars"><div class="bar most" style="height:' + (d.peak / top * 100) + '%"></div>'
    + '<div class="bar" style="height:' + ((d.people ?? 0) / top * 100) + '%"></div></div><div class="tip">'
    + shortDay(d.day) + ': ' + T.most + ' ' + d.peak + (d.peak ? ' (' + clock(d.at) + ')' : '') + ' · ' + T.peopleDay + ' ' + (d.people ?? '–') + '</div></div>').join('');
  $('chart').innerHTML = html;
  $('chart').setAttribute('aria-label', T.days);
  $('from').textContent = shortDay(o.days[0].day);
  $('to').textContent = shortDay(o.days[o.days.length - 1].day);
  $('dayTable').innerHTML = '<tr><td>' + T.day + '</td><td>' + T.most + '</td><td>' + T.peopleDay + '</td><td>' + T.installsDay + '</td><td>' + T.removedDay + '</td></tr>'
    + o.days.slice().reverse().map(d => '<tr><td>' + shortDay(d.day) + '</td><td>' + d.peak + '</td><td>' + (d.people ?? '–') + '</td><td>' + (d.installs ?? 0)
      + '</td><td>' + (d.removed ?? 0) + '</td></tr>').join('');
  $('apps').innerHTML = rows(o.apps, n => 'Bloxkeep ' + n);
  $('langs').innerHTML = rows(o.languages, n => T.langs[n] || n);
  $('foot').textContent = T.foot(o.forMinutes);
}
async function load() {
  try {
    const res = await fetch('online.json' + location.search, { cache: 'no-store' });
    if (!res.ok) throw new Error(res.status);
    draw(await res.json());
  } catch {
    $('foot').innerHTML = '<span class="error">' + T.error + '</span>';
  }
}
load();
setInterval(load, 30000);
</script>
</body>
</html>`;
}
