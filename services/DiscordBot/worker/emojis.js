// Pictures inside a card's words (/pc stats): the app writes {{i:KEY}} where a picture goes and gives each KEY's
// address (a game's own icon for a number, on Roblox's picture server) or none (one of Bloxkeep's icons, STAT_ICONS
// b<name>). Discord shows pictures inside words only as emojis, so each becomes one of the bot's own emojis (an
// application emoji: 2000 at most, usable everywhere), made once and kept.
import { STAT_ICONS } from './stat-icons.js';

export const TOKEN = /\{\{i:([A-Za-z0-9_]{1,28})\}\}/g;
// Emojis kept at most (Discord allows 2000 an application): past it the least used lately go.
export const MAX_EMOJIS = 1900;
// Made in one card at most (each is a picture fetched and sent to Discord): the rest wait for the next card.
export const MAKE_AT_ONCE = 8;
export const MAX_PICTURE = 256 * 1024;

/** Every text of a card's components, each with a way to change it. */
function texts(components, out = []) {
  for (const c of components ?? []) {
    if (!c || typeof c !== 'object')
      continue;
    if (c.type === 10 && typeof c.content === 'string')
      out.push(c);
    texts(c.components, out);
    if (c.accessory)
      texts([c.accessory], out);
  }
  return out;
}

/** The KEYs a card's words ask pictures for. */
export function keysIn(components) {
  const keys = new Set();
  for (const t of texts(components))
    for (const m of t.content.matchAll(TOKEN))
      keys.add(m[1]);
  return [...keys];
}

/** The card with each {{i:KEY}} made the emoji found for it, or taken out (with the space after it) when none. */
export function putEmojis(components, found) {
  for (const t of texts(components))
    t.content = t.content.replace(/\{\{i:([A-Za-z0-9_]{1,28})\}\} ?/g, (_, key) => found.get(key) ? `${found.get(key)} ` : '');
  return components;
}

/** An emoji's name for a KEY (2 to 32 letters, digits or _). */
export const emojiName = key => `bk_${key}`.slice(0, 32);

/** A picture's address the bot may fetch: https on Roblox's picture servers only (or the hosts EMOJI_HOSTS names). */
export function pictureOk(address, hosts = 'rbxcdn.com') {
  try {
    const u = new URL(address);
    return (u.protocol === 'https:' || hosts !== 'rbxcdn.com') && hosts.split(',').some(h => u.hostname === h || u.hostname.endsWith(`.${h}`));
  } catch {
    return false;
  }
}

/** A KEY's picture as a data address Discord takes for an emoji: Bloxkeep's own, or fetched from its address. */
export async function pictureOf(key, address, hosts) {
  if (key.startsWith('b'))
    return STAT_ICONS[key.slice(1)] ?? null;
  if (!address || !pictureOk(address, hosts))
    return null;
  const res = await fetch(address).catch(() => null);
  if (!res?.ok)
    return null;
  const bytes = new Uint8Array(await res.arrayBuffer());
  if (!bytes.length || bytes.length > MAX_PICTURE)
    return null;
  let binary = '';
  for (let i = 0; i < bytes.length; i += 0x8000)
    binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  const type = bytes[0] === 0x89 ? 'image/png' : bytes[0] === 0xff ? 'image/jpeg' : bytes[0] === 0x47 ? 'image/gif' : 'image/webp';
  return `data:${type};base64,${btoa(binary)}`;
}
