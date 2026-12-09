// Takes "Send feedback" from Bloxkeep (an idea or a bug report, ui-gpui/src/core/app/feedback.rs) and posts it to
// the developer's Discord channel. The webhook stays here (secret FEEDBACK_WEBHOOK), out of the app, so nobody can
// post to the channel directly. What anyone can send here is kept small: one JSON body of a couple of megabytes at most,
// a few sends a minute from one address and a few dozen from everyone, and no pings whatever the text says.
const MAX_BODY = 2_000_000; // the plain log's characters (some escaped in JSON: × is ×) and the gzipped one in base64
const MAX_TEXT = 2000;
const MAX_CONTACT = 100;
// `log`: the plain end of error.log, all an app before 2026-11-17 sends (and newer ones send beside `logGz`).
const MAX_LOG = 200_000;
// `logGz`: error.log.2, error.log.1 and error.log (1 MB each) gzipped, in base64; unpacked here, at most this many characters
// (its end), so a bug from early in the week reported at its end still has its lines.
const MAX_LOG_GZ = 1_600_000;
const MAX_LOG_FULL = 4_000_000;
// How it looks: docs/discord-style.md.
const LOGO = 'https://raw.githubusercontent.com/Bloxkeep/roblox-account-manager/main/docs/brand/bloxkeep.png';
const COLORS = { bug: 0xED4245, idea: 0x5865F2 };

export default {
  async fetch(request, env, ctx) {
    const url = new URL(request.url);
    if (url.pathname !== '/feedback')
      return reply({ error: 'not found' }, 404);
    if (request.method !== 'POST')
      return reply({ error: 'POST only' }, 405);
    const ip = request.headers.get('CF-Connecting-IP') || 'unknown';
    // Rate limiting bindings (wrangler.toml); missing ones (a local run) don't limit.
    if (env.LIMITER && !(await env.LIMITER.limit({ key: ip })).success)
      return reply({ error: 'rate' }, 429);
    if (env.LIMITER_ALL && !(await env.LIMITER_ALL.limit({ key: 'all' })).success)
      return reply({ error: 'rate' }, 429);
    if (Number(request.headers.get('content-length') || 0) > MAX_BODY)
      return reply({ error: 'too large' }, 413);
    const raw = await request.text();
    if (raw.length > MAX_BODY)
      return reply({ error: 'too large' }, 413);
    let body;
    try {
      body = JSON.parse(raw);
    } catch {
      return reply({ error: 'not JSON' }, 400);
    }
    const kind = body?.kind === 'bug' || body?.kind === 'idea' ? body.kind : null;
    const text = typeof body?.text === 'string' ? body.text.trim() : '';
    if (!kind || text.length < 3 || text.length > MAX_TEXT)
      return reply({ error: 'text' }, 400);
    const short = (value, max) => typeof value === 'string' ? value.trim().slice(0, max) : '';
    const contact = short(body.contact, MAX_CONTACT);
    // A quiet fix's version has a tag after it ("1.0.23-alpha.5"): before 2026-11-14 those read as '?'.
    const app = typeof body.app === 'string' && /^\d+\.\d+\.\d+(?:-[0-9A-Za-z]+(?:\.[0-9A-Za-z]+)*)?$/.test(body.app) && body.app.length <= 40 ? body.app : '?';
    const windows = short(body.windows, 80) || '?';
    const language = body.language === 'vi' ? 'Tiếng Việt' : 'English';
    // The whole log when it came and unpacks; else the plain end, as before.
    const log = (await unpack(body.logGz)) || short(body.log, MAX_LOG);

    const fields = [
      { name: 'Bloxkeep', value: app === '?' ? '?' : `\`${app}\``, inline: true },
      { name: 'Windows', value: windows.replace(/^Windows /, ''), inline: true },
      { name: 'Language', value: language, inline: true },
    ];
    if (contact)
      fields.push({ name: 'Reply to', value: contact, inline: true });
    if (log)
      fields.push({ name: 'Error log', value: 'In the next message', inline: true });
    const payload = {
      username: 'Bloxkeep',
      avatar_url: LOGO,
      embeds: [{
        title: kind === 'bug' ? 'Bug report' : 'Idea',
        description: text,
        color: COLORS[kind],
        fields,
        thumbnail: { url: LOGO },
        footer: { text: 'Bloxkeep · Feedback', icon_url: LOGO },
        timestamp: new Date().toISOString(),
      }],
      allowed_mentions: { parse: [] },
    };
    const json = { 'Content-Type': 'application/json' };
    const sent = await fetch(`${env.FEEDBACK_WEBHOOK}?wait=true`, { method: 'POST', headers: json, body: JSON.stringify(payload) });
    if (!sent.ok)
      return reply({ error: 'discord' }, 502);
    // The report is in: the app is told at once. The log follows in the background (waitUntil): the person no longer waits on
    // Send for its upload to Discord and the report's link to it.
    if (log) {
      const report = await sent.json();
      ctx.waitUntil(postLog(env, log, report, payload, fields));
    }
    return reply({ ok: true }, 200);
  },
};

// The log in a message of its own, under the report: in the same message Discord shows a file above the embed (a
// file can't go inside one), so the report read as an afterthought under a wall of stack trace. The report's
// "Error log" field then becomes a link to that message: a jump link, since Discord's file links expire in a day.
// The report itself went through: a log that doesn't is not worth an error for the person who sent it.
async function postLog(env, log, report, payload, fields) {
  const json = { 'Content-Type': 'application/json' };
  try {
    const form = new FormData();
    form.append('payload_json', JSON.stringify({
      username: 'Bloxkeep', avatar_url: LOGO, content: '-# Error log for the report above', allowed_mentions: { parse: [] },
    }));
    form.append('files[0]', new Blob([log], { type: 'text/plain' }), 'error-log.txt');
    const logged = await fetch(`${env.FEEDBACK_WEBHOOK}?wait=true`, { method: 'POST', body: form });
    const logMessage = logged.ok ? await logged.json() : null;
    const hook = logMessage ? await (await fetch(env.FEEDBACK_WEBHOOK)).json() : null;
    if (logMessage && hook?.guild_id) {
      const size = `${Math.max(1, Math.round(new TextEncoder().encode(log).length / 1024))} KB`;
      const link = `https://discord.com/channels/${hook.guild_id}/${logMessage.channel_id}/${logMessage.id}`;
      payload.embeds[0].fields = fields.map(f => f.name === 'Error log' ? { ...f, value: `[error-log.txt](${link}) · ${size}` } : f);
      await fetch(`${env.FEEDBACK_WEBHOOK}/messages/${report.id}`, { method: 'PATCH', headers: json, body: JSON.stringify({ embeds: payload.embeds }) });
    }
  } catch {
    // The report stays as sent ("In the next message").
  }
}

/** `logGz` unpacked: its text (its end past MAX_LOG_FULL characters), or '' when missing or broken. */
async function unpack(value) {
  if (typeof value !== 'string' || !value || value.length > MAX_LOG_GZ)
    return '';
  try {
    const bytes = Uint8Array.from(atob(value), c => c.charCodeAt(0));
    const reader = new Blob([bytes]).stream().pipeThrough(new DecompressionStream('gzip')).getReader();
    // Read in pieces and stopped at a limit: a small body can unpack into something huge.
    const decoder = new TextDecoder();
    let text = '';
    for (;;) {
      const { done, value: piece } = await reader.read();
      if (done)
        break;
      text += decoder.decode(piece, { stream: true });
      if (text.length > MAX_LOG_FULL * 2) {
        await reader.cancel();
        break;
      }
    }
    text = (text + decoder.decode()).trim();
    if (text.length > MAX_LOG_FULL) {
      text = text.slice(-MAX_LOG_FULL);
      // From a whole line.
      text = text.slice(text.indexOf('\n') + 1);
    }
    return text;
  } catch {
    return '';
  }
}

function reply(value, status) {
  return new Response(JSON.stringify(value), { status, headers: { 'Content-Type': 'application/json' } });
}
