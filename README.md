<p align="center">
  <img src="RobloxManager/wwwroot/logo.svg" width="88" alt="Bloxkeep logo">
</p>
<h1 align="center">Bloxkeep</h1>
<p align="center">All your Roblox accounts, and everything you do with them, in one Windows app.</p>
<p align="center">English | <a href="README.vi.md">Tiếng Việt</a></p>
<p align="center">
  <a href="https://github.com/Bloxkeep/roblox-account-manager/releases/latest"><img src="https://img.shields.io/github/v/release/Bloxkeep/roblox-account-manager?label=release" alt="Newest release"></a>
  <a href="https://github.com/Bloxkeep/roblox-account-manager/releases"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fbloxkeep-bot.bloxkeep-app.workers.dev%2Fbadge%2Fdownloads" alt="Downloads of the install files"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011%20(64--bit)-0078D4" alt="Windows 10 or 11, 64-bit">
  <img src="https://img.shields.io/badge/Rust-GPUI-B7410E" alt="Built with Rust and GPUI">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Bloxkeep_1.0-green" alt="Bloxkeep License"></a>
  <a href="https://bloxkeep-bot.bloxkeep-app.workers.dev/discord"><img src="https://img.shields.io/badge/Discord-join_the_server-5865F2" alt="Join Bloxkeep's Discord server"></a>
</p>
<p align="center"><a href="https://github.com/Bloxkeep/roblox-account-manager/releases/latest/download/Bloxkeep-Setup.exe"><img src="https://img.shields.io/badge/Download_for_Windows-Bloxkeep--Setup.exe-2ea44f?style=for-the-badge" height="36" alt="Download Bloxkeep for Windows (Bloxkeep-Setup.exe, the newest version)"></a> <a href="https://bloxkeep-bot.bloxkeep-app.workers.dev/discord"><img src="https://img.shields.io/badge/Discord-Join_the_server-5865F2?style=for-the-badge&logo=discord&logoColor=white" height="36" alt="Join Bloxkeep's Discord server"></a></p>
<p align="center"><a href="#download-and-install">Download</a> · <a href="#getting-started">Getting started</a> · <a href="https://bloxkeep.github.io/roblox-account-manager/guide/">User guide</a> · <a href="https://bloxkeep.github.io/roblox-account-manager/">Website</a> · <a href="https://bloxkeep.github.io/roblox-account-manager/whats-new/">What's new</a> · <a href="#community">Community</a> · <a href="#data-and-security">Security</a> · <a href="#faq">FAQ</a> · <a href="PRIVACY.md">Privacy</a></p>

<p align="center"><img src="docs/screenshots/1.1/home.webp" width="900" alt="Bloxkeep's Home: the game played last with its picture and figures, the monthly Recap, your games below, and your accounts down the right side"></p>

Pick a game, pick accounts, press **Play**: Bloxkeep opens a Roblox window for each one and keeps them in the game. Every account also gets Roblox's own pages inside the app (games, friends, avatar, shop, inbox, Limiteds), and Game stats shows what each account has in a game: money, level, items. Accounts and passwords stay on your PC, encrypted with your master password.

**New in 1.1.11:** Game stats with each account's bag in a game, Find items across every account, Recap (your month on Roblox as a short story), Roblox's press-and-hold check solved for you, Limiteds bought and sold from the app, and Bloxkeep's own copy of Roblox's newest build so windows open without waiting for Roblox's updater. [What's new](https://bloxkeep.github.io/roblox-account-manager/whats-new/)

This repository holds Bloxkeep's source code, its releases and the issue tracker. The user guide lives on the [website](https://bloxkeep.github.io/roblox-account-manager/).

*Bloxkeep is an independent project, not affiliated with or endorsed by Roblox Corporation. Roblox is a trademark of Roblox Corporation.*

## Features

<table>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox.webp" width="420" alt="The Roblox tab: friends with Join, and the games each account keeps playing"><br><b>Roblox inside Bloxkeep</b><br>Games, friends, avatar (in 3D), profile, shop and inbox for each account, every account in a tab of its own. Search Roblox's games as you type, even by initials (gpo, ps99) or with a typo.</td>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/game.webp" width="420" alt="A game's page: Play with a server region and privacy, Roblox's figures, and how each of your accounts did there this week"><br><b>A page for every game</b><br>Codes for any game, working and expired, copied in one click. Roblox's figures, gameplay clips with sound, events, news, item values, passes, servers by country and the game's wiki, with how each of your accounts did there this week. <a href="https://bloxkeep.github.io/roblox-account-manager/guide/playing/">Playing</a></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/game-stats.webp" width="420" alt="Game stats: a game's figures for all accounts (speed, money, eggs, tokens), a chart of the last 24 hours and the accounts ranked below"><br><b>Game stats</b><br>A game's own numbers (money, level, kills, items and more) for every account, with charts, a ranking and what each session earned. Pick the numbers, rename them, and share your setup with the Community or take someone else's. Reading a game can get an account banned: Bloxkeep says so before it starts.</td>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/inventory.webp" width="420" alt="Game stats, Inventory: one account's pets in a game with the game's own pictures, how many it has and which are in use"><br><b>Each account's bag</b><br>What an account holds in a game, with the game's own pictures and rarities, sorted the way the game sorts it, with filters such as rarity.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/find-items.webp" width="420" alt="Find items: items from every account's saved bags in a grid, with how many are owned, by how many accounts, in which game and their rarity"><br><b>Find items</b><br>Search every account's saved bag at once: who holds an item and how many, as a list, a grid or a graph grouped the way the game groups its things.</td>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/recap.webp" width="420" alt="Recap: the opening card of November 2026's recap, 'Your month in Roblox, told by Bloxkeep'"><br><b>Recap</b><br>Your month on Roblox as a short animated story to music, with your accounts' avatars: the month's hours, the game played most, your squad of accounts, drops and rejoins, and a player card to keep. It waits on Home when the month ends.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/accounts.webp" width="420" alt="Accounts as a list: each account's state, last game and a Play or Sign in button, with the chosen account's details on the right"><br><b>Every account at a glance</b><br>Add accounts with your phone, username and password (2-step works), a browser window, a cookie or another Bloxkeep file. Roblox's press-and-hold check is solved for you, also for several accounts at once and in the middle of a game. See who is playing, where, why one dropped, who needs to sign in again or is banned. <a href="https://bloxkeep.github.io/roblox-account-manager/guide/accounts/">Accounts</a></td>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/automation.webp" width="420" alt="Automation: presets with their accounts, game, schedule and switches"><br><b>Presets and macros</b><br>Accounts, game and server saved for one click, on a schedule if you like. Macros (Beta) written as plain sentences, with a small panel beside the game. <a href="https://bloxkeep.github.io/roblox-account-manager/guide/presets/">Presets</a> · <a href="https://bloxkeep.github.io/roblox-account-manager/guide/macros/">Macros</a></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/stats.webp" width="420" alt="Statistics: play time, a timeline of each account, play by hour and why accounts dropped"><br><b>Stats and alerts</b><br>Play time against the days before, each account's timeline, why accounts dropped and the time it cost. Alerts in your Discord channel or on your phone, and <code>/pc</code> in Discord to check and control your PC from anywhere: <code>/pc watch</code> shows its Roblox windows live on your phone. <a href="https://bloxkeep.github.io/roblox-account-manager/guide/discord/">Discord</a></td>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/settings.webp" width="420" alt="Settings, Launching: Multi-Roblox, window layouts and the launcher Roblox opens with"><br><b>Roblox your way</b><br>Multi-Roblox, window layouts, graphics, FPS and volume per account; open with Roblox, Bloxstrap, Fishstrap, Voidstrap, Corestrap or your own launcher. Bloxkeep keeps its own copy of Roblox's newest build, and opens the next window only once there is enough free RAM for it. <a href="https://bloxkeep.github.io/roblox-account-manager/guide/settings/">Settings</a></td>
</tr>
</table>

Also: anti-AFK and auto-rejoin to stay in game, the Game monitor and a mini window, account groups, a profile song and decorations on your profile, group chats, each game's privacy set for you while you play, servers picked by country, Easy setup that tunes Roblox for your PC, a theme that follows your Wallpaper Engine wallpaper, the song playing on Spotify in the status bar, an encrypted vault with backups to a OneDrive or Google Drive folder, names hidden for streams, dozens of themes (11 painted by David Revoy and Raghukamath), and 16 languages: English, Tiếng Việt, Español, Português (Brasil), Bahasa Indonesia, Français, Deutsch, Русский, 日本語, 한국어, Türkçe, Polski, ไทย, ລາວ, Filipino and Bahasa Melayu.

Every feature in one list and the illustrated guide: [Bloxkeep's website](https://bloxkeep.github.io/roblox-account-manager/#all).

### The Roblox tab

Each account's Roblox inside Bloxkeep, no browser needed: one tab per account, each with every page below.

<table>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox.webp" width="420" alt="The Games page: friends with Join and the games to keep playing"><br><b>Games</b><br>Friends online with Join, the games each account keeps playing, Roblox's charts, and search as you type.</td>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox/friends.webp" width="420" alt="Friends: friend requests with Accept"><br><b>Friends</b><br>Every friend, who is online or playing, and friend requests to accept in one click.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox/avatar.webp" width="420" alt="Avatar: the avatar in 3D beside what it wears"><br><b>Avatar</b><br>The avatar in 3D, everything it wears, skin colour, R6 or R15, and what the outfit is worth.</td>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox/profile.webp" width="420" alt="Profile: banner, profile song and the account's figures"><br><b>Profile</b><br>The account's profile with a banner, a profile song, its figures and a collection of games.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox/communities.webp" width="420" alt="Communities: a community with its members and your permissions"><br><b>Communities</b><br>Each community's members, roles and your permissions, its store, games and allies; join with several accounts at once.</td>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox/shop.webp" width="420" alt="Marketplace: free items in a grid"><br><b>Marketplace</b><br>Clothing, accessories and animations, new free items, Limiteds, and the items you watch for a lower price.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox/deals.webp" width="420" alt="Limited deals: Limiteds with how far under their RAP they sell"><br><b>Limited deals</b><br>Limiteds selling now below their RAP or Value, the best deal first. Buy one from its owners in two clicks, or put your own copies on sale and change their price.</td>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox/inbox.webp" width="420" alt="Inbox: chats with friends and groups"><br><b>Inbox</b><br>Chats and group chats with an emoji picker, Roblox's Party started from a chat, messages, notifications that work like roblox.com's, your Robux and trades.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox/inventory.webp" width="420" alt="Inventory: the account's accessories"><br><b>Inventory</b><br>What each account owns, by kind, and every private server it pays for.</td>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox/mods.webp" width="420" alt="Mods: skyboxes, textures and effects to install"><br><b>Mods</b><br>Skyboxes, textures, fonts and effects for Roblox, installed in one click.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox/settings.webp" width="420" alt="Settings: the account's status and details"><br><b>Settings</b><br>The account's Roblox settings: its status and violations, privacy, where it is signed in and trades. Change its password (Bloxkeep keeps the new one) or turn on 2-step in one click, and its codes fill in by themselves.</td>
</tr>
</table>

## Download and install

Windows 10 or 11, 64-bit. Nothing else to install first.

| File | For |
|---|---|
| [`Bloxkeep-Setup.exe`](https://github.com/Bloxkeep/roblox-account-manager/releases/latest/download/Bloxkeep-Setup.exe) | A normal install: small, downloads the newest version, any folder, no admin rights. |
| `Bloxkeep-Setup-Offline.exe` | The same with everything inside, for a PC without internet. |
| `Bloxkeep-Portable.zip` | No install: unzip and run `Bloxkeep.exe`. |

All three are on [Releases](https://github.com/Bloxkeep/roblox-account-manager/releases/latest).

> [!CAUTION]
> Only download Bloxkeep from this repository's Releases. A copy from anywhere else may steal your accounts.

The files aren't code-signed yet, so SmartScreen warns the first time: **More info › Run anyway**. Check a file against `SHA256SUMS.txt` in the release if you like. Details: [Install](https://bloxkeep.github.io/roblox-account-manager/guide/getting-started/#install).

### Updates

Bloxkeep updates itself in the background and installs when you aren't using it, coming back unlocked where you left it. **Restart to update** in the bar at the bottom does it now. **Settings › Bloxkeep** turns it off or adds beta versions. [Updates](https://bloxkeep.github.io/roblox-account-manager/guide/getting-started/#updates)

### Uninstall

Windows **Settings › Apps › Installed apps › Bloxkeep › Uninstall**. Tick **Also delete my accounts and settings** to remove your data too; otherwise it's kept for a reinstall. [Uninstall](https://bloxkeep.github.io/roblox-account-manager/guide/getting-started/#uninstall)

## Getting started

1. **Set a master password.** It unlocks Bloxkeep and **can't be recovered**. New PC? Choose **Restore from a backup**.
2. **Add accounts.** **Add account**, then **Sign in with your phone** (recommended), username and password, or a browser window.
3. **Play.** Open a game from Home or the Roblox tab, choose the accounts, press **Play**.

Step by step, with pictures: [Getting started](https://bloxkeep.github.io/roblox-account-manager/guide/getting-started/).

## Community

<a href="https://bloxkeep-bot.bloxkeep-app.workers.dev/discord"><img src="https://img.shields.io/badge/Discord-Join_the_Bloxkeep_server-5865F2?style=for-the-badge&logo=discord&logoColor=white" height="36" alt="Join Bloxkeep's Discord server"></a>

Ask for help, share an idea, and hear about Roblox updates and new Bloxkeep versions as they happen. A quick check when you join keeps scam bots out.

| Channel | For |
|---|---|
| `#announcements` | New Bloxkeep versions and news |
| `#roblox-updates` | Roblox builds coming and live, and outages |
| `#help` | One question per post: what you did, what happened, your version |
| `#bug-reports` | Something broke? The steps and what happened |
| `#ideas` | One idea per post. React to the ones you want |
| `#general-vn` | Trò chuyện bằng tiếng Việt |

Type `/multi` to the bot to see whether Multi-Roblox works on the current Roblox and the one coming next. Nobody from Bloxkeep will ever ask for your cookie, password or 2-step codes.

## Keyboard shortcuts

`Ctrl+K` quick search · `Ctrl+F` search · `Ctrl+L` game box · `Ctrl+A` select all · `Enter` play · `F2` edit · `Delete` delete · `Esc` clear the selection · `Ctrl+Alt+1`–`9` run a macro, `Ctrl+Alt+0` stop them all. Right-click an account for its menu. All of them: [Keyboard shortcuts](https://bloxkeep.github.io/roblox-account-manager/guide/troubleshooting/#keyboard-shortcuts).

## Data and security

- **On your PC only**, in `%LOCALAPPDATA%\Bloxkeep` (the portable copy: a `data` folder beside it).
- **Encrypted** with AES-256-GCM, the key made from your master password (PBKDF2-HMAC-SHA256, 600,000 rounds). The master password is never stored.
- **Your password and cookies only go to Roblox.** Besides Roblox it talks to GitHub (updates), Roblox's captcha providers (only in a puzzle window), and its own bot for the online count, which you can turn off (a code made from this PC that can't be traced back, the version, the language, the games your accounts are in, how many run and why one dropped out; while it is on and Game stats reads a game, also the names of that game's numbers with their values rounded to three digits and what you change in Customize, so Game stats can learn which numbers to pick; never an account) and, while you use Game stats, for its Community, shared setups and pictures (never an account either); plus whatever you choose to send (feedback, your Discord webhook, your backup folder). Every host and what goes there: [privacy policy](PRIVACY.md).
- **Locking** drops every decrypted cookie and password from memory. Copied secrets are wiped from the clipboard after 30 seconds.

> [!WARNING]
> Forget the master password and your saved accounts are gone. A backup only opens with the password it was saved with.

Never send anyone a cookie, `vault.rmv` or a backup: each is a full sign-in to your accounts. More: [Backup and security](https://bloxkeep.github.io/roblox-account-manager/guide/backup-and-security/).

## Backup and restore

Turn on **Settings › Backup & data › Back up to a folder** and pick a OneDrive or Google Drive folder: the encrypted vault is copied there after each change. On a new PC: install, **Restore from a backup**, enter the password it was saved with. [Backups](https://bloxkeep.github.io/roblox-account-manager/guide/backup-and-security/#automatic-backups)

## FAQ

**Is this a virus?** No. New unsigned files get warnings. Compare the SHA-256 with `SHA256SUMS.txt`, read the source or [build it yourself](#build-from-source). If your antivirus removed it, report it as a false positive.

**Found a bug or want a feature?** **Settings › Bloxkeep › Send feedback** (it shows exactly what it sends), post in `#bug-reports` or `#ideas` on [Discord](#community), or [open an issue](https://github.com/Bloxkeep/roblox-account-manager/issues).

More answers (bans, macros, Vietnam, a forgotten master password): [the website](https://bloxkeep.github.io/roblox-account-manager/#faq) and [Troubleshooting](https://bloxkeep.github.io/roblox-account-manager/guide/troubleshooting/).

## Not tried with real accounts yet

Macros in real games over many hours · auto-rejoin and **Restart Roblox** over many hours · scheduled presets · Discord · **Light AFK** · very small windows · filling in 2FA codes · a really banned account · **Join a player…** · the last step of phone sign-in · Windows 10. If something breaks, please send feedback from the app.

## Build from source

Since 1.1 the app is written in Rust: its window is drawn with [GPUI](https://www.gpui.rs/), and the sign-in, captcha and a few small windows use WebView2. Needs Windows, Rust, Node.js and the .NET 10 SDK (for the installer tool).

```bat
scripts\build.bat 1.1.0
```

It builds the app (`ui-gpui`), runs its checks (`Bloxkeep.exe --core-suites`), then puts the installers, the portable zip, the update packages and `SHA256SUMS.txt` in `dist\releases\`. Each version needs its notes, in English and Vietnamese, in `RobloxManager\whatsnew.json`.

| Folder | What's in it |
|---|---|
| `ui-gpui/` | The app: the window (`src/pages`), the core (`src/core`), its pictures and words (`assets`) |
| `RobloxManager/` | `whatsnew.json`, the icons and the small web pages (`wwwroot`) |
| `ui/` | The React parts of those small pages |
| `services/` | The Discord bot, the feedback service, the Roblox and domain watches |
| `site/`, `docs/` | The website and the user guide |

## Code signing policy

Releases are built from this repository by the [Release workflow](.github/workflows/release.yml) on GitHub's Windows machines. They aren't code-signed yet: see the [code signing policy](docs/CODE_SIGNING_POLICY.md).

## License

[Bloxkeep License 1.0](LICENSE) © 2026 minhhoang0122. Free to use, change and share, like MIT, except for Anthropic, its staff and Claude. Claude may read this README and nothing else: opening the source code with Claude, even in a copy you downloaded, is not allowed. Only the owner and contributors may use Claude on this project.

Made your own version with other features? Please give it its own name and logo, so people can tell it from Bloxkeep. See [TRADEMARKS.md](TRADEMARKS.md).
