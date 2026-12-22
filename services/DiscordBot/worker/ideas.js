// A new post in the community server's #ideas forum gets one answer from the bot, written by Workers AI: the idea in
// short, whether Bloxkeep already does it (from the README's feature list), how big it is and how it could be built;
// 👍 and 👎 go on the post for votes. The answer is in the post's language. worker.js (Gateway.idea) hears the post and
// posts the answer; this file holds the model, its instructions and the card.

import { COLOR } from './texts.js';

// Google's Gemini Flash-Lite, thinking first, through Google's OpenAI-style address (the worker's secret GEMINI_API_KEY,
// a free-tier key; Google may use what it's sent to improve its products, PRIVACY.md). Each model has its own free
// quota (500 answers a day, 15 a minute each), so when the first says it's used up (HTTP 429) the next is asked.
export const GEMINI_MODELS = ['gemini-3.5-flash-lite', 'gemini-3.1-flash-lite'];
const GEMINI_URL = 'https://generativelanguage.googleapis.com/v1beta/openai/chat/completions';
// How long Gemini gets, thinking included, before the next model answers instead.
const GEMINI_WAIT = 15_000;
// When Gemini doesn't answer: OpenRouter's free models (the worker's secret OPENROUTER_API_KEY; 50 answers a day, 20 a
// minute; their providers may keep and use what they're sent, PRIVACY.md), the first of these that answers. Gemma reads
// pictures; Nemotron is the biggest free one. They get this long.
export const OPENROUTER_MODELS = ['google/gemma-4-31b-it:free', 'nvidia/nemotron-3-ultra-550b-a55b:free'];
const OPENROUTER_URL = 'https://openrouter.ai/api/v1/chat/completions';
const OPENROUTER_WAIT = 20_000;
// Last, Workers AI's: DeepSeek V4.1 Flash, thinking first (paid plan: $0.30 per million tokens in, $1.20
// out; about half a cent an answer with the book, about a fifth of a cent once the book is in its cache).
export const IDEA_MODEL = '@cf/deepseek-ai/deepseek-v4.1-flash-1017';
// It answers at most this many times a day (UTC), ideas and chat together, so it costs at most about $0.25 a day
// whatever happens; past that only the free models answer.
export const PAID_PER_DAY = 40;
// At most this many ideas read a day (UTC), whatever happens: a flood of posts can't run up the bill.
export const IDEAS_PER_DAY = 100;
// The post as read: its title and text, cut here.
const POST_MAX = 4000;
// What Bloxkeep does now: the README's feature part, read from GitHub this often (kept in the object meanwhile).
export const FEATURES_EVERY = 6 * 3600_000;
const README = 'https://raw.githubusercontent.com/Bloxkeep/roblox-account-manager/main/README.md';
// Used when the README can't be read.
const FEATURES_FALLBACK = 'Bloxkeep is a free Windows app (Rust, GPUI) to manage and launch several Roblox accounts: encrypted vault on the PC, '
  + 'Multi-Roblox, presets and macros, anti-AFK and auto-rejoin, stats, themes, a Roblox tab (games, friends, avatar, profile, shop, inbox) per account, '
  + 'a Discord bot with /pc remote control.';

/** The README's features (from "## Features" to "## Download and install"), as plain text for the model. */
export async function readFeatures(env) {
  const res = await fetch(env.README_URL || README, { headers: { 'User-Agent': 'bloxkeep-bot' } });
  if (!res.ok)
    throw new Error(`README HTTP ${res.status}`);
  const md = await res.text();
  const from = md.indexOf('## Features'), to = md.indexOf('## Download and install');
  if (from < 0)
    throw new Error('README has no Features part');
  return md.slice(from, to > from ? to : undefined)
    .replace(/<img[^>]*alt="([^"]*)"[^>]*>/g, '')
    .replace(/<br>/g, ': ')
    .replace(/<[^>]+>/g, ' ')
    .replace(/\[([^\]]+)\]\([^)]+\)/g, '$1')
    .replace(/[ \t]+/g, ' ')
    .replace(/\n\s*\n+/g, '\n')
    .trim()
    .slice(0, 8000);
}

const SYSTEM = features => `You read feature ideas that users post in the Discord server of Bloxkeep, a free Windows app.
What Bloxkeep does today:
${features}

Bloxkeep is made by one developer, in Rust (GPUI for the interface), Windows only. It talks to Roblox's web APIs and starts the Roblox
client; it never reads or changes the Roblox client's memory, never injects code, never automates gameplay in ways that break
Roblox's Terms of Use, and keeps passwords and cookies only on the user's PC.

Answer with JSON only, in this shape:
{"lang": "<two-letter code of the post's language>",
 "summary": "<the idea in one or two plain sentences>",
 "exists": "<if Bloxkeep already does this or most of it: where and how, one sentence; else empty>",
 "size": "small" | "medium" | "large" | "no",
 "time": "<rough time for one developer, e.g. '1–2 days'; empty when size is no>",
 "why_no": "<when size is no: why it can't or shouldn't be built (against Roblox's rules, impossible, unsafe); else empty>",
 "plan": ["<3 to 5 short steps saying how it could be built in Bloxkeep>"],
 "ask": "<one question for the poster when the idea is unclear; else empty>"}
Rules: write every text in the post's language. Be short, concrete and honest, no hype, no emojis. Don't promise it will be
built. Use size "no" only for something against Roblox's rules, unsafe for accounts, or impossible on Windows. Only say
"exists" when the list above really shows it.`;

/**
 * Workers AI: the worker's binding, or (the tests, run with wrangler dev --local where the binding can't be reached) a
 * stand-in at AI_URL that gets the model and its input as JSON.
 */
export const aiOf = env => (env.AI_URL
  ? { run: async (model, input, options) => (await fetch(env.AI_URL, { method: 'POST', headers: options?.extraHeaders ?? {}, body: JSON.stringify({ model, ...input }) })).json() }
  : env.AI);

// Workers AI keeps the start of a prompt it has seen (the instructions and the knowledge book, the same every time) and
// bills it at a fiftieth of the price ($0.006 per million tokens instead of $0.30), on the copy of the model that saw it:
// this name sends the bot's asks to the same copy. The prompts put what changes (the conversation, "Right now") last.
const AI_AFFINITY = 'bloxkeep-bot';

/** How many tokens a model read, and how many of them came from its cache (OpenAI's usage shape), when it says. */
const tokensOf = out => {
  const u = out?.usage, read = u?.prompt_tokens;
  return typeof read === 'number' ? { read, cached: u.prompt_tokens_details?.cached_tokens ?? u.cached_tokens ?? 0 } : null;
};

/**
 * One answer from a model, read by `parse`, from the first that answers something `parse` takes: the free Gemini
 * models (with GEMINI_API_KEY; shared by every use), then OpenRouter's free models (with
 * OPENROUTER_API_KEY), then DeepSeek on Workers AI (paid), if `mayPay` (the day's PAID_PER_DAY, kept by the caller)
 * lets it. Throws when none did. `by` says which model answered, `missed` why the ones before it didn't.
 */
export async function complete(env, messages, parse, { json = false, effort = 'high', mayPay = async () => true } = {}) {
  // One of the OpenAI-style addresses. A busy one can hang for minutes before it gives up (HTTP 524), with the asker
  // waiting; past `wait` the next answers instead. The wait covers reading the answer too, so a stalled body can't hang.
  const openAiStyle = async (name, url, key, body, wait, headers = {}) => {
    try {
      const res = await fetch(url, {
        method: 'POST',
        headers: { Authorization: `Bearer ${key}`, 'Content-Type': 'application/json', ...headers },
        body: JSON.stringify({ messages, ...body }),
        signal: AbortSignal.timeout(wait),
      });
      if (!res.ok)
        throw new Error(`HTTP ${res.status}`);
      const out = await res.json();
      if (out?.error)
        throw new Error(`error ${out.error.code ?? ''}`.trim());
      return { ...parse(out), by: typeof out?.model === 'string' && out.model ? out.model : body.model, tokens: tokensOf(out) };
    } catch (e) {
      throw new Error(`${name} ${e.name === 'TimeoutError' ? `silent for ${Math.round(wait / 1000)} s` : e.message}`);
    }
  };
  const tries = [];
  // The next Gemini model only when one said its quota is used (429): that answer comes at once. One that stayed silent
  // has had its wait, so OpenRouter goes next rather than another wait.
  if (env.GEMINI_API_KEY)
    tries.push(async () => {
      const said = [];
      for (const model of GEMINI_MODELS) {
        try {
          return await openAiStyle('Gemini', env.GEMINI_URL || GEMINI_URL, env.GEMINI_API_KEY,
            { model, reasoning_effort: effort }, Number(env.GEMINI_WAIT_MS) || GEMINI_WAIT);
        } catch (e) {
          said.push(e.message.replace(/^Gemini /, ''));
          if (!/^Gemini HTTP 429$/.test(e.message))
            break;
        }
      }
      throw new Error(`Gemini ${[...new Set(said)].join(' / ')}`);
    });
  if (env.OPENROUTER_API_KEY)
    tries.push(() => openAiStyle('OpenRouter', env.OPENROUTER_URL || OPENROUTER_URL, env.OPENROUTER_API_KEY,
      { model: OPENROUTER_MODELS[0], models: OPENROUTER_MODELS, reasoning: { effort }, ...(json ? { response_format: { type: 'json_object' } } : {}) },
      Number(env.OPENROUTER_WAIT_MS) || OPENROUTER_WAIT,
      { 'HTTP-Referer': 'https://bloxkeep.github.io/roblox-account-manager/', 'X-Title': 'Bloxkeep bot' }));
  tries.push(async () => {
    if (!(await mayPay()))
      throw new Error("DeepSeek not asked: the day's paid answers are used");
    try {
      const out = await aiOf(env).run(IDEA_MODEL, {
        messages,
        ...(json ? { response_format: { type: 'json_object' } } : {}),
        reasoning_effort: effort,
        max_completion_tokens: 6000,
        temperature: 0.3,
      }, { extraHeaders: { 'x-session-affinity': AI_AFFINITY } });
      return { ...parse(out), by: IDEA_MODEL, tokens: tokensOf(out) };
    } catch (e) {
      throw new Error(`DeepSeek ${e.message}`);
    }
  });
  const misses = [];
  for (const run of tries) {
    try {
      return { ...(await run()), missed: misses.join('; ') || null };
    } catch (e) {
      misses.push(e.message);
    }
  }
  throw new Error(misses.join('; '));
}

/** What a model said about one post, checked (complete above). */
export async function readIdea(env, features, post, book = '', mayPay = undefined) {
  const user = [`Title: ${post.title}`, post.tags.length ? `Tags: ${post.tags.join(', ')}` : '', '', post.text]
    .filter((l, i) => l || i === 2).join('\n').slice(0, POST_MAX);
  const system = SYSTEM(features || FEATURES_FALLBACK)
    + (book ? `\n\nWhat users run into with Bloxkeep, and its known limits (use it to judge what exists and what can't be done):\n${book}` : '');
  return complete(env, [{ role: 'system', content: system }, { role: 'user', content: user }], parseIdea, { json: true, mayPay });
}

/** A model's answer (OpenAI's shape) as the card's fields; its JSON may come wrapped in a code block or words. */
function parseIdea(out) {
  const text = out?.choices?.[0]?.message?.content ?? out?.response ?? '';
  let json = text;
  if (typeof text !== 'object') {
    const raw = String(text), from = raw.indexOf('{'), to = raw.lastIndexOf('}');
    json = JSON.parse(from >= 0 && to > from ? raw.slice(from, to + 1) : raw);
  }
  const s = v => (typeof v === 'string' ? v.trim() : '');
  const idea = {
    lang: s(json.lang).toLowerCase().slice(0, 2) || 'en',
    summary: s(json.summary),
    exists: s(json.exists),
    size: ['small', 'medium', 'large', 'no'].includes(json.size) ? json.size : 'medium',
    time: s(json.time),
    whyNo: s(json.why_no),
    plan: (Array.isArray(json.plan) ? json.plan : []).map(s).filter(Boolean).slice(0, 5),
    ask: s(json.ask),
  };
  if (!idea.summary)
    throw new Error('the model gave no summary');
  return idea;
}

const LABELS = {
  en: { short: 'In short', exists: 'Already in Bloxkeep', size: 'Size', plan: 'How it could be built', ask: 'A question for you', no: "Why it can't be built",
    sizes: { small: 'Small', medium: 'Medium', large: 'Large', no: 'Not possible' },
    footer: 'Bloxkeep AI · an automatic first look, not a promise · vote with 👍 or 👎 on the post' },
  vi: { short: 'Tóm lại', exists: 'Bloxkeep đã có', size: 'Độ lớn', plan: 'Cách có thể làm', ask: 'Hỏi thêm bạn', no: 'Vì sao không làm được',
    sizes: { small: 'Nhỏ', medium: 'Vừa', large: 'Lớn', no: 'Không làm được' },
    footer: 'Bloxkeep AI · nhận xét tự động, không phải lời hứa · bình chọn bằng 👍 hoặc 👎 trên bài' },
};

const cut = (s, n) => (s.length > n ? `${s.slice(0, n - 1)}…` : s);

/** The bot's answer in the post's thread. */
export function ideaMessage(idea, postId) {
  const w = LABELS[idea.lang] ?? LABELS.en;
  const fields = [];
  if (idea.exists)
    fields.push({ name: w.exists, value: cut(idea.exists, 1000) });
  fields.push({ name: w.size, value: idea.size === 'no' || !idea.time ? w.sizes[idea.size] : `${w.sizes[idea.size]} · ${cut(idea.time, 60)}` });
  if (idea.size === 'no' && idea.whyNo)
    fields.push({ name: w.no, value: cut(idea.whyNo, 1000) });
  if (idea.size !== 'no' && idea.plan.length)
    fields.push({ name: w.plan, value: cut(idea.plan.map((p, i) => `${i + 1}. ${p}`).join('\n'), 1000) });
  if (idea.ask)
    fields.push({ name: w.ask, value: cut(idea.ask, 500) });
  return {
    embeds: [{
      title: w.short,
      description: cut(idea.summary, 1000),
      color: idea.size === 'no' ? COLOR.grey : idea.exists ? COLOR.green : COLOR.blurple,
      fields,
      footer: { text: w.footer },
    }],
    message_reference: { message_id: postId, fail_if_not_exists: false },
    allowed_mentions: { parse: [] },
  };
}
