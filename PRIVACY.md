# Privacy policy

Bloxkeep runs on your PC and has no accounts of its own. It never sends your Roblox accounts, their names or ids to
its developer. What reaches the developer is a feedback message you choose to send, the end of `error.log` (account
names, ids and secrets removed) when you uninstall Bloxkeep, and, while Bloxkeep is open, an anonymous "open now" note
so they can see how many people use it right now, and so every Bloxkeep user can see which games Bloxkeep's users play.
While that note is on, Game stats also sends how it reads a game: the names of the game's numbers with their values
rounded to three digits, and what you change in **Customize**, so the developer can check how well it picks numbers on
its own. The note and Game stats' part turn off together in
**Settings › Bloxkeep › Privacy › Add me to the online count**.

## What stays on your PC

Your accounts (cookies, passwords if you saved them, authenticator keys) are kept in `vault.rmv`, encrypted with your
master password (AES-256-GCM, key from PBKDF2-HMAC-SHA256 with 600,000 iterations). The master password is never
stored. The other files in Bloxkeep's data folder, and how they're protected, are listed in
[Data and security](README.md#data-and-security).

## What leaves your PC, and when

| Where | When, and what |
|---|---|
| Roblox's API hosts (`*.roblox.com`, and `*.robloxapp.vnggames.com` for Roblox VNG accounts) | Only for accounts you added: signing in (the password only goes to `auth.roblox.com`), session and ban checks, saving the new sign-in Roblox sends when it renews one, status every 30 seconds, game, server, friend and player lookups, join tickets, the newest Roblox version |
| `www.roblox.com` | The browser sign-in window, profiles, and the join link handed to Roblox |
| `*.rbxcdn.com` | Avatars and game pictures |
| Roblox's captcha providers (Arkose Labs, HUMAN Security) | Only in the puzzle window, when Roblox asks for a captcha during password sign-in |
| Apple's iTunes Search (`itunes.apple.com`, pictures from `*.mzstatic.com`) | Only when your music app (Spotify) plays a song without giving Windows its album picture (none, or a still of the song's video): the song's name and its first artist, and which of Apple's stores to look in (from the song's writing or your PC's region in Windows), to find the album picture. Nothing about you or your accounts |
| LRCLIB (`lrclib.net`, an open library of lyrics) | Only after you turn a song's lyrics on in its card, and while that card is open: the song's name and its first artist, to find the lyrics. Nothing about you or your accounts |
| GitHub (`github.com`, `raw.githubusercontent.com`) | Checking for and downloading Bloxkeep updates (can be turned off in **Settings › Bloxkeep**), and reading the Roblox watch's findings about Roblox builds (`multi-status.json`). No account data is sent |
| Microsoft (`go.microsoft.com`) | Only when WebView2 has to be installed |
| Cloudflare Quick Tunnel (`trycloudflare.com`) | Only after you start remote viewing in **Accounts › Game monitor**. The temporary link serves the list of Roblox windows and their display names when available, and live video from the Roblox window selected by a viewer. Anyone with the full link can watch. No login credentials are sent. The session ends when you stop it, lock Bloxkeep, quit, or after two hours |
| Node.js and GitHub release assets | Remote viewing downloads and verifies the required video and tunnel tools when you first turn it on. No account data is sent with the downloads |
| Bloxkeep's feedback service (a Cloudflare Worker that forwards to the developer's Discord) | Only when you press **Send** in **Send feedback**: your message, a contact if you give one, Bloxkeep's and Windows' versions, the app's language and, if ticked, the end of `error.log` with account names, ids, passwords, cookies and similar details removed. **See exactly what will be sent** shows all of it first ([details](docs/feedback.md)). When you uninstall Bloxkeep, the uninstaller sends the end of `error.log` with the same details removed, with Bloxkeep's and Windows' versions, the language and the reason you picked, if any; its last page says so |
| Bloxkeep's Discord bot (`bloxkeep-bot.bloxkeep-app.workers.dev`, a Cloudflare Worker) | While Bloxkeep is open, unless **Settings › Bloxkeep › Privacy › Add me to the online count** is off: every minute (further apart when many people have Bloxkeep open), and once as it closes, an id made from your PC (Windows' id for the PC, scrambled one way so it can't be traced back; linked to no account, vault, Roblox or Discord, and the same after you reinstall Bloxkeep, so a reinstall isn't counted twice), Bloxkeep's version, where its updating stands in a word (up to date, downloading, waiting to install, stopped by your antivirus, offline, failed, or turned off), the app's language, how long this PC has had Bloxkeep in three rough groups (under a day, under a week, longer) and, once, that a new install has just opened (and whether this Windows user had Bloxkeep before and removed it: Bloxkeep notes in the registry, `HKEY_CURRENT_USER\Software\BloxkeepHistory`, when it was first set up for you, and the uninstaller leaves that one date so a later install can tell; only the yes or no is sent, never the date. Delete that key to forget it); also which games your accounts are in now (Roblox's game ids, not the
servers), how many accounts run, and for each account that dropped out since the last note, its game and why in a word
(kicked, lost connection, server shut down, couldn't join), plus the name you typed for the **Most alts now** board, if
you joined it, which of Bloxkeep's themes you picked (not your custom theme's colours or picture), whether **Watch remotely** is on (never its link), and which games **Game stats** is taking numbers from now (Roblox's game ids). Never an account, its name or its id. Nothing else. The games, the number of accounts, the board name and the theme
are kept with that id only while that Bloxkeep counts as open (on the bot's own storage, so that a restart of the bot doesn't blank them), and deleted with the id; a drop is kept only in memory, for 15 minutes. What others see of it
(in Bloxkeep and in the Discord server's `/online`) are sums: a game once 3 or more PCs are in it, a game where 3 or
more PCs dropped out the same way in the last 15 minutes, the board's names with their number of accounts, and a theme with how many use it once 2 or more PCs do (**Popular** in Settings › Appearance). The bot keeps an id only while that Bloxkeep counts as open (until a while after its last note, or until it says it's closing), then deletes it. It never keeps your IP address and keeps no history of who was open when: only, for each day, the highest number open at once, how many different PCs had Bloxkeep open, how many of those were new installs (and how many of those came back after removing it), how many in each of the three groups, and how many were in each updating state. To count those without keeping ids, each id is scrambled one way with a random key made for that day, and the day's list of scrambled ids and its key are deleted when the day is over (Vietnam time). Turning the switch off sends one last note that you've gone, and nothing after. When you uninstall Bloxkeep with the switch on, the uninstaller sends the same id once with "removed" and the reason you picked, if any (didn't work, not needed, too hard, something else); the bot only adds it to that day's number of removals by reason |
| Bloxkeep's Discord bot, for Game stats' **Community** | Only while you use the Community in Game stats: the same id made from your PC (above), so the bot knows which setups are yours and that you liked or took one only once. When you **Share** a setup: the game's id and name, the title, the name and the note you typed, and the setup itself (which numbers to track, where they sit in the game, their names and kinds). Never an account, its name or its id. A shared setup stays until you remove it or enough players report it; it is kept with that id (to let you replace or remove it), and shown to others without it. When you **Use** a shared setup, once a day while its numbers come in, Bloxkeep tells the bot it works, so others see how many it works for |
| Bloxkeep's Discord bot, for Game stats' **shared choice** | Only while **Add me to the online count** is on, and only when you change what a game tracks in **Customize**: the game's id, the same id made from your PC (above), and what you changed from what the game was given (the numbers you added or renamed, with where each sits in the game, its name and kind, and the ones you took away or hid). Never an account, its name or its id, nor what the numbers are; a place in the game whose name holds a long number (often a player's own id) is left out. The bot keeps one such note per PC and game, replaced when you change it again. Once 3 or more PCs agree on a number, it becomes the game's shared choice, which Bloxkeep reads from `img.letanlex.id.vn` (with no id) for players of a game Bloxkeep has no ready-made setup for, until they set it up themselves |
| Bloxkeep's Discord bot, for measuring how Game stats picks numbers | Only while **Add me to the online count** is on and Game stats reads a game: at most every 10 minutes for each game, the game's id, the same id made from your PC (above), and what the stats reader saw in the game: for each number, where it sits in the game, its name, whether it is a number, words or an on/off, the number rounded to three digits, whether its screen was open, whether it changed, and whether Bloxkeep tracked it on its own. Never the words a value holds, an account, its name or its id: a line whose place or name holds one of your accounts' names or ids is left out, and so are other players' rows and places whose name holds a long number. The bot keeps the newest such list per PC and game and uses it, with the shared-choice notes above, only to check how well Bloxkeep picks numbers on its own |
| Bloxkeep's Discord bot, for Game stats' **pictures** | Only while Game stats shows a game: the game's id and name with the names of the things in its inventory that have no picture Roblox shows, so the bot can look for one; and the ids of the game's pictures that Roblox keeps private (Roblox's own asset ids), to get the ones the bot already keeps. When Bloxkeep gets a private picture itself (from Roblox, signed in as your vault's main account, the way Roblox's own app asks for it while playing), it gives the bot the picture's id and its address on Roblox's servers; the bot fetches the picture from there and keeps it for everyone. Never an account, its name, its id or its sign-in. Pictures are read back from `img.letanlex.id.vn` with nothing sent |
| `img.letanlex.id.vn`, for **profile effects, rooms and painted themes** | Only when you pick a profile effect or one of the painted rooms in the Closet, or a theme with a painted picture, or one you use isn't on this PC yet: Bloxkeep gets its drawings, checks them, and keeps them on this PC. Nothing is sent with the question: no account, no id |
| Bloxkeep's Discord bot, for updates | Every few minutes while **automatic updates** are on, Bloxkeep asks the bot which version is out, so it can update within minutes rather than within the hour. Nothing is sent with the question, and the bot keeps nothing about who asked |
| Bloxkeep's Discord bot, for **Control from Discord** | Only while **Settings › Discord › Control from Discord** is on: a connection kept open to the bot, proven with a random secret made on your PC (the bot keeps only a one-way hash of it); your PC's name and the names of your accounts and presets (so Discord can suggest them as you type `/pc`); and the answers to the `/pc` commands you send from Discord, such as the status card (account names, games, play time). The bot keeps on disk only which Discord account your PC is linked to and the PC's name. The code you type into `/pc link` is kept in memory for ten minutes, and links nothing until you press **Allow** in Bloxkeep; the names, only while the connection is open; commands and answers pass through without being kept. Pictures from `/pc screenshot` (your Roblox windows, without their title bars) go from your PC straight to Discord, to the link of that one answer, and never through the bot. Never cookies or passwords. Turning it off tells the bot to forget the link |
| Your Discord webhook (`discord.com`) | Only when you turn on **Settings › Discord**: account names (or **Account 1**, **Account 2**… when hidden), game names, play time, sessions, PID, RAM, and links to Roblox's own pictures of the games and of the accounts' avatars (no avatar when names are hidden). Never cookies or passwords |
| The backup folder you choose | A copy of the encrypted vault; a OneDrive or Google Drive app may sync it |

**Bloxkeep's Discord bot** (a Cloudflare Worker) runs apart from the app and knows nothing about your accounts unless you
turn on Control from Discord (then only their names, as above). Apart
from the "open now" notes above and **Control from Discord** (only when you turn it on), the app talks to it in one way
only: its Discord button opens the bot's address in your browser, which sends you on to the community server's current
invite, and sends nothing itself. How many people have
Bloxkeep open shows in the bot's status in Discord; its developers also see it by version and language. In the
servers that add it, Discord tells it who posted a message in which channel, but not what the message says (the bot
doesn't ask for message content). It uses that for one thing only: in a server that set up a trap channel with
`/setup`, whoever posts there is banned. It keeps none of it, only what it needs to stay connected (its own session,
and when its connection started and ended), each server's choices made with `/notify`, `/board`, `/setup` and
`/verify`, and a note of each ban for that server's moderators. In a server that uses `/verify`, pressing **Verify**
shows you a captcha; the bot remembers its code (for five minutes) and when you asked (for ten, to limit tries) with
your Discord id, in memory only, and gives you the server's role once you type the code right. The chart in `/online` (for Bloxkeep's developers) is drawn by [QuickChart](https://quickchart.io) from the last seven days' highest numbers of Bloxkeep apps open at once, and nothing else. In the Bloxkeep server's `#ideas`, a new post's title, tags and text (not your name) are sent once to an AI that writes the bot's answer under it: Google's Gemini, on its free tier, where Google may use what it is sent to improve its products; when Gemini doesn't answer, a free model (Google's Gemma or NVIDIA's Nemotron) through [OpenRouter](https://openrouter.ai), whose providers may keep and use what they are sent; or else Cloudflare's Workers AI, which keeps nothing. The bot keeps only that it answered the post. The bot also talks in that server: every message
in `#ask-bloxkeep`, and messages that mention it in a `#help` post. For each answer, your message, the last few
messages before it there (up to 10, from the last two hours) and the names shown with them go once to that AI, with
the pictures in your message (up to 3; not the pictures in the messages before it). To find the bot's notes closest to
your question, your message's text also goes to Cloudflare's Workers AI, which keeps nothing. When those notes don't cover
it and it is more than a greeting or thanks, the bot looks it up on the web first: your message's text (with your
previous message there when it is short, and no name) goes to [Exa](https://exa.ai)'s search, which may keep what it
is sent. The bot keeps, under your Discord id, when you last talked to it, how many answers it gave you that day, and
one short line the AI writes about what you asked (for example "Multi-Roblox closes windows; English"); all of it is
forgotten after 60 days without talking to the bot. Ask a moderator to have it removed sooner. When the bot's notes
don't cover a question, the AI also names its topic in a few words (for example "Mac version"); the bot keeps that topic
for 14 days with no name, id or message, and shows the most asked ones only to Bloxkeep's developers, to know what to
write notes about. Now and then, for a reaction GIF, the AI's few search words (not your message) go to
[GIPHY](https://giphy.com)'s search; the GIF is GIPHY's link, which Discord loads from GIPHY. To spot spam in
`#ask-bloxkeep`, the bot keeps your last few messages there in memory for two minutes; someone who spams, or keeps
insulting the bot, is timed out for 5 minutes (at most once a day), which the bot keeps under their Discord id until the
day is over and notes for the server's moderators.

Each of these services has its own privacy policy: [Roblox](https://www.roblox.com/info/privacy),
[GitHub](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement),
[Microsoft](https://privacy.microsoft.com/privacystatement), [Cloudflare](https://www.cloudflare.com/privacypolicy/),
[Discord](https://discord.com/privacy), [Google (Gemini API)](https://ai.google.dev/gemini-api/terms),
[OpenRouter](https://openrouter.ai/privacy), [Exa](https://exa.ai/privacy-policy), [GIPHY](https://support.giphy.com/hc/en-us/articles/360032872931-GIPHY-Privacy-Policy).

## Removing everything

Uninstalling Bloxkeep removes the program. Your accounts and settings are deleted too when you tick **Also delete my
accounts and settings** in the uninstaller; backups in your backup folder are never touched. See
[Uninstall](README.md#uninstall).

## Questions

Open an issue at https://github.com/Bloxkeep/roblox-account-manager/issues.
