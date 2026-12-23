<p align="center">
  <img src="RobloxManager/wwwroot/logo.svg" width="88" alt="Logo Bloxkeep">
</p>
<h1 align="center">Bloxkeep</h1>
<p align="center">Mọi tài khoản Roblox của bạn, và mọi việc bạn làm với chúng, trong một app Windows.</p>
<p align="center"><a href="README.md">English</a> | Tiếng Việt</p>
<p align="center"><a href="https://github.com/Bloxkeep/roblox-account-manager/releases/latest"><img src="https://img.shields.io/github/v/release/Bloxkeep/roblox-account-manager?label=release" alt="Bản phát hành mới nhất"></a> <a href="https://github.com/Bloxkeep/roblox-account-manager/releases"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fbloxkeep-bot.bloxkeep-app.workers.dev%2Fbadge%2Fdownloads" alt="Số lượt tải file cài"></a> <img src="https://img.shields.io/badge/Windows-10%20%7C%2011%20(64--bit)-0078D4" alt="Windows 10 hoặc 11, 64-bit"> <img src="https://img.shields.io/badge/Rust-GPUI-B7410E" alt="Viết bằng Rust và GPUI"> <a href="LICENSE"><img src="https://img.shields.io/badge/license-Bloxkeep_1.0-green" alt="Giấy phép Bloxkeep"></a> <a href="https://bloxkeep-bot.bloxkeep-app.workers.dev/discord"><img src="https://img.shields.io/badge/Discord-v%C3%A0o_server-5865F2" alt="Vào server Discord của Bloxkeep"></a></p>
<p align="center"><a href="https://github.com/Bloxkeep/roblox-account-manager/releases/latest/download/Bloxkeep-Setup.exe"><img src="https://img.shields.io/badge/T%E1%BA%A3i_cho_Windows-Bloxkeep--Setup.exe-2ea44f?style=for-the-badge" height="36" alt="Tải Bloxkeep cho Windows (Bloxkeep-Setup.exe, bản mới nhất)"></a> <a href="https://bloxkeep-bot.bloxkeep-app.workers.dev/discord"><img src="https://img.shields.io/badge/Discord-V%C3%A0o_server-5865F2?style=for-the-badge&logo=discord&logoColor=white" height="36" alt="Vào server Discord của Bloxkeep"></a></p>
<p align="center"><a href="#tải-về-và-cài-đặt">Tải về</a> · <a href="#bắt-đầu">Bắt đầu</a> · <a href="https://bloxkeep.github.io/roblox-account-manager/vi/guide/">Hướng dẫn</a> · <a href="https://bloxkeep.github.io/roblox-account-manager/vi/">Trang web</a> · <a href="https://bloxkeep.github.io/roblox-account-manager/vi/whats-new/">Có gì mới</a> · <a href="#cộng-đồng">Cộng đồng</a> · <a href="#dữ-liệu-và-bảo-mật">Bảo mật</a> · <a href="#câu-hỏi-thường-gặp">Câu hỏi thường gặp</a> · <a href="PRIVACY.md">Quyền riêng tư</a></p>

<p align="center"><img src="docs/screenshots/1.1/home.webp" width="900" alt="Trang chủ của Bloxkeep: game chơi gần nhất kèm ảnh và số liệu, Recap của tháng, các game bên dưới, danh sách tài khoản bên phải"></p>

Chọn game, chọn tài khoản, bấm **Vào game**: Bloxkeep mở cho mỗi tài khoản một cửa sổ Roblox và giữ chúng ở lại trong game. Mỗi tài khoản còn có đủ các trang của Roblox ngay trong app (game, bạn bè, avatar, cửa hàng, hộp thư, Limited), và Chỉ số game cho biết mỗi tài khoản đang có gì trong một game: tiền, cấp, vật phẩm. Tài khoản và mật khẩu nằm trên máy của bạn, được mã hóa bằng mật khẩu chủ.

**Mới ở bản 1.1.11:** Chỉ số game kèm túi đồ của từng tài khoản, Tìm đồ trên mọi tài khoản, Recap (tháng chơi Roblox của bạn thành một câu chuyện ngắn), tự giải bước bấm giữ xác minh của Roblox, mua bán Limited ngay trong app, và Bloxkeep giữ bản Roblox mới nhất của riêng mình nên cửa sổ mở mà không phải chờ trình cập nhật của Roblox. [Có gì mới](https://bloxkeep.github.io/roblox-account-manager/vi/whats-new/)

Repo này chứa mã nguồn, các bản phát hành và nơi báo lỗi của Bloxkeep. Hướng dẫn sử dụng nằm trên [trang web](https://bloxkeep.github.io/roblox-account-manager/vi/).

*Bloxkeep là dự án độc lập, không liên kết và không được Roblox Corporation bảo trợ. Roblox là thương hiệu của Roblox Corporation.*

## Tính năng

<table>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox.webp" width="420" alt="Tab Roblox: bạn bè kèm nút Vào cùng, và các game từng tài khoản đang chơi dở"><br><b>Roblox ngay trong Bloxkeep</b><br>Game, bạn bè, avatar (3D), hồ sơ, cửa hàng và hộp thư của từng tài khoản, mỗi tài khoản một tab. Tìm game Roblox ngay khi gõ, gõ tắt (gpo, ps99) hay gõ sai vẫn ra.</td>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/game.webp" width="420" alt="Trang của một game: Chơi với khu vực server và quyền riêng tư, số liệu của Roblox, và từng tài khoản của bạn đã chơi ra sao tuần này"><br><b>Mỗi game một trang</b><br>Giftcode của mọi game, cả code dùng được lẫn hết hạn, bấm là chép. Số liệu của Roblox, clip gameplay có tiếng, sự kiện, tin tức, giá vật phẩm, gamepass, server theo quốc gia và wiki của game, kèm thành tích tuần này của từng tài khoản. <a href="https://bloxkeep.github.io/roblox-account-manager/vi/guide/playing/">Chơi game</a></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/game-stats.webp" width="420" alt="Chỉ số game: số liệu của một game cho mọi tài khoản (tốc độ, tiền, trứng, token), biểu đồ 24 giờ qua và bảng xếp hạng tài khoản bên dưới"><br><b>Chỉ số game</b><br>Số liệu riêng của từng game (tiền, cấp, số mạng hạ gục, vật phẩm…) cho mọi tài khoản, có biểu đồ, bảng xếp hạng và số kiếm được mỗi lượt chơi. Tự chọn số, đổi tên, chia sẻ cài đặt lên Cộng đồng hoặc lấy cài đặt của người khác. Đọc số liệu game có thể khiến tài khoản bị ban: Bloxkeep nói rõ trước khi bắt đầu.</td>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/inventory.webp" width="420" alt="Chỉ số game, Túi đồ: thú cưng của một tài khoản trong game, có ảnh của chính game, số lượng và con nào đang dùng"><br><b>Túi đồ của từng tài khoản</b><br>Tài khoản đang giữ gì trong game, có ảnh và độ hiếm của chính game, xếp theo cách game xếp, có bộ lọc như độ hiếm.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/find-items.webp" width="420" alt="Tìm đồ: vật phẩm trong túi đã lưu của mọi tài khoản dạng lưới, kèm số lượng, số tài khoản giữ, thuộc game nào và độ hiếm"><br><b>Tìm đồ</b><br>Tìm trong túi đã lưu của mọi tài khoản cùng lúc: ai giữ món đồ và bao nhiêu, dạng danh sách, lưới hoặc sơ đồ chia nhóm theo cách game chia.</td>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/recap.webp" width="420" alt="Recap: trang mở đầu của Recap tháng 11 năm 2026"><br><b>Recap</b><br>Tháng chơi Roblox của bạn thành một câu chuyện ngắn có hình động và nhạc, với avatar các tài khoản: số giờ trong tháng, game chơi nhiều nhất, đội tài khoản, số lần rớt và vào lại, và một thẻ người chơi để giữ. Recap chờ sẵn ở Trang chủ khi hết tháng.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/accounts.webp" width="420" alt="Tài khoản dạng danh sách: trạng thái, game gần nhất và nút Chơi hay Đăng nhập của từng tài khoản, chi tiết tài khoản đang chọn bên phải"><br><b>Mọi tài khoản trong một màn hình</b><br>Thêm tài khoản bằng điện thoại, tên đăng nhập và mật khẩu (có xác minh 2 bước), cửa sổ trình duyệt, cookie hoặc file Bloxkeep khác. Bước bấm giữ xác minh của Roblox được giải sẵn, kể cả cho nhiều tài khoản cùng lúc và khi đang chơi giữa game. Biết ai đang chơi, chơi ở đâu, vì sao bị văng, ai cần đăng nhập lại hay bị ban. <a href="https://bloxkeep.github.io/roblox-account-manager/vi/guide/accounts/">Tài khoản</a></td>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/automation.webp" width="420" alt="Tự động: các Preset với tài khoản, game, lịch và công tắc"><br><b>Preset và macro</b><br>Lưu sẵn tài khoản, game và server để mở bằng một cú bấm, hẹn giờ nếu muốn. Macro (Beta) viết thành câu dễ hiểu, có bảng nhỏ cạnh game. <a href="https://bloxkeep.github.io/roblox-account-manager/vi/guide/presets/">Preset</a> · <a href="https://bloxkeep.github.io/roblox-account-manager/vi/guide/macros/">Macro</a></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/stats.webp" width="420" alt="Thống kê: giờ chơi, dòng thời gian của từng tài khoản, giờ chơi theo giờ và vì sao bị văng"><br><b>Thống kê và thông báo</b><br>Giờ chơi so với những ngày trước, dòng thời gian của từng tài khoản, vì sao rớt và mất bao lâu. Cảnh báo trong kênh Discord của bạn hoặc trên điện thoại, gõ <code>/pc</code> trong Discord để xem và điều khiển máy từ xa: <code>/pc watch</code> cho xem trực tiếp các cửa sổ Roblox trên điện thoại. <a href="https://bloxkeep.github.io/roblox-account-manager/vi/guide/discord/">Discord</a></td>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/settings.webp" width="420" alt="Cài đặt, Mở game: Multi-Roblox, cách xếp cửa sổ và trình mở Roblox"><br><b>Roblox theo ý bạn</b><br>Multi-Roblox, cách xếp cửa sổ, đồ họa, FPS và âm lượng riêng cho từng tài khoản; mở bằng Roblox, Bloxstrap, Fishstrap, Voidstrap, Corestrap hoặc trình mở của bạn. Bloxkeep giữ bản Roblox mới nhất của riêng mình, và chỉ mở cửa sổ tiếp theo khi còn đủ RAM trống cho nó. <a href="https://bloxkeep.github.io/roblox-account-manager/vi/guide/settings/">Cài đặt</a></td>
</tr>
</table>

Thêm nữa: chống AFK và tự vào lại để ở lại trong game, Theo dõi game và cửa sổ nhỏ, nhóm tài khoản, bài hát và trang trí trên hồ sơ, chat nhóm, tự đặt quyền riêng tư theo từng game khi chơi, chọn server theo quốc gia, Thiết lập nhanh tự chỉnh Roblox cho máy, theme theo hình nền Wallpaper Engine, bài đang phát trên Spotify ở thanh trạng thái, kho mã hóa với sao lưu vào thư mục OneDrive hoặc Google Drive, ẩn tên khi livestream, hàng chục giao diện (11 cái do David Revoy và Raghukamath vẽ), và 16 ngôn ngữ: English, Tiếng Việt, Español, Português (Brasil), Bahasa Indonesia, Français, Deutsch, Русский, 日本語, 한국어, Türkçe, Polski, ไทย, ລາວ, Filipino và Bahasa Melayu.

Danh sách đầy đủ mọi tính năng và hướng dẫn có ảnh: [trang web của Bloxkeep](https://bloxkeep.github.io/roblox-account-manager/vi/#all).

### Tab Roblox

Roblox của từng tài khoản ngay trong Bloxkeep, không cần mở trình duyệt: mỗi tài khoản một tab, mỗi tab đủ các trang dưới đây.

<table>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox.webp" width="420" alt="Trang Game: bạn bè kèm nút Vào cùng và các game đang chơi dở"><br><b>Game</b><br>Bạn bè đang online kèm nút Vào cùng, các game từng tài khoản đang chơi dở, bảng xếp hạng của Roblox, và tìm game ngay khi gõ.</td>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox/friends.webp" width="420" alt="Bạn bè: lời mời kết bạn với nút Chấp nhận"><br><b>Bạn bè</b><br>Mọi người bạn, ai đang online hay đang chơi, và lời mời kết bạn chấp nhận bằng một cú bấm.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox/avatar.webp" width="420" alt="Avatar: avatar 3D cạnh các món đang mặc"><br><b>Avatar</b><br>Avatar 3D, mọi món đang mặc, màu da, R6 hay R15, và bộ đồ trị giá bao nhiêu.</td>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox/profile.webp" width="420" alt="Hồ sơ: banner, bài hát hồ sơ và các con số của tài khoản"><br><b>Hồ sơ</b><br>Hồ sơ của tài khoản với banner, bài hát hồ sơ, các con số và bộ sưu tập game.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox/communities.webp" width="420" alt="Cộng đồng: một cộng đồng với thành viên và quyền của bạn"><br><b>Cộng đồng</b><br>Thành viên, vai trò và quyền của bạn trong từng cộng đồng, cửa hàng, game và đồng minh; nhiều tài khoản cùng tham gia một lúc.</td>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox/shop.webp" width="420" alt="Cửa hàng: lưới các món miễn phí"><br><b>Cửa hàng</b><br>Quần áo, phụ kiện và hoạt ảnh, đồ miễn phí mới, Limited, và các món bạn theo dõi chờ giảm giá.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox/deals.webp" width="420" alt="Limited giá hời: các Limited kèm mức rẻ hơn RAP"><br><b>Limited giá hời</b><br>Các Limited đang bán dưới RAP hoặc Value, món hời nhất lên đầu. Mua từ người đang giữ chỉ với hai lần bấm, hoặc đăng bán bản của bạn và đổi giá.</td>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox/inbox.webp" width="420" alt="Hộp thư: chat với bạn bè và nhóm"><br><b>Hộp thư</b><br>Chat riêng và chat nhóm có bảng emoji, bắt đầu Party của Roblox ngay trong chat, tin nhắn, thông báo dùng như trên roblox.com, Robux và giao dịch.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox/inventory.webp" width="420" alt="Kho đồ: phụ kiện của tài khoản"><br><b>Kho đồ</b><br>Mọi thứ từng tài khoản sở hữu, theo từng loại, và các server riêng đang trả phí.</td>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox/mods.webp" width="420" alt="Mod: skybox, texture và hiệu ứng để cài"><br><b>Mod</b><br>Skybox, texture, font và hiệu ứng cho Roblox, cài bằng một cú bấm.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/1.1/roblox/settings.webp" width="420" alt="Cài đặt: tình trạng và thông tin của tài khoản"><br><b>Cài đặt</b><br>Cài đặt Roblox của tài khoản: tình trạng và vi phạm, quyền riêng tư, nơi đang đăng nhập và giao dịch. Đổi mật khẩu (Bloxkeep giữ luôn mật khẩu mới) hoặc bật xác minh 2 bước chỉ với một lần bấm, mã tự điền sau đó.</td>
</tr>
</table>

## Tải về và cài đặt

Windows 10 hoặc 11, 64-bit. Không cần cài thêm gì trước.

| File | Dùng khi |
|---|---|
| [`Bloxkeep-Setup.exe`](https://github.com/Bloxkeep/roblox-account-manager/releases/latest/download/Bloxkeep-Setup.exe) | Cài bình thường: file nhỏ, tự tải bản mới nhất, chọn thư mục tùy ý, không cần quyền admin. |
| `Bloxkeep-Setup-Offline.exe` | Giống trên nhưng có sẵn mọi thứ bên trong, cho máy không có mạng. |
| `Bloxkeep-Portable.zip` | Không muốn cài: giải nén rồi chạy `Bloxkeep.exe`. |

Cả ba đều có ở trang [Releases](https://github.com/Bloxkeep/roblox-account-manager/releases/latest).

> [!CAUTION]
> Chỉ tải Bloxkeep từ trang Releases của repo này. Bản lấy từ nơi khác có thể bị sửa để lấy cắp tài khoản.

File chưa được ký số nên lần đầu SmartScreen sẽ cảnh báo: bấm **More info › Run anyway**. Muốn chắc thì so file với `SHA256SUMS.txt` trong cùng bản phát hành. Chi tiết: [Cài đặt](https://bloxkeep.github.io/roblox-account-manager/vi/guide/getting-started/#cài-đặt).

### Cập nhật

Bloxkeep tự tải bản mới khi đang chạy và cài vào lúc bạn không dùng, mở lại vẫn đang mở khóa, đúng chỗ bạn đang làm. Bấm **Khởi động lại để cập nhật** ở thanh dưới cùng để cập nhật ngay. Vào **Cài đặt › Bloxkeep** để tắt tự cập nhật hoặc nhận cả bản beta. [Cập nhật](https://bloxkeep.github.io/roblox-account-manager/vi/guide/getting-started/#cập-nhật)

<img src="docs/screenshots/vi/2-restart-to-update.png" width="640" alt="Nút Khởi động lại để cập nhật ở thanh bên">

### Gỡ cài đặt

Windows **Settings › Apps › Installed apps › Bloxkeep › Uninstall**. Tích **Xóa luôn tài khoản và cài đặt** nếu muốn xóa cả dữ liệu, không thì dữ liệu được giữ lại để cài lại sau. [Gỡ cài đặt](https://bloxkeep.github.io/roblox-account-manager/vi/guide/getting-started/#gỡ-cài-đặt)

## Bắt đầu

1. **Đặt mật khẩu chủ.** Mật khẩu này dùng để mở khóa Bloxkeep và **không lấy lại được** nếu quên. Sang máy mới thì chọn **Khôi phục từ bản sao lưu**.
2. **Thêm tài khoản.** Bấm **Thêm tài khoản**, rồi chọn **Đăng nhập bằng điện thoại** (nên dùng), tên đăng nhập và mật khẩu, hoặc cửa sổ trình duyệt.
3. **Vào game.** Mở một game ở Trang chủ hoặc tab Roblox, chọn tài khoản, rồi bấm **Vào game**.

Hướng dẫn từng bước có hình: [Bắt đầu](https://bloxkeep.github.io/roblox-account-manager/vi/guide/getting-started/).

## Cộng đồng

<a href="https://bloxkeep-bot.bloxkeep-app.workers.dev/discord"><img src="https://img.shields.io/badge/Discord-V%C3%A0o_server_Bloxkeep-5865F2?style=for-the-badge&logo=discord&logoColor=white" height="36" alt="Vào server Discord của Bloxkeep"></a>

Hỏi khi cần giúp, góp ý tưởng, và biết ngay khi Roblox cập nhật hay Bloxkeep ra bản mới. Lúc vào server có bước xác minh nhanh để chặn bot lừa đảo.

| Kênh | Dùng để |
|---|---|
| `#announcements` | Bloxkeep ra bản mới và tin tức |
| `#roblox-updates` | Bản Roblox sắp ra, đã ra, và khi Roblox lỗi |
| `#help` | Mỗi câu hỏi một bài: bạn làm gì, chuyện gì xảy ra, bản nào |
| `#bug-reports` | Gặp lỗi? Ghi các bước và chuyện gì xảy ra |
| `#ideas` | Mỗi ý tưởng một bài, thả cảm xúc cho ý bạn thích |
| `#general-vn` | Trò chuyện bằng tiếng Việt |

Gõ `/multi` cho bot để biết Multi-Roblox có chạy trên bản Roblox hiện tại và bản sắp ra không. Không ai của Bloxkeep hỏi cookie, mật khẩu hay mã 2 bước của bạn.

## Phím tắt

`Ctrl+K` tìm nhanh · `Ctrl+F` tìm kiếm · `Ctrl+L` ô chọn game · `Ctrl+A` chọn tất cả · `Enter` vào game · `F2` sửa · `Delete` xóa · `Esc` bỏ chọn · `Ctrl+Alt+1`–`9` chạy macro, `Ctrl+Alt+0` dừng mọi macro. Chuột phải vào tài khoản để mở menu của nó. Đầy đủ: [Phím tắt](https://bloxkeep.github.io/roblox-account-manager/vi/guide/troubleshooting/#phím-tắt).

## Dữ liệu và bảo mật

- **Chỉ nằm trên máy bạn**, trong `%LOCALAPPDATA%\Bloxkeep` (bản portable: thư mục `data` ngay cạnh app).
- **Được mã hóa** bằng AES-256-GCM, khóa tạo từ mật khẩu chủ (PBKDF2-HMAC-SHA256, 600.000 vòng). Mật khẩu chủ không bao giờ được lưu.
- **Mật khẩu và cookie chỉ gửi tới Roblox.** Ngoài Roblox, app chỉ liên lạc với GitHub (cập nhật), bên cung cấp captcha của Roblox (chỉ trong cửa sổ giải đố), và bot của Bloxkeep để đếm số người đang dùng, tắt được (một mã tạo từ máy này, không lần ngược ra được, phiên bản, ngôn ngữ, các game tài khoản của bạn đang ở, số cửa sổ đang chạy và vì sao một tài khoản bị văng; khi bật đếm online và Chỉ số game đang đọc một game, gửi thêm tên các chỉ số của game đó kèm giá trị đã làm tròn còn ba chữ số và những gì bạn đổi trong Tuỳ chỉnh, để Chỉ số game học cách tự chọn chỉ số; không bao giờ gửi tài khoản), và khi bạn dùng Chỉ số game, để chia sẻ cài đặt trong Cộng đồng và lấy ảnh vật phẩm (cũng không bao giờ gửi tài khoản). Còn lại là thứ bạn tự chọn gửi: góp ý, webhook Discord của bạn, thư mục sao lưu. Danh sách đầy đủ: [chính sách quyền riêng tư](PRIVACY.md) (tiếng Anh).
- **Khóa app** là xóa mọi cookie và mật khẩu đã giải mã khỏi bộ nhớ. Thứ bí mật bạn sao chép sẽ bị xóa khỏi clipboard sau 30 giây.

> [!WARNING]
> Quên mật khẩu chủ là mất các tài khoản đã lưu. Bản sao lưu cũng chỉ mở được bằng mật khẩu lúc tạo ra nó.

Đừng bao giờ gửi cho ai cookie, file `vault.rmv` hay bản sao lưu: mỗi thứ đều là chìa khóa đăng nhập đầy đủ vào tài khoản của bạn. Xem thêm: [Sao lưu và bảo mật](https://bloxkeep.github.io/roblox-account-manager/vi/guide/backup-and-security/).

## Sao lưu và khôi phục

Bật **Cài đặt › Sao lưu và dữ liệu › Sao lưu vào thư mục** rồi chọn một thư mục OneDrive hoặc Google Drive: kho mã hóa được chép vào đó sau mỗi lần thay đổi. Sang máy mới: cài Bloxkeep, chọn **Khôi phục từ bản sao lưu**, nhập mật khẩu lúc tạo bản sao lưu. [Sao lưu tự động](https://bloxkeep.github.io/roblox-account-manager/vi/guide/backup-and-security/#sao-lưu-tự-động)

<img src="docs/screenshots/vi/settings-backup.png" width="640" alt="Cài đặt, Sao lưu và dữ liệu">

## Câu hỏi thường gặp

**Có phải virus không?** Không. File mới và chưa ký số thì hay bị cảnh báo. Bạn có thể so SHA-256 với `SHA256SUMS.txt`, đọc mã nguồn, hoặc [tự build](#tự-build-từ-mã-nguồn). Nếu antivirus xóa mất thì báo với hãng đó là nhận nhầm.

**Gặp lỗi hoặc muốn thêm tính năng?** Vào **Cài đặt › Bloxkeep › Gửi góp ý** (app cho xem trước đúng những gì sẽ gửi), đăng vào `#bug-reports` hay `#ideas` trên [Discord](#cộng-đồng), hoặc [mở issue](https://github.com/Bloxkeep/roblox-account-manager/issues).

Các câu hỏi khác (ban tài khoản, macro, dùng ở Việt Nam, quên mật khẩu chủ): [trang web](https://bloxkeep.github.io/roblox-account-manager/vi/#faq) và [Khắc phục sự cố](https://bloxkeep.github.io/roblox-account-manager/vi/guide/troubleshooting/).

## Chưa thử với tài khoản thật

Macro trong game thật nhiều giờ liền · tự vào lại game và **Mở lại Roblox** trong nhiều giờ · Preset hẹn giờ · Discord · **Treo máy nhẹ** · cửa sổ rất nhỏ · điền sẵn mã 2FA · tài khoản bị ban thật · **Vào cùng người chơi…** · bước cuối của đăng nhập bằng điện thoại · Windows 10. Gặp lỗi thì gửi góp ý ngay trong app giúp mình nhé.

## Tự build từ mã nguồn

Từ bản 1.1, app viết bằng Rust: cửa sổ vẽ bằng [GPUI](https://www.gpui.rs/), còn cửa sổ đăng nhập, captcha và vài cửa sổ nhỏ dùng WebView2. Cần Windows, Rust, Node.js và .NET 10 SDK (cho công cụ tạo file cài).

```bat
scripts\build.bat 1.1.0
```

Lệnh này build app (`ui-gpui`), chạy các bài kiểm tra của nó (`Bloxkeep.exe --core-suites`), rồi đặt file cài, bản portable, gói cập nhật và `SHA256SUMS.txt` vào `dist\releases\`. Mỗi phiên bản cần ghi chú tiếng Anh và tiếng Việt trong `RobloxManager\whatsnew.json`.

| Thư mục | Chứa gì |
|---|---|
| `ui-gpui/` | App: giao diện (`src/pages`), phần lõi (`src/core`), hình và chữ (`assets`) |
| `RobloxManager/` | `whatsnew.json`, icon và các trang web nhỏ (`wwwroot`) |
| `ui/` | Phần React của các trang nhỏ đó |
| `services/` | Bot Discord, dịch vụ góp ý, trình theo dõi Roblox và tên miền |
| `site/`, `docs/` | Trang web và hướng dẫn sử dụng |

## Code signing policy

Các bản phát hành được build từ repo này bằng [Release workflow](.github/workflows/release.yml) trên máy Windows của GitHub. Hiện chưa được ký số: xem [code signing policy](docs/CODE_SIGNING_POLICY.md).

## Giấy phép

[Bloxkeep License 1.0](LICENSE) © 2026 minhhoang0122. Được tự do dùng, sửa và chia sẻ như MIT, trừ Anthropic, nhân viên của họ và Claude. Claude chỉ được đọc README này, ngoài ra không được gì khác: dùng Claude mở, đọc, sửa hay dò mã nguồn đều bị cấm, kể cả với bản bạn đã tải về máy. Chỉ chủ dự án và contributor được dùng Claude trên dự án này.

Bạn làm bản riêng với tính năng khác? Hãy đặt tên và logo riêng để mọi người phân biệt được với Bloxkeep. Xem [TRADEMARKS.md](TRADEMARKS.md).
