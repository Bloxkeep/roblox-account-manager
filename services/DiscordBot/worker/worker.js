// Bloxkeep's Discord bot, online around the clock (the green dot) without a server of its own: a Durable Object holds the
// bot's Gateway connection on Cloudflare's free plan. One object, awake all day, is about 11,000 of the 13,000 GB-s a day
// the plan includes. Heartbeats run on the object's alarm rather than a timer, so they survive Cloudflare restarting it;
// after a restart the next alarm, or the minute's cron at the latest, connects again and resumes the session. Every
// connect, close and restart is logged, and /status says how long the bot has been online, to prove it holds up.
//
// The same object reads the news every minute (sources.js): a Roblox build coming (from the Roblox watch, before release)
// or live, Roblox having problems or working again, a new public Bloxkeep version. Each is posted once to the channels
// servers chose with /notify (a Roblox update as a card, edited once Roblox's release notes are out), and every board
// (/board) is edited when what it shows changes. Slash commands come over
// HTTP (/interactions, signed by Discord), so they work even while the object reconnects; so do the Verify button and
// its form (/verify: a captcha drawn by captcha.js, solved in Discord, for a role). It also counts how many people have
// Bloxkeep open right now (online.js): the app says so to /online/ping while it's open.
import { wantPictures, workPictures, picturesStatus } from './itempics.js';
export { ItemPics } from './itempics.js';
import { sayPicks, picksStatus } from './statpicks.js';
export { StatPicks } from './statpicks.js';
import { DurableObject } from 'cloudflare:workers';
import { onceMore } from './calls.js';
import { CODE_LENGTH, captcha } from './captcha.js';
import { COMMANDS, api, inviteUrl, replyUrl, verify } from './discord.js';
import { DAYS_SHOWN, GRACE, GRACE_SLACK_SECONDS, RADAR_MINUTES, beatEvery, communityOf, scramble, dashboardKey, dashboardPage, dayOf, onlineMessage, readBeat } from './online.js';
import { ALL_ACCOUNTS_COMMANDS, ALLOW_FOR, APP_COMMANDS, ANSWER_WAIT, BOARD_FOR, BOARD_GAP, MAX_BOARDS, CODE_FOR, CODE_GRACE, COMMANDS_PER_MINUTE, MAX_CODES, MAX_MESSAGE, MAX_PCS, MAX_UNLINKED, MESSAGES_PER_MINUTE, PC_TEXT, REASKED_GAP, SHOTS_PER_MINUTE, TOKEN_FOR, WRONG_CODES, WRONG_WINDOW, choices, handleOf, makeCode, pcId, readAnswer, readCode, readHello, readIcons, CARD as LAYOUT } from './remote.js';
import { MAKE_AT_ONCE, MAX_EMOJIS, emojiName, keysIn, pictureOf, putEmojis } from './emojis.js';
import { CARDS_KEPT, MAX_FEED_SOCKETS, RAW_KEPT, cardsOf, gameId, isNotice, makeFeedChannel, rawLine, rawOf } from './feeds.js';
import { PRICES_EVERY, PRICES_RETRY, PRICE_SOURCES, readPrices } from './prices.js';
import { WIKI_EVERY, WIKI_ITEMS_MAX, WIKI_REQUESTS_PER_TICK, WIKI_RETRY, WIKI_SOURCES, POPULAR_GAMES, apiOf, readBatch } from './wiki.js';
import { TRAP_REASON, setupServer, trapCount, trapEmbed } from './setup.js';
import { errorChoices, errorMessage } from './errors.js';
import { FEATURES_EVERY, IDEAS_PER_DAY, PAID_PER_DAY, aiOf, ideaMessage, readFeatures, readIdea } from './ideas.js';
import { ASKS_PER_DAY, ASKS_PER_PERSON, ASK_GAP, BOOK_EVERY, FORGET_AFTER, MUTES_PER_DAY, GAPS_FOR, GAPS_KEPT, GIFS_PER_HOUR, HISTORY, MUTE_FOR, OUT_EVERY, REACT_MOODS, outMessage, spamLine, spamOf, HISTORY_FOR, POINTER_GAP, answer, answerMessage, embedTexts, findGif, nearestNotes, searchWeb, sectionsOf, WEB_PER_DAY, WEB_PER_PERSON, webQuery, gifMessage, emojiList, muteNotice, lineOf, nameOf, picturesOf, placeOf, placesOf, pointerMessage, questionOf, reactionOf, readBook, TOP_EVERY, topGames } from './asks.js';
import { newer, readInstallDownloads, readLatestTag, readNotes, readRelease, readStatus, readWatch, release } from './sources.js';
import {
  COUNT_CHANNEL, SITE, addressed, boardEmbed, buildMessage, captchaMessage, codeForm, countChannelName, downloadMessage, downloadsMessage, helpMessage, lang,
  multiEmbed, outageMessage, presenceLines, releaseMessage, replies, statusEmbed, verifyPanel, words,
} from './texts.js';

const GATEWAY = 'wss://gateway.discord.gg';
const QUERY = '/?v=10&encoding=json';
// Closes after which connecting again can't help (a wrong token, intents not allowed): the bot stops and says why.
const FATAL = { 4004: 'token refused', 4010: 'bad shard', 4011: 'sharding required', 4012: 'bad API version', 4013: 'bad intents', 4014: 'intents not allowed' };
// Closes that end the session: the next connection identifies again instead of resuming.
const SESSION_GONE = new Set([4007, 4009]);
const MAX_EVENTS = 2000;
const MAX_BACKOFF = 60_000;
// Bloxkeep's releases are looked at every two minutes (the others every minute): the apps learn of a new one from
// /latest, so they update within minutes of it.
const RELEASE_EVERY = 2 * 60_000;
// How many looks a new release waits for its notes to be readable before it is posted without them (an hour).
const RELEASE_TRIES = 6;
/** A release to post once more (its first post went out wrong); the tests set their own with REPOST_RELEASE. */
const REPOST_DEFAULT = 'v1.0.20';
// An outage counts once two looks in a row say so, and is over after two that say all is well (no posts for a blip).
const OUTAGE_LOOKS = 2;
// A Roblox update posted before Roblox's notes were out: they're looked for this often, for this long, and edited in.
const NOTES_EVERY = 10 * 60_000, NOTES_FOR = 14 * 24 * 3600_000;
// The community server's channel that shows how many have Bloxkeep open: renamed at most this often (Discord allows two
// renames of a channel in ten minutes), and looked for this often while there is none (made by hand, say).
const COUNT_EVERY = 6 * 60_000, COUNT_LOOK = 10 * 60_000;
// The bot's object, kept in eastern North America, next to Discord: slash commands come from Discord's servers there,
// and the posts go back to them. The first object ("bot") was made where the first look at /status came from (Asia),
// which put about 200 ms of ocean on every command; this one takes over its servers' choices and boards (migrate()).
const OBJECT = 'bot-na', OLD_OBJECT = 'bot', PLACE = 'enam';
// The worker's own address: the dashboard's link (/online) points here.
const PUBLIC_URL = 'https://bloxkeep-bot.bloxkeep-app.workers.dev';
// The custom status under the bot's name changes this often, through what's true right now (texts.js presenceLines).
const PRESENCE_EVERY = 20_000;
// What the bot hears from Discord: messages in servers, for the trap (who posted where) and the game feeds (what arrived
// in a feed channel: Message Content, a privileged intent, turned on in the Developer Portal). While Discord refuses
// Message Content (close 4014), the bot goes on without it (Gateway.intents). A session made with other intents is not
// resumed but identified again.
const MESSAGES = 1 << 9, MESSAGE_CONTENT = 1 << 15;
// A captcha is good for this long, and once: a wrong answer means a new picture. Pictures a person may ask for, per window.
const CAPTCHA_FOR = 5 * 60_000, CAPTCHAS_PER = 5, CAPTCHA_WINDOW = 10 * 60_000;
// The community server's invite (/discord) is asked Discord whether it still works at most this often.
const INVITE_RECHECK = 60_000;
// The README's downloads badge: the count is read at most every 10 minutes (the Roblox watch counts that often), and
// 5 minutes after it couldn't be.
const DOWNLOADS_EVERY = 10 * 60_000, DOWNLOADS_RETRY = 5 * 60_000;
// Who Bloxkeep's developers are (the application's owner, or its team's owner and admins) is asked Discord this often.
const DEVELOPERS_RECHECK = 10 * 60_000;
// Commands put in place without installs on people's own accounts are tried again with them this often.
const COMMANDS_RETRY = 60 * 60_000;

export class Gateway extends DurableObject {
  constructor(ctx, env) {
    super(ctx, env);
    this.ws = null;
    this.ready = false;
    this.acked = true;
    this.interval = 41_250;
    this.backoff = 0;
    this.connecting = null;
    ctx.blockConcurrencyWhile(async () => {
      ctx.storage.sql.exec('CREATE TABLE IF NOT EXISTS events (at INTEGER NOT NULL, kind TEXT NOT NULL, detail TEXT)');
      // Where each server wants its news, and which kinds; its language for the posts. A server may split the kinds
      // over several channels (Roblox's news in one, Bloxkeep's in another), each kind in one channel only.
      ctx.storage.sql.exec(`CREATE TABLE IF NOT EXISTS subs (guild TEXT NOT NULL, channel TEXT NOT NULL, role TEXT,
        roblox INTEGER NOT NULL, outages INTEGER NOT NULL, bloxkeep INTEGER NOT NULL, locale TEXT, PRIMARY KEY (guild, channel))`);
      // Made before that, with one channel per server: the same rows in the new shape.
      if ([...ctx.storage.sql.exec('PRAGMA table_info(subs)')].filter(c => c.pk).length === 1) {
        ctx.storage.sql.exec(`CREATE TABLE subs_new (guild TEXT NOT NULL, channel TEXT NOT NULL, role TEXT,
          roblox INTEGER NOT NULL, outages INTEGER NOT NULL, bloxkeep INTEGER NOT NULL, locale TEXT, PRIMARY KEY (guild, channel))`);
        ctx.storage.sql.exec('INSERT INTO subs_new SELECT guild, channel, role, roblox, outages, bloxkeep, locale FROM subs');
        ctx.storage.sql.exec('DROP TABLE subs');
        ctx.storage.sql.exec('ALTER TABLE subs_new RENAME TO subs');
      }
      // Each server's boards, one of each kind (status, downloads): the message edited in place, and a fingerprint of
      // what it shows now.
      ctx.storage.sql.exec(`CREATE TABLE IF NOT EXISTS boards (guild TEXT NOT NULL, kind TEXT NOT NULL DEFAULT 'status', channel TEXT NOT NULL,
        message TEXT NOT NULL, locale TEXT, shown TEXT, PRIMARY KEY (guild, kind))`);
      // Made before there were kinds, with one board per server: the same rows as status boards.
      if (![...ctx.storage.sql.exec('PRAGMA table_info(boards)')].some(c => c.name === 'kind')) {
        ctx.storage.sql.exec(`CREATE TABLE boards_new (guild TEXT NOT NULL, kind TEXT NOT NULL DEFAULT 'status', channel TEXT NOT NULL,
          message TEXT NOT NULL, locale TEXT, shown TEXT, PRIMARY KEY (guild, kind))`);
        ctx.storage.sql.exec("INSERT INTO boards_new (guild, kind, channel, message, locale, shown) SELECT guild, 'status', channel, message, locale, shown FROM boards");
        ctx.storage.sql.exec('DROP TABLE boards');
        ctx.storage.sql.exec('ALTER TABLE boards_new RENAME TO boards');
      }
      // Roblox updates posted before Roblox's notes were out, to edit them in: which release, which post, as it was made.
      ctx.storage.sql.exec(`CREATE TABLE IF NOT EXISTS waiting (release INTEGER NOT NULL, kind TEXT NOT NULL, build TEXT NOT NULL,
        channel TEXT NOT NULL, message TEXT NOT NULL, locale TEXT, role TEXT, at INTEGER NOT NULL)`);
      // Each server's trap channel (/setup): who posts there is banned, unless an owner or one of these roles.
      ctx.storage.sql.exec('CREATE TABLE IF NOT EXISTS traps (guild TEXT PRIMARY KEY, channel TEXT NOT NULL, exempt TEXT NOT NULL, owner TEXT, log TEXT)');
      this.traps = new Map([...ctx.storage.sql.exec('SELECT * FROM traps')].map(t => [t.guild, { ...t, exempt: JSON.parse(t.exempt) }]));
      // Each server's verification (/verify): the role whoever solves the captcha gets, and the button's message.
      ctx.storage.sql.exec('CREATE TABLE IF NOT EXISTS verify (guild TEXT PRIMARY KEY, channel TEXT NOT NULL, role TEXT NOT NULL, message TEXT)');
      // The captchas waiting for an answer, and when each person asked for theirs (kept in memory: after a restart,
      // pressing Verify again is all it takes).
      this.captchas = new Map();
      this.asked = new Map();
      // The Bloxkeep apps open now (online.js): each one's id, until when it counts as online (its next beat is due well
      // before), its version and language. Kept on disk only so that a restart doesn't make everyone vanish until their
      // next beat; a row goes once it's stale.
      ctx.storage.sql.exec('CREATE TABLE IF NOT EXISTS online (id TEXT PRIMARY KEY, until INTEGER NOT NULL, app TEXT NOT NULL, lang TEXT NOT NULL)');
      // The most online at once on each day (Vietnam time), and when.
      ctx.storage.sql.exec('CREATE TABLE IF NOT EXISTS peaks (day TEXT PRIMARY KEY, peak INTEGER NOT NULL, at INTEGER NOT NULL)');
      // How many different PCs had Bloxkeep open on each day (Vietnam time). The day's list holds each one's id scrambled
      // with that day's key (dayKey: random, made for the day), and the list and the key go once the day is over, so
      // nothing leads back to an id or links one day's list to another's: only each day's number stays.
      ctx.storage.sql.exec('CREATE TABLE IF NOT EXISTS seen (day TEXT NOT NULL, key TEXT NOT NULL, PRIMARY KEY (day, key))');
      ctx.storage.sql.exec('CREATE TABLE IF NOT EXISTS people (day TEXT PRIMARY KEY, n INTEGER NOT NULL)');
      // Who stays, counted the same way (numbers per day, nothing per PC): new installs (an app's first "open"), the
      // day's people by how long they've had Bloxkeep, and removals by reason (from the uninstaller).
      ctx.storage.sql.exec('CREATE TABLE IF NOT EXISTS installs (day TEXT PRIMARY KEY, n INTEGER NOT NULL)');
      // The PCs that had Watch remotely on that day, each once.
      ctx.storage.sql.exec('CREATE TABLE IF NOT EXISTS watchers (day TEXT PRIMARY KEY, n INTEGER NOT NULL)');
      ctx.storage.sql.exec('CREATE TABLE IF NOT EXISTS ages (day TEXT NOT NULL, age TEXT NOT NULL, n INTEGER NOT NULL, PRIMARY KEY (day, age))');
      ctx.storage.sql.exec('CREATE TABLE IF NOT EXISTS removals (day TEXT NOT NULL, why TEXT NOT NULL, n INTEGER NOT NULL, PRIMARY KEY (day, why))');
      // Removals by how long the PC had Bloxkeep (kind "age") and by the version removed ("app"), when the uninstaller says.
      ctx.storage.sql.exec(`CREATE TABLE IF NOT EXISTS removed_from (day TEXT NOT NULL, kind TEXT NOT NULL, value TEXT NOT NULL,
        n INTEGER NOT NULL, PRIMARY KEY (day, kind, value))`);
      // Bloxkeep on people's PCs, controlled from Discord (remote.js): each PC linked to one Discord account, and the
      // PC's name as its app last said it (to name it while it's offline).
      ctx.storage.sql.exec('CREATE TABLE IF NOT EXISTS pc_names (pc TEXT PRIMARY KEY, accounts TEXT NOT NULL, presets TEXT NOT NULL)');
      ctx.storage.sql.exec('CREATE TABLE IF NOT EXISTS links (pc TEXT PRIMARY KEY, user TEXT NOT NULL, label TEXT NOT NULL, at INTEGER NOT NULL)');
      // Live game stats cards (/pc stats live): a DM message the PC's numbers are edited into, until `until`.
      ctx.storage.sql.exec(`CREATE TABLE IF NOT EXISTS stat_boards (id TEXT PRIMARY KEY, pc TEXT NOT NULL, user TEXT NOT NULL, channel TEXT NOT NULL,
        message TEXT NOT NULL, game TEXT NOT NULL, until INTEGER NOT NULL)`);
      // The bot's own emojis made from pictures in /pc stats cards (emojis.js): a picture's KEY → the emoji, and when it
      // was last used (the least used lately go past MAX_EMOJIS).
      ctx.storage.sql.exec('CREATE TABLE IF NOT EXISTS app_emojis (key TEXT PRIMARY KEY, id TEXT NOT NULL, name TEXT NOT NULL, used INTEGER NOT NULL)');
      // Codes waiting to be typed (code → { pc, until }), commands waiting for their PC's answer (id → { pc, done }),
      // commands whose outcome may still be followed up (id → { pc, token, until }), each person's last commands and
      // screenshots, and the names Discord shows linked people by (for their app's Settings).
      this.codes = new Map();
      this.answers = new Map();
      this.tokens = new Map();
      this.sent = new Map();
      this.shots = new Map();
      this.names = new Map();
      this.boardEdits = new Map(); // live card id → when it was last edited
      this.boardLast = new Map(); // live card id → the card it last showed (its numbers stay when it stops)
      this.emojiMaking = new Map(); // a picture's KEY → its emoji being made
      // Their unique usernames (@name), what a PC asked to allow a link is told (remote.js handleOf).
      this.handles = new Map();
      // Links waiting for the PC to allow them (pc → { user, label, token, until, replacedAt }), each person's wrong
      // codes, each socket's last messages.
      this.asking = new Map();
      this.wrong = new Map();
      this.heard = new WeakMap();
      // An app's "ping" keeping its socket open is answered without waking anything.
      ctx.setWebSocketAutoResponse(new WebSocketRequestResponsePair('ping', 'pong'));
      this.dayKey = (await ctx.storage.get('dayKey')) ?? null; // { day, key }
      this.here = new Map([...ctx.storage.sql.exec('SELECT * FROM online')].map(r => [r.id, { until: r.until, app: r.app, lang: r.lang }]));
      // What the apps play (online.js communityOf): their drops of the last minutes in memory alone; the names of the
      // games (Roblox universes) kept, read from Roblox once each.
      this.drops = [];
      ctx.storage.sql.exec('CREATE TABLE IF NOT EXISTS universes (id INTEGER PRIMARY KEY, name TEXT, place INTEGER, at INTEGER NOT NULL)');
      this.universes = new Map([...ctx.storage.sql.exec('SELECT * FROM universes WHERE name IS NOT NULL')].map(r => [r.id, { name: r.name, place: r.place }]));
      this.universeAsked = new Map();
      // Game feeds (feeds.js): the hidden channels whose messages are kept, and the last RAW_KEPT of each, as they came.
      ctx.storage.sql.exec('CREATE TABLE IF NOT EXISTS feeds (channel TEXT PRIMARY KEY, guild TEXT NOT NULL, name TEXT NOT NULL, at INTEGER NOT NULL)');
      ctx.storage.sql.exec('CREATE TABLE IF NOT EXISTS feed_raw (channel TEXT NOT NULL, at INTEGER NOT NULL, data TEXT NOT NULL)');
      // A feed shown in the apps (/feed show): its game (and that game's place on Roblox) and what it is; its cards.
      for (const column of ['game TEXT', 'title TEXT', 'place INTEGER'])
        try {
          ctx.storage.sql.exec(`ALTER TABLE feeds ADD COLUMN ${column}`);
        } catch {} // there already
      ctx.storage.sql.exec(`CREATE TABLE IF NOT EXISTS feed_cards (channel TEXT NOT NULL, id TEXT NOT NULL, at INTEGER NOT NULL,
        data TEXT NOT NULL, PRIMARY KEY (channel, id))`);
      // The Wiki tab (wiki.js): each game's items as last read whole, and the read under way (swapped in once complete).
      for (const table of ['wiki_items', 'wiki_stage'])
        ctx.storage.sql.exec(`CREATE TABLE IF NOT EXISTS ${table} (game TEXT NOT NULL, id TEXT NOT NULL, cat TEXT NOT NULL, n INTEGER NOT NULL,
          data TEXT NOT NULL, PRIMARY KEY (game, id))`);
      this.feeds = new Set([...ctx.storage.sql.exec('SELECT channel FROM feeds')].map(r => r.channel));
      this.noContent = (await ctx.storage.get('noContent')) ?? false; // Discord refused Message Content: not asked for
      this.session = (await ctx.storage.get('session')) ?? null; // { id, url, seq }
      this.stopped = (await ctx.storage.get('stopped')) ?? null;
      this.retired = (await ctx.storage.get('retired')) ?? false; // handed over to the object that replaced it
      // A new instance: the first one, or Cloudflare restarted the object (the connection went with it). The time of the
      // old one's last heartbeat answer marks when it stopped being online.
      this.log('woke', String((await ctx.storage.get('lastBeat')) ?? ''));
      // Woken by anything (a deploy, a restart, a look at /status): connect in a moment rather than at the next cron.
      if (env.DISCORD_TOKEN && !this.stopped && !this.retired && (await ctx.storage.getAlarm()) == null)
        await ctx.storage.setAlarm(Date.now() + 1000);
    });
  }

  /** From the cron, every minute: connected, or connecting now. Stopped by a refused token, it starts over once the token is another. */
  async ensure(version) {
    // After a deploy the object goes on with the code it started with for as long as its connection is open (20 minutes
    // and more); the cron, already the new code, says which version that is, and an older object starts over on it.
    const mine = this.env.CF_VERSION?.id;
    if (version && mine && version !== mine) {
      this.ctx.abort('a newer version of the bot was deployed');
      return;
    }
    this.countHere(); // the apps that stopped saying they're open, forgotten
    if (!this.env.DISCORD_TOKEN || this.retired)
      return; // not set yet (the worker's settings): nothing to connect with
    if (this.stopped && this.stopped.token !== await tokenHash(this.env.DISCORD_TOKEN))
      await this.restart();
    if (this.stopped)
      return;
    if (!this.ws)
      await this.connect();
    else if ((await this.ctx.storage.getAlarm()) == null)
      await this.ctx.storage.setAlarm(Date.now() + this.interval);
    // No news posted before the old object handed over its servers' choices (it then posts nothing more).
    if (!await this.migrate())
      return;
    await this.registerCommands();
    await this.poll();
    await this.refreshPrices().catch(e => this.log('prices', String(e?.message ?? e).slice(0, 200)));
    await this.refreshWiki().catch(e => this.log('wiki', String(e?.message ?? e).slice(0, 200)));
    await this.dropGoneFeeds().catch(e => this.log('feed', String(e?.message ?? e).slice(0, 200)));
    await this.nameUniverses().catch(e => this.log('games', String(e?.message ?? e).slice(0, 200)));
  }

  // ───────────────────────────── moving ─────────────────────────────

  /**
   * Once: the old object's servers' choices, boards, news state and log copied here, and the old one told to stop (it
   * drops its connection and never connects again). Tried again every minute until the old one answers: just after a
   * deploy it may still run code from before this existed. True once done (or when there is nothing to take over).
   */
  async migrate() {
    if (await this.ctx.storage.get('migrated'))
      return true;
    const name = this.env.OLD_OBJECT_NAME ?? OLD_OBJECT;
    const oldId = name ? this.env.GATEWAY.idFromName(name) : null;
    if (oldId && !oldId.equals(this.ctx.id)) {
      let data;
      try {
        data = await this.env.GATEWAY.get(oldId).retire();
      } catch (e) {
        this.log('migrate failed', String(e?.message ?? e).slice(0, 200));
        return false;
      }
      const sql = this.ctx.storage.sql;
      // Choices made here meanwhile win over the old ones.
      for (const s of data.subs)
        sql.exec('INSERT OR IGNORE INTO subs (guild, channel, role, roblox, outages, bloxkeep, locale) VALUES (?, ?, ?, ?, ?, ?, ?)',
          s.guild, s.channel, s.role, s.roblox, s.outages, s.bloxkeep, s.locale);
      for (const b of data.boards)
        sql.exec('INSERT OR IGNORE INTO boards (guild, channel, message, locale, shown) VALUES (?, ?, ?, ?, ?)', b.guild, b.channel, b.message, b.locale, b.shown);
      for (const e of data.events)
        sql.exec('INSERT INTO events (at, kind, detail) VALUES (?, ?, ?)', e.at, e.kind, e.detail);
      if (data.snap && !(await this.ctx.storage.get('snap')))
        await this.ctx.storage.put('snap', data.snap);
      this.log('migrated', `${data.subs.length} subscriptions, ${data.boards.length} boards`);
    }
    await this.ctx.storage.put('migrated', true);
    return true;
  }

  /** The old object's side: everything it holds, handed over, and it stops for good. */
  async retire() {
    this.retired = true;
    await this.ctx.storage.put('retired', true);
    await this.ctx.storage.deleteAlarm();
    this.drop(1000);
    this.log('retired', 'handed over');
    const sql = this.ctx.storage.sql;
    return {
      subs: [...sql.exec('SELECT * FROM subs')],
      boards: [...sql.exec('SELECT * FROM boards')],
      events: [...sql.exec('SELECT at, kind, detail FROM events ORDER BY at, rowid')],
      snap: (await this.ctx.storage.get('snap')) ?? null,
    };
  }

  /**
   * Where the app's Discord button goes (/discord): an invite into Bloxkeep's community server that never expires, made
   * by the bot in the channel newcomers see (the /verify channel). Made again whenever it stops working (someone deleted
   * it, or Discord dropped it); while that can't be done, Bloxkeep's website.
   */
  async invite() {
    const guild = this.env.COMMUNITY_GUILD;
    if (!guild || !this.env.DISCORD_TOKEN)
      return SITE;
    const recheck = Number(this.env.INVITE_RECHECK_MS ?? INVITE_RECHECK);
    const kept = await this.ctx.storage.get('invite'); // { code, checked }
    if (kept && Date.now() - kept.checked < recheck)
      return `https://discord.gg/${kept.code}`;
    if (kept) {
      // Only "unknown invite" means it's gone; Discord being slow or busy doesn't.
      const check = await api(this.env, 'GET', `/invites/${kept.code}`);
      if (check.status !== 404) {
        if (check.ok)
          await this.ctx.storage.put('invite', { code: kept.code, checked: Date.now() });
        return `https://discord.gg/${kept.code}`;
      }
    }
    const channel = [...this.ctx.storage.sql.exec('SELECT channel FROM verify WHERE guild = ?', guild)][0]?.channel;
    if (!channel)
      return SITE;
    const res = await api(this.env, 'POST', `/channels/${channel}/invites`, { max_age: 0, max_uses: 0, unique: true },
      { 'X-Audit-Log-Reason': encodeURIComponent("The invite behind the Bloxkeep app's Discord button") });
    if (!res.ok) {
      this.log('invite failed', `HTTP ${res.status}`);
      return SITE;
    }
    const code = (await res.json()).code;
    await this.ctx.storage.put('invite', { code, checked: Date.now() });
    this.log('invite', kept ? `${kept.code} stopped working, made ${code}` : `made ${code}`);
    return `https://discord.gg/${code}`;
  }

  /**
   * The install files' downloads for the README's badge (null before the count was first read): the Roblox watch's
   * count (sources.js readInstallDownloads), read at most every 10 minutes. When it can't be read, the last count stays
   * rather than the badge going to "unknown".
   */
  async downloads() {
    const every = Number(this.env.DOWNLOADS_EVERY_MS ?? DOWNLOADS_EVERY);
    const kept = (await this.ctx.storage.get('downloads')) ?? { n: null, next: 0 };
    if (Date.now() < kept.next)
      return kept.n;
    try {
      kept.n = await readInstallDownloads(this.env);
      kept.next = Date.now() + every;
    } catch (e) {
      kept.next = Date.now() + Math.min(every, DOWNLOADS_RETRY);
      this.log('downloads', e.message);
    }
    await this.ctx.storage.put('downloads', kept);
    return kept.n;
  }

  // ───────────────────────────── prices ─────────────────────────────

  /** A feed channel no more: what it got is forgotten, and the apps lose its cards. */
  async forgetFeed(channel) {
    const sql = this.ctx.storage.sql;
    const shown = [...sql.exec('SELECT game FROM feeds WHERE channel = ?', channel)][0]?.game;
    sql.exec('DELETE FROM feeds WHERE channel = ?', channel);
    sql.exec('DELETE FROM feed_raw WHERE channel = ?', channel);
    sql.exec('DELETE FROM feed_cards WHERE channel = ?', channel);
    this.feeds.delete(channel);
    if (shown)
      this.toFeedSockets(await this.feedsNow());
  }

  /**
   * Feed channels deleted in Discord are forgotten (2026-11-06: Deepwoken's was deleted and stayed in the apps; /feed
   * remove can't pick a deleted channel). Looked at once an hour, and on /feed list.
   */
  async dropGoneFeeds(now = false) {
    if (!now && Date.now() - (this.feedsLookedAt ?? 0) < 3600_000)
      return;
    this.feedsLookedAt = Date.now();
    for (const channel of [...this.feeds]) {
      const res = await api(this.env, 'GET', `/channels/${channel}`);
      if (res.status === 404) {
        await this.forgetFeed(channel);
        this.log('feed', `gone ${channel}`);
      }
    }
  }

  /**
   * The games' price lists (prices.js), each read once a day (an hour after a failed read; now with /feed prices). The
   * apps ask for them in their Wiki tab (/wiki). A failed read keeps the last list. Returns what happened to each source.
   */
  async refreshPrices(force = false) {
    const every = Number(this.env.PRICES_EVERY_MS ?? PRICES_EVERY), done = [];
    for (const source of PRICE_SOURCES) {
      const key = `prices:${source.game}`, kept = (await this.ctx.storage.get(key)) ?? { at: 0, next: 0, items: [] };
      if (!force && Date.now() < kept.next)
        continue;
      try {
        const items = await readPrices(source, this.env.PRICES_API || source.api);
        const changed = JSON.stringify(items) !== JSON.stringify(kept.items);
        Object.assign(kept, { at: Date.now(), next: Date.now() + every, items, error: null });
        await this.ctx.storage.put(key, kept);
        this.log('prices', `${source.game}: ${items.length} items${changed ? '' : ', unchanged'}`);
        done.push({ source, n: items.length, changed });
      } catch (e) {
        kept.next = Date.now() + Math.min(every, PRICES_RETRY);
        kept.error = String(e?.message ?? e).slice(0, 200);
        await this.ctx.storage.put(key, kept);
        this.log('prices', `${source.game}: ${kept.error}`);
        done.push({ source, error: kept.error, n: kept.items.length });
      }
    }
    return done;
  }

  /** A list as the apps get it: where it's from, when it was read, its items (pictures through /prices/img). */
  pricesOf(source, kept) {
    const base = this.env.PUBLIC_URL || PUBLIC_URL;
    return {
      source: { name: source.name, url: source.site }, at: kept.at,
      items: kept.items.map(i => ({ ...i, img: i.img ? `${base}/prices/img?u=${encodeURIComponent(i.img)}` : null })),
    };
  }

  // ───────────────────────────── wiki ─────────────────────────────

  /**
   * The games' wikis (wiki.js), each read whole once a day, a few requests a minute (the cron's tick) so no tick does
   * much: pages go into wiki_stage and replace a game's items once all its categories came. A failed read drops the read
   * under way, keeps the last items and tries again in an hour.
   */
  async refreshWiki() {
    const sql = this.ctx.storage.sql, now = Date.now();
    const state = (await this.ctx.storage.get('wiki')) ?? { next: 0, at: {}, job: null, error: null };
    if (!state.job) {
      if (now < state.next)
        return;
      sql.exec('DELETE FROM wiki_stage');
      state.job = { s: 0, c: 0, cont: null };
    }
    const sources = WIKI_SOURCES, budget = Number(this.env.WIKI_REQUESTS ?? WIKI_REQUESTS_PER_TICK);
    try {
      for (let n = 0; n < budget && state.job; n++) {
        const job = state.job, source = sources[job.s], cat = source.cats[job.c];
        const { items, next } = await readBatch(source, cat, job.cont, this.env.WIKI_API || apiOf(source));
        let count = [...sql.exec('SELECT COUNT(*) AS n FROM wiki_stage WHERE game = ?', source.game)][0].n;
        for (const item of items)
          if (count < WIKI_ITEMS_MAX && sql.exec('INSERT OR IGNORE INTO wiki_stage VALUES (?, ?, ?, ?, ?)', source.game, item.id, item.cat, count,
            JSON.stringify(item)).rowsWritten)
            count++;
        if (next) {
          job.cont = next;
          continue;
        }
        job.cont = null;
        if (++job.c < source.cats.length)
          continue;
        // The game read whole: its items now.
        sql.exec('DELETE FROM wiki_items WHERE game = ?', source.game);
        sql.exec('INSERT INTO wiki_items SELECT * FROM wiki_stage WHERE game = ?', source.game);
        sql.exec('DELETE FROM wiki_stage WHERE game = ?', source.game);
        state.at[source.game] = Date.now();
        this.log('wiki', `${source.game}: ${count} items`);
        job.c = 0;
        if (++job.s >= sources.length) {
          state.job = null;
          state.error = null;
          state.next = Date.now() + Number(this.env.WIKI_EVERY_MS ?? WIKI_EVERY);
        }
      }
    } catch (e) {
      state.error = `${sources[state.job.s]?.game}: ${String(e?.message ?? e).slice(0, 160)}`;
      this.log('wiki', state.error);
      sql.exec('DELETE FROM wiki_stage');
      state.job = null;
      state.next = Date.now() + Math.min(Number(this.env.WIKI_EVERY_MS ?? WIKI_EVERY), WIKI_RETRY);
    }
    await this.ctx.storage.put('wiki', state);
  }

  /** The Wiki tab's games: those with a price list or items, in that order, with how many and when they were read. */
  async wikiIndex() {
    const games = [], counts = new Map([...this.ctx.storage.sql.exec('SELECT game, COUNT(*) AS n FROM wiki_items GROUP BY game')].map(r => [r.game, r.n]));
    const at = ((await this.ctx.storage.get('wiki')) ?? {}).at ?? {};
    // Every game comes with its wiki: the app opens it straight away (POPULAR_GAMES, else the source's own).
    const wikiOf = (id, own = null) => POPULAR_GAMES.find(g => g.game === id)?.wiki ?? own;
    for (const source of PRICE_SOURCES) {
      const kept = await this.ctx.storage.get(`prices:${source.game}`);
      if (kept?.items?.length)
        games.push({ id: source.game, name: source.title, place: source.place ?? null, kind: 'prices', count: kept.items.length, at: kept.at, wiki: wikiOf(source.game) });
    }
    for (const source of WIKI_SOURCES)
      if (counts.get(source.game))
        games.push({ id: source.game, name: source.name, place: source.place ?? null, kind: 'wiki', count: counts.get(source.game), at: at[source.game] ?? null, wiki: wikiOf(source.game, source.wiki) });
    // The rest of the games everyone sees.
    for (const g of POPULAR_GAMES)
      if (!games.some(had => had.id === g.game))
        games.push({ id: g.game, name: g.name, place: g.place, kind: 'game', count: 0, at: null, wiki: g.wiki });
    return { games };
  }

  /** One game of the Wiki tab: its price list, or its wiki's items in the order read (categories in the source's order). */
  async wikiGame(id) {
    const prices = PRICE_SOURCES.find(s => s.game === id);
    if (prices) {
      const kept = await this.ctx.storage.get(`prices:${id}`);
      return kept?.items?.length ? { id, name: prices.title, kind: 'prices', ...this.pricesOf(prices, kept) } : null;
    }
    const source = WIKI_SOURCES.find(s => s.game === id);
    if (!source)
      return null;
    const items = [...this.ctx.storage.sql.exec('SELECT data FROM wiki_items WHERE game = ? ORDER BY n', id)].map(r => JSON.parse(r.data));
    if (!items.length)
      return null;
    const at = ((await this.ctx.storage.get('wiki')) ?? {}).at?.[id] ?? null;
    return {
      id, name: source.name, kind: 'wiki', at, source: { name: source.title, url: source.wiki },
      license: { name: 'CC BY-SA', url: 'https://creativecommons.org/licenses/by-sa/3.0/' },
      cats: source.cats.filter(c => items.some(i => i.cat === c)), items,
    };
  }

  /** Whether a picture may go through /prices/img: only one an item of a list has now. */
  async priceImage(url) {
    for (const source of PRICE_SOURCES)
      if (((await this.ctx.storage.get(`prices:${source.game}`))?.items ?? []).some(i => i.img === url))
        return true;
    return false;
  }

  /** How long a slash command took between Cloudflare's edge and this object, and where it entered (for /status). */
  noteInteraction(colo, name, ms) {
    (this.timings ??= []).push({ at: new Date().toISOString(), colo, name, ms });
    this.timings.splice(0, Math.max(0, this.timings.length - 20));
  }

  /** Where this object runs (Cloudflare's code for the place, "IAD", "SIN"…), asked once per instance. */
  async place() {
    if (this.colo === undefined) {
      try {
        const trace = await (await fetch(this.env.TRACE_URL || 'https://www.cloudflare.com/cdn-cgi/trace')).text();
        this.colo = /^colo=(\w+)/m.exec(trace)?.[1] ?? null;
      } catch {
        this.colo = null;
      }
    }
    return this.colo;
  }

  // ───────────────────────────── commands ─────────────────────────────

  /** The slash commands, put in place with Discord again whenever their list (discord.js) changes. */
  async registerCommands() {
    if (!this.env.DISCORD_APP_ID)
      return;
    const want = await tokenHash(JSON.stringify(COMMANDS)), had = await this.ctx.storage.get('commands');
    // Put in place without installs on people's own accounts (below): asked again every hour, so turning that on in
    // the Developer Portal is taken up without a deploy.
    if (had === want || (had === `${want}:servers` && Date.now() - ((await this.ctx.storage.get('commandsAt')) ?? 0) < Number(this.env.COMMANDS_RETRY_MS ?? COMMANDS_RETRY)))
      return;
    let res = await api(this.env, 'PUT', `/applications/${this.env.DISCORD_APP_ID}/commands`, COMMANDS);
    // Refused (the application not set up for installs on people's own accounts yet, Developer Portal › Installation):
    // /pc in servers and the bot's DMs only, rather than no commands updated at all.
    let note = 'registered';
    if (res.status === 400) {
      res = await api(this.env, 'PUT', `/applications/${this.env.DISCORD_APP_ID}/commands`,
        COMMANDS.map(c => c.integration_types ? { ...c, integration_types: [0], contexts: c.contexts.filter(k => k !== 2) } : c));
      note = 'registered without user installs';
    }
    if (res.ok)
      await this.ctx.storage.put({ commands: note === 'registered' ? want : `${want}:servers`, commandsAt: Date.now() });
    this.log('commands', res.ok ? note : `HTTP ${res.status}`);
  }

  // ── Bloxkeep from Discord (remote.js) ──

  /** A Bloxkeep app connecting (worker.js /remote/connect): its socket, one per PC; told at once whether it's linked. */
  async fetch(request) {
    const url = new URL(request.url);
    if (url.pathname === '/feeds/connect' && request.headers.get('Upgrade') === 'websocket')
      return this.feedSocket();
    if (url.pathname !== '/remote/connect' || request.headers.get('Upgrade') !== 'websocket')
      return new Response('not found', { status: 404 });
    const pc = await pcId((request.headers.get('Authorization') ?? '').replace(/^Bearer\s+/i, ''));
    if (!pc)
      return new Response('no key', { status: 401 });
    // Apps that aren't linked yet are let in up to a limit, so made-up keys can't fill the object; linked ones always.
    // Counted socket by socket: links of PCs that aren't connected (most of them) once made room for that many more
    // made-up keys (2026-10-30 review).
    const linked = [...this.ctx.storage.sql.exec('SELECT 1 FROM links WHERE pc = ?', pc)].length > 0;
    if (!linked && this.unlinkedSockets() >= Number(this.env.MAX_UNLINKED ?? MAX_UNLINKED))
      return new Response('busy', { status: 503 });
    for (const old of this.ctx.getWebSockets(pc))
      old.close(4000, 'connected again');
    const [client, server] = Object.values(new WebSocketPair());
    this.ctx.acceptWebSocket(server, [pc]);
    server.serializeAttachment({ pc, hello: null });
    server.send(JSON.stringify(this.linkState(pc)));
    // Back within the grace its code had once it left (webSocketClose): the code works its full ten minutes again.
    for (const c of this.codes.values())
      if (c.pc === pc && c.until > Date.now())
        c.until = c.ends;
    // A link it was asked to allow before it connected again: asked again.
    const ask = this.asking.get(pc);
    if (ask && ask.until > Date.now())
      server.send(JSON.stringify(this.askMessage(ask)));
    return new Response(null, { status: 101, webSocket: client });
  }

  /** The sockets of apps whose PC isn't linked. */
  unlinkedSockets() {
    const linked = new Set([...this.ctx.storage.sql.exec('SELECT pc FROM links')].map(r => r.pc));
    let n = 0;
    for (const ws of this.ctx.getWebSockets()) {
      const pc = ws.deserializeAttachment()?.pc;
      if (pc && !linked.has(pc)) // not the game feeds' sockets: they have no PC
        n++;
    }
    return n;
  }

  /** What a PC is told of a link waiting for its Allow: who asks (their @username and id), and whom it would replace. */
  askMessage(ask) {
    return { t: 'ask', user: this.handles.get(ask.user) ?? ask.user, id: ask.user, replacing: ask.replacing ?? null };
  }

  /** Whether this PC is linked, and to whom (the name Discord showed them by when they last used /pc). */
  linkState(pc) {
    const link = [...this.ctx.storage.sql.exec('SELECT user FROM links WHERE pc = ?', pc)][0];
    return { t: 'link', linked: !!link, user: link ? this.names.get(link.user) ?? null : null };
  }

  /** The socket of a PC's app, and what it said about itself, while connected. */
  appOf(pc) {
    const ws = this.ctx.getWebSockets(pc)[0];
    return ws ? { ws, hello: ws.deserializeAttachment()?.hello ?? null } : null;
  }

  /** The accounts' and presets' names a PC's app last gave (autocomplete). */
  namesOf(pc) {
    const row = [...this.ctx.storage.sql.exec('SELECT accounts, presets FROM pc_names WHERE pc = ?', pc)][0];
    return row ? { accounts: JSON.parse(row.accounts), presets: JSON.parse(row.presets) } : null;
  }

  async webSocketMessage(ws, raw) {
    if (typeof raw !== 'string' || raw.length > MAX_MESSAGE)
      return ws.close(1009, 'too large');
    let m;
    try {
      m = JSON.parse(raw);
    } catch {
      return;
    }
    const me = ws.deserializeAttachment() ?? {}, pc = me.pc, sql = this.ctx.storage.sql;
    if (me.feeds) // a game feeds' socket only listens (its "ping" is answered without waking anything)
      return ws.close(1008, 'listen only');
    if (!pc || !m || typeof m !== 'object')
      return;
    // More than an app ever sends (its names, a code now and then, answers): the socket is closed.
    const now = Date.now(), times = (this.heard.get(ws) ?? []).filter(t => t > now - 60_000);
    times.push(now);
    this.heard.set(ws, times);
    if (times.length > Number(this.env.MESSAGES_PER_MINUTE ?? MESSAGES_PER_MINUTE))
      return ws.close(1008, 'too many messages');
    if ((m.t === 'allow' || m.t === 'deny') && this.asking.has(pc)) { // the person at the PC answered a link
      const ask = this.asking.get(pc);
      // An answer to someone else's question (another /pc link replaced it while the box was up): nobody is linked by
      // it, and the PC is asked the question it has now. An app that doesn't say whose (1.0.12, 1.0.13): its Allow
      // right after the question changed is taken as one pressed on the old question (2026-10-30 review).
      const stale = typeof m.user === 'string' ? m.user !== ask.user
        : m.t === 'allow' && ask.replacedAt && now - ask.replacedAt < Number(this.env.REASKED_GAP_MS ?? REASKED_GAP);
      if (stale) {
        ask.replacedAt = 0; // asked again now: the next answer is to this question
        ws.send(JSON.stringify(this.askMessage(ask)));
        return;
      }
      this.asking.delete(pc);
      clearTimeout(ask.timer);
      const edit = data => api(this.env, 'PATCH', `/webhooks/${this.env.DISCORD_APP_ID}/${ask.token}/messages/@original`, { ...data, allowed_mentions: { parse: [] } }).catch(() => {});
      if (m.t === 'deny' || ask.until < now) {
        ws.send(JSON.stringify(this.linkState(pc)));
        await edit({ content: m.t === 'deny' ? PC_TEXT.refusedLink(ask.label) : PC_TEXT.allowLate(ask.label) });
        return;
      }
      sql.exec('INSERT OR REPLACE INTO links (pc, user, label, at) VALUES (?, ?, ?, ?)', pc, ask.user, ask.label, now);
      ws.send(JSON.stringify(this.linkState(pc)));
      await edit({ content: PC_TEXT.linked(ask.label) });
      return;
    }
    if (m.t === 'hello') { // its PC's, accounts' and presets' names (autocomplete), sent again when they change
      // A socket's attachment holds 2 KB: the names (autocomplete) wait in a table, the rest stays with the socket.
      const { accounts, presets, ...hello } = readHello(m);
      sql.exec('INSERT OR REPLACE INTO pc_names (pc, accounts, presets) VALUES (?, ?, ?)', pc, JSON.stringify(accounts), JSON.stringify(presets));
      me.hello = hello;
      ws.serializeAttachment(me);
      sql.exec('UPDATE links SET label = ? WHERE pc = ?', me.hello.name, pc);
      if (me.hello.stats) // its live cards, again after a restart
        ws.send(JSON.stringify(this.boardsOf(pc)));
      return;
    }
    if (m.t === 'code') { // a code to link it, replacing any earlier one
      // Connected again with a code still shown (keep): the same one while it still works here, else a new one (a
      // restart forgot it, and typing it would count as a wrong guess).
      const kept = typeof m.keep === 'string' ? this.codes.get(m.keep) : null;
      if (kept?.pc === pc && kept.until > now) {
        kept.until = kept.ends;
        return ws.send(JSON.stringify({ t: 'code', code: m.keep, until: kept.until }));
      }
      for (const [code, c] of this.codes)
        if (c.pc === pc || c.until < now)
          this.codes.delete(code);
      // Full: codes of apps not connected make room first (only connected ones, of which there are so many at most, can
      // fill it).
      if (this.codes.size >= Number(this.env.MAX_CODES ?? MAX_CODES))
        for (const [code, c] of this.codes)
          if (!this.ctx.getWebSockets(c.pc).length)
            this.codes.delete(code);
      if (this.codes.size >= Number(this.env.MAX_CODES ?? MAX_CODES))
        return ws.send(JSON.stringify({ t: 'busy' }));
      const code = makeCode(c => this.codes.has(c)), until = now + CODE_FOR;
      this.codes.set(code, { pc, until, ends: until }); // until: earlier while its app is gone (webSocketClose)
      ws.send(JSON.stringify({ t: 'code', code, until }));
      return;
    }
    if (m.t === 'board' && typeof m.id === 'string') // a live card's numbers
      return this.editBoard(ws, pc, m);
    if (m.t === 'unlink') { // turned off in the app, or unlinked there
      sql.exec('DELETE FROM links WHERE pc = ?', pc);
      sql.exec('DELETE FROM pc_names WHERE pc = ?', pc);
      for (const [code, c] of this.codes)
        if (c.pc === pc)
          this.codes.delete(code);
      clearTimeout(this.asking.get(pc)?.timer);
      this.asking.delete(pc);
      ws.send(JSON.stringify(this.linkState(pc)));
      return;
    }
    if (m.t === 'answer' && typeof m.id === 'string') {
      if (this.answers.get(m.id)?.pc !== pc)
        return;
      const data = await this.withEmojis(readAnswer(m), readIcons(m));
      // (Looked up again: making emojis can outlast the quick answer, which then waits as a late one.)
      const waiting = this.answers.get(m.id);
      if (waiting?.pc === pc)
        waiting.done(data);
      return;
    }
    if (m.t === 'shown' && typeof m.id === 'string') { // a screenshot's pictures sent to Discord by the PC itself
      const waiting = this.answers.get(m.id);
      if (waiting?.pc === pc) {
        clearTimeout(waiting.late);
        this.answers.delete(m.id);
      }
      return;
    }
    if (m.t === 'later' && typeof m.id === 'string') { // how it went, once done (a preset's windows all open)
      const t = this.tokens.get(m.id);
      if (t?.pc === pc && t.until > Date.now())
        await api(this.env, 'POST', `/webhooks/${this.env.DISCORD_APP_ID}/${t.token}`, readAnswer(m)).catch(() => {});
    }
  }

  webSocketClose(ws, code) {
    try {
      ws.close(code === 1005 || code === 1006 ? 1000 : code, 'bye');
    } catch {}
    // Its code works only a little longer, unless the PC is connected again on another socket: apps gone don't keep
    // codes for ten minutes (2026-10-30 review: made-up keys connecting, asking and leaving filled the room for codes).
    // Not at once: an app from before (1.0.12, 1.0.13) back after a blip still shows that code, and never asks again.
    const pc = ws.deserializeAttachment()?.pc, until = Date.now() + CODE_GRACE;
    if (pc && !this.ctx.getWebSockets(pc).some(other => other !== ws && other.readyState === WebSocket.OPEN))
      for (const waiting of this.codes.values())
        if (waiting.pc === pc && waiting.until > until)
          waiting.until = until;
  }

  /** The PCs a Discord account linked, oldest first. */
  pcsOf(user) {
    return [...this.ctx.storage.sql.exec('SELECT pc, label FROM links WHERE user = ? ORDER BY at', user)];
  }

  /** The PC /pc unlink is for: never guessed among several, and of two with one name the one not connected (a PC left behind). */
  pickToUnlink(pcs, wanted) {
    if (pcs.length > 1 && !wanted)
      return PC_TEXT.whichPc(pcs.map(p => `**${p.label}**`).join(', '));
    const named = pcs.filter(p => p.label.toLowerCase() === String(wanted).toLowerCase());
    return named.find(p => !this.appOf(p.pc)) ?? this.pickPc(pcs, wanted);
  }

  /** The PC a command is for: the one named, else the only one, else the only one connected. A string says why none. */
  pickPc(pcs, wanted) {
    if (!pcs.length)
      return PC_TEXT.noPc;
    if (wanted) {
      const named = pcs.filter(p => p.label.toLowerCase() === String(wanted).toLowerCase());
      return named.length ? named.find(p => this.appOf(p.pc)) ?? named[0] : PC_TEXT.unknownPc(wanted);
    }
    if (pcs.length === 1)
      return pcs[0];
    const up = pcs.filter(p => this.appOf(p.pc));
    return up.length === 1 ? up[0] : PC_TEXT.whichPc(pcs.map(p => `**${p.label}**`).join(', '));
  }

  /** /pc: link, unlink here, or a command handed to the PC and its answer shown (edited in when it comes late). */
  async pcCommand(i) {
    const user = i.member?.user ?? i.user, sub = i.data.options?.[0], opt = n => sub?.options?.find(o => o.name === n)?.value;
    const mine = data => ({ type: 4, data: { allowed_mentions: { parse: [] }, ...data, flags: 64 } });
    const sql = this.ctx.storage.sql, now = Date.now();
    if (!user?.id)
      return mine({ content: '?' });
    this.names.set(user.id, user.global_name || user.username || null);
    this.handles.set(user.id, handleOf(user));
    const times = (this.sent.get(user.id) ?? []).filter(t => t > now - 60_000);
    if (times.length >= Number(this.env.COMMANDS_PER_MINUTE ?? COMMANDS_PER_MINUTE))
      return mine({ content: PC_TEXT.tooFast });
    this.sent.set(user.id, [...times, now]);
    if (sub?.name === 'link') {
      // A few wrong codes per person in ten minutes, so codes can't be guessed.
      const wrong = (this.wrong.get(user.id) ?? []).filter(t => t > now - WRONG_WINDOW);
      if (wrong.length >= WRONG_CODES)
        return mine({ content: PC_TEXT.tooManyWrong });
      const typed = readCode(opt('code')), code = this.codes.get(typed);
      if (!code || code.until < now) {
        this.wrong.set(user.id, [...wrong, now]);
        return mine({ content: PC_TEXT.badCode });
      }
      const pcs = this.pcsOf(user.id);
      if (!pcs.some(p => p.pc === code.pc) && pcs.length >= MAX_PCS)
        return mine({ content: PC_TEXT.tooManyPcs });
      const app = this.appOf(code.pc), label = app?.hello?.name ?? 'PC';
      if (!app)
        return mine({ content: PC_TEXT.offline(label) });
      this.codes.delete(typed);
      // An app from before links could be allowed (1.0.12, whose hello never says it can ask): linked at once, as it was.
      // One whose hello isn't known is asked, never linked unasked.
      if (app.hello && !app.hello.ask) {
        sql.exec('INSERT OR REPLACE INTO links (pc, user, label, at) VALUES (?, ?, ?, ?)', code.pc, user.id, label, now);
        app.ws.send(JSON.stringify(this.linkState(code.pc)));
        return mine({ content: PC_TEXT.linked(label) });
      }
      // Not linked yet: the person at the PC allows it in Bloxkeep first, which says who asks (and whom it replaces).
      const before = this.asking.get(code.pc);
      if (before)
        clearTimeout(before.timer);
      const was = [...sql.exec('SELECT user FROM links WHERE pc = ?', code.pc)][0]?.user;
      const timer = setTimeout(() => {
        if (this.asking.get(code.pc)?.token !== i.token)
          return;
        this.asking.delete(code.pc);
        this.appOf(code.pc)?.ws.send(JSON.stringify(this.linkState(code.pc)));
        api(this.env, 'PATCH', `/webhooks/${this.env.DISCORD_APP_ID}/${i.token}/messages/@original`, { content: PC_TEXT.allowLate(label), allowed_mentions: { parse: [] } }).catch(() => {});
      }, Number(this.env.ALLOW_FOR_MS ?? ALLOW_FOR));
      const replacing = was && was !== user.id ? this.handles.get(was) ?? 'another Discord account' : null;
      // Someone else's question still up on the PC: an answer that doesn't say whose comes too soon after this to be
      // to this one (see webSocketMessage).
      const replacedAt = before && before.until > now && before.user !== user.id ? now : 0;
      const ask = { user: user.id, label, token: i.token, until: now + Number(this.env.ALLOW_FOR_MS ?? ALLOW_FOR), timer, replacing, replacedAt };
      this.asking.set(code.pc, ask);
      app.ws.send(JSON.stringify(this.askMessage(ask)));
      return mine({ content: PC_TEXT.allowFirst(label) });
    }
    const pc = sub?.name === 'unlink' ? this.pickToUnlink(this.pcsOf(user.id), opt('pc')) : this.pickPc(this.pcsOf(user.id), opt('pc'));
    if (typeof pc === 'string')
      return mine({ content: pc });
    const app = this.appOf(pc.pc);
    if (sub?.name === 'unlink') {
      sql.exec('DELETE FROM links WHERE pc = ?', pc.pc);
      app?.ws.send(JSON.stringify(this.linkState(pc.pc)));
      return mine({ content: PC_TEXT.unlinked(pc.label) });
    }
    if (!Object.hasOwn(APP_COMMANDS, sub?.name ?? ''))
      return mine({ content: '?' });
    if (sub.name === 'stats' && opt('live') === false) // works with the PC off too
      return mine(this.stopBoards(user, pc, app));
    if (!app)
      return mine({ content: PC_TEXT.offline(pc.label) });
    // A screenshot is always "thinking…" first: the PC is handed this answer's own link (replyUrl) and edits its
    // pictures in itself, so they never pass through here. Fewer of them a minute than other commands.
    // So is starting Watch remotely: its link is the key to the PC's screen, and the PC puts it in itself.
    const watch = sub.name === 'watch' && opt('action') !== 'stop';
    if (sub.name === 'watch' && !app.hello?.watch)
      return mine({ content: PC_TEXT.updateFirstWatch(pc.label) });
    if (sub.name === 'stats' && !app.hello?.stats)
      return mine({ content: PC_TEXT.updateFirstStats(pc.label) });
    if (sub.name === 'stats' && opt('live') === true)
      return mine(await this.startBoard(user, pc, app, opt('game')));
    const shot = sub.name === 'screenshot' || watch;
    if (sub.name === 'screenshot' && !app.hello?.shots)
      return mine({ content: PC_TEXT.updateFirst(pc.label) });
    if (shot && !watch) {
      const shots = (this.shots.get(user.id) ?? []).filter(t => t > now - 60_000);
      if (shots.length >= SHOTS_PER_MINUTE)
        return mine({ content: PC_TEXT.shotsTooFast });
      this.shots.set(user.id, [...shots, now]);
    }
    const id = crypto.randomUUID(), field = APP_COMMANDS[sub.name];
    for (const [k, t] of this.tokens)
      if (t.until < now)
        this.tokens.delete(k);
    this.tokens.set(id, { pc: pc.pc, token: i.token, until: now + TOKEN_FOR });
    const answer = shot ? null : new Promise(resolve => {
      const timer = setTimeout(() => resolve(null), Number(this.env.ANSWER_WAIT_MS ?? ANSWER_WAIT));
      this.answers.set(id, { pc: pc.pc, done: a => { clearTimeout(timer); resolve(a); } });
    });
    app.ws.send(JSON.stringify({ t: 'command', id, command: sub.name, value: field ? String(opt(field) ?? '') : null, ...(shot ? { reply: replyUrl(this.env, i.token) } : {}) }));
    const quick = await answer;
    if (quick) {
      this.answers.delete(id);
      return { type: 4, data: quick };
    }
    // Slow (a busy PC): "thinking…" now, the answer edited in when it comes, or a word that it didn't after a minute.
    const edit = data => api(this.env, 'PATCH', `/webhooks/${this.env.DISCORD_APP_ID}/${i.token}/messages/@original`, data).catch(() => {});
    const late = setTimeout(() => {
      if (this.answers.delete(id))
        edit({ content: PC_TEXT.noAnswer(pc.label), allowed_mentions: { parse: [] } });
    }, Number(this.env.ANSWER_LATE_MS ?? 60_000));
    this.answers.set(id, { pc: pc.pc, late, done: a => { clearTimeout(late); this.answers.delete(id); edit(a); } });
    return { type: 5, data: { flags: 64 } };
  }

  /** A PC's live cards still running, as its app is told them (it sends each one's numbers every minute). */
  boardsOf(pc) {
    const rows = [...this.ctx.storage.sql.exec('SELECT id, game FROM stat_boards WHERE pc = ? AND until > ?', pc, Date.now())];
    return { t: 'boards', boards: rows.map(r => ({ id: r.id, game: r.game })) };
  }

  /** /pc stats live:True: a card in the person's DMs (any game, or the one named), its numbers edited in by the PC. */
  async startBoard(user, pc, app, game) {
    const sql = this.ctx.storage.sql, now = Date.now();
    if ([...sql.exec('SELECT id FROM stat_boards WHERE user = ? AND until > ?', user.id, now)].length >= MAX_BOARDS)
      return { content: PC_TEXT.tooManyBoards };
    const dm = await api(this.env, 'POST', '/users/@me/channels', { recipient_id: user.id }).catch(() => null);
    const channel = dm?.ok ? (await dm.json().catch(() => ({}))).id : null;
    const first = { flags: LAYOUT, components: [{ type: 17, accent_color: 0x4E5058, components: [{ type: 10, content: PC_TEXT.boardStarting(pc.label) }] }], allowed_mentions: { parse: [] } };
    const posted = channel ? await api(this.env, 'POST', `/channels/${channel}/messages`, first).catch(() => null) : null;
    const message = posted?.ok ? (await posted.json().catch(() => ({}))).id : null;
    if (!message)
      return { content: PC_TEXT.noDm };
    const id = crypto.randomUUID(), until = now + Number(this.env.BOARD_FOR_MS ?? BOARD_FOR);
    sql.exec('DELETE FROM stat_boards WHERE until <= ?', now);
    sql.exec('INSERT INTO stat_boards (id, pc, user, channel, message, game, until) VALUES (?, ?, ?, ?, ?, ?, ?)', id, pc.pc, user.id, channel, message, String(game ?? '').slice(0, 100), until);
    app.ws.send(JSON.stringify(this.boardsOf(pc.pc)));
    return { content: PC_TEXT.boardStarted(`https://discord.com/channels/@me/${channel}/${message}`, Math.round(until / 1000)) };
  }

  /** /pc stats live:False: the person's live cards from that PC stop, each saying so under its last numbers. */
  stopBoards(user, pc, app) {
    const sql = this.ctx.storage.sql;
    const rows = [...sql.exec('SELECT id, channel, message FROM stat_boards WHERE pc = ? AND user = ?', pc.pc, user.id)];
    sql.exec('DELETE FROM stat_boards WHERE pc = ? AND user = ?', pc.pc, user.id);
    for (const r of rows) {
      this.boardEdits.delete(r.id);
      api(this.env, 'PATCH', `/channels/${r.channel}/messages/${r.message}`, this.boardCard(this.boardLast.get(r.id), PC_TEXT.boardStopped)).catch(() => {});
      this.boardLast.delete(r.id);
    }
    app?.ws.send(JSON.stringify(this.boardsOf(pc.pc)));
    return { content: rows.length ? PC_TEXT.boardsStopped(rows.length) : PC_TEXT.noBoards };
  }

  /** A live card's numbers from its PC, edited in (once a minute at most); one that ended, was deleted in Discord or
   *  whose PC was unlinked goes, and the PC is told. */
  async editBoard(ws, pc, m) {
    const sql = this.ctx.storage.sql, now = Date.now();
    const b = [...sql.exec('SELECT s.* FROM stat_boards s JOIN links l ON l.pc = s.pc AND l.user = s.user WHERE s.id = ? AND s.pc = ?', m.id, pc)][0];
    if (!b) {
      sql.exec('DELETE FROM stat_boards WHERE id = ? AND pc = ?', m.id, pc);
      return ws.send(JSON.stringify(this.boardsOf(pc)));
    }
    if (now - (this.boardEdits.get(b.id) ?? 0) < Number(this.env.BOARD_GAP_MS ?? BOARD_GAP))
      return;
    this.boardEdits.set(b.id, now);
    const ended = b.until <= now, answer = await this.withEmojis(readAnswer(m), readIcons(m));
    // (Words only, a game gone from Game stats: in a card all the same, as the message was posted.)
    const components = answer.components ?? [{ type: 17, accent_color: 0x4E5058, components: [{ type: 10, content: answer.content ?? '…' }] }];
    this.boardLast.set(b.id, components);
    const line = ended ? PC_TEXT.boardEnded : PC_TEXT.boardLive(Math.round(b.until / 1000));
    const res = await api(this.env, 'PATCH', `/channels/${b.channel}/messages/${b.message}`, this.boardCard(components, line)).catch(() => null);
    if (ended || res?.status === 404 || res?.status === 403) {
      sql.exec('DELETE FROM stat_boards WHERE id = ?', b.id);
      this.boardEdits.delete(b.id);
      this.boardLast.delete(b.id);
      ws.send(JSON.stringify(this.boardsOf(pc)));
    }
  }

  /** A live card as it is edited in: its last card (or none) with a small line at its foot (when it stops updating). */
  boardCard(components, line) {
    const card = structuredClone(components ?? [{ type: 17, accent_color: 0x4E5058, components: [] }]);
    const box = card.findLast(c => c.type === 17);
    (box ? box.components : card).push({ type: 10, content: line });
    return { flags: LAYOUT, components: card, allowed_mentions: { parse: [] } };
  }

  /** A card's {{i:KEY}} made the bot's emojis (emojis.js): those it has, and up to MAKE_AT_ONCE new ones made now. */
  async withEmojis(data, icons) {
    if (!data.components)
      return data;
    const keys = keysIn(data.components);
    if (!keys.length)
      return data;
    const sql = this.ctx.storage.sql, now = Date.now(), found = new Map();
    let made = 0;
    for (const key of keys) {
      const row = [...sql.exec('SELECT id, name FROM app_emojis WHERE key = ?', key)][0];
      if (row) {
        sql.exec('UPDATE app_emojis SET used = ? WHERE key = ?', now, key);
        found.set(key, `<:${row.name}:${row.id}>`);
        continue;
      }
      if (made >= MAKE_AT_ONCE)
        continue;
      made++;
      const emoji = await this.makeEmoji(key, icons.get(key));
      if (emoji)
        found.set(key, `<:${emoji.name}:${emoji.id}>`);
    }
    putEmojis(data.components, found);
    return data;
  }

  /** One of the bot's emojis made from a picture (once: two cards asking at the same time share it); null when it can't be. */
  makeEmoji(key, address) {
    if (this.emojiMaking.has(key))
      return this.emojiMaking.get(key);
    const making = (async () => {
      const sql = this.ctx.storage.sql, app = this.env.DISCORD_APP_ID, name = emojiName(key);
      const image = await pictureOf(key, address, this.env.EMOJI_HOSTS ?? 'rbxcdn.com').catch(() => null);
      if (!image)
        return null;
      // Room first: the least used lately go.
      const over = [...sql.exec('SELECT COUNT(*) AS n FROM app_emojis')][0].n - (Number(this.env.MAX_EMOJIS ?? MAX_EMOJIS) - 1);
      if (over > 0)
        for (const old of [...sql.exec('SELECT key, id FROM app_emojis ORDER BY used LIMIT ?', over)]) {
          await api(this.env, 'DELETE', `/applications/${app}/emojis/${old.id}`).catch(() => null);
          sql.exec('DELETE FROM app_emojis WHERE key = ?', old.key);
        }
      let res = await api(this.env, 'POST', `/applications/${app}/emojis`, { name, image }).catch(() => null);
      let emoji = res?.ok ? await res.json().catch(() => null) : null;
      // One of that name made before (a restart forgot it): found among the bot's emojis.
      if (!emoji?.id) {
        res = await api(this.env, 'GET', `/applications/${app}/emojis`).catch(() => null);
        const all = res?.ok ? (await res.json().catch(() => ({}))).items ?? [] : [];
        emoji = all.find(e => e.name === name) ?? null;
      }
      if (!emoji?.id)
        return null;
      sql.exec('INSERT OR REPLACE INTO app_emojis (key, id, name, used) VALUES (?, ?, ?, ?)', key, emoji.id, name, Date.now());
      return { id: emoji.id, name };
    })().finally(() => this.emojiMaking.delete(key));
    this.emojiMaking.set(key, making);
    return making;
  }

  /** /pc's autocomplete: the person's PCs, and the chosen (or only) PC's presets or accounts, as its app last said them. */
  pcChoices(i) {
    const user = (i.member?.user ?? i.user)?.id, sub = i.data?.options?.[0], options = sub?.options ?? [];
    const focused = options.find(o => o.focused), pcs = user ? this.pcsOf(user) : [];
    const answer = list => ({ type: 8, data: { choices: choices(list, focused?.value) } });
    if (!focused)
      return answer([]);
    if (focused.name === 'pc')
      return answer(pcs.map(p => p.label));
    const pc = this.pickPc(pcs, options.find(o => o.name === 'pc')?.value);
    const hello = typeof pc !== 'string' && this.appOf(pc.pc) ? this.namesOf(pc.pc) : null;
    if (focused.name === 'name')
      return answer(hello?.presets ?? []);
    if (focused.name === 'game') // the games its Game stats tracks, kept with its socket
      return answer(typeof pc !== 'string' ? this.appOf(pc.pc)?.hello?.games ?? [] : []);
    if (focused.name === 'account')
      return answer([...(ALL_ACCOUNTS_COMMANDS.includes(sub.name) ? [PC_TEXT.allAccounts] : []), ...(hello?.accounts ?? [])]);
    return answer([]);
  }

  /** A slash command (worker.js checked Discord's signature): the reply Discord shows. */
  async interaction(i) {
    const l = lang(i.locale ?? i.guild_locale), r = replies(l), name = i.data?.name;
    // Seen only by who asked (mine): flag 64, besides a card's own.
    const reply = (data, mine = false) => ({ type: 4, data: { ...data, allowed_mentions: { parse: [] }, ...(mine ? { flags: (data.flags ?? 0) | 64 } : {}) } });
    if (name === 'pc')
      return this.pcCommand(i);
    const snap = await this.snapshot();
    switch (name) {
      case 'help':
        return reply(helpMessage(l, inviteUrl(this.env)));
      case 'download':
        return reply(downloadMessage(l, snap.bloxkeep?.version, inviteUrl(this.env)));
      case 'multi':
        return reply({ embeds: [multiEmbed(l, snap.watch)] });
      case 'robloxstatus':
        return reply({ embeds: [statusEmbed(l, snap.status ?? { code: 100, parts: [], incident: null })] });
      case 'error':
        return reply(errorMessage(l, i.data?.options?.find(o => o.name === 'code')?.value));
      case 'feed':
        return this.feedCommand(i, reply);
      case 'online': { // anyone, in the channel; Bloxkeep's developers get it all, seen only by them
        if (!await this.isDeveloper(i.member?.user?.id ?? i.user?.id))
          return reply(onlineMessage(this.onlineNow(), null, null, false));
        const key = await dashboardKey(this.env.DISCORD_TOKEN);
        return reply(onlineMessage(this.onlineNow(), key ? `${this.env.PUBLIC_URL || PUBLIC_URL}/online?key=${key}` : null, await this.botReach(), true, await this.gapsNow()), true);
      }
    }
    if (!i.guild_id)
      return reply({ content: r.guildOnly }, true);
    // Discord shows these to people who can manage the server only; checked again here all the same.
    if (!(BigInt(i.member?.permissions ?? 0) & (1n << 5n)))
      return reply({ content: r.noRight }, true);
    const sub = i.data.options?.[0], opt = n => sub?.options?.find(o => o.name === n)?.value;
    const sql = this.ctx.storage.sql, guild = i.guild_id, locale = i.guild_locale ?? i.locale ?? 'en-US';
    if (name === 'notify' && sub?.name === 'set') {
      const channel = opt('channel'), role = opt('role') ?? null;
      const kinds = { roblox: opt('roblox') ?? true, outages: opt('outages') ?? true, bloxkeep: opt('bloxkeep') ?? true };
      if (!kinds.roblox && !kinds.outages && !kinds.bloxkeep)
        return reply({ content: r.noKinds }, true);
      // A first post there says what will come, and proves the bot may post in that channel.
      const posted = replies(lang(locale)), named = Object.keys(kinds).filter(k => kinds[k]).map(k => posted.kinds[k]).join(', ');
      const hello = await api(this.env, 'POST', `/channels/${channel}/messages`, { content: posted.hello(named), allowed_mentions: { parse: [] } });
      if (!hello.ok)
        return reply({ content: r.cantPost(channel) }, true);
      sql.exec('INSERT OR REPLACE INTO subs (guild, channel, role, roblox, outages, bloxkeep, locale) VALUES (?, ?, ?, ?, ?, ?, ?)',
        guild, channel, role, +kinds.roblox, +kinds.outages, +kinds.bloxkeep, locale);
      // Each kind goes to one channel: the kinds chosen here leave the server's other channels, emptied ones dropped.
      for (const k of Object.keys(kinds).filter(k => kinds[k]))
        sql.exec(`UPDATE subs SET ${k} = 0 WHERE guild = ? AND channel != ?`, guild, channel);
      sql.exec('DELETE FROM subs WHERE guild = ? AND roblox = 0 AND outages = 0 AND bloxkeep = 0', guild);
      const muted = role && i.data.resolved?.roles?.[role]?.mentionable === false;
      const list = Object.entries(kinds).filter(([, on]) => on).map(([k]) => r.kinds[k]).join(', ');
      return reply({ content: r.notifyOn(channel, role, list) + (muted ? r.roleMuted(role) : '') }, true);
    }
    if (name === 'notify' && sub?.name === 'off') {
      sql.exec('DELETE FROM subs WHERE guild = ?', guild);
      return reply({ content: r.notifyOff }, true);
    }
    if (name === 'notify' && sub?.name === 'show') {
      const all = [...sql.exec('SELECT * FROM subs WHERE guild = ?', guild)];
      if (!all.length)
        return reply({ content: r.notifyNone }, true);
      return reply({ content: all.map(s => r.notifyOn(s.channel, s.role, ['roblox', 'outages', 'bloxkeep'].filter(k => s[k]).map(k => r.kinds[k]).join(', '))).join('\n') }, true);
    }
    if (name === 'board' && sub?.name === 'set') {
      const channel = opt('channel'), kind = opt('kind') ?? 'status', board = await this.boardBody(kind, lang(locale), snap);
      const res = await api(this.env, 'POST', `/channels/${channel}/messages`, board);
      if (!res.ok)
        return reply({ content: r.cantPost(channel) }, true);
      const message = (await res.json()).id;
      sql.exec('INSERT OR REPLACE INTO boards (guild, kind, channel, message, locale, shown) VALUES (?, ?, ?, ?, ?, ?)',
        guild, kind, channel, message, locale, await boardShown(board));
      return reply({ content: r.boardOn(channel) }, true);
    }
    if (name === 'board' && sub?.name === 'off') {
      sql.exec('DELETE FROM boards WHERE guild = ? AND kind = ?', guild, opt('kind') ?? 'status');
      return reply({ content: r.boardOff }, true);
    }
    if (name === 'verify' && sub?.name === 'set') {
      const channel = opt('channel'), role = opt('role');
      if (!await mayGive(this.env, i, role))
        return reply({ content: r.verifyNoRight(role) }, true);
      const res = await api(this.env, 'POST', `/channels/${channel}/messages`, verifyPanel(lang(locale)));
      if (!res.ok)
        return reply({ content: r.cantPost(channel) }, true);
      sql.exec('INSERT OR REPLACE INTO verify (guild, channel, role, message) VALUES (?, ?, ?, ?)', guild, channel, role, (await res.json()).id);
      return reply({ content: r.verifyOn(channel, role) }, true);
    }
    if (name === 'verify' && sub?.name === 'off') {
      sql.exec('DELETE FROM verify WHERE guild = ?', guild);
      return reply({ content: r.verifyOff }, true);
    }
    return reply({ content: '?' }, true);
  }

  /**
   * A press on Verify (a new captcha, its picture in `png`), on "Enter the code" (the form), or the code typed in (the
   * role, when right). Everything is seen only by that person; worker.js sends Discord the answer, with the picture.
   */
  async component(i) {
    const l = lang(i.locale ?? i.guild_locale), r = replies(l), id = i.data?.custom_id;
    const mine = data => ({ type: 4, data: { ...data, flags: 64, allowed_mentions: { parse: [] } } });
    // After the form: the captcha's message itself is changed to say how it went (its picture and button gone).
    const instead = content => ({ type: 7, data: { content, embeds: [], components: [], attachments: [] } });
    const v = i.guild_id ? [...this.ctx.storage.sql.exec('SELECT * FROM verify WHERE guild = ?', i.guild_id)][0] : null;
    const user = i.member?.user?.id, key = `${i.guild_id}:${user}`;
    if (!v || !user)
      return { reply: mine({ content: r.verifyNotSet }) };
    if (i.member.roles?.includes(v.role))
      return { reply: id === 'verify-form' ? instead(r.verifyAlready) : mine({ content: r.verifyAlready }) };
    if (id === 'verify') {
      const now = Date.now(), recent = (this.asked.get(key) ?? []).filter(t => now - t < CAPTCHA_WINDOW);
      if (recent.length >= CAPTCHAS_PER)
        return { reply: mine({ content: r.verifySlow }) };
      this.asked.set(key, [...recent, now]);
      const { code, png } = await captcha(this.env.CAPTCHA_CODE);
      this.captchas.set(key, { code, until: now + CAPTCHA_FOR });
      return { reply: mine(captchaMessage(l)), png };
    }
    if (id === 'verify-code')
      return { reply: { type: 9, data: codeForm(l, CODE_LENGTH) } };
    if (id === 'verify-form') {
      const typed = String(i.data.components?.[0]?.components?.[0]?.value ?? '').replace(/\s/g, '').toUpperCase();
      const waiting = this.captchas.get(key);
      this.captchas.delete(key);
      if (!waiting || Date.now() > waiting.until)
        return { reply: instead(r.verifyExpired) };
      if (typed !== waiting.code)
        return { reply: instead(r.verifyWrong) };
      const res = await api(this.env, 'PUT', `/guilds/${i.guild_id}/members/${user}/roles/${v.role}`, undefined,
        { 'X-Audit-Log-Reason': encodeURIComponent('Solved the captcha (/verify)') });
      this.log('verified', `${i.guild_id} ${res.status}`);
      return { reply: instead(res.ok ? r.verifyDone : r.verifyCant(v.role)) };
    }
    return { reply: mine({ content: '?' }) };
  }

  /** The topics the bot's notes didn't answer in the last 7 days, the most asked first: [{topic, n}]. */
  async gapsNow(now = Date.now()) {
    const counts = new Map();
    for (const g of (await this.ctx.storage.get('gaps')) ?? []) {
      if (now - g.at > 7 * 86_400_000)
        continue;
      const key = g.topic.toLowerCase();
      const seen = counts.get(key) ?? { topic: g.topic, n: 0 };
      seen.n++;
      counts.set(key, seen);
    }
    return [...counts.values()].sort((a, b) => b.n - a.n);
  }

  /** Bloxkeep's developers: the application's owner, or its team's owner and admins (asked Discord now and then). */
  async isDeveloper(who) {
    if (!who)
      return false;
    if (!this.developers || Date.now() - this.developers.at > DEVELOPERS_RECHECK) {
      const app = await (await api(this.env, 'GET', '/oauth2/applications/@me')).json().catch(() => ({}));
      const ids = app.team
        ? [app.team.owner_user_id, ...(app.team.members ?? []).filter(m => m.role === 'admin' && m.membership_state === 2).map(m => m.user.id)]
        : [app.owner?.id];
      this.developers = { ids: ids.filter(Boolean), at: Date.now() };
    }
    return this.developers.ids.includes(who);
  }

  /** How far the bot reaches, for /online: Discord's approximate counts (none if it's slow, an answer has 3 s) and the PCs linked. */
  async botReach() {
    const ask = api(this.env, 'GET', '/applications/@me').then(res => res.json()).catch(() => ({}));
    const app = await Promise.race([ask, new Promise(done => setTimeout(() => done({}), 1500))]);
    return {
      servers: app.approximate_guild_count, installs: app.approximate_user_install_count,
      linked: [...this.ctx.storage.sql.exec('SELECT COUNT(*) AS n FROM links')][0].n,
    };
  }

  // ───────────────────────────── online now ─────────────────────────────

  /**
   * A beat from a Bloxkeep app (online.js readBeat): open now, or closing. The answer says when to send the next: later
   * the more are online, so that all the beats together stay within the bot's daily budget (online.js beatEvery).
   */
  async beat(b) {
    const now = Date.now();
    const sql = this.ctx.storage.sql, day = dayOf(now);
    if (b.gone) {
      if (this.here.delete(b.id))
        sql.exec('DELETE FROM online WHERE id = ?', b.id);
      // A removal counts once a day per PC (the day's list, under a key of its own), whatever is sent again.
      if (b.removed && await this.notePerson('removed:' + b.id, now, false)) {
        sql.exec('INSERT INTO removals (day, why, n) VALUES (?, ?, 1) ON CONFLICT (day, why) DO UPDATE SET n = n + 1', day, b.why ?? 'none');
        for (const [kind, value] of [['age', b.age], ['app', b.app]])
          if (value)
            sql.exec(`INSERT INTO removed_from (day, kind, value, n) VALUES (?, ?, ?, 1)
              ON CONFLICT (day, kind, value) DO UPDATE SET n = n + 1`, day, kind, value);
      }
      return {};
    }
    // Counted among the day's people once (a restart forgets that it was: the day's list then says so), and only then
    // by how long it has had Bloxkeep and as a new install, so a beat sent again counts nothing twice.
    const counted = this.here.get(b.id)?.counted;
    if (counted !== day && await this.notePerson(b.id, now)) {
      if (b.age)
        sql.exec('INSERT INTO ages (day, age, n) VALUES (?, ?, 1) ON CONFLICT (day, age) DO UPDATE SET n = n + 1', day, b.age);
      if (b.first)
        sql.exec('INSERT INTO installs (day, n) VALUES (?, 1) ON CONFLICT (day) DO UPDATE SET n = n + 1', day);
    }
    if (b.watching && await this.notePerson('watch:' + b.id, now, false))
      sql.exec('INSERT INTO watchers (day, n) VALUES (?, 1) ON CONFLICT (day) DO UPDATE SET n = n + 1', day);
    const was = this.here.get(b.id);
    this.here.set(b.id, { until: now, app: b.app, lang: b.lang, counted: dayOf(now), games: b.games, alts: b.alts, name: b.name,
      theme: b.theme, watching: b.watching, since: b.name ? (was?.name ? was.since : now) : null });
    for (const d of b.drops)
      this.drops.push({ id: b.id, game: d.game, why: d.why, at: now });
    const count = this.countHere(now), next = this.beatEvery(count), until = now + this.onlineFor(next);
    this.here.get(b.id).until = until;
    this.ctx.storage.sql.exec(`INSERT INTO online (id, until, app, lang) VALUES (?, ?, ?, ?)
      ON CONFLICT (id) DO UPDATE SET until = excluded.until, app = excluded.app, lang = excluded.lang`, b.id, until, b.app, b.lang);
    this.notePeak(count, now);
    const c = this.community(now), rank = c.ranked.indexOf(b.id);
    const { ranked, ...shown } = c;
    return { next, community: { ...shown, you: b.name ? { rank: rank >= 0 ? rank + 1 : null, of: ranked.length } : null } };
  }

  /** The sums alone, for an app not in the count (GET /online/community): no PC's id, no place of its own. */
  communityShown() {
    const { ranked, ...shown } = this.community();
    return { ...shown, you: null };
  }

  /** What the apps play now (online.js communityOf), worked out at most every 20 seconds (every beat in the checks). */
  community(now = Date.now()) {
    if (this.communityAt && now - this.communityAt < (Number(this.env.COMMUNITY_EVERY_MS ?? 20_000)) && this.communityNow)
      return this.communityNow;
    this.countHere(now);
    this.drops = this.drops.filter(d => d.at >= now - RADAR_MINUTES * 60_000).slice(-5000);
    const min = this.env.COMMUNITY_MIN ? { game: Number(this.env.COMMUNITY_MIN), radar: Number(this.env.COMMUNITY_MIN) } : {};
    this.communityNow = communityOf(this.here, this.drops, this.universes, now, min);
    this.communityAt = now;
    return this.communityNow;
  }

  /** The names of the games the apps play that the bot hasn't read yet, from Roblox (50 in one ask; each asked again
   * after an hour at the most once it failed). */
  async nameUniverses(now = Date.now()) {
    const want = new Set();
    for (const h of this.here.values())
      for (const u of h.games ?? [])
        if (!this.universes.has(u) && now - (this.universeAsked.get(u) ?? 0) > 3600_000)
          want.add(u);
    const list = [...want].slice(0, 50);
    if (!list.length)
      return;
    for (const u of list)
      this.universeAsked.set(u, now);
    const got = await fetch((this.env.ROBLOX_GAMES_URL || 'https://games.roblox.com/v1/games?universeIds=') + list.join(','),
      { headers: { 'User-Agent': 'Bloxkeep-bot/1.0' } });
    if (!got.ok)
      throw new Error(`games ${got.status}`);
    for (const g of (await got.json())?.data ?? []) {
      if (!Number.isSafeInteger(g?.id) || typeof g.name !== 'string' || !g.name.trim())
        continue;
      // "[🌌] Ride A Pet" → "Ride A Pet": a game's name without its update marks and emoji.
      const name = g.name.replace(/[[\]()【】「」\p{Extended_Pictographic}️]+/gu, ' ').replace(/\s+/g, ' ').trim().slice(0, 60) || g.name.slice(0, 60);
      const place = Number.isSafeInteger(g.rootPlaceId) ? g.rootPlaceId : null;
      this.universes.set(g.id, { name, place });
      this.ctx.storage.sql.exec('INSERT OR REPLACE INTO universes (id, name, place, at) VALUES (?, ?, ?, ?)', g.id, name, place, now);
    }
  }

  beatEvery(count) {
    return beatEvery(count, Number(this.env.BEAT_BUDGET) || undefined);
  }

  /** One of the day's people: their id scrambled with the day's key, counted if the day's list hasn't it yet. */
  /** Notes a PC in the day's list (scrambled); whether it is new there today. person: counted among the day's people. */
  async notePerson(id, now, person = true) {
    const day = dayOf(now);
    if (this.dayKey?.day !== day) {
      this.dayKey = { day, key: crypto.randomUUID() + crypto.randomUUID() };
      await this.ctx.storage.put('dayKey', this.dayKey);
      this.ctx.storage.sql.exec('DELETE FROM seen WHERE day < ?', day);
    }
    const key = await scramble(this.dayKey.key, id);
    const fresh = this.ctx.storage.sql.exec('INSERT OR IGNORE INTO seen (day, key) VALUES (?, ?)', day, key).rowsWritten > 0;
    if (fresh && person)
      this.ctx.storage.sql.exec('INSERT INTO people (day, n) VALUES (?, 1) ON CONFLICT (day) DO UPDATE SET n = n + 1', day);
    return fresh;
  }

  /** How long a beat that says the next comes in `next` seconds keeps its app online (shorter in the checks). */
  onlineFor(next) {
    return Number(this.env.ONLINE_FOR_MS) || (next * GRACE + GRACE_SLACK_SECONDS) * 1000;
  }

  /** How many are online now; the ones that stopped saying so are forgotten on the way. */
  countHere(now = Date.now()) {
    for (const [id, h] of this.here) {
      if (now > h.until) {
        this.here.delete(id);
        this.ctx.storage.sql.exec('DELETE FROM online WHERE id = ?', id);
      }
    }
    return this.here.size;
  }

  /** Today's peak, raised when more are online than ever before today. */
  notePeak(count, now) {
    const day = dayOf(now);
    if (this.peak?.day !== day)
      this.peak = [...this.ctx.storage.sql.exec('SELECT * FROM peaks WHERE day = ?', day)][0] ?? { day, peak: 0, at: now };
    if (count <= this.peak.peak)
      return;
    this.peak = { day, peak: count, at: now };
    this.ctx.storage.sql.exec('INSERT OR REPLACE INTO peaks (day, peak, at) VALUES (?, ?, ?)', day, count, now);
  }

  /** What /online and the dashboard show: online now, by version and language, today's peak and the last days' peaks. */
  onlineNow() {
    const now = Date.now(), count = this.countHere(now);
    const tally = key => [...[...this.here.values()].reduce((m, h) => m.set(h[key], (m.get(h[key]) ?? 0) + 1), new Map())]
      .map(([name, n]) => ({ name, n })).sort((a, b) => b.n - a.n || String(a.name).localeCompare(String(b.name), 'en', { numeric: true }));
    const days = [];
    for (let n = DAYS_SHOWN - 1; n >= 0; n--)
      days.push(dayOf(now - n * 86_400_000));
    const peaks = new Map([...this.ctx.storage.sql.exec('SELECT * FROM peaks WHERE day >= ?', days[0])].map(p => [p.day, p]));
    const people = new Map([...this.ctx.storage.sql.exec('SELECT * FROM people WHERE day >= ?', days[0])].map(p => [p.day, p.n]));
    const installs = new Map([...this.ctx.storage.sql.exec('SELECT * FROM installs WHERE day >= ?', days[0])].map(p => [p.day, p.n]));
    const watchers = new Map([...this.ctx.storage.sql.exec('SELECT * FROM watchers WHERE day >= ?', days[0])].map(p => [p.day, p.n]));
    const ages = new Map(), why = new Map();
    for (const r of this.ctx.storage.sql.exec('SELECT * FROM ages WHERE day >= ?', days[0]))
      ages.set(r.day, { ...ages.get(r.day), [r.age]: r.n });
    for (const r of this.ctx.storage.sql.exec('SELECT * FROM removals WHERE day >= ?', days[0]))
      why.set(r.day, { ...why.get(r.day), [r.why]: r.n });
    const goneAges = new Map(), goneApps = new Map();
    for (const r of this.ctx.storage.sql.exec('SELECT * FROM removed_from WHERE day >= ?', days[0])) {
      const into = r.kind === 'age' ? goneAges : goneApps;
      into.set(r.day, { ...into.get(r.day), [r.value]: r.n });
    }
    // People: none counted yet today is 0; an earlier day without a number is one from before they were counted (null).
    const today = days.at(-1);
    const shown = days.map(day => ({ day, peak: peaks.get(day)?.peak ?? 0, at: peaks.get(day)?.at ?? null,
      people: people.get(day) ?? (day === today ? 0 : null), installs: installs.get(day) ?? 0, watchers: watchers.get(day) ?? 0, ages: ages.get(day) ?? {},
      removed: Object.values(why.get(day) ?? {}).reduce((a, n) => a + n, 0), why: why.get(day) ?? {},
      goneAges: goneAges.get(day) ?? {}, goneApps: goneApps.get(day) ?? {} }));
    return {
      now: count, watching: [...this.here.values()].filter(h => h.watching).length, at: new Date(now).toISOString(), forMinutes: Math.round(this.onlineFor(this.beatEvery(count)) / 60_000),
      today: shown.at(-1), days: shown, apps: tally('app'), languages: tally('lang'), community: (({ ranked, ...c }) => c)(this.community(now)),
    };
  }

  // ───────────────────────────── game feeds (feeds.js) ─────────────────────────────

  /** A message (new or edited) in a feed channel, kept as it came; the oldest go past RAW_KEPT. Shown in the apps: its card too. */
  keepRaw(d, kind) {
    const sql = this.ctx.storage.sql, now = Date.now(), raw = rawOf(d, kind);
    sql.exec('INSERT INTO feed_raw (channel, at, data) VALUES (?, ?, ?)', d.channel_id, now, JSON.stringify(raw));
    sql.exec('DELETE FROM feed_raw WHERE channel = ? AND rowid NOT IN (SELECT rowid FROM feed_raw WHERE channel = ? ORDER BY rowid DESC LIMIT ?)',
      d.channel_id, d.channel_id, RAW_KEPT);
    // An edit that says nothing of its words (a pin, an embed's picture loading) leaves the card as it was.
    if (kind === 'edit' && d.content === undefined && d.embeds === undefined && d.components === undefined)
      return;
    for (const card of this.keepCard(d.channel_id, raw, now))
      this.toFeedSockets({ t: 'card', card });
  }

  /**
   * A shown feed's cards for a kept message (the message's id, then id:1, id:2… for the others it holds), stored (the
   * newest CARDS_KEPT); none when the feed isn't shown or it says nothing. An edit that now holds fewer: the rest go.
   */
  keepCard(channel, raw, at) {
    const sql = this.ctx.storage.sql, feed = [...sql.exec('SELECT game FROM feeds WHERE channel = ?', channel)][0];
    if (!feed?.game || !raw.id || isNotice(raw))
      return [];
    // In the message's order, top first (newest first in the apps, so a millisecond apart).
    const cards = cardsOf(raw, at).map((made, i) => ({ id: i ? `${raw.id}:${i}` : raw.id, src: channel, game: gameId(feed.game), at: at - i, ...made }));
    for (const card of cards)
      sql.exec('INSERT OR REPLACE INTO feed_cards (channel, id, at, data) VALUES (?, ?, ?, ?)', channel, card.id, card.at, JSON.stringify(card));
    for (const old of [...sql.exec("SELECT id FROM feed_cards WHERE channel = ? AND (id = ? OR id LIKE ?)", channel, raw.id, `${raw.id}:%`)])
      if (!cards.some(c => c.id === old.id))
        this.dropCard(channel, old.id);
    sql.exec('DELETE FROM feed_cards WHERE channel = ? AND id NOT IN (SELECT id FROM feed_cards WHERE channel = ? ORDER BY at DESC LIMIT ?)',
      channel, channel, CARDS_KEPT);
    return cards;
  }

  /** A message deleted in a feed channel: its cards go, in the apps too. */
  dropCard(channel, id) {
    const sql = this.ctx.storage.sql;
    for (const { id: gone } of [...sql.exec("SELECT id FROM feed_cards WHERE channel = ? AND (id = ? OR id LIKE ?)", channel, id, `${id}:%`)]) {
      sql.exec('DELETE FROM feed_cards WHERE channel = ? AND id = ?', channel, gone);
      this.toFeedSockets({ t: 'gone', id: gone });
    }
  }

  /**
   * What an app is told when it connects (and all of them when a feed is shown or hidden): the games, their sources, the
   * cards.
   */
  async feedsNow() {
    const sql = this.ctx.storage.sql, games = new Map();
    for (const f of sql.exec('SELECT channel, game, title, place FROM feeds WHERE game IS NOT NULL ORDER BY at')) {
      const id = gameId(f.game);
      const g = games.get(id) ?? { id, name: f.game, place: null, sources: [] };
      g.place ??= f.place ?? null;
      g.sources.push({ id: f.channel, title: f.title ?? '' });
      games.set(id, g);
    }
    const cards = [...sql.exec('SELECT c.data FROM feed_cards c JOIN feeds f ON f.channel = c.channel WHERE f.game IS NOT NULL ORDER BY c.at DESC')]
      .map(r => JSON.parse(r.data));
    return { t: 'feeds', games: [...games.values()], cards };
  }

  /** An app listening for game feeds (worker.js /feeds/connect): no key, it only listens; told everything at once. */
  async feedSocket() {
    if (this.ctx.getWebSockets('feeds').length >= Number(this.env.MAX_FEED_SOCKETS ?? MAX_FEED_SOCKETS))
      return new Response('busy', { status: 503 });
    const now = await this.feedsNow();
    const [client, server] = Object.values(new WebSocketPair());
    this.ctx.acceptWebSocket(server, ['feeds']);
    server.serializeAttachment({ feeds: true });
    server.send(JSON.stringify(now));
    return new Response(null, { status: 101, webSocket: client });
  }

  toFeedSockets(message) {
    const text = JSON.stringify(message);
    for (const ws of this.ctx.getWebSockets('feeds'))
      try {
        ws.send(text);
      } catch {} // gone meanwhile
  }

  /** What a feed channel kept, newest first: the dashboard key's /feeds/raw.json, and /feed raw. */
  feedRaw(channel) {
    return [...this.ctx.storage.sql.exec('SELECT at, data FROM feed_raw WHERE channel = ? ORDER BY rowid DESC', channel)]
      .map(r => ({ keptAt: new Date(r.at).toISOString(), ...JSON.parse(r.data) }));
  }

  /** /feed, Bloxkeep's developers only: a hidden channel per source, and what arrived in each. */
  async feedCommand(i, reply) {
    const mine = content => reply({ content: content.slice(0, 2000) }, true);
    if (!await this.isDeveloper(i.member?.user?.id ?? i.user?.id))
      return mine("Only Bloxkeep's developers can use this.");
    if (!i.guild_id)
      return mine('In a server only.');
    const sub = i.data.options?.[0], opt = n => sub?.options?.find(o => o.name === n)?.value;
    const sql = this.ctx.storage.sql;
    // Message Content refused before: asked for again (turned on since, perhaps); refused again, the bot goes on without.
    const contentNote = this.noContent
      ? "\nMessage Content is off: messages arrive, but their text and embeds come empty. Turn it on (Developer Portal → Bot → Message Content Intent); the bot asks for it again at your next /feed."
      : '';
    if (this.noContent) {
      this.noContent = false;
      await this.ctx.storage.delete('noContent');
      this.drop(4000);
      this.connect().catch(() => {});
    }
    if (sub?.name === 'new') {
      const me = await api(this.env, 'GET', '/users/@me');
      const bot = me.ok ? (await me.json()).id : null;
      if (!bot)
        return mine("Couldn't ask Discord who the bot is. Try again.");
      const made = await makeFeedChannel((m, path, body) => api(this.env, m, path, body), i.guild_id, bot, opt('name'), opt('bot') ?? null);
      if (made.error === 'name')
        return mine('Give it a name with letters or digits, like shindo-spawn.');
      if (made.error)
        return mine(made.refused
          ? "Discord refused: the bot needs Manage Channels in this server (Server Settings → Roles → its role). Give it that, then run this again."
          : `Discord refused (${made.error}). Try again.`);
      sql.exec('INSERT OR REPLACE INTO feeds (channel, guild, name, at) VALUES (?, ?, ?, ?)', made.channel, i.guild_id, made.name, Date.now());
      this.feeds.add(made.channel);
      this.log('feed', `${made.made ? 'made' : 'kept'} ${made.name}`);
      return mine(`${made.made ? 'Made' : 'Already there:'} <#${made.channel}>, hidden, under Feeds.${made.bot ? ` <@${made.bot}> may post there.` : ''} Bring a source into it: Follow their channel into it, or invite their bot and have it post there. Then /feed raw shows what came.${contentNote}`);
    }
    if (sub?.name === 'list') {
      await this.dropGoneFeeds(true);
      const rows = [...sql.exec(`SELECT f.channel, f.name, f.game, f.title, COUNT(r.at) AS n, MAX(r.at) AS last FROM feeds f
        LEFT JOIN feed_raw r ON r.channel = f.channel WHERE f.guild = ? GROUP BY f.channel ORDER BY f.at`, i.guild_id)];
      if (!rows.length)
        return mine(`No feed channels yet: /feed new makes one.${contentNote}`);
      return mine(rows.map(r => `<#${r.channel}>: ${r.n ? `${r.n} kept, last <t:${Math.floor(r.last / 1000)}:R>` : 'nothing yet'}${
        r.game ? ` · in Bloxkeep: ${r.game} › ${r.title}` : ''}`).join('\n') + `\n${this.ctx.getWebSockets('feeds').length} apps listening.` + contentNote);
    }
    if (sub?.name === 'prices') {
      const done = await this.refreshPrices(true);
      return mine(done.map(d => d.error
        ? `${d.source.name}: couldn't read it (${d.error}). The last list stays (${d.n} items); tried again in an hour.`
        : `${d.source.name}: ${d.n} items${d.changed ? ', new in the apps\' Wiki tab' : ', nothing changed'}. Next read in a day.`).join('\n') || 'No price lists.');
    }
    const channel = opt('channel');
    if (!this.feeds.has(channel))
      return mine(`<#${channel}> isn't a feed channel. /feed list shows them.`);
    if (sub?.name === 'raw') {
      const kept = this.feedRaw(channel), key = await dashboardKey(this.env.DISCORD_TOKEN);
      const link = key ? `\nAll of it, as it came: ${this.env.PUBLIC_URL || PUBLIC_URL}/feeds/raw.json?key=${key}&channel=${channel}` : '';
      if (!kept.length)
        return mine(`Nothing has arrived in <#${channel}> yet.${contentNote}`);
      return mine(`<#${channel}>, newest first:\n${kept.slice(0, 8).map(r => `• ${rawLine(r)}`).join('\n')}${link}${contentNote}`);
    }
    if (sub?.name === 'show') {
      const game = String(opt('game') ?? '').trim(), title = String(opt('title') ?? '').trim(), place = opt('place') ?? null;
      if (!gameId(game))
        return mine('Give the game a name with letters or digits, like Blox Fruits.');
      // The game's place, said once, goes for all its feeds (that game's only: 2026-11-06 Deepwoken's went to Blox Fruits').
      sql.exec('UPDATE feeds SET game = ?, title = ?, place = ? WHERE channel = ?', game, title, place, channel);
      if (place)
        for (const f of [...sql.exec('SELECT channel, game FROM feeds WHERE game IS NOT NULL AND channel != ?', channel)])
          if (gameId(f.game) === gameId(game))
            sql.exec('UPDATE feeds SET place = ? WHERE channel = ?', place, f.channel);
      // What it kept already shows at once, oldest first.
      sql.exec('DELETE FROM feed_cards WHERE channel = ?', channel);
      for (const r of [...sql.exec('SELECT at, data FROM feed_raw WHERE channel = ? ORDER BY rowid', channel)])
        this.keepCard(channel, JSON.parse(r.data), r.at);
      this.toFeedSockets(await this.feedsNow());
      const shown = [...sql.exec('SELECT COUNT(*) AS n FROM feed_cards WHERE channel = ?', channel)][0].n;
      this.log('feed', `shown ${game} · ${title}`);
      return mine(`<#${channel}> shows in Bloxkeep under ${game} as “${title}”${shown ? ` (${shown} already there)` : ''}. Open apps get it now.`);
    }
    if (sub?.name === 'hide') {
      sql.exec('UPDATE feeds SET game = NULL WHERE channel = ?', channel);
      sql.exec('DELETE FROM feed_cards WHERE channel = ?', channel);
      this.toFeedSockets(await this.feedsNow());
      return mine(`<#${channel}> no longer shows in Bloxkeep. What it gets is still kept here (/feed raw).`);
    }
    if (sub?.name === 'remove') {
      await this.forgetFeed(channel);
      return mine(`<#${channel}> is no longer a feed: what it got is forgotten. The channel itself stays; delete it in Discord if you like.`);
    }
    return mine('Unknown /feed command.');
  }

  // ───────────────────────────── the community server ─────────────────────────────

  /** /setup: answered "thinking…" at once (worker.js); the work goes on here and the answer is edited when it's done. */
  startSetup(i) {
    const work = this.runSetup(i).catch(e => this.log('setup failed', String(e?.message ?? e).slice(0, 200)));
    this.ctx.waitUntil?.(work);
  }

  async runSetup(i) {
    const answer = content => api(this.env, 'PATCH', `/webhooks/${i.application_id}/${i.token}/messages/@original`, { content: content.slice(0, 2000), allowed_mentions: { parse: [] } });
    // Only Bloxkeep's developers, whoever else manages the server.
    const who = i.member?.user?.id ?? i.user?.id;
    if (!await this.isDeveloper(who)) {
      await answer("Only Bloxkeep's developers can set up a server with this.");
      return;
    }
    const bot = (await (await api(this.env, 'GET', '/users/@me')).json()).id;
    const result = await setupServer(this.env, i.guild_id, bot, who);
    this.ctx.storage.sql.exec('INSERT OR REPLACE INTO traps (guild, channel, exempt, owner, log) VALUES (?, ?, ?, ?, ?)',
      i.guild_id, result.trap.channel, JSON.stringify(result.trap.exempt), result.trap.owner, result.modLog);
    this.traps.set(i.guild_id, { guild: i.guild_id, channel: result.trap.channel, exempt: result.trap.exempt, owner: result.trap.owner, log: result.modLog });
    if (result.count && i.guild_id === this.env.COMMUNITY_GUILD)
      await this.ctx.storage.put('countChannel', { ...result.count, at: 0, looked: Date.now() });
    // The bot's own news in #roblox-updates, pinging @Roblox updates, and its board there, pinned.
    if (result.updates) {
      const sql = this.ctx.storage.sql;
      sql.exec('INSERT OR REPLACE INTO subs (guild, channel, role, roblox, outages, bloxkeep, locale) VALUES (?, ?, ?, 1, 1, 1, ?)',
        i.guild_id, result.updates, result.pings, 'en-US');
      if (![...sql.exec("SELECT guild FROM boards WHERE guild = ? AND kind = 'status'", i.guild_id)].length) {
        const board = await this.boardBody('status', lang('en-US'), await this.snapshot());
        const res = await api(this.env, 'POST', `/channels/${result.updates}/messages`, board);
        if (res.ok) {
          const message = (await res.json()).id;
          sql.exec("INSERT OR REPLACE INTO boards (guild, kind, channel, message, locale, shown) VALUES (?, 'status', ?, ?, ?, ?)",
            i.guild_id, result.updates, message, 'en-US', await boardShown(board));
          await api(this.env, 'PUT', `/channels/${result.updates}/pins/${message}`);
          result.made.push('board in #roblox-updates');
        } else {
          result.failed.push(`board: HTTP ${res.status}`);
        }
      }
    }
    this.log('setup', `${result.made.length} made, ${result.failed.length} failed`);
    await answer([
      result.made.length ? `Done. Made: ${result.made.join(', ')}.` : 'Done: everything was already there.',
      ...(result.failed.length ? [`Couldn't: ${result.failed.join('; ')}`] : []),
    ].join('\n'));
  }

  /**
   * A message in a server: posted in that server's trap channel by anyone but its owner, a moderator, an admin or a
   * bot, it gets its sender banned, with their messages from the last hour deleted, and says so in #mod-log.
   */
  async trap(d) {
    const t = d.guild_id ? this.traps.get(d.guild_id) : null;
    if (!t || d.channel_id !== t.channel || d.author?.bot || d.webhook_id)
      return;
    const user = d.author?.id;
    if (!user || user === t.owner || (d.member?.roles ?? []).some(r => t.exempt.includes(r)))
      return;
    const key = `${d.guild_id}/${user}`;
    if ((this.banned ??= new Set()).has(key))
      return; // several messages at once: one ban
    this.banned.add(key);
    setTimeout(() => this.banned.delete(key), 10 * 60_000);
    const res = await api(this.env, 'PUT', `/guilds/${d.guild_id}/bans/${user}`, { delete_message_seconds: 3600 },
      { 'X-Audit-Log-Reason': encodeURIComponent(TRAP_REASON) });
    this.log('trap', `${d.guild_id} HTTP ${res.status}`);
    if (res.ok)
      await this.countTrapped(d.guild_id, t.channel).catch(() => {});
    if (!t.log)
      return;
    const name = String(d.author?.username ?? '').replace(/[\\*_`~|>]/g, m => `\\${m}`);
    await api(this.env, 'POST', `/channels/${t.log}/messages`, {
      embeds: [{
        title: res.ok ? 'Banned by the trap' : "The trap couldn't ban",
        color: res.ok ? 0xED4245 : 0xFEE75C,
        description: `<@${user}> (${name}) posted in <#${t.channel}>.` + (res.ok
          ? ' Their messages from the last hour were deleted.'
          : ` Discord answered HTTP ${res.status}: the bot needs Ban Members, and its role above the member's roles.`),
        footer: { text: 'Bloxkeep · Trap' }, timestamp: new Date().toISOString(),
      }],
      allowed_mentions: { parse: [] },
    });
  }

  /**
   * A new post in the community server's #ideas forum (its first message has the thread's own id): Workers AI reads
   * it once (ideas.js) and the bot answers in the thread, then puts 👍 and 👎 on the post for votes.
   */
  async idea(d) {
    const guild = this.env.COMMUNITY_GUILD;
    if (!aiOf(this.env) || !guild || d.guild_id !== guild || d.id !== d.channel_id || d.author?.bot || d.webhook_id)
      return;
    if ((this.ideasSeen ??= new Set()).has(d.id) || await this.ctx.storage.get(`idea:${d.id}`))
      return;
    this.ideasSeen.add(d.id);
    const forum = await this.ideasForum();
    if (!forum)
      return;
    const res = await api(this.env, 'GET', `/channels/${d.channel_id}`);
    const thread = res.ok ? await res.json() : null;
    if (thread?.parent_id !== forum.id)
      return;
    await this.ctx.storage.put(`idea:${d.id}`, Date.now());
    const day = new Date().toISOString().slice(0, 10);
    const used = (await this.ctx.storage.get('ideas-day')) ?? {};
    const count = used.day === day ? used.count : 0;
    if (count >= (Number(this.env.IDEAS_PER_DAY) || IDEAS_PER_DAY)) {
      this.log('idea', `skipped ${d.id}: the day's ${count} ideas are used`);
      return;
    }
    await this.ctx.storage.put('ideas-day', { day, count: count + 1 });
    api(this.env, 'POST', `/channels/${d.channel_id}/typing`).catch(() => {});
    const names = new Map((forum.available_tags ?? []).map(t => [t.id, t.name]));
    const post = {
      title: String(thread.name ?? ''),
      text: String(d.content ?? ''),
      tags: (thread.applied_tags ?? []).map(id => names.get(id)).filter(Boolean),
    };
    const idea = await readIdea(this.env, await this.features(), post, await this.book(), () => this.mayPay());
    const sent = await api(this.env, 'POST', `/channels/${d.channel_id}/messages`, ideaMessage(idea, d.id));
    const reacted = [];
    for (const emoji of ['👍', '👎'])
      reacted.push((await api(this.env, 'PUT', `/channels/${d.channel_id}/messages/${d.id}/reactions/${encodeURIComponent(emoji)}/@me`)).status);
    this.log('idea', `${d.id} ${idea.lang} ${idea.size} by ${idea.by}${idea.missed ? ` (${idea.missed})` : ''}: answer HTTP ${sent.status}, votes HTTP ${reacted.join('/')}`
      + (sent.status === 403 ? ' (the bot needs Send Messages in Threads in #ideas)' : '')
      + (reacted.includes(403) ? ' (the bot needs Add Reactions in #ideas)' : ''));
  }

  /**
   * The community server's channels, asked Discord at most hourly; the last list while it can't be. A message from a
   * channel the list doesn't have (one made or remade since) asks again, at most once a minute (posts in forums, which
   * the list never has, would otherwise ask on every message).
   */
  async communityChannels(seen = null) {
    const age = this.channelsAt ? Date.now() - this.channelsAt : Infinity;
    const unknown = seen && Array.isArray(this.channelsList) && !this.channelsList.some(c => c.id === seen);
    if (age < 3600_000 && !(unknown && age >= 60_000))
      return this.channelsList ?? [];
    const res = await api(this.env, 'GET', `/guilds/${this.env.COMMUNITY_GUILD}/channels`);
    if (res.ok) {
      this.channelsList = await res.json();
      this.channelsAt = Date.now();
    }
    return Array.isArray(this.channelsList) ? this.channelsList : [];
  }

  /** The community server's #ideas forum (its id and tags). */
  async ideasForum() {
    return (await this.communityChannels()).find(c => c.type === 15 && /\bideas?\b/i.test(c.name ?? '')) ?? null;
  }

  /** What Bloxkeep does now, for the model: the README's features, read again every few hours. */
  async features() {
    if (this.featuresText && Date.now() - this.featuresAt < FEATURES_EVERY)
      return this.featuresText;
    try {
      this.featuresText = await readFeatures(this.env);
      this.featuresAt = Date.now();
    } catch (e) {
      this.log('idea', `README not read: ${e.message}`);
    }
    return this.featuresText ?? '';
  }

  /** The knowledge book (asks.js), read again every BOOK_EVERY; the last one read while it can't be. */
  /**
   * Whether the paid model (ideas.js complete) may answer once more today: true, and counted, while the day's
   * PAID_PER_DAY (UTC) aren't used; the first time they are, a log line says so.
   */
  async mayPay() {
    const day = new Date().toISOString().slice(0, 10), most = Number(this.env.PAID_PER_DAY) || PAID_PER_DAY;
    const used = (await this.ctx.storage.get('paid-day')) ?? {};
    const n = used.day === day ? used.n : 0;
    if (n >= most) {
      if (!used.full)
        await this.ctx.storage.put('paid-day', { day, n, full: true });
      if (!used.full)
        this.log('ask', `the day's ${most} paid answers are used: only the free model answers until tomorrow (UTC)`);
      return false;
    }
    await this.ctx.storage.put('paid-day', { day, n: n + 1 });
    return true;
  }

  /** Roblox's most played games now (asks.js topGames), read at most every TOP_EVERY; empty when Roblox can't be read. */
  async topGames() {
    if (this.topAt && Date.now() - this.topAt < TOP_EVERY)
      return this.topList ?? [];
    try {
      this.topList = await topGames(this.env);
    } catch (e) {
      this.log('ask', `top games not read: ${e.message}`);
    }
    this.topAt = Date.now();
    return this.topList ?? [];
  }

  /**
   * The book's notes closest to a message (asks.js nearestNotes), often none. The notes' vectors are made once for each
   * book read and kept in the object. Nothing when Workers AI can't be asked: the whole book is still there.
   */
  async nearNotes(book, text) {
    if (!book || text.length < 3)
      return [];
    try {
      if (this.notesOf?.book !== book) {
        const notes = sectionsOf(book);
        this.notesOf = { book, notes, vectors: await embedTexts(this.env, notes.map(n => n.text)) };
      }
      const [vector] = await embedTexts(this.env, [text.slice(0, 1000)]);
      return nearestNotes(this.notesOf.notes, this.notesOf.vectors, vector);
    } catch (e) {
      this.log('ask', `notes not searched: ${e.message}`);
      return [];
    }
  }

  /**
   * A web search before the answer (asks.js searchWeb) for a message the book has no note for and that asks something
   * (webQuery): {lines} found, {why} when it wasn't searched, or null when there's nothing to search. Within the day's
   * WEB_PER_DAY in all (kept on disk) and WEB_PER_PERSON for one person; none for the rest of the day once Exa says the
   * month's searches are used (HTTP 402).
   */
  async webSearch(text, history, name, who, day, notes) {
    if (!this.env.EXA_API_KEY || notes.length)
      return null;
    const query = webQuery(text, history, name);
    if (!query)
      return null;
    if (this.webOut === day)
      return { why: "Exa's searches are used" };
    const used = (await this.ctx.storage.get('web-day')) ?? {};
    const count = used.day === day ? used.n : 0;
    if (count >= (Number(this.env.WEB_PER_DAY) || WEB_PER_DAY))
      return { why: `the day's ${count} searches are used` };
    if (this.webBy?.day !== day)
      this.webBy = { day, by: new Map() };
    const theirs = this.webBy.by.get(who) ?? 0;
    if (theirs >= WEB_PER_PERSON)
      return { why: `their ${theirs} searches today are used` };
    this.webBy.by.set(who, theirs + 1);
    await this.ctx.storage.put('web-day', { day, n: count + 1 });
    try {
      return { query, lines: await searchWeb(this.env, query) };
    } catch (e) {
      if (/HTTP 402$/.test(e.message))
        this.webOut = day;
      return { why: e.message };
    }
  }

  async book() {
    if (this.bookAt && Date.now() - this.bookAt < BOOK_EVERY)
      return this.bookText ?? '';
    try {
      this.bookText = await readBook(this.env);
    } catch (e) {
      this.log('ask', `book not read: ${e.message}`);
    }
    this.bookAt = Date.now();
    return this.bookText ?? '';
  }

  /**
   * A message in the community server where the bot talks (asks.js): every message in the chat channel that isn't
   * for someone else, a mention in a #help post; a mention anywhere else gets a pointer. Not a new #ideas post (idea
   * answers those). One per person every ASK_GAP. Past ASKS_PER_DAY answers a day, or ASKS_PER_PERSON for one person (not
   * Bloxkeep's developers), only the free models answer: never the paid one, never silence because of a count.
   */
  async ask(d) {
    const guild = this.env.COMMUNITY_GUILD, me = this.env.DISCORD_APP_ID, who = d.author?.id;
    if (!aiOf(this.env) || !guild || d.guild_id !== guild || d.author?.bot || d.webhook_id || !who)
      return;
    // A message is looked at once, also across a restart: a deploy or eviction loses the object's memory, and the
    // resumed connection then hands over again what came since the last saved sequence number (a message answered
    // twice, a person muted and told so twice). The ids it went on to answer are kept in storage.
    this.asksSeen ??= new Set((await this.ctx.storage.get('asks-seen')) ?? []);
    if (this.asksSeen.has(d.id))
      return;
    this.asksSeen.add(d.id);
    if (this.asksSeen.size > 500)
      this.asksSeen = new Set([...this.asksSeen].slice(-100));
    const mentioned = (d.mentions ?? []).some(u => u.id === me);
    const places = placesOf(await this.communityChannels(d.channel_id));
    let place = 'chat';
    if (d.channel_id !== places.chat) {
      if (!mentioned)
        return;
      const res = await api(this.env, 'GET', `/channels/${d.channel_id}`);
      place = placeOf(places, d.channel_id, res.ok ? (await res.json()).parent_id ?? null : null, d.id === d.channel_id);
      if (place === 'idea')
        return;
      if (place === 'other') {
        const now = Date.now(), last = (this.pointedAt ??= new Map()).get(who) ?? 0;
        if (now - last >= POINTER_GAP) {
          this.pointedAt.set(who, now);
          const sent = await api(this.env, 'POST', `/channels/${d.channel_id}/messages`, pointerMessage(places, d.id));
          this.log('ask', `${d.id} outside the places: pointer HTTP ${sent.status}`);
        }
        return;
      }
    } else {
      // In the chat channel, people talking to each other are left alone, and so is a message with no words.
      const toOthers = (d.mentions ?? []).some(u => u.id !== me && !u.bot)
        || (d.referenced_message && d.referenced_message.author?.id !== me && !d.referenced_message.author?.bot);
      if (!mentioned && toOthers)
        return;
      if (!questionOf(d.content, me) && !(d.attachments ?? []).length && !(d.sticker_items ?? []).length)
        return;
    }

    const now = Date.now(), last = (this.askedAt ??= new Map()).get(who) ?? 0;
    // Spam, measured: a short time out and one light line, instead of an answer.
    const said = [...((this.said ??= new Map()).get(who) ?? []).filter(m => now - m.at < 120_000),
      { at: now, text: String(d.content ?? '').trim().toLowerCase() || (d.sticker_items ?? []).map(s => s.id).join() }];
    this.said.set(who, said.slice(-10));
    if (this.said.size > 300)
      for (const [id, list] of this.said)
        if (now - (list.at(-1)?.at ?? 0) > 120_000)
          this.said.delete(id);
    const spam = spamOf(said, now);
    const spamUntil = spam ? await this.mute(d, `spam: ${spam}`) : 0;
    if (spamUntil) {
      await this.ctx.storage.put('asks-seen', [...this.asksSeen].slice(-100));
      const line = await api(this.env, 'POST', `/channels/${d.channel_id}/messages`, spamLine(d.content, null, d.id, muteNotice(who, spamUntil, d.content)));
      this.log('ask', `${d.id} ${place}: muted for spam (${spam}), line HTTP ${line.status}`);
      return;
    }
    if (now - last < (Number(this.env.ASK_GAP_MS) || ASK_GAP)) {
      this.log('ask', `skipped ${d.id}: the same person wrote ${Math.round((now - last) / 1000)} s ago`);
      return;
    }
    const day = new Date(now).toISOString().slice(0, 10);
    const used = (await this.ctx.storage.get('asks-day')) ?? {};
    const count = used.day === day ? used.count : 0;
    const person = (await this.ctx.storage.get(`who:${who}`)) ?? null;
    const theirs = person?.day === day ? person.n : 0;
    const freeOnly = count >= (Number(this.env.ASKS_PER_DAY) || ASKS_PER_DAY) ? `the day's ${count} answers are used`
      : theirs >= (Number(this.env.ASKS_PER_PERSON) || ASKS_PER_PERSON) && !await this.isDeveloper(who) ? `their ${theirs} answers today are used` : '';
    this.askedAt.set(who, now);
    await this.ctx.storage.put('asks-seen', [...this.asksSeen].slice(-100));
    for (const [id, at] of this.askedAt)
      if (now - at > ASK_GAP)
        this.askedAt.delete(id);
    await this.ctx.storage.put('asks-day', { day, count: count + 1 });
    if (used.day !== day)
      this.forgetOldPeople(now).catch(() => {});
    api(this.env, 'POST', `/channels/${d.channel_id}/typing`).catch(() => {});

    const [history, emojis, book, features, snap, pictures, top, notes] = await Promise.all([
      this.recentLines(d, place, now), this.communityEmojis(), this.book(), this.features(), this.snapshot().catch(() => null),
      picturesOf(d.attachments), this.topGames(), this.book().then(b => this.nearNotes(b, questionOf(d.content, me))),
    ]);
    const web = await this.webSearch(questionOf(d.content, me), history, nameOf(d), who, day, notes);
    const noMute = place === 'chat' && person ? await this.muteBlock(d) : '';
    const live = [`Today: ${day} (UTC).`, ...presenceLines(snap, this.countHere(now)).slice(0, -1),
      ...(top.length ? ['', "Most played on Roblox now (Roblox's Top Playing Now chart, players in game):", ...top] : [])].join('\n');
    const commands = words('en').cmds.map(([c, t]) => `${c}: ${t}`).join('\n')
      + '\n/pc status, /pc preset, /pc close, /pc switch, /pc screenshot, /pc watch, /pc link, /pc unlink';
    let got;
    try {
      got = await answer(this.env, { book, features, live, places, commands, emoji: emojiList(emojis) }, {
        history, message: lineOf(d, me), name: nameOf(d), person, place, pictures, notes, web, noMute, mayPay: freeOnly ? async () => false : () => this.mayPay(), now,
      });
    } catch (e) {
      // No model could answer: say so (once an hour per person) instead of going quiet.
      const told = (this.toldOut ??= new Map()).get(who) ?? 0;
      if (now - told >= OUT_EVERY) {
        for (const [id, at] of this.toldOut)
          if (now - at >= OUT_EVERY)
            this.toldOut.delete(id);
        this.toldOut.set(who, now);
        const out = await api(this.env, 'POST', `/channels/${d.channel_id}/messages`, outMessage(d.content, person?.note, d.id));
        e.message += `; told them so, HTTP ${out.status}`;
      }
      throw e;
    }
    let sent = null, reacted = null, muted = '', until = 0;
    // The model's mute: only someone it has talked with before, never for a first message. Words written for a time
    // out that didn't happen ("take 5 more minutes") would be a lie: they're left out.
    if (got.mute && place === 'chat') {
      until = person && !noMute ? await this.mute(d, `the AI: ${got.reply || '(no words)'}`) : 0;
      muted = until ? ', muted' : `, not muted (${!person ? 'new' : noMute || 'Discord refused'})${got.reply ? ', its words left out' : ''}`;
      if (!until)
        got.reply = '';
    }
    const notice = until ? muteNotice(who, until, d.content, got.reply) : '';
    if (got.reply || notice)
      sent = await api(this.env, 'POST', `/channels/${d.channel_id}/messages`, answerMessage(got.reply, d.id, notice));
    // A GIF the model asked for, in the chat channel only, after the words (or as the answer when there are none).
    let gif = '';
    if (got.gif && place === 'chat' && this.env.GIPHY_API_KEY) {
      const hour = Math.floor(now / 3600_000);
      if ((this.gifHour?.hour === hour ? this.gifHour.n : 0) >= GIFS_PER_HOUR) {
        gif = `, no gif "${got.gif}" (the hour's ${GIFS_PER_HOUR} are used)`;
      } else {
        this.gifHour = { hour, n: (this.gifHour?.hour === hour ? this.gifHour.n : 0) + 1 };
        try {
          const posted = await api(this.env, 'POST', `/channels/${d.channel_id}/messages`, gifMessage(await findGif(this.env, got.gif), got.reply ? null : d.id));
          gif = `, gif "${got.gif}" HTTP ${posted.status}`;
        } catch (e) {
          gif = `, no gif "${got.gif}" (${e.message})`;
        }
      }
    }
    // A reaction only where one fits the message (the model's "mood"): never on a question, a problem, someone upset.
    const fits = REACT_MOODS.includes(got.mood);
    const reaction = got.react && fits ? reactionOf(got.react, emojis) : null;
    const dropped = got.react && !fits ? `, react "${got.react}" left off (${got.mood || 'no mood'})` : '';
    if (reaction)
      reacted = await api(this.env, 'PUT', `/channels/${d.channel_id}/messages/${d.id}/reactions/${encodeURIComponent(reaction)}/@me`);
    await this.ctx.storage.put(`who:${who}`, { seen: now, note: got.note || person?.note || '', day, n: theirs + 1 });
    if (got.gap) {
      const gaps = ((await this.ctx.storage.get('gaps')) ?? []).filter(g => now - g.at < GAPS_FOR);
      gaps.push({ at: now, topic: got.gap });
      await this.ctx.storage.put('gaps', gaps.slice(-GAPS_KEPT));
    }
    const tokens = got.tokens ? `, ${got.tokens.cached}/${got.tokens.read} tokens cached` : '';
    const pics = pictures.seen.length || pictures.skipped ? `, ${pictures.seen.length} picture(s) seen${pictures.skipped ? `, ${pictures.skipped} not` : ''}` : '';
    this.log('ask', `${d.id} ${place} by ${got.by}${got.missed ? ` (${got.missed})` : ''}${book ? '' : ' without the book'}${notes.length ? `, beside it ${notes.map(n => `"${n.title}"`).join(', ')}` : ''}${got.section ? `, section "${got.section}"` : ''}${web ? (web.lines ? `, web: ${web.lines.length} result(s)` : `, web not searched (${web.why})`) : ''}${freeOnly ? `, free models only (${freeOnly})` : ''}${pics}${tokens}`
      + `${got.looked ? `, looked up "${got.looked}"${got.lookupError ? ` (${got.lookupError})` : ''}` : ''}: `
      + `${sent ? `answer HTTP ${sent.status}` : 'no answer'}${muted}${gif}${dropped}${reacted ? `, react HTTP ${reacted.status}` : ''}`
      + (sent?.status === 403 ? ' (the bot needs Send Messages there)' : '') + (reacted?.status === 403 ? ' (the bot needs Add Reactions there)' : ''));
  }

  /**
   * Why the sender of `d` can't be timed out now, or '' when they can: Bloxkeep's developers, the server's owner and
   * its moderators (the trap's exempt roles) never; someone timed out already not again until it ends (their messages
   * sent just before it still come in); anyone else up to MUTES_PER_DAY times a day.
   */
  async muteBlock(d) {
    const who = d.author?.id, day = new Date().toISOString().slice(0, 10), t = this.traps.get(d.guild_id);
    if (!who || who === t?.owner || (d.member?.roles ?? []).some(r => t?.exempt?.includes(r)) || await this.isDeveloper(who))
      return 'a developer or moderator';
    const done = (await this.ctx.storage.get('muted')) ?? {};
    if ((done.until?.[who] ?? 0) > Date.now())
      return 'timed out right now';
    const times = (done.day === day ? done.ids : []).filter(id => id === who).length;
    return times >= MUTES_PER_DAY ? `timed out ${times} times today already` : '';
  }

  /**
   * A 5-minute time out for the sender of `d` in the community server, when muteBlock allows it. Said in #mod-log.
   * When it ends (a time) once Discord has done it, else false.
   */
  async mute(d, why) {
    const who = d.author?.id, day = new Date().toISOString().slice(0, 10), t = this.traps.get(d.guild_id);
    if (await this.muteBlock(d))
      return false;
    const done = (await this.ctx.storage.get('muted')) ?? {}, now = Date.now();
    const ends = Object.fromEntries(Object.entries(done.until ?? {}).filter(([, at]) => at > now));
    const until = now + (Number(this.env.MUTE_FOR_MS) || MUTE_FOR); // shorter only in tests
    await this.ctx.storage.put('muted', { day, ids: [...(done.day === day ? done.ids : []), who], until: { ...ends, [who]: until } });
    const res = await api(this.env, 'PATCH', `/guilds/${d.guild_id}/members/${who}`,
      { communication_disabled_until: new Date(until).toISOString() },
      { 'X-Audit-Log-Reason': encodeURIComponent(`Bloxkeep bot, 5 minutes: ${why}`.slice(0, 400)) });
    this.log('mute', `${d.id} HTTP ${res.status}: ${why.slice(0, 120)}`);
    if (t?.log) {
      const name = String(d.author?.username ?? '').replace(/[\\*_`~|>]/g, m => `\\${m}`);
      await api(this.env, 'POST', `/channels/${t.log}/messages`, {
        embeds: [{
          title: res.ok ? 'Muted 5 minutes by the bot' : "The bot couldn't mute",
          color: res.ok ? 0xFEE75C : 0xED4245,
          description: `<@${who}> (${name}) in <#${d.channel_id}>: ${why.slice(0, 300)}` + (res.ok ? ''
            : ` Discord answered HTTP ${res.status}: the bot needs Timeout Members, and its role above the member's roles.`),
          footer: { text: 'Bloxkeep · Chat' }, timestamp: new Date().toISOString(),
        }],
        allowed_mentions: { parse: [] },
      }).catch(() => {});
    }
    return res.ok ? until : false;
  }

  /**
   * The messages before `d` the model reads: the last HISTORY within HISTORY_FOR, oldest first; in a #help post its
   * first message too (the question). Needs Read Message History; nothing when that's refused.
   */
  async recentLines(d, place, now) {
    const me = this.env.DISCORD_APP_ID;
    const res = await api(this.env, 'GET', `/channels/${d.channel_id}/messages?before=${d.id}&limit=${HISTORY}`);
    let list = res.ok ? await res.json() : [];
    list = (Array.isArray(list) ? list : []).filter(m => !m.timestamp || now - Date.parse(m.timestamp) < HISTORY_FOR).reverse();
    if (place === 'help' && d.id !== d.channel_id && !list.some(m => m.id === d.channel_id)) {
      const first = await api(this.env, 'GET', `/channels/${d.channel_id}/messages/${d.channel_id}`);
      if (first.ok)
        list.unshift(await first.json());
    }
    return list.map(m => lineOf(m, me));
  }

  /** People not talked with for FORGET_AFTER: forgotten (once a day). */
  async forgetOldPeople(now) {
    const gone = [...(await this.ctx.storage.list({ prefix: 'who:' }))].filter(([, p]) => now - (p?.seen ?? 0) > FORGET_AFTER).map(([k]) => k);
    for (let i = 0; i < gone.length; i += 128)
      await this.ctx.storage.delete(gone.slice(i, i + 128));
    const gaps = (await this.ctx.storage.get('gaps')) ?? [];
    const kept = gaps.filter(g => now - g.at < GAPS_FOR);
    if (kept.length < gaps.length)
      await this.ctx.storage.put('gaps', kept);
  }

  /** The community server's custom emoji, asked Discord at most hourly. */
  async communityEmojis() {
    if (this.emojisAt && Date.now() - this.emojisAt < 3600_000)
      return this.emojis ?? [];
    const res = await api(this.env, 'GET', `/guilds/${this.env.COMMUNITY_GUILD}/emojis`);
    if (res.ok)
      this.emojis = await res.json();
    this.emojisAt = Date.now();
    return Array.isArray(this.emojis) ? this.emojis : [];
  }

  /** The trap's post shows how many it has caught: the server's bans for the trap's reason, counted again after each. */
  async countTrapped(guild, channel) {
    const get = async path => {
      const res = await api(this.env, 'GET', path);
      return res.ok ? res.json() : null;
    };
    const n = await trapCount(get, guild), me = await get('/users/@me'), list = await get(`/channels/${channel}/messages?limit=20`);
    const post = me && Array.isArray(list) ? list.find(m => m.author?.id === me.id) : null;
    if (Number.isInteger(n) && post)
      await api(this.env, 'PATCH', `/channels/${channel}/messages/${post.id}`, { embeds: [trapEmbed(n)] });
  }

  // ───────────────────────────── news ─────────────────────────────

  /** What the sources said last; read now if never yet (a first command before the first minute's look). */
  /** The newest public Bloxkeep, for /latest. */
  async latest() {
    const snap = await this.snapshot();
    return snap.latest ?? snap.bloxkeep?.version?.replace(/^v/, '') ?? null;
  }

  async snapshot() {
    return (await this.ctx.storage.get('snap')) ?? await this.poll();
  }

  /**
   * Every minute: the sources read again, each change posted once to the servers that want that kind of news, and the
   * boards edited where what they show has changed. The first look only takes note (nothing old is announced).
   */
  async poll() {
    const prev = (await this.ctx.storage.get('snap')) ?? null, now = Date.now();
    const snap = prev ? structuredClone(prev) : { announced: {}, outage: { down: false, bad: 0, good: 0, since: null } };
    const releaseDue = !prev || now - (prev.releaseAt ?? 0) >= (Number(this.env.RELEASE_EVERY_MS) || RELEASE_EVERY);
    const [watch, status, tag] = await Promise.all([
      readWatch(this.env).catch(() => null),
      readStatus(this.env).catch(() => null),
      releaseDue ? readLatestTag(this.env).catch(() => null) : Promise.resolve(null),
    ]);
    const posts = [];
    let changed = false;
    if (watch) {
      changed ||= JSON.stringify(watch) !== JSON.stringify(prev?.watch);
      snap.watch = watch;
      const a = snap.announced;
      // A build coming, once the watch has checked it; a build gone live. A new weekly release always, a build within
      // the same release (a fix Roblox pushes) only when it changes something for Multi-Roblox.
      const worth = (build, before) => !before || release(build.version) !== release(before) || (build.verdict && build.verdict !== 'same');
      // With Roblox's notes when they're out already; else posted without, and the notes edited in later (addNotes).
      const update = async (kind, build) => {
        const notes = await readNotes(this.env, release(build.version)).catch(() => null);
        posts.push({ kind: 'roblox', make: l => buildMessage(l, kind, build, { notes, liveAt: now }), waiting: !notes && { kind, build } });
      };
      // Only forward: GitHub's raw files can answer from an older copy for a few minutes after the watch writes a newer
      // one, and an older build read again must not be announced again (0.746 was posted twice on 2026-11-04).
      if (watch.next?.verdict && a.coming !== watch.next.version && (!a.live || newer(watch.next.version, a.live))
        && (!a.coming || newer(watch.next.version, a.coming))) {
        if (prev && worth(watch.next, a.coming ?? a.live))
          await update('coming', watch.next);
        a.coming = watch.next.version;
      }
      if (watch.live && a.live !== watch.live.version && (!a.live || newer(watch.live.version, a.live))) {
        if (prev && worth(watch.live, a.live))
          await update('live', watch.live);
        a.live = watch.live.version;
      }
    }
    if (status) {
      changed ||= JSON.stringify(status) !== JSON.stringify(prev?.status);
      snap.status = status;
      const o = snap.outage, bad = status.code >= 300;
      o.bad = bad ? o.bad + 1 : 0;
      o.good = bad ? 0 : o.good + 1;
      if (!o.down && o.bad >= OUTAGE_LOOKS) {
        o.down = true;
        o.since = now;
        if (prev)
          posts.push({ kind: 'outages', make: l => outageMessage(l, 'down', status) });
      } else if (o.down && o.good >= OUTAGE_LOOKS) {
        const since = o.since;
        o.down = false;
        o.since = null;
        posts.push({ kind: 'outages', make: l => outageMessage(l, 'up', status, since) });
      }
    }
    if (releaseDue)
      snap.releaseAt = now;
    // What /latest says, as soon as the tag is out (the post waits for its notes, below).
    if (tag && !/-/.test(tag))
      snap.latest = tag.replace(/^v/, '');
    const announcedBefore = snap.announced.release;
    if (tag && tag !== snap.announced.release && !/-/.test(tag)) {
      const rel = await readRelease(this.env, tag);
      // Its notes not readable yet (GitHub not answering): asked again at the next look, for up to RELEASE_TRIES looks,
      // rather than posted without its highlights.
      const tries = snap.releaseTries?.tag === tag ? snap.releaseTries.n + 1 : 1;
      if (!rel.read && tries < RELEASE_TRIES) {
        snap.releaseTries = { tag, n: tries };
      } else {
        delete snap.releaseTries;
        changed = true;
        snap.bloxkeep = { version: rel.version, url: rel.url, at: rel.at ?? now };
        if (prev && (!snap.announced.release || newer(tag, snap.announced.release)))
          posts.push({ kind: 'bloxkeep', make: l => releaseMessage(l, rel) });
        snap.announced.release = tag;
      }
    }
    // The newest version's date (the downloads board's "Released"), once, when it was announced before dates were kept;
    // 0 when GitHub didn't say.
    if (releaseDue && snap.bloxkeep && snap.bloxkeep.at === undefined && tag === `v${snap.bloxkeep.version}`)
      snap.bloxkeep.at = (await readRelease(this.env, tag).catch(() => null))?.at ?? 0;
    // Posted once more, the release whose first post went out wrong (1.0.20's was empty, 2026-11-07): only while it is
    // still the newest, announced before this look (not twice in a row), once its notes read, and never twice (snap.reposted).
    const REPOST = this.env.REPOST_RELEASE ?? REPOST_DEFAULT;
    if (REPOST && tag === REPOST && announcedBefore === REPOST && snap.reposted !== REPOST) {
      const rel = await readRelease(this.env, REPOST);
      if (rel.read && rel.en) {
        snap.reposted = REPOST;
        changed = true;
        posts.push({ kind: 'bloxkeep', make: l => releaseMessage(l, rel) });
      }
    }
    if (changed || !snap.changedAt)
      snap.changedAt = now;
    await this.ctx.storage.put('snap', snap);
    for (const p of posts)
      await this.broadcast(p.kind, p.make, p.waiting);
    await this.addNotes(now);
    await this.updateBoards(snap);
    await this.updateCountChannel(now);
    return snap;
  }

  /**
   * The community server's channel that shows how many have Bloxkeep open now ("🟢 Using Bloxkeep: 3": /setup makes it,
   * or one named so by hand that the bot may manage): renamed when the number changes, at most every six minutes, and
   * looked for every ten minutes while there is none.
   */
  async updateCountChannel(now) {
    if (!this.env.DISCORD_TOKEN || !this.env.COMMUNITY_GUILD)
      return;
    const was = (await this.ctx.storage.get('countChannel')) ?? { id: null, name: null, at: 0, looked: 0 }, c = { ...was };
    if (!c.id && now - c.looked >= (Number(this.env.COUNT_LOOK_MS) || COUNT_LOOK)) {
      c.looked = now;
      const res = await api(this.env, 'GET', `/guilds/${this.env.COMMUNITY_GUILD}/channels`);
      const list = res.ok ? await res.json() : [];
      const found = Array.isArray(list) ? list.find(x => x.type === 2 && COUNT_CHANNEL.test(x.name ?? '')) : null;
      if (found)
        Object.assign(c, { id: found.id, name: found.name });
    }
    const want = countChannelName(this.countHere(now));
    if (c.id && want !== c.name && now - c.at >= (Number(this.env.COUNT_EVERY_MS) || COUNT_EVERY)) {
      c.at = now;
      const res = await api(this.env, 'PATCH', `/channels/${c.id}`, { name: want });
      if (res.ok)
        c.name = want;
      else if (res.status === 404) // deleted: looked for again within the hour
        Object.assign(c, { id: null, name: null });
      this.log('count channel', `${want} ${res.status}`);
    }
    if (JSON.stringify(c) !== JSON.stringify(was))
      await this.ctx.storage.put('countChannel', c);
  }

  /**
   * One post to every server that wants this kind of news, in its language, pinging its role if it chose one. A Roblox
   * update still `waiting` for Roblox's notes is kept, to edit them in once they're out.
   */
  async broadcast(kind, make, waiting) {
    if (!this.env.DISCORD_TOKEN)
      return;
    const sql = this.ctx.storage.sql;
    for (const s of [...sql.exec(`SELECT * FROM subs WHERE ${kind} = 1`)]) {
      const res = await api(this.env, 'POST', `/channels/${s.channel}/messages`, addressed(make(lang(s.locale)), s.role));
      if (res.status === 404) // the channel is gone: so is the subscription
        sql.exec('DELETE FROM subs WHERE guild = ? AND channel = ?', s.guild, s.channel);
      else if (res.ok) {
        const id = (await res.json()).id;
        if (waiting)
          sql.exec('INSERT INTO waiting VALUES (?, ?, ?, ?, ?, ?, ?, ?)', release(waiting.build.version), waiting.kind, JSON.stringify(waiting.build),
            s.channel, id, s.locale ?? null, s.role ?? null, Date.now());
        // Published, for the servers following an announcement channel (a text channel: Discord says no). An edit
        // reaches them too.
        await api(this.env, 'POST', `/channels/${s.channel}/messages/${id}/crosspost`);
      }
      this.log('posted', `${kind} ${s.guild} ${res.status}`);
    }
  }

  /**
   * Roblox's notes looked for (every ten minutes, for two weeks) for each release posted without them; once they're out,
   * each of its posts is edited to show them. A post that was deleted, or can't be edited any more, is let go.
   */
  async addNotes(now) {
    const sql = this.ctx.storage.sql;
    sql.exec('DELETE FROM waiting WHERE at < ?', now - NOTES_FOR);
    const releases = [...sql.exec('SELECT DISTINCT release FROM waiting')].map(r => r.release);
    const asked = Object.fromEntries(Object.entries((await this.ctx.storage.get('notesAsked')) ?? {}).filter(([n]) => releases.includes(Number(n))));
    for (const n of releases) {
      if (now - (asked[n] ?? 0) < (Number(this.env.NOTES_EVERY_MS) || NOTES_EVERY))
        continue;
      asked[n] = now;
      const notes = await readNotes(this.env, n).catch(() => null);
      if (!notes)
        continue;
      for (const p of [...sql.exec('SELECT rowid, * FROM waiting WHERE release = ?', n)]) {
        const body = addressed(buildMessage(lang(p.locale), p.kind, JSON.parse(p.build), { notes, liveAt: p.at }), p.role);
        const res = await api(this.env, 'PATCH', `/channels/${p.channel}/messages/${p.message}`, body);
        if (res.ok || (res.status >= 400 && res.status < 500 && res.status !== 429))
          sql.exec('DELETE FROM waiting WHERE rowid = ?', p.rowid);
        this.log('notes', `${n} ${p.channel} ${res.status}`);
      }
    }
    await this.ctx.storage.put('notesAsked', asked);
  }

  /** A board's message by its kind: the status board (Roblox, Multi-Roblox, outages, Bloxkeep) or the downloads board. */
  async boardBody(kind, l, snap) {
    return kind === 'downloads'
      ? downloadsMessage(l, snap, await this.downloads())
      : { embeds: [boardEmbed(l, snap)], allowed_mentions: { parse: [] } };
  }

  /** Each board edited when what it shows has changed; one whose message was deleted is forgotten. */
  async updateBoards(snap) {
    if (!this.env.DISCORD_TOKEN)
      return;
    const sql = this.ctx.storage.sql;
    for (const b of [...sql.exec('SELECT * FROM boards')]) {
      const board = await this.boardBody(b.kind, lang(b.locale), snap), shown = await boardShown(board);
      if (shown === b.shown)
        continue;
      const res = await api(this.env, 'PATCH', `/channels/${b.channel}/messages/${b.message}`, board);
      if (res.ok)
        sql.exec('UPDATE boards SET shown = ? WHERE guild = ? AND kind = ?', shown, b.guild, b.kind);
      else if (res.status === 404)
        sql.exec('DELETE FROM boards WHERE guild = ? AND kind = ?', b.guild, b.kind);
    }
  }

  /** Heartbeats, and connecting again after a drop (after a pause that grows while it keeps failing). */
  async alarm() {
    if (this.stopped || this.retired)
      return;
    if (!this.ws) {
      await this.connect();
      return;
    }
    if (!this.acked) {
      // Discord stopped answering heartbeats: the connection is dead even if it looks open.
      this.log('zombie', '');
      this.drop(4000);
      await this.connect();
      return;
    }
    this.acked = false;
    this.send({ op: 1, d: this.session?.seq ?? null });
    await this.ctx.storage.setAlarm(Date.now() + this.interval);
  }

  connect() {
    // One attempt at a time: the cron and the alarm may both ask.
    return this.connecting ??= this.open().finally(() => { this.connecting = null; });
  }

  async open() {
    if (this.stopped || this.ws || !this.env.DISCORD_TOKEN)
      return;
    const resume = !!(this.session?.id && this.session?.url && this.session.intents === this.intents());
    const base = this.env.GATEWAY_URL || (resume ? this.session.url : GATEWAY);
    try {
      const res = await fetch(base.replace(/^ws/, 'http').replace(/\/+$/, '') + QUERY, { headers: { Upgrade: 'websocket' } });
      const ws = res.webSocket;
      if (!ws)
        throw new Error(`HTTP ${res.status}`);
      ws.accept();
      this.ws = ws;
      this.ready = false;
      this.acked = true;
      this.resuming = resume;
      ws.addEventListener('message', e => this.onMessage(ws, e.data));
      ws.addEventListener('close', e => this.onClose(ws, e.code, e.reason));
      ws.addEventListener('error', () => this.onClose(ws, 1006, 'error'));
      this.log('connect', resume ? 'resume' : 'identify');
    } catch (e) {
      this.log('connect failed', String(e?.message ?? e).slice(0, 200));
      await this.retry();
    }
  }

  async onMessage(ws, data) {
    if (ws !== this.ws)
      return;
    let msg;
    try {
      msg = JSON.parse(typeof data === 'string' ? data : new TextDecoder().decode(data));
    } catch {
      return;
    }
    if (msg.s != null && this.session)
      this.session.seq = msg.s;
    switch (msg.op) {
      case 10: // Hello: start heartbeating (the first one after a random part of the interval), then identify or resume.
        this.interval = msg.d?.heartbeat_interval || this.interval;
        if (this.resuming)
          this.send({ op: 6, d: { token: this.env.DISCORD_TOKEN, session_id: this.session.id, seq: this.session.seq ?? null } });
        else
          this.send({ op: 2, d: this.identity() });
        await this.ctx.storage.setAlarm(Date.now() + Math.floor(this.interval * Math.random()));
        break;
      case 11: // Heartbeat answered: the session (with its sequence number) saved now and then, not at every message.
        this.acked = true;
        this.ctx.storage.put('lastBeat', Date.now());
        if (this.session)
          this.ctx.storage.put('session', this.session);
        break;
      case 1: // Discord asks for a heartbeat now.
        this.send({ op: 1, d: this.session?.seq ?? null });
        break;
      case 7: // Discord asks to reconnect (and resume).
        this.log('reconnect asked', '');
        this.drop(4000);
        await this.connect();
        break;
      case 9: // Invalid session: resumable or not, said by d.
        this.log('invalid session', msg.d ? 'resumable' : 'new session');
        if (!msg.d)
          await this.forgetSession();
        this.drop(4000);
        this.backoff = 1000 + Math.floor(Math.random() * 4000); // Discord: wait 1–5 s before identifying again
        await this.ctx.storage.setAlarm(Date.now() + this.backoff);
        break;
      case 0:
        if (msg.t === 'MESSAGE_DELETE') {
          if (this.feeds.has(msg.d?.channel_id))
            this.dropCard(msg.d.channel_id, msg.d.id);
          break;
        }
        if (msg.t === 'MESSAGE_CREATE' || msg.t === 'MESSAGE_UPDATE') {
          // Every message in every server the bot is in: kept cheap, and the session saved only now and then (below).
          if (this.feeds.has(msg.d.channel_id))
            this.keepRaw(msg.d, msg.t === 'MESSAGE_CREATE' ? 'new' : 'edit');
          if (msg.t === 'MESSAGE_CREATE') {
            this.trap(msg.d).catch(() => {});
            this.idea(msg.d).catch(e => this.log('idea', `failed: ${e.message}`));
            this.ask(msg.d).catch(e => this.log('ask', `failed: ${e.message}`));
          }
          break;
        }
        if (msg.t === 'READY') {
          this.session = { id: msg.d.session_id, url: msg.d.resume_gateway_url, seq: msg.s, intents: this.intents() };
          this.online('ready', msg.d.user?.username ?? '');
        } else if (msg.t === 'RESUMED') {
          this.online('resumed', '');
        }
        if (this.session)
          this.ctx.storage.put('session', this.session);
        break;
    }
  }

  online(kind, detail) {
    this.ready = true;
    this.backoff = 0;
    this.log(kind, detail);
    this.rotatePresence();
  }

  /** The custom status under the bot's name, moving through what's true right now; stops with the connection. */
  rotatePresence() {
    clearInterval(this.presenceTimer);
    let n = 0;
    const show = async () => {
      if (!this.ws || !this.ready) {
        clearInterval(this.presenceTimer);
        return;
      }
      const lines = presenceLines(await this.ctx.storage.get('snap'), this.countHere());
      this.send({ op: 3, d: { since: null, activities: [{ type: 4, name: 'Custom Status', state: lines[n++ % lines.length] }], status: 'online', afk: false } });
    };
    this.presenceTimer = setInterval(show, Number(this.env.PRESENCE_EVERY_MS) || PRESENCE_EVERY);
  }

  async onClose(ws, code, reason) {
    if (ws !== this.ws)
      return;
    this.ws = null;
    this.ready = false;
    this.log('closed', `${code} ${reason || ''}`.trim());
    if (code === 4014 && !this.noContent) { // Message Content not turned on: go on without it (the feeds come empty)
      this.noContent = true;
      await this.ctx.storage.put('noContent', true);
      this.log('no message content', 'going on without it');
      await this.retry();
      return;
    }
    if (FATAL[code]) {
      this.stopped = { code, why: FATAL[code], at: Date.now(), token: await tokenHash(this.env.DISCORD_TOKEN) };
      await this.ctx.storage.put('stopped', this.stopped);
      await this.ctx.storage.deleteAlarm();
      this.log('stopped', `${code} ${FATAL[code]}`);
      return;
    }
    if (SESSION_GONE.has(code))
      await this.forgetSession();
    await this.retry();
  }

  /** Connects again after a pause: 1 s, doubling while it keeps failing, at most a minute. */
  async retry() {
    this.backoff = Math.min(this.backoff ? this.backoff * 2 : 1000, MAX_BACKOFF);
    await this.ctx.storage.setAlarm(Date.now() + this.backoff);
  }

  /** Closes the connection on our side; its close event is then ignored (the caller connects again itself). */
  drop(code) {
    const ws = this.ws;
    this.ws = null;
    this.ready = false;
    clearInterval(this.presenceTimer);
    try {
      ws?.close(code, 'reconnect');
    } catch {
      // Already closed.
    }
  }

  async forgetSession() {
    this.session = null;
    await this.ctx.storage.delete('session');
  }

  intents() {
    return this.noContent ? MESSAGES : MESSAGES | MESSAGE_CONTENT;
  }

  identity() {
    return {
      token: this.env.DISCORD_TOKEN,
      intents: this.intents(),
      properties: { os: 'linux', browser: 'bloxkeep', device: 'bloxkeep' },
      presence: { since: null, activities: [{ type: 4, name: 'Custom Status', state: presenceLines(null)[0] }], status: 'online', afk: false },
    };
  }

  send(payload) {
    try {
      this.ws?.send(JSON.stringify(payload));
    } catch {
      // Closing meanwhile: the close event takes it from here.
    }
  }

  log(kind, detail) {
    const sql = this.ctx.storage.sql;
    sql.exec('INSERT INTO events (at, kind, detail) VALUES (?, ?, ?)', Date.now(), kind, detail ?? '');
    sql.exec('DELETE FROM events WHERE rowid IN (SELECT rowid FROM events ORDER BY at DESC LIMIT -1 OFFSET ?)', MAX_EVENTS);
  }

  /**
   * How the bot is doing, and how long it has been online since it first connected (to judge the green dot over days;
   * the time before, without a token, isn't counted).
   */
  async status() {
    const all = [...this.ctx.storage.sql.exec('SELECT at, kind, detail FROM events ORDER BY at, rowid')];
    const first = all.findIndex(e => e.kind === 'connect');
    const events = first < 0 ? [] : all.slice(first);
    const now = Date.now();
    let onlineMs = 0, since = null, restarts = 0, connects = 0, longestOffMs = 0, offSince = events[0]?.at ?? now;
    const goOffline = at => {
      if (since == null)
        return;
      onlineMs += Math.max(0, at - since);
      since = null;
      offSince = at;
    };
    for (const e of events) {
      if (e.kind === 'ready' || e.kind === 'resumed') {
        if (since == null) {
          longestOffMs = Math.max(longestOffMs, e.at - offSince);
          since = e.at;
        }
      } else if (e.kind === 'woke') {
        restarts++;
        // The old instance was online until its last answered heartbeat.
        const lastBeat = Number(e.detail) || e.at;
        goOffline(since != null ? Math.max(since, Math.min(lastBeat, e.at)) : e.at);
      } else if (e.kind === 'closed' || e.kind === 'zombie' || e.kind === 'stopped') {
        goOffline(e.at);
      } else if (e.kind === 'connect') {
        connects++;
      }
    }
    if (since != null)
      onlineMs += now - since;
    else
      longestOffMs = Math.max(longestOffMs, now - offSince);
    const spanMs = events.length ? now - events[0].at : 0;
    return {
      state: !this.env.DISCORD_TOKEN ? 'no token' : this.retired ? 'retired' : this.stopped ? 'stopped' : this.ready ? 'online' : this.ws ? 'connecting' : 'offline',
      stopped: this.stopped,
      place: await this.place(),
      interactions: this.timings ?? [],
      heartbeatMs: this.interval,
      lastBeat: (await this.ctx.storage.get('lastBeat')) ?? null,
      log: {
        from: events[0] ? new Date(events[0].at).toISOString() : null,
        hours: Math.round(spanMs / 36e4) / 10,
        onlinePct: spanMs ? Math.round(onlineMs / spanMs * 10000) / 100 : null,
        longestOfflineSec: Math.round(longestOffMs / 1000),
        restarts, // Cloudflare starting the object again since the first connect
        connects,
      },
      recent: all.slice(-40).map(e => ({ at: new Date(e.at).toISOString(), kind: e.kind, detail: e.kind === 'woke' ? undefined : e.detail || undefined })),
    };
  }

  /** Starts over after a fatal close, a new token set since: the log is kept. */
  async restart() {
    this.stopped = null;
    this.backoff = 0;
    await this.ctx.storage.delete('stopped');
    await this.forgetSession();
    this.drop(1000);
    this.log('restart', 'new token');
  }
}

/** A token's fingerprint, so a stop remembers which token was refused without keeping the token itself. */
async function tokenHash(token) {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(token ?? ''));
  return [...new Uint8Array(digest)].slice(0, 8).map(b => b.toString(16).padStart(2, '0')).join('');
}

/**
 * Whether whoever used the command could give this role by hand, by Discord's own rule: Manage Roles (or Administrator)
 * and the role below their highest one, the server's owner above all; never @everyone or a role an app manages. The bot
 * gives /verify's role to anyone who solves the captcha, so without this Manage Server alone would hand out any role
 * under the bot's own (a moderator's, say).
 */
async function mayGive(env, i, role) {
  const perms = BigInt(i.member?.permissions ?? 0);
  if (!(perms & (1n << 28n)) && !(perms & (1n << 3n)))
    return false;
  const res = await api(env, 'GET', `/guilds/${i.guild_id}`);
  if (!res.ok)
    return false;
  const guild = await res.json();
  const target = guild.roles?.find(x => x.id === role);
  if (!target || target.managed || role === i.guild_id)
    return false;
  if (guild.owner_id === i.member?.user?.id)
    return true;
  const mine = new Set(i.member?.roles ?? []);
  const top = Math.max(0, ...guild.roles.filter(x => mine.has(x.id)).map(x => x.position));
  return target.position < top;
}

/** A fingerprint of what a board shows, without its timestamp: the board is edited only when this changes. */
function boardShown(board) {
  const embeds = board.embeds.map(({ timestamp, ...rest }) => rest);
  return tokenHash(JSON.stringify({ embeds, components: board.components ?? [] }));
}

/**
 * A Bloxkeep app saying it's open (or closing). Small bodies only, and a few dozen a minute from one address at most
 * (an internet café's PCs share one); the address is only the rate limit's key, never kept.
 */
async function ping(request, env, gateway) {
  if (env.PING_LIMITER && !(await env.PING_LIMITER.limit({ key: request.headers.get('CF-Connecting-IP') || 'unknown' })).success)
    return Response.json({ error: 'rate' }, { status: 429 });
  const raw = await request.text();
  if (raw.length > 3000)
    return Response.json({ error: 'too large' }, { status: 413 });
  let beat;
  try {
    beat = readBeat(JSON.parse(raw));
  } catch {
    beat = null;
  }
  if (!beat)
    return Response.json({ error: 'bad beat' }, { status: 400 });
  try {
    return Response.json(await gateway.beat(beat));
  } catch {
    return Response.json({ error: 'busy' }, { status: 503 }); // the object starting over (a deploy): the next beat counts
  }
}

/**
 * The README's downloads badge (shields.io's endpoint badge reads this): the install files' downloads, as the bot's
 * object last read them (Gateway.downloads), kept as long per Cloudflare location. "unknown" only before the count was
 * ever read.
 */
async function downloadsBadge(env, ctx) {
  const key = new Request('https://bloxkeep-bot.invalid/badge/downloads'), cache = caches.default;
  const hit = await cache.match(key);
  if (hit)
    return hit;
  const n = await ask(env, g => g.downloads()).catch(() => null);
  if (n == null)
    return Response.json({ schemaVersion: 1, label: 'downloads', message: 'unknown', color: 'lightgrey', isError: true },
      { headers: { 'Cache-Control': 'max-age=300' } });
  const message = n >= 1000 ? `${(n / 1000).toFixed(n >= 10_000 ? 0 : 1).replace(/\.0$/, '')}k` : String(n);
  const seconds = Math.floor(Number(env.DOWNLOADS_EVERY_MS ?? DOWNLOADS_EVERY) / 1000);
  const res = Response.json({ schemaVersion: 1, label: 'downloads', message, color: 'brightgreen' },
    { headers: { 'Cache-Control': `public, max-age=${seconds}` } });
  if (seconds > 0)
    ctx.waitUntil(cache.put(key, res.clone()));
  return res;
}

/**
 * The newest public Bloxkeep, for the apps: { version }. Kept a minute per Cloudflare location, so however many apps
 * ask, the object answers a few times a minute. Nothing is sent and nothing is kept about who asks.
 */
/**
 * What Bloxkeep's users play now (online.js communityOf), for an app that isn't in the online count: the same sums a
 * beat's answer has, without the PCs' order (ids), kept 30 s per Cloudflare location so the object sees a few asks a minute.
 */
async function communityNow(env, ctx) {
  const key = new Request('https://bloxkeep-bot.invalid/online/community'), cache = caches.default;
  const hit = await cache.match(key);
  if (hit)
    return hit;
  const community = await ask(env, g => g.communityShown()).catch(() => null);
  const seconds = Number(env.COMMUNITY_CACHE_S ?? 30);
  const res = Response.json({ community }, { headers: { 'Cache-Control': community && seconds > 0 ? `public, max-age=${seconds}` : 'no-store' } });
  if (community && seconds > 0)
    ctx.waitUntil(cache.put(key, res.clone()));
  return res;
}

async function latestVersion(env, ctx) {
  const key = new Request('https://bloxkeep-bot.invalid/latest'), cache = caches.default;
  const hit = await cache.match(key);
  if (hit)
    return hit;
  const version = await ask(env, g => g.latest()).catch(() => null);
  const seconds = Number(env.LATEST_CACHE_S ?? 60);
  const res = Response.json({ version }, { headers: { 'Cache-Control': version && seconds > 0 ? `public, max-age=${seconds}` : 'no-store' } });
  if (version && seconds > 0)
    ctx.waitUntil(cache.put(key, res.clone()));
  return res;
}

/**
 * An item's picture for the apps' price lists: only one a list has now (the object says), fetched once and kept a week
 * per Cloudflare location, so the website's picture host sees a few reads a week rather than one per app.
 */
async function priceImage(u, env, ctx) {
  const key = new Request(`https://bloxkeep-bot.invalid/prices/img?u=${encodeURIComponent(u)}`), cache = caches.default;
  const hit = await cache.match(key);
  if (hit)
    return hit;
  if (!/^https:\/\//.test(u) || !await ask(env, g => g.priceImage(u)).catch(() => false))
    return new Response('not found', { status: 404 });
  const got = await fetch(u, { headers: { 'User-Agent': 'Bloxkeep-bot/1.0 (+https://bloxkeep.github.io/roblox-account-manager)' } }).catch(() => null);
  const type = got?.headers.get('Content-Type') ?? '';
  if (!got?.ok || !/^image\/(png|jpeg|webp|gif)$/.test(type.split(';')[0].trim()))
    return new Response('not found', { status: 404, headers: { 'Cache-Control': 'max-age=600' } });
  const body = await got.arrayBuffer();
  if (body.byteLength > 2_000_000)
    return new Response('too big', { status: 404 });
  const res = new Response(body, { headers: { 'Content-Type': type, 'Cache-Control': 'public, max-age=604800', 'X-Content-Type-Options': 'nosniff' } });
  ctx.waitUntil(cache.put(key, res.clone()));
  return res;
}

/** The games the list is made of, as a short word: a new game (a deploy) makes the list's cache key a new one. */
const GAMES_KEY = [...POPULAR_GAMES, ...WIKI_SOURCES, ...PRICE_SOURCES].map(g => `${g.game}:${g.place ?? ''}:${g.wiki ?? ''}`).join()
  .split('').reduce((h, c) => (Math.imul(h, 31) + c.charCodeAt(0)) >>> 0, 7).toString(36);

/**
 * The Wiki tab's list of games (/wiki) and one game's items (/wiki/<game>): kept 10 minutes per Cloudflare location, so
 * many apps opening the tab wake the object a few times an hour (an app keeps what it got for longer).
 */
async function wiki(url, env, ctx) {
  const id = url.pathname === '/wiki' ? null : decodeURIComponent(url.pathname.slice('/wiki/'.length));
  if (id !== null && !/^[a-z0-9-]{1,40}$/.test(id))
    return Response.json({ error: 'not found' }, { status: 404 });
  // The list's key changes with its games, so a new game (a deploy) isn't hidden behind the old list for 10 minutes.
  const key = new Request(`https://bloxkeep-bot.invalid/wiki${id ? `/${id}` : `?g=${GAMES_KEY}`}`), cache = caches.default;
  const hit = await cache.match(key);
  if (hit)
    return hit;
  const body = await ask(env, g => (id ? g.wikiGame(id) : g.wikiIndex())).catch(() => undefined);
  if (body === undefined)
    return Response.json({ error: 'busy' }, { status: 503, headers: { 'Cache-Control': 'no-store' } });
  if (body === null)
    return Response.json({ error: 'not found' }, { status: 404, headers: { 'Cache-Control': 'max-age=60' } });
  const seconds = Number(env.WIKI_CACHE_S ?? 600);
  const res = Response.json(body, { headers: { 'Cache-Control': seconds > 0 ? `public, max-age=${seconds}` : 'no-store' } });
  if (seconds > 0)
    ctx.waitUntil(cache.put(key, res.clone()));
  return res;
}

/** The bot's object: made in eastern North America the first time, then wherever it is. */
const bot = env => env.GATEWAY.get(env.GATEWAY.idFromName(env.OBJECT_NAME || OBJECT), { locationHint: PLACE });
/** A call someone waits for, made once more if the object was starting over (a deploy: calls.js). */
const ask = (env, call) => onceMore(() => bot(env), call);

export default {
  async fetch(request, env, ctx) {
    const url = new URL(request.url);
    const gateway = bot(env);
    if (url.pathname === '/status')
      return Response.json({ ...await gateway.status(), itemPictures: await picturesStatus(env).catch(() => null), statPicks: await picksStatus(env).catch(() => null) }, { headers: { 'Cache-Control': 'no-store' } });
    if (url.pathname === '/itempics/want' && request.method === 'POST') // an app's inventory things with no picture (itempics.js)
      return wantPictures(request, env);
    if (url.pathname === '/statpicks' && request.method === 'POST') // what a PC tracks in a game, for everyone's shared choice (statpicks.js)
      return sayPicks(request, env);
    if (url.pathname === '/discord') // the app's Discord button
      return new Response(null, { status: 302, headers: { Location: await gateway.invite(), 'Cache-Control': 'no-store' } });
    if (url.pathname === '/badge/downloads') // the README's downloads badge
      return downloadsBadge(env, ctx);
    if (url.pathname === '/online/ping' && request.method === 'POST') // a Bloxkeep app, open now (online.js)
      return ping(request, env, gateway);
    if (url.pathname === '/online/community') // what Bloxkeep's users play, for an app not in the count: sums only
      return communityNow(env, ctx);
    if (url.pathname === '/online' || url.pathname === '/online.json') { // the dashboard, with the key /online gives
      const key = await dashboardKey(env.DISCORD_TOKEN);
      if (!key || url.searchParams.get('key') !== key)
        return Response.json({ error: 'not found' }, { status: 404 });
      const noStore = { 'Cache-Control': 'no-store', 'X-Robots-Tag': 'noindex' };
      return url.pathname === '/online'
        ? new Response(dashboardPage(), { headers: { 'Content-Type': 'text/html; charset=utf-8', ...noStore } })
        : Response.json(await ask(env, g => g.onlineNow()), { headers: noStore });
    }
    if (url.pathname === '/feeds/raw.json') { // what a feed channel kept, as it came (/feed raw gives the link)
      const key = await dashboardKey(env.DISCORD_TOKEN);
      if (!key || url.searchParams.get('key') !== key)
        return Response.json({ error: 'not found' }, { status: 404 });
      const channel = url.searchParams.get('channel') ?? '';
      return Response.json(await ask(env, g => g.feedRaw(channel)), { headers: { 'Cache-Control': 'no-store', 'X-Robots-Tag': 'noindex' } });
    }
    if (url.pathname === '/latest') // which Bloxkeep is out: an open app checks for it at once (rather than within the hour)
      return latestVersion(env, ctx);
    if (url.pathname === '/wiki' || url.pathname.startsWith('/wiki/')) // the apps' Wiki tab (wiki.js, prices.js)
      return wiki(url, env, ctx);
    if (url.pathname === '/prices/img') // an item's picture in a price list (prices.js)
      return priceImage(url.searchParams.get('u') ?? '', env, ctx);
    if (url.pathname === '/feeds/connect') { // a Bloxkeep app listening for game feeds (feeds.js)
      if (env.PING_LIMITER && !(await env.PING_LIMITER.limit({ key: request.headers.get('CF-Connecting-IP') || 'unknown' })).success)
        return new Response('rate', { status: 429 });
      return gateway.fetch(request);
    }
    if (url.pathname === '/remote/connect') { // a Bloxkeep app that can be controlled from Discord (remote.js)
      if (env.PING_LIMITER && !(await env.PING_LIMITER.limit({ key: request.headers.get('CF-Connecting-IP') || 'unknown' })).success)
        return new Response('rate', { status: 429 });
      return gateway.fetch(request);
    }
    if (url.pathname === '/interactions' && request.method === 'POST') {
      const body = await request.text();
      if (!await verify(env.DISCORD_PUBLIC_KEY, request.headers.get('X-Signature-Ed25519'), request.headers.get('X-Signature-Timestamp'), body))
        return new Response('bad signature', { status: 401 });
      const i = JSON.parse(body);
      if (i.type === 1) // Discord checking the address
        return Response.json({ type: 1 });
      if (i.type === 2 && i.data?.name === 'setup') {
        // Many calls to Discord: "thinking…" now (seen only by them), the result when it's done.
        ctx.waitUntil(gateway.startSetup(i));
        return Response.json({ type: 5, data: { flags: 64 } });
      }
      if (i.type === 2) {
        const started = Date.now(), reply = await ask(env, g => g.interaction(i));
        ctx.waitUntil(gateway.noteInteraction(request.cf?.colo ?? null, i.data?.name ?? '', Date.now() - started));
        return Response.json(reply);
      }
      if (i.type === 4) { // what to suggest while someone types (/error's codes here; /pc's from its PCs)
        if (i.data?.name === 'error')
          return Response.json(errorChoices(lang(i.locale ?? i.guild_locale), i.data.options?.find(o => o.focused)?.value));
        return Response.json(await ask(env, g => g.pcChoices(i)));
      }
      if (i.type === 3 || i.type === 5) { // a button pressed, a form sent (/verify)
        const started = Date.now(), { reply, png } = await ask(env, g => g.component(i));
        ctx.waitUntil(gateway.noteInteraction(request.cf?.colo ?? null, i.data?.custom_id ?? '', Date.now() - started));
        if (!png)
          return Response.json(reply);
        // The captcha's picture goes with the answer, as the file its embed shows.
        const form = new FormData();
        form.append('payload_json', JSON.stringify(reply));
        form.append('files[0]', new Blob([png], { type: 'image/png' }), 'captcha.png');
        return new Response(form);
      }
      return Response.json({ error: 'unsupported' }, { status: 400 });
    }
    return Response.json({ error: 'not found' }, { status: 404 });
  },

  async scheduled(event, env, ctx) {
    ctx.waitUntil(bot(env).ensure(env.CF_VERSION?.id).catch(() => {})); // an object starting over rejects this call
    ctx.waitUntil(workPictures(env).catch(() => {})); // inventory pictures: one web look-up a minute at most (itempics.js)
  },
};
