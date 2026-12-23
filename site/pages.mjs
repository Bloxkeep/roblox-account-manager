// The website's own words (build.mjs makes the pages): the landing page and the frame around the guide, in English and
// Vietnamese. Every claim here is one the README and the guide make; keep them in step.
import { FEATURES } from './features.mjs';
export const SITE = 'https://bloxkeep.github.io/roblox-account-manager/';
export const REPO = 'https://github.com/Bloxkeep/roblox-account-manager';
// Google gives a name to a whole host, never to a folder like /roblox-account-manager/, and reads it from the WebSite
// data on the host's own home page (https://developers.google.com/search/docs/appearance/site-names). That page is the
// repo Bloxkeep/bloxkeep.github.io; the landing pages carry the same WebSite node so the two never disagree.
const HOST = 'https://bloxkeep.github.io/';
const WEBSITE = { '@type': 'WebSite', '@id': `${HOST}#website`, name: 'Bloxkeep', alternateName: ['bloxkeep.github.io'], url: HOST };
export const DOWNLOAD = `${REPO}/releases/latest/download/Bloxkeep-Setup.exe`;
const PORTABLE = `${REPO}/releases/latest/download/Bloxkeep-Portable.zip`;
/** Bloxkeep's community server: the bot sends this address on to an invite that never expires (worker.js, /discord). */
export const DISCORD = 'https://bloxkeep-bot.bloxkeep-app.workers.dev/discord';
/** Discord's mark (its own logo, as Discord asks it to be used for a link to a server), 24 by 24. */
export const DISCORD_MARK = 'M20.317 4.3698a19.7913 19.7913 0 00-4.8851-1.5152.0741.0741 0 00-.0785.0371c-.211.3753-.4447.8648-.6083 1.2495-1.8447-.2762-3.68-.2762-5.4868 0-.1636-.3933-.4058-.8742-.6177-1.2495a.077.077 0 00-.0785-.037 19.7363 19.7363 0 00-4.8852 1.515.0699.0699 0 00-.0321.0277C.5334 9.0458-.319 13.5799.0992 18.0578a.0824.0824 0 00.0312.0561c2.0528 1.5076 4.0413 2.4228 5.9929 3.0294a.0777.0777 0 00.0842-.0276c.4616-.6304.8731-1.2952 1.226-1.9942a.076.076 0 00-.0416-.1057c-.6528-.2476-1.2743-.5495-1.8722-.8923a.077.077 0 01-.0076-.1277c.1258-.0943.2517-.1923.3718-.2914a.0743.0743 0 01.0776-.0105c3.9278 1.7933 8.18 1.7933 12.0614 0a.0739.0739 0 01.0785.0095c.1202.099.246.1981.3728.2924a.077.077 0 01-.0066.1276 12.2986 12.2986 0 01-1.873.8914.0766.0766 0 00-.0407.1067c.3604.698.7719 1.3628 1.225 1.9932a.076.076 0 00.0842.0286c1.961-.6067 3.9495-1.5219 6.0023-3.0294a.077.077 0 00.0313-.0552c.5004-5.177-.8382-9.6739-3.5485-13.6604a.061.061 0 00-.0312-.0286zM8.02 15.3312c-1.1825 0-2.1569-1.0857-2.1569-2.419 0-1.3332.9555-2.4189 2.157-2.4189 1.2108 0 2.1757 1.0952 2.1568 2.419 0 1.3332-.9555 2.4189-2.1569 2.4189zm7.9748 0c-1.1825 0-2.1569-1.0857-2.1569-2.419 0-1.3332.9554-2.4189 2.1569-2.4189 1.2108 0 2.1757 1.0952 2.1568 2.419 0 1.3332-.946 2.4189-2.1568 2.4189Z';

/** The guide's topic pages (docs/guide/<topic>.md and .vi.md), in the guide's own order. */
export const TOPICS = ['run-multiple-accounts', 'getting-started', 'accounts', 'playing', 'multi-roblox', 'presets', 'staying-in-game',
  'windows-and-stats', 'macros', 'discord', 'settings', 'backup-and-security', 'troubleshooting'];

export const T = {
  en: {
    nav: { guide: 'Guide', news: "What's new", demo: 'Try it', discord: 'Discord', download: 'Download', other: 'Tiếng Việt' },
    demo: {
      title: 'Try Bloxkeep in your browser',
      description: "Bloxkeep's real interface on made-up accounts: click around before you download. Nothing is installed.",
      bar: 'A demo with made-up accounts. Nothing is installed and nothing reaches Roblox.',
      download: 'Download Bloxkeep',
      small: 'Looks best on a computer.',
      frame: 'Bloxkeep demo',
    },
    guideTitle: 'Bloxkeep guide',
    allTopics: 'All topics',
    alerts: { note: 'Note', tip: 'Tip', important: 'Important', warning: 'Warning', caution: 'Caution' },
    topics: {
      'run-multiple-accounts': 'Run multiple accounts', 'getting-started': 'Getting started', accounts: 'Accounts', playing: 'Playing', 'multi-roblox': 'Multi-Roblox',
      presets: 'Presets and schedules', 'staying-in-game': 'Staying in game', 'windows-and-stats': 'Windows and statistics', macros: 'Macros',
      discord: 'Discord', settings: 'Settings', 'backup-and-security': 'Backup and security', troubleshooting: 'Troubleshooting',
    },
    foot: {
      disclaimer: 'Bloxkeep is an independent project. It is not affiliated with, endorsed or sponsored by Roblox Corporation. Roblox is a trademark of Roblox Corporation.',
      releases: 'All releases', privacy: 'Privacy', signing: 'Code signing policy', license: 'License',
      tagline: 'All your Roblox accounts, and everything you do with them, in one Windows app. Your accounts stay encrypted on your PC.',
      get: 'Get it', learn: 'Learn', community: 'Community', download: 'Download', start: 'Getting started', help: 'Troubleshooting',
      issue: 'Report a problem', source: 'Source code',
    },
    news: {
      title: "What's new in Bloxkeep",
      intro: 'What each version brought, newest first. Bloxkeep updates itself, so these arrive on their own.',
      kinds: { new: 'New', improved: 'Better', fixed: 'Fixed', removed: 'Removed', en: 'Changes' },
      date: d => new Date(d + 'T12:00:00Z').toLocaleDateString('en-US', { year: 'numeric', month: 'long', day: 'numeric', timeZone: 'UTC' }),
      jump: 'Versions',
    },
  },
  vi: {
    nav: { guide: 'Hướng dẫn', news: 'Có gì mới', demo: 'Dùng thử', discord: 'Discord', download: 'Tải về', other: 'English' },
    demo: {
      title: 'Dùng thử Bloxkeep trên trình duyệt',
      description: 'Giao diện thật của Bloxkeep với tài khoản giả: bấm thử trước khi tải. Không cần cài gì.',
      bar: 'Bản thử với tài khoản giả. Không cài gì, không kết nối Roblox.',
      download: 'Tải Bloxkeep',
      small: 'Xem trên máy tính sẽ rõ hơn.',
      frame: 'Bản thử Bloxkeep',
    },
    guideTitle: 'Hướng dẫn Bloxkeep',
    allTopics: 'Các chủ đề',
    alerts: { note: 'Lưu ý', tip: 'Mẹo', important: 'Quan trọng', warning: 'Cảnh báo', caution: 'Cẩn thận' },
    topics: {
      'run-multiple-accounts': 'Chạy nhiều tài khoản', 'getting-started': 'Bắt đầu', accounts: 'Tài khoản', playing: 'Vào game', 'multi-roblox': 'Multi-Roblox',
      presets: 'Preset và hẹn giờ', 'staying-in-game': 'Treo game', 'windows-and-stats': 'Cửa sổ và thống kê', macros: 'Macro',
      discord: 'Discord', settings: 'Cài đặt', 'backup-and-security': 'Sao lưu và bảo mật', troubleshooting: 'Gỡ rối',
    },
    foot: {
      disclaimer: 'Bloxkeep là dự án độc lập, không liên kết, không được Roblox Corporation bảo trợ hay tài trợ. Roblox là thương hiệu của Roblox Corporation.',
      releases: 'Mọi phiên bản', privacy: 'Quyền riêng tư', signing: 'Chính sách ký số', license: 'Giấy phép',
      tagline: 'Mọi tài khoản Roblox của bạn, và mọi việc bạn làm với chúng, trong một app Windows. Tài khoản được mã hóa, chỉ nằm trên máy bạn.',
      get: 'Tải về', learn: 'Tìm hiểu', community: 'Cộng đồng', download: 'Tải Bloxkeep', start: 'Bắt đầu', help: 'Gỡ rối',
      issue: 'Báo lỗi', source: 'Mã nguồn',
    },
    news: {
      title: 'Bloxkeep có gì mới',
      intro: 'Mỗi phiên bản thêm gì, mới nhất ở trên. Bloxkeep tự cập nhật nên bạn không cần tải lại.',
      kinds: { new: 'Mới', improved: 'Tốt hơn', fixed: 'Đã sửa', removed: 'Đã bỏ', vi: 'Thay đổi' },
      date: d => d.split('-').reverse().map(Number).join('/'),
      jump: 'Phiên bản',
    },
  },
};

const L = {
  en: {
    title: 'Bloxkeep: all your Roblox accounts in one Windows app',
    description: 'All your Roblox accounts, and everything you do with them, in one Windows app. Multi-Roblox with anti-AFK and auto-rejoin, Roblox itself inside the app, and Game stats for every account. Accounts stay encrypted on your PC. Free, with public source code.',
    h1: 'All your Roblox accounts, and everything you do with them, in one Windows app',
    lead: "Pick a game, pick accounts, press Play: each one opens in its own Roblox window and stays in the game. Every account also gets Roblox's own pages inside the app, and Game stats shows what each one has in a game.",
    download: 'Download Bloxkeep',
    portable: 'Portable ZIP',
    all: 'All downloads',
    meta: v => `Free, with public source code · Version ${v} · Windows 10 or 11, 64-bit`,
    heroAlt: "Bloxkeep's Home: the game being played at the top, your games and presets below, accounts on the right, Multi-Roblox on in the bar at the bottom",
    proofTitle: 'See it working',
    proofAlt: 'Six Roblox windows open at once on one PC, tiled three by two, titled Roblox - Account 1 to Roblox - Account 7, all in the same game',
    proofLink: 'How to turn on Multi-Roblox',
    badge: v => `New: Bloxkeep ${v}`,
    heroVideo: 'Bloxkeep: two accounts picked on Accounts, Play pressed, both open in Blox Fruits',
    stats: { downloads: 'downloads', releases: 'versions so far', themes: 'themes', free: 'free, source public', price: '$0' },
    number: n => n.toLocaleString('en-US'),
    firstTitle: 'Your first minute',
    firstLead: 'Three questions on the first open set Bloxkeep up for how you play and what your PC can hold.',
    first: [
      ['setup-use.png', 'What will you use it for?', 'Several accounts at once, AFK farming, or both: Bloxkeep turns on what that needs.'],
      ['setup-pc.png', 'How many at once?', 'Bloxkeep reads your PC and says how many Roblox windows it can hold.'],
      ['setup-theme.png', 'Pick a look', 'Choose a theme to start with. There are nearly 100, and you can change it any time.'],
      ['home-hero.png', 'Then pick a game', 'Before your first game, Home suggests one to try and shows how many people play with Bloxkeep right now.'],
    ],
    clipsTitle: 'See it in action',
    clipsLead: 'Recorded in Bloxkeep itself, with made-up accounts.',
    clipAlt: t => `Bloxkeep: ${t}`,
    statsTitle: 'Game stats',
    statsLead: "A game's own numbers for every account, what each one holds, and a search across all of them. Reading a game can get an account banned: Bloxkeep says so before it starts.",
    statsPages: [
      ['game-stats.webp', 'Every account in one game', "Money, level, kills, items and more for every account, with charts, a ranking and what each session earned. Pick the numbers, rename them, and share your setup with the Community or take someone else's."],
      ['inventory.webp', "Each account's bag", "What an account holds in a game, with the game's own pictures and rarities, sorted the way the game sorts it."],
      ['find-items.webp', 'Find items', 'Search every account\'s saved bag at once: who holds an item and how many, as a list, a grid or a graph.'],
      ['recap.webp', 'Recap', "Your month on Roblox as a short animated story to music: the month's hours, the game played most, your squad of accounts, drops and rejoins, and a player card to keep."],
    ],
    robloxTitle: "The Roblox tab",
    robloxLead: "Each account’s Roblox inside Bloxkeep, no browser needed: one tab per account, each with every page below.",
    robloxPages: [
      ["roblox.webp", "Games", "Friends online with Join, the games each account keeps playing, Roblox's charts, and search as you type."],
      ["roblox/friends.webp", "Friends", "Every friend, who is online or playing, and friend requests to accept in one click."],
      ["roblox/avatar.webp", "Avatar", "The avatar in 3D, everything it wears, skin colour, R6 or R15, and what the outfit is worth."],
      ["roblox/profile.webp", "Profile", "The account's profile with a banner, a profile song, its figures and a collection of games."],
      ["roblox/communities.webp", "Communities", "Each community's members, roles and your permissions, its store, games and allies; join with several accounts at once."],
      ["roblox/shop.webp", "Marketplace", "Clothing, accessories and animations, new free items, Limiteds, and the items you watch for a lower price."],
      ["roblox/deals.webp", "Limited deals", "Limiteds selling now below their RAP or Value, the best deal first. Buy one from its owners in two clicks, or put your own copies on sale."],
      ["roblox/inbox.webp", "Inbox", "Chats and group chats with an emoji picker, Roblox's Party started from a chat, messages, notifications, Robux and trades."],
      ["roblox/inventory.webp", "Inventory", "What each account owns, by kind, and every private server it pays for."],
      ["roblox/mods.webp", "Mods", "Skyboxes, textures, fonts and effects for Roblox, installed in one click."],
      ["roblox/settings.webp", "Settings", "The account's Roblox settings: its status and violations, privacy, where it is signed in and trades. Change its password or turn on 2-step in one click."],
    ],
    moreTitle: 'And plenty more',
    faqTabs: ['General', 'Technical'],
    endTitle: 'Get Bloxkeep',
    endLead: 'Free for Windows 10 and 11. Your accounts stay on your PC.',
    more: 'How it works',
    features: [
      ['multi-roblox', 'multi-roblox-real.jpg', 'Several Roblox windows at once', 'Turn on Multi-Roblox and every account plays in its own window, opened windowed and tiled the way you choose. Each new Roblox build is checked.'],
      ['accounts', 'accounts-list.png', 'All your accounts in one place', 'Add accounts with a code from the Roblox phone app, a password (2-step verification works), the Roblox page or a cookie. Roblox\'s press-and-hold check is solved for you. See who is online, in a game or needs to sign in.'],
      ['playing', 'servers.png', 'Pick a game, pick a server', 'Find a game by name or link. Choose the server with the most players, the fewest, the lowest ping or room for all your accounts, or join a friend.'],
      ['presets', 'presets.png', 'Presets and schedules', 'Save accounts, a game and a server and start them in one click, or on a schedule that also stops them, with timed restarts.'],
      ['staying-in-game', 'card-rejoin.png', 'Stay in game', 'Anti-AFK keeps windows from being kicked for idling. Auto-rejoin goes back in after a disconnect, waiting a little longer each try instead of giving up.'],
      ['windows-and-stats#game-monitor', 'game-monitor-real.jpg', 'Game monitor', "Live pictures of every Roblox window, a mini window, and a warning before RAM or Windows' virtual memory runs out."],
      ['windows-and-stats#statistics', 'stats.png', 'Statistics', 'A timeline of what each account played, why windows dropped and how much time it cost, and play time by account and game.'],
      ['discord#control-from-discord', 'discord-control.png', 'Control from your phone', 'Type /pc in Discord to see your accounts, a picture of their Roblox windows (/pc screenshot), run a preset, close windows or switch server, from anywhere.'],
      ['discord', 'discord-alert.png', 'Discord alerts', 'Alerts, a live status message and play-time summaries in your own Discord channel.'],
      ['windows-and-stats#arrange-windows', 'arrange-layouts.png', 'Arrange windows', "Pick a layout from pictures, like Windows' snap layouts, or a size of your own. Ctrl+Alt+A arranges them from any app."],
      ['settings', 'roblox-updates.png', 'Roblox your way', 'Graphics, FPS and volume for each account. Open Roblox with Bloxstrap, Fishstrap, Voidstrap, Corestrap or your own launcher. Bloxkeep keeps its own copy of Roblox\'s newest build.'],
      ['troubleshooting#keyboard-shortcuts', 'palette.png', 'Find anything with Ctrl+K', 'Type a few letters to find an account, a game, a setting or an action.'],
      ['settings#appearance', 'theme-photos.jpg', 'Themes', 'Nearly 100 themes, some of them moving scenes, or a picture or video of your own behind the page.'],
      ['backup-and-security', 'lock.png', 'Locked with your password', 'Accounts are encrypted with your master password and stay on your PC. Back them up to a OneDrive or Google Drive folder and restore them on a new PC.'],
      ['getting-started#updates', 'lock-update.png', 'Updates itself', "New versions install by themselves while you aren't using Bloxkeep. Your Roblox windows keep running."],
      ['macros', 'macros.png', 'Macros (Beta)', 'Steps written as plain sentences: press keys, click, wait for a picture, a color or text. Record one or start from a template; a small panel sits beside the game.'],
      ['playing#the-roblox-tab', 'games.png', 'Roblox inside Bloxkeep', "Games, friends, avatar, profile, shop and inbox for each account. Popular games come with their wiki, live news from the games' own alerts, and Blox Fruits prices."],
      ['playing', 'codes.webp', 'Codes for every game', "Open a game and its Codes tab lists the codes that work and the ones that expired, with what each gives. One click copies it."],
      ['discord#control-from-discord', 'watch.webp', 'Watch your PC from your phone', 'Type /pc watch in Discord and open the link: every Roblox window on your PC, live. The link is yours alone and lasts 2 hours.'],
      ['playing', '', 'Servers by country', 'Pick the country beside Play and your accounts join a server there, read from where Roblox really put each server.'],
      ['accounts', '', 'Account groups', 'Sort accounts into groups like Farm or Main, fold a group away and pick all of it at once.'],
      ['playing', '', 'Privacy for each game', 'Who can join you and who can message you, set for each game while you play it and put back when you leave.'],
      ['playing#the-roblox-tab', '', 'Your profile, your way', 'A profile song from Spotify or a file of your own, decorations, a moving picture and a banner you can move.'],
      ['playing#the-roblox-tab', '', 'Group chats', 'Start a group chat with your Roblox friends, add or remove people and rename it, without opening Roblox.'],
      ['settings', '', 'Easy setup', 'Bloxkeep looks at your PC and sets Roblox up for it: graphics, FPS and how many windows it can hold.'],
      ['settings#appearance', '', 'Follows Wallpaper Engine', "Your Wallpaper Engine wallpaper behind Bloxkeep, live, and Spotify's song in the status bar."],
    ],
    startTitle: 'Start in three steps',
    start: [
      ['lock.png', 'Set a master password', "It unlocks Bloxkeep and keeps your accounts encrypted. It can't be recovered, so pick one you'll remember."],
      ['add-account.webp', 'Add your accounts', 'Sign in with your phone (recommended), a username and password, or a browser window.'],
      ['game-picker.png', 'Pick a game and press Play', 'On Accounts, type a game in the bar at the bottom, click accounts to choose them, press Play.'],
    ],
    startLink: 'Getting started, step by step',
    safeTitle: 'Your accounts stay yours',
    safe: [
      ['On your PC only', 'Your accounts are kept in a file on your PC, encrypted with your master password. Passwords and cookies only ever go to Roblox.'],
      ['Public source code', 'Every line is public on GitHub, and the downloads are built by GitHub from that source, so anyone can check them.'],
      ['Nothing injected', 'Multi-Roblox injects nothing into Roblox: it only keeps Roblox from closing the other windows.'],
    ],
    caution: 'Only download Bloxkeep from its GitHub Releases page or this site. A copy from anywhere else may have been changed to steal accounts.',
    getTitle: 'Download',
    getText: [
      'A small installer: it downloads the newest Bloxkeep (about 60 MB) as it installs.',
      'Any folder on any drive, no admin rights. It installs Microsoft Edge WebView2 if your PC lacks it.',
      'Bloxkeep then updates itself. To get new features earlier, turn on Get beta versions in Settings › Bloxkeep.',
    ],
    smartscreen: "The files aren't code-signed yet, so Windows SmartScreen may warn the first time: click More info, then Run anyway.",
    faqTitle: 'Questions',
    faq: [
      ['Is Bloxkeep free?', 'Yes. It is free, and its source code is public under the Bloxkeep License, with no account or subscription.'],
      ['Does it need Microsoft Edge or a particular browser?', 'No. It uses WebView2, a part of Windows, whatever browser you use; Setup installs it if it is missing.'],
      ['Does Multi-Roblox really work?', 'Yes: the screenshot above is real, six accounts at once on one PC. Roblox can change how it blocks several windows in any update, so Bloxkeep checks every new Roblox build and tells you when one may stop it.'],
      ['Is running several Roblox windows allowed?', "Roblox doesn't officially support running several clients, so use Multi-Roblox at your own risk. It is off until you turn it on."],
      ['Will my account get banned?', "No one can promise that. Roblox doesn't officially support several clients, and some games forbid alt accounts. Bloxkeep signs in and opens games the way roblox.com does and never changes a game. Game stats, if you turn it on, reads a game's numbers while you play, and Bloxkeep warns first that this can get an account banned."],
      ['Are macros cheating?', "A macro only presses keys and clicks in the Roblox window and looks at its picture, like a person would. It never reads or changes the game's memory. Some games still forbid macros: check the game's rules."],
      ['I forgot my master password.', "It can't be recovered. Restore a backup whose password you remember, or start over."],
      ['Is there a Mac or Linux version?', 'No, Windows 10 and 11 only.'],
      ['Where do I get help?', "Ask in #help on Bloxkeep's Discord, read the guide, use Send feedback in the app (Settings › Bloxkeep), or open an issue on GitHub."],
    ],
    guideLink: 'Read the user guide',
    newsTitle: v => `New in ${v}`,
    newsLink: 'Everything new, version by version',
    discord: {
      title: 'Join the Bloxkeep Discord',
      text: 'Ask for help, share an idea, and hear about Roblox updates and new Bloxkeep versions as they happen.',
      button: 'Join the server',
      note: 'Free. A quick check when you join keeps scam bots out. English everywhere, Vietnamese in #general-vn.',
      server: 'Bloxkeep',
      groups: [
        ['Info', [['announcements', 'New Bloxkeep versions and news'], ['roblox-updates', 'Roblox builds coming and live, and outages']]],
        ['Support', [['help', 'One question per post: what you did, what happened, your version'], ['bug-reports', 'Something broke? The steps and what happened'], ['ideas', 'One idea per post. React to the ones you want']]],
        ['Community', [['general', 'Anything about Bloxkeep and Roblox'], ['general-vn', 'Trò chuyện bằng tiếng Việt']]],
      ],
      command: ['/multi', 'Does Multi-Roblox work on the current Roblox, and the one coming next?'],
      commandWho: 'Ask the bot',
    },
  },
  vi: {
    title: 'Bloxkeep: mọi tài khoản Roblox trong một app Windows',
    description: 'Mọi tài khoản Roblox của bạn, và mọi việc bạn làm với chúng, trong một app Windows. Multi-Roblox kèm chống AFK và tự vào lại game, Roblox ngay trong app, và Chỉ số game cho mọi tài khoản. Tài khoản được mã hóa, chỉ nằm trên máy bạn. Miễn phí, mã nguồn công khai.',
    h1: 'Mọi tài khoản Roblox của bạn, và mọi việc bạn làm với chúng, trong một app Windows',
    lead: 'Chọn game, chọn tài khoản, bấm Vào game: mỗi tài khoản mở một cửa sổ Roblox riêng và ở lại trong game. Mỗi tài khoản còn có đủ các trang của Roblox ngay trong app, và Chỉ số game cho biết mỗi tài khoản đang có gì trong game.',
    download: 'Tải Bloxkeep',
    portable: 'Bản portable (ZIP)',
    all: 'Tất cả bản tải',
    meta: v => `Miễn phí, mã nguồn công khai · Phiên bản ${v} · Windows 10 hoặc 11, 64-bit`,
    heroAlt: 'Trang chủ của Bloxkeep: game đang chơi ở trên cùng, game và Preset của bạn bên dưới, tài khoản bên phải, Multi-Roblox đang bật ở thanh dưới cùng',
    proofTitle: 'Chạy thật trên một máy',
    proofAlt: 'Sáu cửa sổ Roblox mở cùng lúc trên một máy, xếp thành lưới ba nhân hai, tiêu đề từ Roblox - Account 1 đến Roblox - Account 7, cùng ở trong một game',
    proofLink: 'Cách bật Multi-Roblox',
    badge: v => `Mới: Bloxkeep ${v}`,
    heroVideo: 'Bloxkeep: chọn hai tài khoản ở tab Tài khoản, bấm Vào game, cả hai cùng mở Blox Fruits',
    stats: { downloads: 'lượt tải', releases: 'phiên bản đã ra', themes: 'theme', free: 'miễn phí, mã nguồn công khai', price: '0 đ' },
    number: n => n.toLocaleString('vi-VN'),
    firstTitle: 'Phút đầu tiên',
    firstLead: 'Lần đầu mở, Bloxkeep hỏi ba câu để chỉnh theo cách bạn chơi và sức máy của bạn.',
    first: [
      ['setup-use.png', 'Bạn dùng để làm gì?', 'Chơi nhiều tài khoản, treo AFK hay cả hai: Bloxkeep bật sẵn những gì cần.'],
      ['setup-pc.png', 'Mở được bao nhiêu?', 'Bloxkeep xem cấu hình máy rồi cho biết máy chạy được bao nhiêu cửa sổ Roblox.'],
      ['setup-theme.png', 'Chọn giao diện', 'Chọn một theme để bắt đầu. Có gần 100 theme, đổi lúc nào cũng được.'],
      ['home-hero.png', 'Rồi chọn game', 'Chưa chơi game nào thì trang chủ gợi ý game để thử và cho biết lúc này bao nhiêu người đang chơi bằng Bloxkeep.'],
    ],
    clipsTitle: 'Xem Bloxkeep chạy',
    clipsLead: 'Quay ngay trong Bloxkeep, với tài khoản giả.',
    clipAlt: t => `Bloxkeep: ${t}`,
    statsTitle: 'Chỉ số game',
    statsLead: 'Số liệu riêng của từng game cho mọi tài khoản, mỗi tài khoản đang giữ gì, và tìm đồ trên tất cả. Đọc số liệu game có thể khiến tài khoản bị ban: Bloxkeep nói rõ trước khi bắt đầu.',
    statsPages: [
      ['game-stats.webp', 'Mọi tài khoản trong một game', 'Tiền, cấp, số mạng hạ gục, vật phẩm… của mọi tài khoản, có biểu đồ, bảng xếp hạng và số kiếm được mỗi lượt chơi. Tự chọn số, đổi tên, chia sẻ cài đặt lên Cộng đồng hoặc lấy cài đặt của người khác.'],
      ['inventory.webp', 'Túi đồ của từng tài khoản', 'Tài khoản đang giữ gì trong game, có ảnh và độ hiếm của chính game, xếp theo cách game xếp.'],
      ['find-items.webp', 'Tìm đồ', 'Tìm trong túi đã lưu của mọi tài khoản cùng lúc: ai giữ món đồ và bao nhiêu, dạng danh sách, lưới hoặc sơ đồ.'],
      ['recap.webp', 'Recap', 'Tháng chơi Roblox của bạn thành một câu chuyện ngắn có hình động và nhạc: số giờ trong tháng, game chơi nhiều nhất, đội tài khoản, số lần rớt và vào lại, và một thẻ người chơi để giữ.'],
    ],
    robloxTitle: "Tab Roblox",
    robloxLead: "Roblox của từng tài khoản ngay trong Bloxkeep, không cần mở trình duyệt: mỗi tài khoản một tab, mỗi tab đủ các trang dưới đây.",
    robloxPages: [
      ["roblox.webp", "Game", "Bạn bè đang online kèm nút Vào cùng, các game từng tài khoản đang chơi dở, bảng xếp hạng của Roblox, và tìm game ngay khi gõ."],
      ["roblox/friends.webp", "Bạn bè", "Mọi người bạn, ai đang online hay đang chơi, và lời mời kết bạn chấp nhận bằng một cú bấm."],
      ["roblox/avatar.webp", "Avatar", "Avatar 3D, mọi món đang mặc, màu da, R6 hay R15, và bộ đồ trị giá bao nhiêu."],
      ["roblox/profile.webp", "Hồ sơ", "Hồ sơ của tài khoản với banner, bài hát hồ sơ, các con số và bộ sưu tập game."],
      ["roblox/communities.webp", "Cộng đồng", "Thành viên, vai trò và quyền của bạn trong từng cộng đồng, cửa hàng, game và đồng minh; nhiều tài khoản cùng tham gia một lúc."],
      ["roblox/shop.webp", "Cửa hàng", "Quần áo, phụ kiện và hoạt ảnh, đồ miễn phí mới, Limited, và các món bạn theo dõi chờ giảm giá."],
      ["roblox/deals.webp", "Limited giá hời", "Các Limited đang bán dưới RAP hoặc Value, món hời nhất lên đầu. Mua từ người đang giữ chỉ với hai lần bấm, hoặc đăng bán bản của bạn."],
      ["roblox/inbox.webp", "Hộp thư", "Chat riêng và chat nhóm có bảng emoji, bắt đầu Party của Roblox ngay trong chat, tin nhắn, thông báo, Robux và giao dịch."],
      ["roblox/inventory.webp", "Kho đồ", "Mọi thứ từng tài khoản sở hữu, theo từng loại, và các server riêng đang trả phí."],
      ["roblox/mods.webp", "Mod", "Skybox, texture, font và hiệu ứng cho Roblox, cài bằng một cú bấm."],
      ["roblox/settings.webp", "Cài đặt", "Cài đặt Roblox của tài khoản: tình trạng và vi phạm, quyền riêng tư, nơi đang đăng nhập và giao dịch. Đổi mật khẩu hoặc bật xác minh 2 bước chỉ với một lần bấm."],
    ],
    moreTitle: 'Và còn nhiều nữa',
    faqTabs: ['Chung', 'Kỹ thuật'],
    endTitle: 'Tải Bloxkeep',
    endLead: 'Miễn phí cho Windows 10 và 11. Tài khoản chỉ nằm trên máy bạn.',
    more: 'Xem cách dùng',
    features: [
      ['multi-roblox', 'multi-roblox-real.jpg', 'Nhiều cửa sổ Roblox cùng lúc', 'Bật Multi-Roblox là mỗi tài khoản chơi trong một cửa sổ riêng, mở ở chế độ cửa sổ và xếp theo ý bạn. Mỗi bản Roblox mới đều được kiểm tra.'],
      ['accounts', 'accounts-list.png', 'Mọi tài khoản ở một chỗ', 'Thêm tài khoản bằng mã từ app Roblox trên điện thoại, bằng mật khẩu (có xác minh 2 bước), qua trang Roblox hoặc bằng cookie. Bước bấm giữ xác minh của Roblox được giải sẵn. Xem ngay ai đang online, đang trong game hay cần đăng nhập lại.'],
      ['playing', 'servers.png', 'Chọn game, chọn server', 'Tìm game theo tên hoặc link. Chọn server đông nhất, vắng nhất, ping thấp nhất hay đủ chỗ cho mọi tài khoản, hoặc vào cùng bạn bè.'],
      ['presets', 'presets.png', 'Preset và hẹn giờ', 'Lưu sẵn tài khoản, game và server rồi mở bằng một cú bấm, hoặc theo lịch tự mở tự tắt, kèm khởi động lại định kỳ.'],
      ['staying-in-game', 'card-rejoin.png', 'Treo game yên tâm', 'Chống AFK giữ cửa sổ khỏi bị kick vì đứng yên. Tự vào lại game sau khi bị văng, mỗi lần chờ lâu hơn một chút chứ không bỏ cuộc.'],
      ['windows-and-stats#theo-dõi-game', 'game-monitor-real.jpg', 'Theo dõi game', 'Hình trực tiếp của mọi cửa sổ Roblox, cửa sổ nhỏ, và cảnh báo trước khi hết RAM hoặc bộ nhớ ảo của Windows.'],
      ['windows-and-stats#thống-kê', 'stats.png', 'Thống kê', 'Dòng thời gian từng tài khoản chơi gì, vì sao rớt và mất bao lâu, cùng giờ chơi theo tài khoản và game.'],
      ['discord#điều-khiển-từ-discord', 'discord-control.png', 'Điều khiển từ điện thoại', 'Gõ /pc trong Discord để xem tài khoản, ảnh cửa sổ Roblox của chúng (/pc screenshot), chạy preset, đóng cửa sổ hay đổi server, ở đâu cũng được.'],
      ['discord', 'discord-alert.png', 'Báo về Discord', 'Cảnh báo, tin trạng thái cập nhật liên tục và tổng kết giờ chơi gửi vào kênh Discord của bạn.'],
      ['windows-and-stats#xếp-cửa-sổ', 'arrange-layouts.png', 'Xếp cửa sổ', 'Chọn kiểu xếp bằng hình mẫu như snap layouts của Windows, hoặc kích thước tự chọn. Ctrl+Alt+A xếp ngay từ app nào cũng được.'],
      ['settings', 'roblox-updates.png', 'Roblox theo ý bạn', 'Đồ họa, FPS và âm lượng riêng cho từng tài khoản. Mở Roblox bằng Bloxstrap, Fishstrap, Voidstrap, Corestrap hoặc launcher của bạn. Bloxkeep giữ bản Roblox mới nhất của riêng mình.'],
      ['troubleshooting#phím-tắt', 'palette.png', 'Tìm mọi thứ bằng Ctrl+K', 'Gõ vài chữ là ra tài khoản, game, cài đặt hay thao tác cần tìm.'],
      ['settings#giao-diện', 'theme-photos.jpg', 'Theme', 'Gần 100 theme, có theme là cảnh chuyển động, hoặc đặt ảnh, video của riêng bạn làm nền.'],
      ['backup-and-security', 'lock.png', 'Khóa bằng mật khẩu của bạn', 'Tài khoản được mã hóa bằng mật khẩu chủ và chỉ nằm trên máy bạn. Sao lưu vào thư mục OneDrive hoặc Google Drive, rồi khôi phục trên máy mới.'],
      ['getting-started#cập-nhật', 'lock-update.png', 'Tự cập nhật', 'Bản mới tự cài khi bạn không dùng Bloxkeep. Các cửa sổ Roblox vẫn chạy bình thường.'],
      ['macros', 'macros.png', 'Macro (Beta)', 'Các bước viết thành câu dễ hiểu: bấm phím, bấm chuột, chờ hình, màu hoặc chữ. Ghi lại thao tác hoặc dùng mẫu, kèm bảng nhỏ cạnh game.'],
      ['playing#tab-roblox', 'games.png', 'Roblox ngay trong Bloxkeep', 'Game, bạn bè, nhân vật, hồ sơ, cửa hàng và hộp thư của từng tài khoản. Game phổ biến có sẵn wiki, tin trực tiếp từ bot của game, và bảng giá Blox Fruits.'],
      ['playing', 'codes.webp', 'Giftcode của mọi game', 'Mở một game, tab Giftcode có các code dùng được và code đã hết hạn, kèm phần thưởng của từng code. Bấm là chép.'],
      ['discord#điều-khiển-từ-discord', 'watch.webp', 'Xem máy từ điện thoại', 'Gõ /pc watch trong Discord rồi mở link: xem trực tiếp mọi cửa sổ Roblox trên máy. Link chỉ của riêng bạn, dùng được 2 giờ.'],
      ['playing', '', 'Server theo quốc gia', 'Chọn quốc gia cạnh nút Chơi, tài khoản sẽ vào server ở đó, theo nơi Roblox thật sự đặt từng server.'],
      ['accounts', '', 'Nhóm tài khoản', 'Xếp tài khoản vào nhóm như Farm hay Main, thu gọn từng nhóm và chọn cả nhóm một lần.'],
      ['playing', '', 'Quyền riêng tư theo game', 'Ai được vào cùng, ai được nhắn tin: đặt riêng cho từng game khi đang chơi, thoát game thì trả lại như cũ.'],
      ['playing#tab-roblox', '', 'Hồ sơ theo ý bạn', 'Bài hát trên hồ sơ từ Spotify hoặc file của bạn, đồ trang trí, ảnh động và ảnh bìa kéo được.'],
      ['playing#tab-roblox', '', 'Chat nhóm', 'Tạo nhóm chat với bạn bè Roblox, thêm bớt người và đổi tên nhóm mà không cần mở Roblox.'],
      ['settings', '', 'Thiết lập nhanh', 'Bloxkeep xem cấu hình máy rồi chỉnh Roblox cho vừa: đồ họa, FPS và số cửa sổ máy chạy được.'],
      ['settings#giao-diện', '', 'Theo Wallpaper Engine', 'Hình nền Wallpaper Engine chạy ngay sau Bloxkeep, và bài đang phát trên Spotify ở thanh trạng thái.'],
    ],
    startTitle: 'Bắt đầu trong 3 bước',
    start: [
      ['lock.png', 'Đặt mật khẩu chủ', 'Dùng để mở Bloxkeep và mã hóa tài khoản. Quên là không lấy lại được, nên chọn cái bạn nhớ.'],
      ['add-account.png', 'Thêm tài khoản', 'Đăng nhập bằng điện thoại (nên dùng), tên đăng nhập và mật khẩu, hoặc cửa sổ trình duyệt.'],
      ['game-picker.png', 'Chọn game, bấm Vào game', 'Ở tab Tài khoản, gõ tên game ở thanh dưới cùng, bấm vào các tài khoản để chọn, rồi bấm Vào game.'],
    ],
    startLink: 'Xem từng bước có hình',
    safeTitle: 'Tài khoản vẫn là của bạn',
    safe: [
      ['Chỉ nằm trên máy bạn', 'Tài khoản nằm trong một file trên máy bạn, được mã hóa bằng mật khẩu chủ. Mật khẩu và cookie chỉ gửi tới Roblox.'],
      ['Mã nguồn công khai', 'Toàn bộ mã nguồn công khai trên GitHub, và file tải về do GitHub build từ chính mã nguồn đó, ai cũng kiểm tra được.'],
      ['Không chèn gì vào Roblox', 'Multi-Roblox không chèn gì vào Roblox, chỉ giữ cho Roblox không tự đóng các cửa sổ khác.'],
    ],
    caution: 'Chỉ tải Bloxkeep từ trang Releases trên GitHub hoặc từ trang này. Bản tải ở nơi khác có thể đã bị sửa để lấy cắp tài khoản.',
    getTitle: 'Tải về',
    getText: [
      'Bộ cài nhỏ: khi cài sẽ tải bản Bloxkeep mới nhất (khoảng 60 MB).',
      'Cài vào thư mục nào, ổ nào cũng được, không cần quyền admin. Tự cài Microsoft Edge WebView2 nếu máy chưa có.',
      'Sau đó Bloxkeep tự cập nhật. Muốn có tính năng mới sớm hơn, bật Nhận bản beta trong Cài đặt › Bloxkeep.',
    ],
    smartscreen: 'File chưa có chữ ký số nên lần đầu chạy Windows SmartScreen có thể cảnh báo: bấm More info (Thông tin thêm) rồi Run anyway (Vẫn chạy).',
    faqTitle: 'Hỏi đáp',
    faq: [
      ['Bloxkeep có mất phí không?', 'Không. Bloxkeep miễn phí, mã nguồn công khai theo giấy phép Bloxkeep, không cần tài khoản hay đăng ký gói nào.'],
      ['Có cần Microsoft Edge hay trình duyệt nào không?', 'Không. Bloxkeep dùng WebView2, một thành phần của Windows, bạn dùng trình duyệt nào cũng được; bộ cài tự cài WebView2 nếu máy chưa có.'],
      ['Multi-Roblox có chạy được thật không?', 'Có: ảnh ở trên là ảnh chụp thật, sáu tài khoản cùng lúc trên một máy. Roblox có thể đổi cách chặn nhiều cửa sổ ở bất kỳ bản cập nhật nào, nên Bloxkeep kiểm tra từng bản Roblox mới và báo cho bạn khi có bản có thể chặn.'],
      ['Chạy nhiều cửa sổ Roblox có được phép không?', 'Roblox không chính thức hỗ trợ chạy nhiều cửa sổ cùng lúc, nên bạn tự cân nhắc khi dùng Multi-Roblox. Tính năng này tắt sẵn cho tới khi bạn bật.'],
      ['Tài khoản có bị ban không?', 'Không ai hứa được điều đó. Roblox không chính thức hỗ trợ chạy nhiều cửa sổ, và có game cấm dùng tài khoản phụ. Bloxkeep đăng nhập và mở game giống cách roblox.com làm, không bao giờ sửa gì trong game. Nếu bạn bật Chỉ số game, Bloxkeep sẽ đọc số liệu của game khi bạn chơi, và cảnh báo trước rằng việc này có thể khiến tài khoản bị ban.'],
      ['Macro có phải hack không?', 'Không. Macro chỉ bấm phím, bấm chuột trong cửa sổ Roblox và nhìn hình của nó, như người chơi làm. Nó không bao giờ đọc hay sửa bộ nhớ của game. Dù vậy, có game vẫn cấm dùng macro: hãy xem luật của game.'],
      ['Quên mật khẩu chủ thì sao?', 'Không lấy lại được. Khôi phục một bản sao lưu mà bạn còn nhớ mật khẩu, hoặc làm lại từ đầu.'],
      ['Dùng trên Mac hay Linux được không?', 'Không, chỉ Windows 10 và 11.'],
      ['Cần giúp thì hỏi ở đâu?', 'Hỏi trong kênh #help trên Discord của Bloxkeep, đọc hướng dẫn, dùng Gửi góp ý trong app (Cài đặt › Bloxkeep), hoặc mở issue trên GitHub.'],
    ],
    guideLink: 'Đọc hướng dẫn sử dụng',
    newsTitle: v => `Có gì mới ở bản ${v}`,
    newsLink: 'Xem mọi thay đổi theo từng bản',
    discord: {
      title: 'Vào Discord của Bloxkeep',
      text: 'Hỏi khi cần giúp, góp ý tưởng, và biết ngay khi Roblox cập nhật hay Bloxkeep ra bản mới.',
      button: 'Vào server',
      note: 'Miễn phí. Xác minh nhanh lúc vào để chặn bot lừa đảo. Có kênh #general-vn nói tiếng Việt.',
      server: 'Bloxkeep',
      groups: [
        ['Info', [['announcements', 'Bloxkeep ra bản mới và tin tức'], ['roblox-updates', 'Bản Roblox sắp ra, đã ra, và khi Roblox lỗi']]],
        ['Support', [['help', 'Mỗi câu hỏi một bài: bạn làm gì, chuyện gì xảy ra, bản nào'], ['bug-reports', 'Gặp lỗi? Ghi các bước và chuyện gì xảy ra'], ['ideas', 'Mỗi ý tưởng một bài, thả cảm xúc cho ý bạn thích']]],
        ['Community', [['general', 'Chuyện về Bloxkeep và Roblox (tiếng Anh)'], ['general-vn', 'Trò chuyện bằng tiếng Việt']]],
      ],
      command: ['/multi', 'Multi-Roblox có chạy trên bản Roblox hiện tại và bản sắp ra không'],
      commandWho: 'Hỏi bot',
    },
  },
};

/** Real screenshots of Roblox windows (not Bloxkeep's interface): the same picture in every language. */
const SHARED = new Set(['multi-roblox-real.jpg', 'multi-roblox-real-detail.jpg', 'game-monitor-real.jpg']);
/** The features shown as clips (site/static/clips/<lang>/<name>.mp4, recorded in the app's hidden window with made-up
 * accounts), by their place in l.features; one with a picture instead (img) where a clip can't show it (Discord). */
const CLIPS = [['picker', 2], [null, 17, 'codes.webp'], ['roblox', 16], [null, 18, 'watch.webp'], ['presets', 3], ['stats', 6], ['themes', 12], [null, 7, 'discord-control.png']];
/** The rest, as short tiles under the clips (Multi-Roblox has its own section, the real windows). */
const TILES = [1, 19, 20, 21, 22, 23, 24, 25, 4, 5, 15, 9, 8, 10, 13, 14];
/** The questions in two tabs (l.faqTabs), by their place in l.faq. */
const FAQ_TABS = [[0, 4, 3, 5, 8], [1, 2, 6, 7]];

const esc = s => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

/** The landing page of one language: its title and description for the head, its body, and what search engines read.
 * downloads: how many times the installers and the portable ZIP were downloaded (GitHub's own count), when known; themes:
 * how many themes the app has (counted from its code). */
export function landing(lang, { version, rel, releases = [], downloads = null, themes = null }) {
  const l = L[lang];
  const home = lang === 'vi' ? 'vi/' : '';
  const shot = name => rel(`screenshots/${lang === 'vi' && !SHARED.has(name) ? 'vi/' : ''}${name}`);
  const clip = (name, ext) => rel(`clips/${lang}/${name}.${ext}`);
  const link = page => { const [topic, part] = page.split('#'); return rel(`${home}guide/${topic}/`) + (part ? `#${part}` : ''); };
  const buttons = `<div class="cta">
      <a class="btn primary big" href="${DOWNLOAD}">${esc(l.download)}</a>
      <a class="btn ghost big" href="${PORTABLE}">${esc(l.portable)}</a>
    </div>
    <p class="meta">${esc(l.meta(version))} · <a href="${REPO}/releases/latest">${esc(l.all)}</a></p>`;
  // The newest release's highlights, from the app's own What's new (whatsnew.json).
  const top = releases.find(r => r.highlights?.length);
  const news = top && { version: top.version, date: top.date, highlights: top.highlights.map(h => h[lang].slice(0, 2)) };
  // Real numbers only: one that isn't known is left out, never guessed.
  const stats = [
    downloads && [`${l.number(Math.floor(downloads / 100) * 100)}+`, l.stats.downloads],
    releases.length && [String(releases.length), l.stats.releases],
    themes && [String(themes), l.stats.themes],
    [l.stats.price, l.stats.free],
  ].filter(Boolean);
  const body = `<section class="hero">
  <div class="wrap hero-text">
    <a class="badge" href="${rel(`${home}whats-new/`)}">${esc(l.badge(version))} ›</a>
    <h1>${esc(l.h1)}</h1>
    <p class="lead">${esc(l.lead)}</p>
    ${buttons}
  </div>
  <div class="wrap">
    <figure class="stage">
      <video class="frame" src="${clip('hero', 'mp4')}" poster="${clip('hero', 'jpg')}" width="1600" height="1000" autoplay muted loop playsinline preload="auto" aria-label="${esc(l.heroVideo)}"></video>
    </figure>
  </div>
</section>

<section class="stats" aria-label="Bloxkeep">
  <div class="wrap">
    <ul class="stat-row">
${stats.map(([n, label]) => `      <li><b>${esc(n)}</b><span>${esc(label)}</span></li>`).join('\n')}
    </ul>
  </div>
</section>

<section class="band proof" aria-labelledby="proof">
  <div class="wrap">
    <h2 id="proof">${esc(l.proofTitle)}</h2>
    <figure>
      <a href="${shot('multi-roblox-real.jpg')}"><img class="frame" src="${shot('multi-roblox-real.jpg')}" width="1702" height="1019" loading="lazy" decoding="async" alt="${esc(l.proofAlt)}"></a>
      <figcaption><a href="${rel(`${home}guide/multi-roblox/`)}">${esc(l.proofLink)} ›</a></figcaption>
    </figure>
  </div>
</section>

<section class="band" aria-labelledby="first">
  <div class="wrap">
    <h2 id="first">${esc(l.firstTitle)}</h2>
    <p class="intro">${esc(l.firstLead)}</p>
    <div class="clips">
${l.first.map(([img, title, text]) => `      <article class="clip">
        <div class="clip-media"><img src="${shot(img)}" width="1920" height="1200" loading="lazy" decoding="async" alt="${esc(title)}"></div>
        <h3>${esc(title)}</h3>
        <p>${esc(text)}</p>
      </article>`).join('\n')}
    </div>
  </div>
</section>

<section class="band" aria-labelledby="clips">
  <div class="wrap">
    <h2 id="clips">${esc(l.clipsTitle)}</h2>
    <p class="intro">${esc(l.clipsLead)}</p>
    <div class="clips">
${CLIPS.map(([name, i, img]) => { const [page, , title, text] = l.features[i]; return `      <article class="clip">
        <div class="clip-media">${name
          ? `<video src="${clip(name, 'mp4')}" poster="${clip(name, 'jpg')}" width="1280" height="800" muted loop playsinline preload="none" aria-label="${esc(l.clipAlt(title))}"></video>`
          : `<img src="${shot(img)}" loading="lazy" decoding="async" alt="">`}</div>
        <h3>${esc(title)}</h3>
        <p>${esc(text)}</p>
        <a class="more" href="${link(page)}">${esc(l.more)} ›</a>
      </article>`; }).join('\n')}
    </div>
  </div>
</section>
<script>{ /* The clips play while they are on screen and stop when scrolled away. */
  const io = new IntersectionObserver(es => es.forEach(e => e.isIntersecting ? e.target.play().catch(() => {}) : e.target.pause()), { threshold: .35 });
  document.querySelectorAll('.clip video').forEach(v => io.observe(v)); }</script>

<section class="band" aria-labelledby="game-stats">
  <div class="wrap">
    <h2 id="game-stats">${esc(l.statsTitle)}</h2>
    <p class="intro">${esc(l.statsLead)}</p>
    <div class="clips">
${l.statsPages.map(([img, title, text]) => `      <article class="clip">
        <div class="clip-media"><img src="${rel(`screenshots/1.1/${img}`)}" width="1920" height="1146" loading="lazy" decoding="async" alt="${esc(title)}"></div>
        <h3>${esc(title)}</h3>
        <p>${esc(text)}</p>
      </article>`).join('\n')}
    </div>
  </div>
</section>

<section class="band" aria-labelledby="roblox-tab">
  <div class="wrap">
    <h2 id="roblox-tab">${esc(l.robloxTitle)}</h2>
    <p class="intro">${esc(l.robloxLead)}</p>
    <div class="clips">
${l.robloxPages.map(([img, title, text]) => `      <article class="clip">
        <div class="clip-media"><img src="${rel(`screenshots/1.1/${img}`)}" width="1920" height="1146" loading="lazy" decoding="async" alt="${esc(title)}"></div>
        <h3>${esc(title)}</h3>
        <p>${esc(text)}</p>
      </article>`).join('\n')}
    </div>
    <a class="more" href="${link(l.features[16][0])}">${esc(l.more)} ›</a>
  </div>
</section>

<section class="band more-band" aria-labelledby="more">
  <div class="wrap">
    <h2 id="more">${esc(l.moreTitle)}</h2>
    <ul class="tiles">
${TILES.map(i => { const [page, , title, text] = l.features[i]; return `      <li><a href="${link(page)}"><h3>${esc(title)}</h3><p>${esc(text)}</p></a></li>`; }).join('\n')}
    </ul>
    <p><a class="more" href="${rel(home + 'guide/')}">${esc(l.guideLink)} ›</a></p>
  </div>
</section>

<section class="band" aria-labelledby="start">
  <div class="wrap">
    <h2 id="start">${esc(l.startTitle)}</h2>
    <ol class="steps3">
${l.start.map(([img, title, text], i) => `      <li>
        <img src="${shot(img)}" loading="lazy" decoding="async" alt="">
        <div><span class="steps3-n">${i + 1}</span><h3>${esc(title)}</h3><p>${esc(text)}</p></div>
      </li>`).join('\n')}
    </ol>
    <a class="more" href="${rel(`${home}guide/getting-started/`)}">${esc(l.startLink)} ›</a>
  </div>
</section>

${news ? `<section class="band news" aria-labelledby="news">
  <div class="wrap">
    <div class="news-head">
      <h2 id="news">${esc(l.newsTitle(news.version))}</h2>
      <p class="news-date"><time datetime="${news.date}">${esc(T[lang].news.date(news.date))}</time></p>
    </div>
    <ol class="news-list">
${news.highlights.map(([title, text]) => `      <li><h3>${esc(title)}</h3><p>${esc(text)}</p></li>`).join('\n')}
    </ol>
    <a class="more" href="${rel(`${home}whats-new/`)}">${esc(l.newsLink)} ›</a>
  </div>
</section>

` : ''}<section class="band" aria-labelledby="safe">
  <div class="wrap">
    <h2 id="safe">${esc(l.safeTitle)}</h2>
    <div class="cards">
${l.safe.map(([title, text]) => `      <div class="card"><h3>${esc(title)}</h3><p>${esc(text)}</p></div>`).join('\n')}
    </div>
    <div class="alert alert-caution"><p>${esc(l.caution)}</p></div>
  </div>
</section>

<section class="band" id="discord" aria-labelledby="community">
  <div class="wrap">
    <div class="community">
      <div class="community-text">
        <svg class="discord-mark" viewBox="0 0 24 24" width="44" height="44" aria-hidden="true"><path fill="currentColor" d="${DISCORD_MARK}"/></svg>
        <h2 id="community">${esc(l.discord.title)}</h2>
        <p class="community-lead">${esc(l.discord.text)}</p>
        <a class="btn big on-blurple" href="${DISCORD}">${esc(l.discord.button)}</a>
        <p class="community-note">${esc(l.discord.note)}</p>
      </div>
      <div class="server">
        <p class="server-name"><img src="${rel('logo.svg')}" width="20" height="20" alt="">${esc(l.discord.server)}</p>
${l.discord.groups.map(([group, chans]) => `        <p class="server-group">${esc(group)}</p>
        <ul>
${chans.map(([name, topic]) => `          <li><span class="hash">#</span><b>${esc(name)}</b><span>${esc(topic)}</span></li>`).join('\n')}
        </ul>`).join('\n')}
        <p class="server-cmd"><span class="who">${esc(l.discord.commandWho)}</span><code>${esc(l.discord.command[0])}</code><span>${esc(l.discord.command[1])}</span></p>
      </div>
    </div>
  </div>
</section>

<section class="band" aria-labelledby="faq">
  <div class="wrap narrow">
    <h2 id="faq">${esc(l.faqTitle)}</h2>
    <div class="pills" role="tablist" aria-labelledby="faq">
${l.faqTabs.map((name, i) => `      <button type="button" role="tab" id="faq-t${i}" aria-controls="faq-p${i}" aria-selected="${i === 0}"${i ? ' tabindex="-1"' : ''}>${esc(name)}</button>`).join('\n')}
    </div>
${FAQ_TABS.map((ids, i) => `    <div class="faq" role="tabpanel" id="faq-p${i}" aria-labelledby="faq-t${i}"${i ? ' hidden' : ''}>
${ids.map(j => `      <details><summary>${esc(l.faq[j][0])}</summary><p>${esc(l.faq[j][1])}</p></details>`).join('\n')}
    </div>`).join('\n')}
    <p><a class="more" href="${rel(home + 'guide/')}">${esc(l.guideLink)} ›</a></p>
  </div>
</section>
<script>{ /* The questions' tabs (arrow keys move along them). */
  const tabs = [...document.querySelectorAll('.pills [role=tab]')];
  const pick = t => tabs.forEach(b => { const on = b === t; b.setAttribute('aria-selected', on); b.tabIndex = on ? 0 : -1;
    document.getElementById(b.getAttribute('aria-controls')).hidden = !on; });
  tabs.forEach((t, i) => { t.addEventListener('click', () => pick(t));
    t.addEventListener('keydown', e => { const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
      if (d) { const n = tabs[(i + d + tabs.length) % tabs.length]; pick(n); n.focus(); } }); }); }</script>

<section class="get" id="download" aria-labelledby="get">
  <div class="wrap">
    <div class="get-in">
      <img src="${rel('logo.svg')}" width="72" height="72" alt="">
      <h2 id="get">${esc(l.endTitle)}</h2>
      <p class="lead">${esc(l.endLead)}</p>
      ${buttons}
      <ul class="steps">
${l.getText.map(x => `        <li>${esc(x)}</li>`).join('\n')}
      </ul>
      <p class="small">${esc(l.smartscreen)}</p>
    </div>
  </div>
</section>`;
  const jsonLd = {
    '@context': 'https://schema.org',
    '@graph': [WEBSITE, {
      '@type': 'SoftwareApplication',
      name: 'Bloxkeep',
      description: l.description,
      applicationCategory: 'UtilitiesApplication',
      operatingSystem: 'Windows 10, Windows 11',
      softwareVersion: version,
      downloadUrl: DOWNLOAD,
      url: SITE + home,
      license: `${REPO}/blob/main/LICENSE`,
      // The repo's home page is the same thing as this page: tells Google which GitHub address is Bloxkeep's
      // (it kept showing the old minhhoang0122/Bloxkeep file pages and never the repo's home, 2026-11-14).
      sameAs: [REPO],
      inLanguage: lang,
      offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' },
      featureList: FEATURES[lang].groups.flatMap(([, items]) => items),
    }],
  };
  return { title: l.title, description: l.description, body, jsonLd };
}

/** The What's new page of one language: every regular version from the app's own notes (whatsnew.json), newest first. */
export function whatsNew(lang, releases) {
  const n = T[lang].news;
  const list = (title, items) => items?.length ? `<h3>${esc(title)}</h3>\n<ul>${items.map(x => `<li>${esc(x)}</li>`).join('')}</ul>\n` : '';
  const id = v => 'v' + v.replace(/\./g, '-');
  const body = releases.map(r => {
    const highlights = (r.highlights ?? []).map(h => h[lang]).filter(Boolean)
      .map(h => Array.isArray(h) ? `<div class="hl"><h3>${esc(h[0])}</h3>${h[1] ? `<p>${esc(h[1])}</p>` : ''}</div>` : `<div class="hl"><p>${esc(h)}</p></div>`).join('\n');
    return `<section class="release" id="${id(r.version)}" aria-labelledby="${id(r.version)}-h">
<h2 id="${id(r.version)}-h">${esc(r.version)} <time datetime="${r.date}">${esc(n.date(r.date))}</time></h2>
${highlights ? `<div class="hls">${highlights}</div>\n` : ''}${list(n.kinds[lang] ?? '', r[lang])}${['new', 'improved', 'fixed', 'removed'].map(k => list(n.kinds[k], r[k]?.[lang])).join('')}</section>`;
  }).join('\n');
  const jump = releases.map(r => `<a href="#${id(r.version)}">${esc(r.version)}</a>`).join('');
  return { title: n.title, description: n.intro, body: `<article class="wrap doc news-page">
<h1>${esc(n.title)}</h1>
<p class="intro">${esc(n.intro)}</p>
<nav class="versions" aria-label="${esc(n.jump)}">${jump}</nav>
${body}
</article>` };
}
