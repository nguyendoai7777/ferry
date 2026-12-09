# ferry-gd2_03 — Đồng bộ thư mục máy → điện thoại

| Thuộc tính | Giá trị |
|---|---|
| Trạng thái | ✅ 09/12/2026 (build + clippy + test xanh, test đầu-cuối với điện thoại giả; điện thoại thật chờ chủ dự án — mục 8) |
| Repo | ferry |
| Model | opus (nghiệp vụ so khác biệt + xoá an toàn) |
| Cỡ | L |
| Phụ thuộc | gd2_02 |
| Quyết định áp dụng | D-9, D-13, D-16, D-31, W-1, W-14 |
| File đụng tới | MỚI `crates/core/src/sync/{mod,scan,diff,manifest}.rs`, `crates/core/src/ipc/{sync,update}.rs`, `crates/daemon/src/engine/{sync,queue_add}.rs`, `crates/ui/src/views/sync_page.rs`, `crates/ui/src/views/main_window/{nav,sync}.rs`, `crates/ui/src/views/phone_browser/dest_bar.rs`; sửa `config.rs`, `ipc.rs`, `view.rs`, `engine.rs`, `ipc_server.rs`, `main.rs`, `model.rs`, `side_nav.rs`, `main_window.rs`, `phone_browser/mod.rs`, `assets.rs`, `i18n/*.toml` |

## 1. Làm gì

Chủ dự án 09/12/2026: tính năng "Sync folder" — chọn thư mục trên máy, chọn chỗ trên điện thoại, nút Đồng bộ; mỗi lần bấm
quét lại khác biệt tệp / thư mục và đồng bộ sang điện thoại (tệp nhạc thêm lời ⇒ điện thoại nhận bản mới). Luật: W-14.

## 2. Không làm

Tự đồng bộ khi thư mục đổi (theo dõi tệp), đồng bộ hai chiều, đổi PROTOCOL. Xoá tệp người dùng tự để trên điện thoại.

## 3. Cách làm

- `ferry-core::sync`: `scan_local` (BFS, bỏ tệp rỗng / rác hệ thống / symlink thư mục, sâu ≤ 8, ≤ 50 000 mục),
  `scan_remote` (`GET /dirs` từng tầng), `manifest` (sổ cỡ + mtime đã gửi, ghi nguyên tử), `diff::plan` (gửi / thay /
  xoá / tạo thư mục rỗng), `next_manifest`.
- Daemon `engine/sync.rs`: `SyncOp::{Add, Remove, Run}`; lượt chạy ở task nền: quét ⇒ so ⇒ xoá bản cũ + mục đã xoá, tạo
  thư mục ⇒ thêm lô vào hàng đợi (nhãn = tên thư mục) ⇒ ghi sổ; kết quả vào `Snapshot::syncs`.
- UI: mục cột trái "Đồng bộ thư mục", trang `SyncPage` (thẻ cặp: đường máy, điện thoại + đường, trạng thái lần cuối,
  nút Đồng bộ / Bỏ); "Thêm thư mục" = hộp chọn thư mục OS ⇒ trình duyệt điện thoại chế độ chọn đích `sync: true`.

## 8. Case test

- C1 (tự động, `engine::tests::sync_folder_mirrors_changes`): lần đầu gửi 2 tệp, giữ tệp người dùng trên điện thoại;
  thêm trùng ⇒ `Exists`; sửa tệp cùng cỡ + xoá tệp ⇒ thay 1, xoá 1, tệp người dùng còn.
- C2 (tự động, `sync::diff` / `scan` / `manifest`): luật so, xoá chỉ mục của mình, nhận tệp đã có cùng cỡ lần đầu.
- C3 `[owner-qa]`: Đồng bộ thư mục → Thêm thư mục → chọn thư mục nhạc → chọn `Music` trên điện thoại → Đồng bộ vào đây ⇒
  hàng đợi gửi cả thư mục, thẻ hiện "Gửi N tệp".
- C4 `[owner-qa]`: thêm lời cho một bài trên máy, bấm Đồng bộ ⇒ điện thoại có bản có lời (không thêm `bài (1).mp3`).
- C5 `[owner-qa]`: xoá một bài trên máy, Đồng bộ ⇒ bài đó mất trên điện thoại; tệp tự chép vào thư mục đó không mất.
- C6 `[owner-qa]`: tắt "Cho máy tính duyệt bộ nhớ" trên điện thoại ⇒ Đồng bộ báo cần bật.

## 9. Ghi chép

- Thay tệp không có route riêng ⇒ `DELETE /entries` bản cũ rồi gửi lại (§6.9 tự đổi tên khi trùng nên không thể ghi đè).
  Lỗi mạng giữa chừng ⇒ dừng lượt, sổ giữ mục cũ ⇒ lần sau làm lại.
- Lần đầu chưa có sổ: tệp trên điện thoại cùng tên + cùng cỡ coi là đã đồng bộ (không gửi lại cả thư viện đã chép tay).
- Tệp gửi thất bại không vào sổ ⇒ lần sau gửi lại.
- D-31: tách `ipc/update.rs`, `engine/queue_add.rs`, `main_window/nav.rs`, `phone_browser/dest_bar.rs`; mốc hạ theo.
