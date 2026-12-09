// Bloxkeep from Discord (/pc): a person links the Bloxkeep on their PC to their Discord account, then asks it how their
// accounts are doing, runs a preset, closes windows, switches server or sees the windows, from anywhere. The app keeps a WebSocket to the
// bot's object while Settings › Discord › Control from Discord is on (worker.js Gateway.fetch, accepted with Cloudflare's
// hibernation API, so a quiet socket costs nothing); the bot hands each command to that PC and shows its answer.
//
// What the bot keeps: which Discord account each PC is linked to (the PC by a hash of a secret only that app has),
// on disk; a six-letter code while a link is being made, in memory for ten minutes; the names of the PC, its accounts
// and presets that its app sent, for autocomplete, with the socket only (gone when it closes). Commands and answers
// pass through without being kept. The pictures of /pc screenshot don't pass here at all: the PC is handed that one
// command's reply link (Discord's, good for 15 minutes and for that answer only) and sends them to Discord itself, so
// the object that keeps the bot online never holds them. /pc watch's link (the key to the PC's Roblox windows, live)
// goes up the same way.

// A code to link a PC: six letters and digits, no look-alikes (0/O, 1/I/L), good for ten minutes and once.
export const CODE_FOR = 10 * 60_000;
// Once its app's socket closes, a code works this much longer at most (the app back after a blip still shows it).
export const CODE_GRACE = 2 * 60_000;
const CODE_CHARS = 'ABCDEFGHJKMNPQRSTUVWXYZ23456789';
export const LINK_CODE_LENGTH = 6;
// How long the bot waits for the PC's answer before it says "working on it" and edits that once the answer comes. Discord
// wants an answer within 3 s of the command, and reaching the bot's object takes part of that: 2.5 s left too little,
// and a slow run said "The application did not respond" though the command ran (2026-10-30 review).
export const ANSWER_WAIT = 1500;
// An Allow from an app that doesn't say whose question it answers (1.0.12, 1.0.13) is refused this soon after someone
// else's question replaced the one it may have been pressed on; the new question is put again instead.
export const REASKED_GAP = 10_000;
// Discord lets a command's answer be changed (and followed up) for 15 minutes.
export const TOKEN_FOR = 15 * 60_000;
// Commands one person may send in a minute (all their PCs together).
export const COMMANDS_PER_MINUTE = 20;
// PCs one Discord account may link.
export const MAX_PCS = 10;
// A link waits this long for the person at the PC to allow it in Bloxkeep (a code seen on a stream, or given to
// someone who asked for it, links nothing by itself).
export const ALLOW_FOR = 5 * 60_000;
// Wrong codes one Discord account may type in ten minutes.
export const WRONG_CODES = 5, WRONG_WINDOW = 10 * 60_000;
// What the object holds for apps at most: codes waiting, apps connected that aren't linked, messages a minute from one.
export const MAX_CODES = 5000, MAX_UNLINKED = 3000, MESSAGES_PER_MINUTE = 60;
// What one message from an app may be at most (a status card with 25 accounts is about 5 KB).
export const MAX_MESSAGE = 16_000;
const MAX_NAME = 60, MAX_LIST = 200;
// Game names a PC gives for /pc stats's autocomplete: kept with its socket (2 KB at most there).
const MAX_GAMES = 10, MAX_GAME_NAME = 40;
// Live game stats cards (/pc stats live): a few a person, each updated at most once a minute, for 12 hours.
export const MAX_BOARDS = 3, BOARD_GAP = 50_000, BOARD_FOR = 12 * 3600_000;
// Screenshots one person may ask for in a minute (all their PCs together): each shows minimized windows for a moment
// and sends pictures from their PC, so fewer than other commands.
export const SHOTS_PER_MINUTE = 4;

const option = (name, description, extra = {}) => ({ type: 3, name, description, ...extra });
const pcOption = option('pc', 'Which PC (only needed when you linked more than one)', { autocomplete: true });

/** /pc and its subcommands: usable in servers, in a DM with the bot, and anywhere once the app is added to an account. */
export const PC_COMMAND = {
  name: 'pc', description: 'Bloxkeep on your PC, from Discord: status, game stats, presets, windows',
  integration_types: [0, 1], contexts: [0, 1, 2],
  options: [
    { type: 1, name: 'link', description: 'Link Bloxkeep on a PC to your Discord (Settings › Discord gives the code)', options: [option('code', 'The code Bloxkeep shows', { required: true, min_length: LINK_CODE_LENGTH, max_length: LINK_CODE_LENGTH + 2 })] },
    { type: 1, name: 'status', description: 'Which accounts are in a game right now', options: [pcOption] },
    { type: 1, name: 'stats', description: "Your accounts' numbers in a game Bloxkeep tracks (Game stats)", options: [option('game', 'The game (all tracked games when left out)', { autocomplete: true }),
      { type: 5, name: 'live', description: 'True: a card in your DMs that updates every minute. False: stop those cards' }, pcOption] },
    { type: 1, name: 'preset', description: 'Run a preset', options: [option('name', 'The preset', { required: true, autocomplete: true }), pcOption] },
    { type: 1, name: 'close', description: "Close an account's Roblox window, or all of them", options: [option('account', 'The account, or "All accounts"', { required: true, autocomplete: true }), pcOption] },
    { type: 1, name: 'switch', description: 'Move an account to another server of its game, or all of them', options: [option('account', 'The account, or "All accounts"', { required: true, autocomplete: true }), pcOption] },
    { type: 1, name: 'screenshot', description: "See an account's Roblox window, or all of them", options: [option('account', 'The account, or "All accounts"', { required: true, autocomplete: true }), pcOption] },
    { type: 1, name: 'watch', description: "Watch the PC's Roblox windows live: a private link, or stop it", options: [option('action', 'Start (when left out) or stop', { choices: [{ name: 'Start', value: 'start' }, { name: 'Stop', value: 'stop' }] }), pcOption] },
    { type: 1, name: 'unlink', description: 'Stop controlling a PC from Discord', options: [pcOption] },
  ],
};

/** The commands the app is sent (the subcommand's name), and the option each needs. */
export const APP_COMMANDS = { status: null, stats: 'game', preset: 'name', close: 'account', switch: 'account', screenshot: 'account', watch: 'action' };

/** The commands whose account may be "All accounts". */
export const ALL_ACCOUNTS_COMMANDS = ['close', 'switch', 'screenshot'];

/** A new code; `taken` says whether one is in use already. */
export function makeCode(taken) {
  for (;;) {
    const bytes = crypto.getRandomValues(new Uint8Array(LINK_CODE_LENGTH));
    const code = [...bytes].map(b => CODE_CHARS[b % CODE_CHARS.length]).join('');
    if (!taken(code))
      return code;
  }
}

/**
 * Who asks, as the PC is told: the account's unique username (@name), which nobody else can have, never the name it
 * shows (global_name), which anyone can set to the PC owner's (2026-10-30 review).
 */
export const handleOf = user => user?.discriminator && user.discriminator !== '0' ? `${user.username}#${user.discriminator}` : `@${user?.username ?? '?'}`;

/** A code as typed: upper case, spaces and dashes left out. */
export const readCode = text => String(text ?? '').toUpperCase().replace(/[\s-]/g, '');

/** The PC's id: a hash of the secret its app holds (the secret itself is never kept). */
export async function pcId(secret) {
  if (typeof secret !== 'string' || secret.length < 32 || secret.length > 200)
    return null;
  const hash = await crypto.subtle.digest('SHA-256', new TextEncoder().encode('bloxkeep-remote:' + secret));
  return [...new Uint8Array(hash)].slice(0, 16).map(b => b.toString(16).padStart(2, '0')).join('');
}

const text = (v, max) => typeof v === 'string' ? v.slice(0, max) : '';
const list = v => Array.isArray(v) ? v.slice(0, MAX_LIST).map(x => text(x, MAX_NAME)).filter(Boolean) : [];

/** What the app says about itself when it connects (and when its names change): only names, cut short. */
export const readHello = m => ({ name: text(m.name, MAX_NAME) || 'PC', accounts: list(m.accounts), presets: list(m.presets), lang: m.lang === 'vi' ? 'vi' : 'en', ask: m.ask === true, shots: m.shots === true, watch: m.watch === true,
  stats: m.stats === true, games: Array.isArray(m.games) ? m.games.slice(0, MAX_GAMES).map(x => text(x, MAX_GAME_NAME)).filter(Boolean) : [] });

/**
 * The app's answer to a command, as Discord takes it: text and embeds only (no mentions, no files, no components), seen
 * by the person who asked only.
 */
// Discord's newer layout (components): a message in it says so with this flag, and has no content or embeds.
export const CARD = 1 << 15;

/** A PC's answer as Discord takes it, seen only by who asked: words, embeds, or a card in Discord's newer layout. */
export function readAnswer(m) {
  if (Array.isArray(m.components) && m.components.length)
    return { components: m.components.slice(0, 10).filter(c => c && typeof c === 'object'), allowed_mentions: { parse: [] }, flags: 64 | CARD };
  const data = { content: text(m.content, 2000), allowed_mentions: { parse: [] }, flags: 64 };
  if (Array.isArray(m.embeds))
    data.embeds = m.embeds.slice(0, 10).filter(e => e && typeof e === 'object');
  if (!data.content && !data.embeds?.length)
    data.content = '…';
  return data;
}

/** The pictures a PC gives for a card's {{i:KEY}} (emojis.js): KEY → address, a few dozen at most. */
export function readIcons(m) {
  const out = new Map();
  if (m.icons && typeof m.icons === 'object' && !Array.isArray(m.icons))
    for (const [k, v] of Object.entries(m.icons).slice(0, 40))
      if (/^[A-Za-z0-9_]{1,28}$/.test(k) && typeof v === 'string' && v.length < 500)
        out.set(k, v);
  return out;
}

/** Autocomplete's choices: the names that contain what was typed so far, first those that start with it (25 at most). */
export function choices(names, typed) {
  const t = String(typed ?? '').toLowerCase();
  const hits = names.filter(n => n.toLowerCase().includes(t));
  hits.sort((a, b) => +!a.toLowerCase().startsWith(t) - +!b.toLowerCase().startsWith(t));
  return hits.slice(0, 25).map(n => ({ name: n, value: n }));
}

/** The bot's own words for /pc (the app answers the rest in its own language). */
export const PC_TEXT = {
  linked: pc => `Linked: **${pc}** can now be controlled from here. Try \`/pc status\`.`,
  allowFirst: pc => `Bloxkeep on **${pc}** is asking whether to allow this. Press **Allow** there to finish linking (within 5 minutes).`,
  refusedLink: pc => `Bloxkeep on **${pc}** didn't allow it. Nothing was linked.`,
  allowLate: pc => `Nobody allowed it on **${pc}** within 5 minutes. Nothing was linked: get a new code in Bloxkeep.`,
  tooManyWrong: 'Too many wrong codes. Wait 10 minutes, then try again with the code Bloxkeep shows.',
  busy: 'Bloxkeep\'s bot is too busy for a new code right now. Try again in a minute.',
  badCode: "That code doesn't work: it may be mistyped or more than 10 minutes old. Bloxkeep shows a new one in Settings › Discord.",
  tooManyPcs: `You have ${MAX_PCS} PCs linked already. Unlink one first with \`/pc unlink\`.`,
  noPc: 'No PC is linked to your Discord yet. In Bloxkeep, open Settings › Discord › Control from Discord, then type `/pc link` with the code it shows.',
  whichPc: names => `You have more than one PC linked: pick one in the \`pc\` box (${names}).`,
  unknownPc: pc => `None of your linked PCs is called **${pc}**.`,
  offline: pc => `**${pc}** isn't connected right now: Bloxkeep is closed, the PC is off or offline, or Control from Discord is turned off there.`,
  unlinked: pc => `Unlinked: **${pc}** can't be controlled from Discord any more.`,
  slow: 'Asked Bloxkeep. Its answer will show here.',
  noAnswer: pc => `**${pc}** didn't answer in time. It may still have done it: check with \`/pc status\`.`,
  tooFast: 'Too many commands in a minute. Wait a moment, then try again.',
  updateFirst: pc => `Bloxkeep on **${pc}** can't take screenshots yet: update it there first.`,
  shotsTooFast: `${SHOTS_PER_MINUTE} screenshots a minute at most. Wait a moment, then try again.`,
  updateFirstWatch: pc => `Bloxkeep on **${pc}** can't start Watch remotely from Discord yet: update it there first.`,
  updateFirstStats: pc => `Bloxkeep on **${pc}** can't show game stats in Discord yet: update it there first.`,
  boardStarting: pc => `Game stats from **${pc}**: the first numbers come in a moment.`,
  boardStarted: (link, until) => `Live card sent to your DMs: ${link}\n-# It updates every minute until <t:${until}:t>. \`/pc stats live:False\` stops it.`,
  boardLive: until => `-# Updates every minute until <t:${until}:t>`,
  boardEnded: '-# No longer updated. `/pc stats live:True` starts a new card.',
  boardStopped: '-# Stopped. `/pc stats live:True` starts a new card.',
  boardsStopped: n => n === 1 ? 'Stopped your live card.' : `Stopped your ${n} live cards.`,
  noBoards: 'No live card to stop.',
  tooManyBoards: `You have ${MAX_BOARDS} live cards already. Stop them first: \`/pc stats live:False\`.`,
  noDm: "The bot can't send you a DM. Allow direct messages from the Bloxkeep server's members (or from apps) in Discord's privacy settings, then try again.",
  allAccounts: 'All accounts',
};
