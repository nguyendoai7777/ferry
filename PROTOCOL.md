# ferry — App PC "cầu nối" gửi video sang điện thoại qua WiFi

> Hợp đồng chung với app điện thoại `video-player` (Android đã cài — `video-player/android`, task_09; iOS cài đúng giao
> thức này sau). Tệp này **tự đủ**: triết lý, mô hình, màn hình, và **giao thức v1**. Ngày chốt: 2026-11-10 (W-1);
> bổ sung IPv6 (§6.8) + thư mục kiểu copy/paste (§6.9) 2026-11-11 (W-3); duyệt bộ nhớ điện thoại (§6.11) 2026-11-11 (W-7); thư mục mới / đổi tên / xoá trên điện thoại (§6.12)
> 2026-11-11 (W-8); sao chép / dời trên điện thoại (§6.13) 2026-11-12 (W-9).
> **Đổi giao thức = sửa tệp này trước, rồi sửa cả hai phía** (bản bên `video-player` phải giống hệt mục 6).
> Mục 3 là đề xuất gốc; bố cục thật của repo ở `CLAUDE.md`.

---

## 1. App PC là gì (và không là gì)

Điện thoại có thư viện video. Máy tính có video (tải về, quay màn hình, xuất từ trình dựng). App PC là **cái ống** nối hai
đầu qua WiFi nhà: kéo thả video vào là nó chảy sang điện thoại, đứt mạng thì tự nối lại, xong thì im lặng.

- **Là**: cầu nối đẩy (PC → điện thoại) là chính, kéo về (điện thoại → PC) là phụ. Chạy nền ở khay hệ thống.
- **Không là**: trình phát video, trình quản lý thư viện, trình sửa video. Không có "đồng bộ hai chiều" kiểu Dropbox
  (không xoá hộ, không tự kéo mọi thứ về). Điện thoại là chủ thư viện; PC chỉ gửi và nhận khi được bảo.

Trang web (`http://<ip>:<port>` + PIN) trên điện thoại vẫn còn cho máy lạ / dùng một lần. App PC dành cho **máy của
mình, dùng hằng ngày**: ghép một lần, sau đó không phải gõ gì nữa.

## 2. Triết lý thiết kế

1. **Không bắt người dùng nghĩ về mạng.** Không bao giờ hỏi IP/cổng ở luồng chính: dò bằng mDNS, nhớ thiết bị theo
   `id` (không theo IP — IP DHCP đổi hoài). Ô "nhập địa chỉ tay" chỉ nằm ở màn Thêm điện thoại
   (mạng chặn multicast; Cài đặt không còn danh sách địa chỉ tay — gỡ 12/11/2026).
2. **Ghép một lần, tin lâu dài.** PIN 6 số chỉ dùng lúc ghép. Sau đó dùng token lâu dài, cất trong kho khoá của hệ
   điều hành (Keychain / Credential Manager / Secret Service) — không bao giờ ghi ra file cấu hình thường.
3. **Hàng đợi là trung tâm, không phải nút "Gửi".** Mọi thứ người dùng thả vào thành một mục trong hàng đợi bền
   (ghi đĩa). Tắt app, sập điện, đổi WiFi, điện thoại tắt sync → mở lại vẫn còn nguyên, tự chạy tiếp từ byte cuối.
4. **Tiếp tục, không làm lại.** Upload luôn dùng giao thức nối tiếp (§6.5). Đứt giữa chừng 3 GB không bao giờ gửi lại từ
   đầu (trừ khi điện thoại đã tắt server — phiên upload mất, §6.5).
5. **Điện thoại là nguồn sự thật.** Trước khi gửi, hỏi danh sách: trùng tên + cỡ thì bỏ qua (báo "đã có"). Tên trên
   điện thoại có thể khác tên gửi (điện thoại tự đổi khi trùng) — tin vào phản hồi, không tự đoán.
6. **Im lặng khi ổn, rõ ràng khi hỏng.** Không popup cho từng file xong. Một thông báo hệ thống khi cả lô xong. Lỗi thì
   nói việc người dùng phải làm ("Bật Sync WiFi trên điện thoại", "Điện thoại hết chỗ — cần thêm 1,2 GB"), không nói mã
   HTTP.
7. **Lõi tách khỏi giao diện.** Một crate lõi không phụ thuộc UI (dò, ghép, hàng đợi, truyền), có test riêng; UI kit
   Rust chỉ vẽ trạng thái và gửi lệnh. Sau này làm CLI hay bản khác chỉ việc dùng lại lõi.
8. **Nhẹ và lịch sự với máy.** Không quét ổ cứng. Không giữ CPU khi rảnh. Băng thông: luôn hết cỡ, không có tuỳ chọn
   giới hạn (bỏ 12/11/2026). Một file một lúc cho mỗi điện thoại (điện thoại ghi đĩa tuần tự nhanh hơn ghi song song).

## 3. Kiến trúc đề xuất (gốc — bố cục thật ở `CLAUDE.md`)

```
pc-app/
  core/            crate thư viện, không UI
    discovery      mDNS browse `_vpsync._tcp`, + địa chỉ tay; phát sự kiện Online/Offline theo device id
    pairing        POST /api/v1/pair, cất/xoá token trong keyring
    client         HTTP thuần: info, list, download (Range), upload nối tiếp
    queue          hàng đợi bền (SQLite hoặc JSON append-only), máy trạng thái từng mục, retry/backoff
    watch          (đã gỡ 12/11/2026) thư mục "Gửi sang điện thoại": file mới ổn định → vào hàng đợi
  app/             UI kit của chủ dự án: khay hệ thống + cửa sổ
```

- Lõi chạy trên một runtime async (tokio) riêng; UI nhận **ảnh chụp trạng thái** qua channel (không chia sẻ mutex với UI).
- Crate gợi ý (cân nhắc theo UI kit đang dùng): `mdns-sd` (dò), `reqwest` hoặc `hyper` (stream thân request từ file,
  không đọc cả file vào RAM), `keyring` (token), `directories` (đường dữ liệu), `rusqlite` hoặc `serde_json` (hàng đợi),
  `uuid` (client id).
- Client id: UUID sinh một lần lúc cài, lưu cạnh cấu hình. Tên client: tên máy (`hostname`), cho đổi.

## 4. Màn hình

Ít, phẳng, mỗi màn một việc.

1. **Khay hệ thống** (luôn có): biểu tượng có 3 trạng thái — rảnh / đang gửi (kèm %) / cần chú ý. Menu: **Mở** ·
   **Thoát** (12/11/2026: bỏ "Cài đặt…", "Tạm dừng / Tiếp tục tất cả" — cả hai có trong cửa sổ). Đóng cửa sổ rồi mở lại ⇒
   y như lúc đóng: trang, lịch sử Lùi, khay chờ, thư mục đang mở của trình duyệt điện thoại (Lùi / Tiến, nhánh cây, mục
   chọn, vị trí cuộn), cỡ / vị trí cửa sổ; không giữ hộp thoại. Máy đã Quên / thư mục đã mất ⇒ về trang / thư mục cha gần
   nhất, không báo lỗi.
2. **Cửa sổ chính** = một vùng thả lớn + hàng đợi bên dưới.
   - Đầu cửa sổ: thiết bị đang chọn (tên điện thoại, chấm xanh/xám online). Nhiều điện thoại thì là menu chọn.
   - Hai nút **"Chọn tệp…"** (hộp chọn tệp của hệ điều hành, chọn **nhiều** tệp) và **"Chọn thư mục…"** (hộp chọn thư
     mục, nhiều thư mục nếu OS cho), cạnh vùng thả. Thả / dán (Ctrl+V · Cmd+V sau khi Copy trong Explorer / Finder) cũng
     được. Tệp / thư mục đã chọn vào **khay chờ gửi** (danh sách ngắn, bỏ được từng mục) — chưa gửi ngay.
   - Bấm **"Gửi sang điện thoại…"** ⇒ mở **trình duyệt điện thoại kiểu Explorer** (mục 4.6) để chọn thư mục đích ⇒ "Gửi
     vào đây" ⇒ cả khay thành một lô. Đẩy y như copy/paste giữa hai ổ — thư mục giữ nguyên cây con trên điện thoại (§6.9). Mọi loại tệp đều được
     gửi (§6.6, đổi 08/12/2026); app điện thoại không nhận loại nào thì mục đó Failed "không nhận loại tệp này".
   - Hàng đợi: mỗi dòng = tên, cỡ, thanh tiến độ, tốc độ, trạng thái; nút tạm dừng / huỷ / thử lại. Mục xong gom vào
     "Đã gửi" (gập được), giữ 7 ngày rồi tự dọn.
3. **Thư viện điện thoại** (tab phụ): trình duyệt kiểu Explorer (mục 4.6) ở chế độ thư viện. Chọn video → "Tải về máy"
   (vào hàng đợi chiều ngược lại, tải tiếp bằng `Range`). Thư mục mới / đổi tên / xoá qua menu chuột phải khi điện thoại
   khai `edit` (§6.12, W-8).
4. **Thêm điện thoại** (màn hướng dẫn): bước 1 "Trên điện thoại: mở app → [icon WiFi ở thanh điều hướng đáy] → Bật “Cho phép nhận”" (màn Đồng bộ WiFi). Bước 2 danh sách
   điện thoại dò thấy (chưa ghép; mDNS + quét LAN dự phòng §6.2). Bước 3 chọn một → ô PIN 6 số (đọc trên màn điện thoại) → xong.
5. **Cài đặt**: ngôn ngữ, khởi động cùng hệ thống, giao diện (thiết bị đã ghép ở màn Danh sách thiết bị). Không có giới
   hạn băng thông, địa chỉ tay, thư mục theo dõi, thư mục tải về (bỏ 12/11/2026).

6. **Trình duyệt điện thoại kiểu Explorer** (một component, dùng ở hộp chọn đích khi gửi và ở tab thư viện điện thoại):
   - Thanh trên: nút Lùi / Tiến / Lên, **thanh địa chỉ dạng breadcrumb** (`Pixel 8 › Chuyến đi › Ngày 1`, bấm từng đoạn
     để nhảy), nút làm mới, ô tìm theo tên trong thư mục đang mở.
   - Trái: **cây thư mục** (gốc = nơi lưu của điện thoại; nhóm "Khác" cho video có `dir = null`, chỉ xem / tải, không
     làm đích). Phải: **bảng chi tiết** — cột Tên (icon thư mục / video), Ngày sửa, Loại, Cỡ; thư mục trước, bấm tiêu đề
     cột để sắp; nhấp đúp thư mục để vào; chọn nhiều bằng Ctrl/Cmd + click, Shift + click.
   - Dựng hoàn toàn từ `GET /api/v1/list` (§6.4): thư mục = các tiền tố của `dir`. Thư mục rỗng không tồn tại trên điện
     thoại ⇒ nút **"Thư mục mới"** tạo thư mục ảo phía PC (in nghiêng) cho tới khi có tệp đầu tiên gửi vào.
   - Chế độ **chọn đích** (khi gửi): thanh dưới "Gửi N tệp (x GB) vào: Chuyến đi/Ngày 1" + nút "Gửi vào đây" / "Huỷ";
     mặc định mở ở thư mục đích lần trước của điện thoại đó. Chế độ **thư viện** (tab 3): nút "Tải về máy" cho mục đã
     chọn; thả / dán từ máy tính vào thư mục đang mở ⇒ gửi vào đó (không hỏi lại).
   - Điện thoại offline ⇒ hiện danh sách lần cuối, mờ đi, không cho "Gửi vào đây".
   - **Menu chuột phải** (W-8, chỉ khi điện thoại khai `edit` — §6.12; không có thì chỉ còn "Thư mục mới" ảo như trên):
     - **Tệp**: Đổi tên · Xoá. Chọn nhiều rồi chuột phải lên một mục đang chọn ⇒ chỉ "Xoá N mục".
     - **Thư mục** (bảng hoặc cây): Mở · Thư mục mới bên trong · Đổi tên · Xoá. Gốc của cây chỉ có "Thư mục mới";
       nhóm "Khác" không có menu.
     - **Khoảng trống của bảng**: Thư mục mới · Làm mới.
     - Thư mục ảo (chưa có trên điện thoại): Đổi tên · Xoá chỉ sửa phía PC.
     - Thư mục mới / đổi tên mở hộp nhập tên; xoá luôn hỏi lại, nói rõ số mục và "không hoàn tác được" (điện thoại không
       có thùng rác). Offline ⇒ mục sửa bị tắt.

Văn bản: tiếng Việt + tiếng Anh theo ngôn ngữ hệ thống. Dùng chữ "Gửi sang điện thoại" / "Tải về máy", tránh chữ
"upload/sync" với người dùng.

## 5. Máy trạng thái

### Thiết bị

```
Unknown ─(mDNS thấy, chưa có token)→ Discovered ─(PIN đúng)→ Paired
Paired ──(mDNS thấy + GET /api/v1/info → paired:true)→ Online
Online ─(mất mDNS 30 s / lỗi kết nối)→ Offline ─(thấy lại)→ Online
Online/Offline ─(info trả paired:false hoặc 401)→ NeedsRepair   (điện thoại đã "Quên máy tính")
```

- `Offline` là bình thường (điện thoại chưa bật Sync WiFi). Hàng đợi chờ, không báo lỗi; nhắc nhẹ trên khay:
  "Bật Sync WiFi trên điện thoại để gửi N video".
- Khi thấy lại thiết bị ở IP mới: cập nhật địa chỉ, không hỏi gì.

### Mục upload

```
Queued → Checking (list: trùng dir+tên+cỡ? → Skipped)
       → Creating (POST /uploads → upload id, lưu ngay vào hàng đợi)
       → Sending  (PATCH theo khúc; sau mỗi khúc lưu offset)
       → Done (201 + mục thư viện)            ← lưu tên thật trên điện thoại
Lỗi mạng / 5xx / 503 → Waiting (backoff 2 s, 4 s … tối đa 60 s) → HEAD lấy offset → Sending
404 upload id (server đã tắt) → Creating lại từ đầu
409 Upload-Offset lệch → HEAD → tiếp từ offset đúng
415 / 413 → Failed (không thử lại; nói lý do)
410 ở POST /uploads → cả lô Failed "Điện thoại từ chối nhận" (không thử lại, §6.5)
507 → Paused (hết chỗ; báo số GB thiếu; người dùng bấm thử lại)
File nguồn đổi (cỡ/mtime khác lúc thả vào) → Failed "File đã thay đổi"
```

Một lần thả / dán = một **lô**: hàng đợi hiện lô như một dòng gộp (tên thư mục hoặc "N tệp", tổng tiến độ), mở ra thấy
từng tệp. Mỗi tệp vẫn là một mục riêng với máy trạng thái trên và mang theo `dir` đích (§6.9).

## 6. Giao thức v1 (điện thoại = server, PC = client)

### 6.1 Chung

- HTTP/1.1 thường (không TLS) trên LAN. **Mỗi kết nối đúng một request** — server luôn trả `Connection: close`. Đừng
  dùng keep-alive pool (hoặc tắt nó: `reqwest::ClientBuilder::pool_max_idle_per_host(0)`).
- Server đọc chờ tối đa 60 s không nhận byte nào thì đóng. Tối đa 16 kết nối đồng thời; quá thì `503` + `Retry-After: 2`.
- Server nghe **cả IPv4 lẫn IPv6** trên cùng một cổng (socket dual-stack). Host header theo RFC: `[fd12::5]:8080`.
- Header tên file / thư mục: URL-encoded UTF-8 (percent-encoding mọi byte ngoài ASCII in được).
- Lỗi: thân `text/plain` ngắn, chỉ để log; client quyết theo **mã trạng thái**.
- Xác thực: `Authorization: Bearer <token>`. Token từ §6.3 (lâu dài) hoặc từ đăng nhập trang web (sống tới khi tắt server).
- Server chỉ chạy khi người dùng bật Sync WiFi trên điện thoại (foreground service, có thông báo). Android 15+ giới hạn
  ~6 giờ/ngày: hết hạn mức thì server tự tắt → client thấy `Offline`.

### 6.2 Dò thiết bị

- mDNS/DNS-SD: kiểu dịch vụ **`_vpsync._tcp`**, tên instance = tên điện thoại (có thể bị hệ thống thêm hậu tố
  ` (2)` khi trùng). TXT:
  - `api=1` — phiên bản giao thức; client bỏ qua thiết bị có `api` lớn hơn bản mình hiểu… nhưng vẫn gọi `info`.
  - `id=<16 ký tự hex>` — id cố định của điện thoại (giữ qua lần bật/tắt, đổi khi cài lại app). **Khoá nhận dạng.**
  - `mk=<hãng>`, `md=<model>` (tuỳ chọn, 08/12/2026) — như `maker` / `model` của `info` (§6.3), để PC hiện tên đầy đủ
    ngay khi dò thấy.
- Địa chỉ lấy từ bản ghi SRV + **A và AAAA** của mDNS, cộng `addresses` trong `info` (§6.3). Giữ mọi địa chỉ của thiết
  bị; thứ tự thử (IPv4 / IPv6 ngang hàng, mạng nào chạy thì dùng mạng đó — §6.8):
  1. IPv4 cùng subnet với một interface của PC;
  2. IPv6 global / ULA (`fc00::/7`) cùng prefix /64 với PC;
  3. IPv6 link-local `fe80::/10` kèm **scope id = interface PC đã nhận bản ghi mDNS đó**;
  4. mọi địa chỉ còn lại.
- **Quét LAN dự phòng** (khi mDNS không tới: router / AP isolation không chuyển multicast giữa các máy WiFi — gặp
  11/11/2026; PC và điện thoại khác subnet — mDNS không qua router, vd WiFi công ty `172.16.0.0/23` ↔ `172.16.4.0/23`;
  hoặc điện thoại không quảng bá được): PC gọi `GET /api/v1/info` (§6.3, route sẵn có, không token), cổng mặc định
  `8080`. Nhận máy trả JSON đúng §6.3 với `app` là app điện thoại của xmobile (`xmobile.<tên>`: `xmobile.videoplayer`, `xmobile.ferry`… — mọi app dùng chung
  thư viện `wifisync`; trước 08/12/2026 PC chỉ nhận `xmobile.videoplayer` nên app Ferry không bao giờ hiện khi quét) — từ đó như địa chỉ nhập tay (`id`, tên,
  `addresses`; máy đã ghép thì nối lại kèm token ở địa chỉ mới). Dải quét:
  1. subnet IPv4 của mỗi interface PC (bỏ interface ảo: Docker, máy ảo, VPN — 08/12/2026), trọn subnet tới `/22` (prefix ngắn hơn ⇒ chỉ `/22` quanh IP của PC);
  2. `/24` của mọi IPv4 điện thoại từng dùng (địa chỉ nhập tay, `info.addresses`, địa chỉ của máy đã ghép) — điện thoại
     ở subnet khác mà PC nối thẳng được (qua router) đổi IP do DHCP vẫn tìm lại được.
  Bỏ loopback / link-local `169.254/16` / IP của PC; tối đa 2048 host một lượt; host còn sống ở `8080` (trả lời hoặc từ
  chối nối) được thử thêm cổng `8081`–`8089` — lõi `wifisync` lùi sang đó khi `8080` bận, vd một điện thoại chạy cả
  Ferry lẫn Musiz (08/12/2026); nối TCP trước (hết giờ 600 ms), cổng mở mới
  gửi HTTP; tối đa 128 kết nối cùng lúc. Khi nào chạy:
  - màn Thêm điện thoại (§4 mục 4) đang mở: lúc mở màn rồi 4 s một lần suốt bước chọn máy (kể cả khi đã thấy máy khác), cả hai dải — mạng hay làm rơi multicast từ WiFi sang dây (gặp 14/11/2026: router nhà, PC cắm dây, mDNS im) thì đây là đường dò chính, điện thoại vừa bật nhận phải hiện trong vài giây;
  - máy đã ghép nối hỏng ở mọi địa chỉ đã biết (Offline): chỉ dải 2 của máy đó, tối đa 5 phút một lần.
  Không quét nền gì khác. IPv6 không quét (/64 quá rộng) — địa chỉ IPv6 lấy từ `info.addresses`. Điện thoại không cần
  làm gì thêm.
- Nhập tay: `1.2.3.4:8080`, `[fd12::5]:8080`, `[fe80::5%en0]:8080` (Windows `%12`) — màn điện thoại hiện sẵn IPv4 và
  IPv6; rồi `GET /api/v1/info` để lấy `id`.

### 6.3 Thông tin + ghép đôi

`GET /api/v1/info` — không cần xác thực.
```json
{"app":"xmobile.videoplayer","api":1,"id":"3f9a0c1d2b4e5a67","name":"Pixel 8","paired":false,
 "port":8080,"addresses":["192.168.1.23","fd12:3456:789a::23"],"features":["ipv6","dirs"],
 "maker":"Google","model":"Pixel 8"}
```
- `name`: tên máy người dùng đặt (Android `Settings.Global.DEVICE_NAME`, thiếu thì `Build.MODEL`; iOS
  `UIDevice.current.name`). `maker` (Android `Build.MANUFACTURER`, iOS `"Apple"`) + `model` (Android `Build.MODEL`, iOS
  mã máy `utsname.machine`) tuỳ chọn (08/12/2026): PC hiện `{maker} {name} ({model})` — vd `Vivo iQOO Neo10 (V2425A)`;
  tên đã mở đầu bằng hãng thì không thêm hãng, tên đã chứa model thì không thêm `(model)`. Thiếu ⇒ PC hiện `name` như cũ.
  Chỉ để hiển thị; nhận dạng vẫn theo `id`.
- `paired` = `true` khi request kèm Bearer token hợp lệ. Dùng nó để kiểm token còn sống.
- **`id` và token bền** (nhắc lại 12/11/2026, gặp thật: vivo đổi `id` + xoá token mỗi lần tắt / bật "Cho phép nhận" ⇒ PC
  bắt ghép lại PIN): tắt / bật server, thoát app, khởi động lại máy **không** được đổi `id` hay huỷ token. PIN chỉ dùng
  cho lần ghép đầu (hoặc sau "Quên các máy tính đã ghép"). PC nhận máy theo `id`; `id` đổi = máy lạ.
- `port` + `addresses`: mọi địa chỉ LAN của điện thoại (IPv4 riêng + IPv6 global / ULA; **không** link-local — scope
  phía điện thoại vô nghĩa với PC). Thêm đường khi mDNS chỉ trả một họ địa chỉ hoặc IP đổi.
- `features`: tính năng điện thoại có. Điện thoại cũ không có trường này = `[]`. `dirs` ⇒ nhận `X-File-Dir` (§6.5, §6.9); `batch` ⇒ nhận danh sách cả lô (§6.10); `browse` ⇒ duyệt bộ nhớ (§6.11); `edit` ⇒ thư mục mới / đổi tên / xoá (§6.12); `copy` ⇒ sao chép / dời trên điện thoại (§6.13); `fetch` ⇒ tải theo đường, Cắt / Sao chép sang máy tính (§6.14);
  thiếu ⇒ PC gửi phẳng và báo "Cập nhật app trên điện thoại để giữ thư mục". `ipv6` ⇒ server nghe IPv6.

`POST /api/v1/pair` — không cần xác thực.
- Header: `X-Client-Id: <8–64 ký tự [A-Za-z0-9_-]>` (UUID của PC), `X-Client-Name: <URL-encoded, ≤ 64 ký tự>` (tuỳ chọn, thiếu thì "PC"),
  `Content-Type: text/plain`, `Content-Length`.
- Thân: PIN 6 số (đang hiện trên màn điện thoại; PIN mới mỗi lần bật server).
- `200` →
  ```json
  {"token":"<64 hex>","id":"3f9a0c1d2b4e5a67","name":"Pixel 8"}
  ```
  Token lâu dài, sống qua lần bật/tắt server và khởi động lại máy. Ghép lại cùng `X-Client-Id` → token cũ mất hiệu lực.
  Điện thoại nhớ tối đa 16 máy (máy lâu không dùng nhất bị bỏ).
- `400` thiếu/sai header · `403` sai PIN · `429` + `Retry-After: <giây>` khi sai 5 lần liền (khoá 30 s, chung cả trang
  web) · `411`/`413` thân thiếu/quá dài.

`DELETE /api/v1/pair` — Bearer. Máy PC tự "quên điện thoại": huỷ token trên điện thoại. `204`.
Điện thoại cũng có nút "Quên các máy tính đã ghép" → mọi token lâu dài chết → PC nhận `401` → `NeedsRepair`.

### 6.4 Danh sách + tải về

`GET /api/v1/list` — Bearer. `200`:
```json
{"items":[{"id":"…","name":"clip.mp4","size":7340032,"modified":1762761600000,"mime":"video/mp4"}]}
```
- `id` là chuỗi mờ (opaque), dùng nguyên văn trong URL (URL-encode khi ghép đường dẫn). Không suy luận gì từ nó.
- `dir`: thư mục chứa video, **tương đối so với nơi lưu của điện thoại** (gốc nhận upload), `/` phân cách, `""` = gốc
  (vd `"Chuyến đi/Ngày 1"`). `null` (hoặc vắng) = video nằm ngoài nơi lưu (thư mục quét / thư mục người dùng thêm) — PC
  xếp vào nhóm "Khác", không dùng làm đích gửi. Điện thoại cũ không có trường này = coi như `""`.
- `modified`: mili giây Unix. Mới nhất trước. Gồm thư viện của app ở mọi nơi lưu (bộ nhớ riêng, `Movies/VideoPlayer`, thư mục lưu người dùng chọn).

`GET` / `HEAD /api/v1/file/<id>` — Bearer. Tải về; hỗ trợ `Range: bytes=a-b` (một khoảng), `If-Range` với `ETag`,
`206`/`416`; `Content-Disposition` có `filename*`. Tải tiếp: lưu `ETag`, gửi `Range: bytes=<đã có>-` + `If-Range: <etag>`;
nhận `200` (file đã đổi) thì ghi lại từ đầu.

### 6.5 Upload nối tiếp (kiểu tus rút gọn)

1. **Tạo** — `POST /api/v1/uploads`, Bearer, không thân (`Content-Length: 0`).
   Header: `X-File-Name: <URL-encoded>` (chỉ lấy phần tên, không thư mục), `Upload-Length: <tổng byte, > 0>`,
   `X-File-Dir: <URL-encoded>` (tuỳ chọn, chỉ khi `features` có `dirs` — §6.9).
   `X-Batch-Files: <số tệp của lô>`, `X-Batch-Bytes: <tổng byte của lô>` (tuỳ chọn, gửi ở **mọi** `POST` của lô —
   điện thoại dùng để hỏi người dùng "N tệp (cỡ)"; thiếu thì điện thoại tự đếm các `POST` đã thấy).
   Khi `features` có `batch`: thêm `X-Batch-Id`, `X-Batch-Index` và (có điều kiện) thân JSON danh sách lô — §6.10.
   - `201` + `Location: /api/v1/uploads/<uid>` + thân `{"id":"<uid>","offset":0,"length":<tổng>,"dir":"<đã làm sạch>"}`
   - `415` app không nhận loại tệp này (§6.6) · `507` không đủ chỗ (cần tổng + 16 MB) · `400` thiếu header / `X-File-Dir` sai
     (§6.9) · `403` không ghi được vào thư mục đích (vùng cấm, app thiếu quyền bộ nhớ — §6.11; PC báo "không cho ghi vào
     thư mục này", không thử lại) · `503` quá nhiều phiên upload dở (tối đa 8).
   - `503` + `Retry-After: 2` + thân `{"error":"awaiting_approval"}` — điện thoại tắt "Tự động nhận file", đang chờ
     người dùng bấm Nhận. **Chờ rồi gửi lại đúng `POST` này** (như `503` khác); không giới hạn số lần, người dùng có thể
     để lâu. Điện thoại trả ngay, không giữ request treo.
   - `410` + thân `{"error":"declined"}` — **người dùng từ chối lô**. Dừng cả lô của điện thoại này (mọi tệp chưa
     `Done` → Failed "Điện thoại từ chối nhận"), **không thử lại**, không HEAD/PATCH các upload cũ. Điện thoại tiếp tục
     trả `410` cho mọi `POST` của máy này tới khi phiên nhận hết (không có request nào trong 10 s); lô sau sẽ được hỏi lại.
   - Đã nhận một phiên thì các `POST` tiếp theo của phiên đó (cùng PC, không rảnh quá 10 s) không hỏi lại.
2. **Gửi khúc** — `PATCH /api/v1/uploads/<uid>`, Bearer.
   Header: `Upload-Offset: <byte bắt đầu khúc này>`, `Content-Length: <cỡ khúc, > 0>`, `Content-Type:
   application/offset+octet-stream`. Thân: byte thô.
   - `204` + `Upload-Offset: <offset mới>` — chưa đủ, gửi khúc tiếp.
   - `201` + thân mục thư viện (như một phần tử của `list`) — **khúc cuối, file đã vào thư viện**. `name` có thể khác tên
     gửi (trùng thì điện thoại đổi).
   - `409` + `Upload-Offset: <offset đúng>` — offset gửi lên lệch. Tiếp từ offset đúng.
   - `423` — đang có một PATCH khác cho cùng upload. Chờ rồi `HEAD`.
   - `413` — khúc vượt quá `Upload-Length`. `404` — không có upload này (server đã tắt/khởi động lại, hoặc quá hạn) → tạo lại.
   - Đứt kết nối giữa khúc: phần byte đã tới **được giữ**. Client `HEAD` để biết offset thật rồi gửi tiếp.
   - Khúc gợi ý: 32 MB. Mỗi khúc một kết nối mới; đứt giữa khúc không mất byte đã tới, nên khúc lớn chỉ tiết kiệm bắt
     tay TCP — đừng nhỏ hơn 4 MB.
3. **Hỏi offset** — `HEAD /api/v1/uploads/<uid>`, Bearer → `200` + `Upload-Offset`, `Upload-Length`. `404` như trên.
4. **Huỷ** — `DELETE /api/v1/uploads/<uid>`, Bearer → `204`, file tạm bị xoá.

Vòng đời phiên upload: chỉ trong bộ nhớ điện thoại khi server chạy. Tắt Sync WiFi / app bị kill → mọi phiên dở bị huỷ,
file tạm xoá → PC nhận `404` → tạo lại từ 0. Phiên không có byte mới trong 60 phút cũng bị huỷ.

### 6.6 Loại tệp nhận

PC gửi **mọi loại tệp** (đổi 08/12/2026, trước đó PC chỉ gửi video). Điện thoại tự quyết theo app (`SyncHost.acceptsUpload`
của `wifisync`): `xmobile.videoplayer` chỉ nhận đuôi video `mp4 m4v mov mkv webm ts 3gp avi flv` (không phân biệt hoa
thường), tệp khác trả `415`; `xmobile.ferry` nhận mọi loại. PC nhận `415` ⇒ mục Failed "không nhận loại tệp này", không thử
lại. PC chỉ dùng danh sách đuôi video để gắn loại "Video" khi duyệt điện thoại.

### 6.7 API cũ (trang web, vẫn chạy)

`GET /` trang · `POST /api/login` (thân PIN → cookie) · `GET /api/list` (mảng JSON) · `GET /api/file/<id>` ·
`PUT /api/upload` (một phát, không nối tiếp). App PC **không** dùng các route này.

### 6.8 IPv4 + IPv6

- Điện thoại: một `ServerSocket` dual-stack (`::`, cùng cổng cho cả hai họ); mDNS quảng bá A + AAAA; màn Sync hiện URL
  IPv4 và URL IPv6 (global / ULA, dạng `http://[fd12::5]:8080`); `info.addresses` liệt kê cả hai.
- PC: dò mDNS trên mọi interface (cả hai họ); thiết bị là một `id` với **tập địa chỉ**, không phải một IP.
  - Nối kiểu "happy eyeballs" đơn giản: thử địa chỉ đầu theo thứ tự §6.2, sau 250 ms chưa nối được thì thử song song địa
    chỉ kế; địa chỉ thắng được nhớ cho tới khi lỗi kết nối, lỗi thì chọn lại từ đầu (không đổi giữa một khúc PATCH).
  - Upload nối tiếp không phụ thuộc địa chỉ: khúc sau đi đường khác vẫn đúng (phiên upload theo `uid`, không theo kết nối).
  - **Bẫy**: crate `url` (và `reqwest`) không nhận zone id `%en0` trong URL. Đừng ghép IP vào URL: dùng host giả
    `<id>.vpsync.invalid` + `ClientBuilder::resolve(host, SocketAddr)` (link-local: `SocketAddrV6` có `scope_id`) — một
    đường code cho cả IPv4, IPv6, link-local.
- Mạng chỉ có IPv6 (không DHCPv4) hoặc chỉ IPv4 đều phải chạy. Mạng chặn multicast: quét LAN dự phòng, cuối cùng là nhập tay (§6.2).

### 6.9 Thư mục — đẩy như copy/paste

PC đẩy tệp và thư mục y như copy/paste giữa hai ổ trong Explorer / Finder; điện thoại dựng lại cây trong nơi lưu.

- **Đích**: gốc nơi lưu (mặc định) hoặc thư mục người dùng chọn ở tab thư viện điện thoại (một `dir` có thật trong `list`).
- **Tệp lẻ** thả vào ⇒ `X-File-Dir = <đích>`.
- **Thư mục** thả vào (vd `D:\Phim\Chuyến đi`) ⇒ mỗi tệp bên trong gửi với
  `X-File-Dir = <đích>/Chuyến đi/<đường con>` (giữ tên thư mục được thả làm gốc, như paste). Thư mục không có tệp nào
  (ở mọi cấp) thì không tạo. Tệp điện thoại không nhận (§6.6) thì Failed, tệp khác vẫn gửi.
- **Mã hoá** `X-File-Dir`: URL-encode cả chuỗi UTF-8; sau khi giải mã, `/` là phân cách (PC Windows đổi `\` thành `/`
  trước khi gửi; điện thoại cũng coi `\` là phân cách).
- **Điện thoại làm sạch** từng đoạn như tên tệp (ký tự cấm `\ : * ? " < > |` và ký tự điều khiển → `_`, bỏ `.` đầu,
  bỏ khoảng trắng hai đầu), bỏ đoạn rỗng và `.`; `..` ⇒ `400`; quá 8 cấp hoặc quá 255 ký tự sau làm sạch ⇒ `400`.
  **Đang khai `browse` (W-11, W-12) ⇒ không bỏ `.` đầu**: thư mục ẩn có thật trong bộ nhớ là đích hợp lệ (vd gửi vào
  `.vdr/media`, thả thư mục `.config`), đoạn đúng bằng `.` / `..` vẫn xử lý như trên. Không `browse` (nơi lưu riêng của
  app) ⇒ vẫn bỏ `.` đầu như cũ.
  Chuỗi rỗng = gốc. `dir` trong phản hồi (`POST /uploads`, `201` cuối) là bản đã làm sạch — PC lưu lại để đối chiếu.
- **Trùng**: thư mục đã có ⇒ gộp vào (như paste "merge"); tệp trùng tên trong cùng thư mục ⇒ điện thoại đổi tên
  `a (1).mp4`. PC tránh gửi lại bằng bước Checking (trùng `dir` + tên + cỡ ⇒ bỏ qua, §5).
- Thư mục chưa có ⇒ điện thoại tạo khi **commit** (khúc cuối) — upload dở / huỷ không để lại thư mục rỗng.

### 6.10 Danh sách cả lô — điện thoại thấy trước mọi tệp sẽ nhận

Chỉ khi `info.features` có `batch`. Mục đích: màn "Đang nhận" trên điện thoại hiện **đủ** các tệp của lô ngay từ đầu
(chờ / đang nhận / xong / lỗi / đã có sẵn) như hàng đợi trên PC, và hỏi "N tệp (cỡ)" đúng ngay lần đầu.

- Mọi `POST /api/v1/uploads` của một lô mang thêm:
  - `X-Batch-Id: <id lô>` — 8…64 ký tự `[A-Za-z0-9_-]`, PC sinh ngẫu nhiên cho mỗi lô;
  - `X-Batch-Index: <số thứ tự tệp trong danh sách, từ 0>`.
- **Thân danh sách**: PC gửi kèm thân JSON (`Content-Type: application/json`, `Content-Length` đúng, ≤ 1 MiB, ≤ 10 000
  mục) ở mọi `POST` của lô **cho tới khi** một `POST` của lô đó nhận `201` (gửi lại cả khi thử lại sau `503`). Sau đó
  `POST` của lô gửi không thân (`Content-Length: 0`) như cũ. Điện thoại bỏ qua bản danh sách trùng của cùng `X-Batch-Id`.

  ```json
  {"files":[
    {"name":"fastcast_2026-11-10_11-01-25.mp4","dir":"Ghi màn hình","length":5138022},
    {"name":"fastcast_2026-11-09_10-48-24.mp4","dir":"","length":1153433,"skip":true}
  ]}
  ```
  - `name`, `dir`: chuỗi thô (không URL-encode) — cùng giá trị PC sẽ gửi ở `X-File-Name` / `X-File-Dir` của tệp đó.
  - `length`: byte, > 0. `skip: true` — PC sẽ **không** gửi tệp này (đã có trên điện thoại, kiểm bằng `list`); điện
    thoại hiện "Đã có sẵn", không tính vào số tệp / cỡ cần nhận.
  - Thứ tự mảng = `X-Batch-Index`.
- Lỗi: thân không phải JSON hợp lệ / sai kiểu / `X-Batch-*` sai định dạng / index ngoài danh sách đã nhận → `400`;
  thân > 1 MiB → `413`. `401` / `503` / `410` như §6.5 (kiểm token trước, rồi cổng xác nhận).
- Điện thoại mất danh sách (server khởi động lại) mà PC đã thôi gửi thân: `POST` vẫn chạy, tệp hiện như không có lô.
- Tệp trong danh sách mà tới khi phiên kết thúc (§6.5, rảnh 10 s) PC không gửi → điện thoại hiện "Không gửi".
- Huỷ một tệp giữa lô: PC `DELETE` upload (nếu đã tạo) — điện thoại hiện lỗi cho tệp đó; tệp chưa tạo thì thôi không gửi.

### 6.11 Duyệt bộ nhớ điện thoại — gửi vào đúng thư mục có thật

Chỉ khi `info.features` có `browse` (W-7). Mục đích: PC dựng lại **cây thư mục thật** của bộ nhớ trong điện thoại
(`Alarms`, `DCIM`, `Download`, `Movies`…) như màn quản lý tệp, để người dùng chọn đúng chỗ đẩy tệp vào.

- **Bật phía điện thoại**: công tắc "Cho máy tính duyệt bộ nhớ" ở màn Sync WiFi; bật thì xin quyền đọc / ghi mọi tệp
  (Android 11+: `MANAGE_EXTERNAL_STORAGE`, màn "Truy cập mọi tệp"; Android 10-: `READ/WRITE_EXTERNAL_STORAGE`).
  Người dùng không bật hoặc không cấp quyền ⇒ **không** khai `browse`, mọi thứ như §6.4, §6.9. Quyền bị thu hồi lúc
  server chạy ⇒ thôi khai `browse` ngay (`info` lần sau), route dưới trả `403`.
- **Gốc đổi khi có `browse`**: "gốc nơi lưu" của §6.4, §6.5, §6.9 = **gốc bộ nhớ trong dùng chung**
  (`/storage/emulated/0`, cái người dùng thấy là "Bộ nhớ điện thoại"). Mọi `dir` — `X-File-Dir`, `dir` trong `list`,
  thân `201` — tương đối so với gốc đó (vd `"Movies/VideoPlayer"`, `"Download/Phim"`). Tệp của thư viện nằm ngoài bộ
  nhớ dùng chung (bộ nhớ riêng của app, thẻ nhớ) ⇒ `dir = null`. Không có `X-File-Dir` ⇒ thư mục lưu mặc định của app
  (giữ như cũ, `dir` trong phản hồi cho PC biết nó ở đâu).
- **iOS (W-12)**: không có bộ nhớ dùng chung ⇒ gốc của mọi `dir` = **thư mục `Documents` của chính app** (sandbox),
  cùng route, cùng mã lỗi §6.11–§6.14, không cần quyền hệ thống. Công tắc "Cho máy tính duyệt bộ nhớ" vẫn có; bật ⇒
  khai `browse` + `edit` + `copy` + `fetch` ngay (không có hộp xin quyền). App khai `UIFileSharingEnabled` +
  `LSSupportsOpeningDocumentsInPlace` để cây này hiện trong app Tệp ("Trên iPhone" › tên app) — người dùng thấy cùng
  một cây ở Tệp và ở Ferry. Vùng cấm thay `Android/` bằng thư mục hệ thống quản lý: `Inbox` (và mục bên trong) — chỉ
  đọc, không tạo / đổi tên / xoá / dời vào; mục ẩn W-11 được phép như Android. Tệp nhận qua Ferry nằm thẳng trong cây
  này (`X-File-Dir` tương đối so với `Documents`), không còn "thư viện riêng" tách khỏi cây.
- **Tệp nhận qua Ferry vào thư viện**: mọi tệp nhận được (ở bất kỳ thư mục nào) có trong `list` với `dir` thật, để
  bước Checking (trùng `dir` + tên + cỡ) và "Tải về máy" vẫn chạy.
- **Liệt kê** — `GET /api/v1/dirs?path=<URL-encoded>`, Bearer. `path` như `X-File-Dir` (`/` phân cách, thiếu / rỗng
  = gốc), làm sạch như §6.9. `200`:
  ```json
  {"path":"DCIM",
   "dirs":[{"name":"Camera","modified":1762761600000,"count":412}],
   "files":[{"name":"note.txt","size":1200,"modified":1762761600000},
            {"name":"clip.mp4","size":7340032,"modified":1762761600000,"id":"…"}]}
  ```
  - Chỉ con **trực tiếp** của `path` (không đệ quy). `path` trong phản hồi là bản đã làm sạch.
  - `dirs[].count`: số mục trực tiếp bên trong (như "4 mục" của màn quản lý tệp); không đếm được ⇒ bỏ trường. PC dùng
    `count > 0` để vẽ nút mở rộng trên cây trước khi liệt kê thư mục đó.
  - `files[]`: mọi tệp (không chỉ video). `id` chỉ có khi tệp nằm trong thư viện (dùng được với `/api/v1/file/<id>`,
    "Tải về máy"); thiếu ⇒ PC chỉ hiện, không tải.
  - `modified`: mili giây Unix. Thứ tự không quan trọng (PC tự sắp).
  - **Mục ẩn** (tên bắt đầu bằng `.`) **vẫn liệt kê** (W-11, 12/11/2026) — PC tự nhận ra theo tên và vẽ nhạt hơn. Không
    liệt kê: `Android/data`, `Android/obb` (Android không cho đọc). Thư mục `Android` vẫn liệt kê.
  - Lỗi: `400` `path` sai (`..`, quá 8 cấp / 255 ký tự) · `404` không có thư mục đó · `403` chưa / hết quyền.
- **Ghi**: `POST /api/v1/uploads` với `X-File-Dir` trỏ vào `Android` hoặc con của nó, hoặc thư mục điện thoại không
  ghi được ⇒ `403` (PC: Failed, không thử lại). Thư mục chưa có ⇒ tạo khi commit như §6.9.
- PC đọc lại `info` (kèm Bearer) mỗi lần mở / làm mới trình duyệt điện thoại và khi `dirs` trả `403` ⇒ bật / tắt công
  tắc hay cấp / thu hồi quyền lúc đã Online có hiệu lực ở lần mở kế, không cần nối lại.
- PC: có `browse` ⇒ trình duyệt điện thoại (§4) dựng từ `dirs` (mở thư mục nào liệt kê thư mục đó, nhớ các lần đã
  đọc), "Thư mục mới" vẫn là thư mục ảo tới khi có tệp; không `browse` ⇒ dựng từ `list` như cũ. Thư mục đích nhớ theo
  từng chế độ (đổi chế độ ⇒ về gốc), vì cùng một chuỗi `dir` mang nghĩa khác nhau.

### 6.12 Sửa bộ nhớ điện thoại — thư mục mới, đổi tên, xoá

Chỉ khi `info.features` có **`edit`** (W-8), và `edit` chỉ được khai khi đang có `browse` (cùng công tắc + quyền của
§6.11; mất quyền ⇒ thôi khai cả hai). Mọi đường tương đối so với gốc bộ nhớ dùng chung như §6.11.

- **Chung**: Bearer. `path` làm sạch như `X-File-Dir` (§6.9: `/` hoặc `\` phân cách, ký tự cấm → `_`, bỏ đoạn rỗng và
  `.`). Lỗi chung: `400` `..` / quá 8 cấp / quá 255 ký tự / thân JSON sai · `403` không có `edit` (công tắc tắt, mất
  quyền), hoặc chạm vùng cấm: **gốc** (`path` rỗng), `Android` và mọi thứ bên trong (mục ẩn — đoạn bắt đầu bằng `.` —
  **được phép** từ W-11) ·
  `404` không có mục đó · `409` đã có mục cùng tên (so không phân biệt hoa thường, như hệ tệp của Android).
  Thân request `Content-Type: application/json`, ≤ 4 KB. Thư viện (`list`) đi theo ngay sau khi trả lời: tệp bị xoá
  mất khỏi `list`, tệp đổi tên / nằm trong thư mục đổi tên có `name` / `dir` mới (`id` được phép đổi).
- **Thư mục mới** — `POST /api/v1/dirs` `{"path":"Download/Phim"}` ⇒ `201` `{"path":"Download/Phim"}` (bản đã làm
  sạch). Tạo luôn thư mục cha còn thiếu. `409` nếu đã có mục (tệp hoặc thư mục) ở đúng đường đó.
- **Đổi tên** — `POST /api/v1/rename` `{"path":"Download/a.mp4","name":"b.mp4"}` ⇒ `200` `{"path":"Download/b.mp4"}`.
  Tệp hay thư mục đều được; chỉ đổi tên trong cùng thư mục (không dời). `name` là một đoạn tên: làm sạch như trên;
  rỗng / `.` / `..` / quá 255 byte UTF-8 ⇒ `400` (tên bắt đầu bằng `.` hợp lệ — tạo / đổi thành mục ẩn). Trùng tên cũ ⇒ `200` không làm gì; chỉ khác hoa
  thường ⇒ đổi (không `409`).
- **Xoá** — `DELETE /api/v1/entries?path=<URL-encoded>` ⇒ `204`. Thư mục xoá cả cây con. Không có thùng rác, không
  hoàn tác — PC phải hỏi người dùng trước. Một request một mục; chọn nhiều thì PC gửi lần lượt.
- Đang nhận upload vào đúng tệp / thư mục đó ⇒ `409` (PC thử lại sau). Điện thoại không tự dọn upload dở vì xoá.
- PC: `409` ⇒ "Đã có mục tên này"; `404` ⇒ đọc lại thư mục cha; `403` ⇒ "Điện thoại không cho sửa ở đây". Xong mọi
  việc ⇒ đọc lại (`GET /dirs`) thư mục cha của mục vừa sửa.

### 6.13 Sao chép / dời trên điện thoại — Cắt · Sao chép · Dán

Chỉ khi `info.features` có **`copy`** (W-9), và `copy` chỉ được khai khi đang có `edit` (§6.12). Như Cắt / Sao chép / Dán
của Explorer: PC giữ "bảng nháp" (đường các mục đã chọn), điện thoại chỉ làm từng mục khi PC dán. Chung với §6.12: Bearer,
`path` / `dir` làm sạch như `X-File-Dir`, thân JSON ≤ 4 KB, `400` / `403` / `404` như §6.12 (vùng cấm áp cho cả `path`
lẫn `dir`, trừ `dir` rỗng = gốc là đích hợp lệ), mỗi request một mục — chọn nhiều thì PC gửi lần lượt.

- **Sao chép** — `POST /api/v1/copy` `{"path":"Download/a.mp4","dir":"Movies"}` ⇒ `201` `{"path":"Movies/a.mp4"}`.
  Tệp hay thư mục (chép cả cây con). Đích đã có mục cùng tên (không phân biệt hoa thường) ⇒ điện thoại **tự đặt tên mới**
  `a (2).mp4`, `a (3).mp4`… (thư mục: `Phim (2)`) rồi trả đường thật — không `409`; chép vào chính thư mục đang chứa nó
  cũng ra bản `(2)`. Chép thư mục vào chính nó / cây con của nó ⇒ `400`. Thiếu chỗ ⇒ `507` (dở dang thì dọn bản chép dở).
- **Dời (Cắt → Dán)** — `POST /api/v1/move` `{"path":"Download/a.mp4","dir":"Movies"}` ⇒ `200` `{"path":"Movies/a.mp4"}`.
  Trùng tên ở đích ⇒ tự đặt tên mới như trên. `dir` = thư mục đang chứa ⇒ `200` không làm gì. Dời thư mục vào chính nó /
  cây con ⇒ `400`.
- Đang nhận upload vào mục đó ⇒ `409` (PC thử lại sau). Thư viện (`list`) đi theo như §6.12.
- PC: Cắt / Sao chép không gọi mạng; Dán bật khi bảng nháp có mục và điện thoại có `copy`. Dán xong ⇒ đọc lại thư mục
  đích (và thư mục nguồn khi dời); dời xong thì bảng nháp rỗng, sao chép thì giữ để dán tiếp.

### 6.14 Tải theo đường dẫn — Cắt · Sao chép sang máy tính

Chỉ khi `info.features` có **`fetch`** (W-10), và `fetch` chỉ được khai khi đang có `browse` (§6.11; cùng công tắc + quyền,
mất quyền ⇒ thôi khai). Mục đích: như Explorer — chọn tệp / thư mục trong trình duyệt điện thoại trên PC, Sao chép (hoặc
Cắt) rồi dán vào trình quản lý tệp của máy (Files, Explorer, Finder). Tệp ngoài thư viện không có `id` (§6.11) nên
`/api/v1/file/<id>` không dùng được; route dưới tải theo đường.

- **Tải** — `GET` / `HEAD /api/v1/fetch?path=<URL-encoded>`, Bearer. `path` là một **tệp**, tương đối so với gốc bộ nhớ
  dùng chung, làm sạch như §6.12. Như §6.4: `Range: bytes=a-b` (một khoảng) / `bytes=a-`, `If-Range` với `ETag`, `206` /
  `416` (kèm `Content-Range: bytes */<cỡ>`), `Content-Length`, `Content-Disposition` có `filename*`, `Accept-Ranges:
  bytes`. **`ETag` bắt buộc** và đổi khi nội dung đổi (gợi ý: `"<size>-<modified>"`) — PC dùng nó để tải tiếp đúng tệp.
  `Content-Type` theo đuôi, không biết ⇒ `application/octet-stream`.
- Lỗi: `400` `path` sai (`..`, quá 8 cấp / 255 ký tự, rỗng) · `403` không có `fetch` / mất quyền, hoặc
  `Android/data`, `Android/obb` (như §6.11 — đọc được `Android/` thì tải được) · `404` không có tệp đó, hoặc
  `path` là thư mục. Thư mục không có route riêng: PC tự liệt kê cây bằng `GET /dirs` (§6.11) rồi tải từng tệp.
- **Xoá thư mục chỉ khi rỗng** — `DELETE /api/v1/entries?path=<URL-encoded>&ifEmpty=1` (cần `edit`, §6.12): như xoá
  thường nhưng thư mục còn mục bất kỳ (**kể cả mục** `dirs` không trả) ⇒ `409`, không xoá gì. Với tệp, `ifEmpty`
  không có tác dụng. Điện thoại khai `fetch` + `edit` thì phải hiểu tham số này.
- **PC — Sao chép sang máy**: tải mọi tệp đã chọn (thư mục: cả cây con theo `dirs`) vào một thư mục tạm riêng của app
  trên PC, giữ nguyên cây; đứt mạng thì tải tiếp bằng `Range` + `If-Range`, không đọc cả tệp vào RAM. Tải đủ mới đặt
  danh sách tệp tạm lên clipboard của hệ thống (Linux `text/uri-list` + `x-special/gnome-copied-files`, Windows
  `CF_HDROP` + `Preferred DropEffect`, macOS file URL) ⇒ người dùng dán ở trình quản lý tệp. Thư mục tạm dọn khi
  Sao chép / Cắt lần sau, khi người dùng bỏ, và sau 24 giờ.
- **PC — Cắt sang máy** (cần thêm `edit`): như trên, clipboard đánh dấu "dời" (`cut` / `DROPEFFECT_MOVE`). Chỉ xoá
  trên điện thoại khi **biết chắc đã dán**: trình quản lý tệp dời mục tạm đi (mục tạm cấp đầu biến khỏi thư mục tạm,
  còn thư mục tạm thì còn). Khi đó, với từng tệp đã tải: `GET /dirs` của thư mục cha, `size` + `modified` vẫn như lúc tải
  ⇒ `DELETE` tệp đó; khác (điện thoại đã sửa tệp) ⇒ giữ. Thư mục: xoá từ dưới lên bằng `ifEmpty=1` ⇒ thư mục còn mục
  không tải (mục ẩn, tệp mới) được giữ. Không dán (bỏ, hết 24 giờ, Sao chép / Cắt khác) ⇒ không xoá gì. macOS Finder
  không có Cắt cho tệp: Cắt vẫn đặt file URL, dời bằng ⌥⌘V thì vẫn nhận ra như trên.

## 7. Kiểm thử

- **Không cần điện thoại thật**: Android emulator + `adb forward tcp:18080 tcp:8080` → nhập tay `127.0.0.1:18080`
  (mDNS không qua được `adb forward`; để kiểm dò thì dùng điện thoại thật cùng WiFi).
- Bật server trên emulator: mở app → icon WiFi ở thanh điều hướng đáy → Bật “Cho phép nhận” (hoặc `adb shell am start -n
  com.xmobile.videoplayer/.sync.ui.SyncActivity` với bản debug). PIN hiện trên màn hình.
- `curl` mẫu:
  ```bash
  curl -s http://127.0.0.1:18080/api/v1/info
  curl -s -X POST -H 'X-Client-Id: 0e5e6d0c-test' -H 'X-Client-Name: My%20PC' --data '123456' http://127.0.0.1:18080/api/v1/pair
  curl -s -i -X POST -H "Authorization: Bearer $T" -H 'X-File-Name: a.mp4' -H 'Upload-Length: 7340032' http://127.0.0.1:18080/api/v1/uploads
  curl -s -i -X PATCH -H "Authorization: Bearer $T" -H 'Upload-Offset: 0' --data-binary @part0 http://127.0.0.1:18080/api/v1/uploads/$U
  ```
- Lõi PC nên có test với một server giả trong tiến trình (cùng hợp đồng §6) cho các ca: đứt giữa khúc, `409`, `404`
  phiên mất, `507`, `401` sau khi bị quên, IP đổi giữa chừng.

## 8. Ngoài phạm vi v1 (đừng làm trước)

Đồng bộ thư mục hai chiều · kéo thả để dời / chép giữa thư mục trên điện thoại (dùng Cắt / Sao chép / Dán §6.13) · mã hoá TLS / ghép bằng QR · đánh thức điện thoại từ xa
(điện thoại phải tự bật Sync WiFi) · nhiều điện thoại gửi song song cùng lúc (cho phép chọn, nhưng hàng đợi mỗi máy chạy
tuần tự) · duyệt ngoài sandbox của app trên iOS (iOS không có bộ nhớ dùng chung — W-12).
