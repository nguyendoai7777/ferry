# ferry-gd2_02 — Thả tệp vào đâu trong cửa sổ cũng về trang Gửi tệp

| Thuộc tính | Giá trị |
|---|---|
| Trạng thái | ✅ 09/12/2026 (build + clippy + test xanh; kéo thả thật chờ chủ dự án thử — mục 8) |
| Repo | ferry |
| Model | sonnet (UI, không nghiệp vụ) — session điều phối làm luôn |
| Cỡ | S — ~15 dòng |
| Phụ thuộc | gd1_08 |
| Quyết định áp dụng | D-9, D-31, W-4 |
| File đụng tới | `crates/ui/src/views/main_window.rs`, MỚI `crates/ui/src/views/main_window/route.rs` |

## 1. Làm gì

Chủ dự án 08/12/2026: "kéo dir / file vào app (không cần biết đang ở màn nào) là tự nhảy về màn Send files". Thả tệp /
thư mục ở bất kỳ trang nào (Danh sách thiết bị, Cài đặt, Thêm điện thoại, bước chọn nơi gửi) ⇒ về trang Gửi tệp, mục thả
vào khay chờ như thả vào vùng thả.

## 2. Không làm

Trang thư viện điện thoại giữ cách cũ: thả vào đó là gửi thẳng vào thư mục đang mở (PROTOCOL 4.6) — cụ thể hơn, đã có.

## 8. Case test

- C1 `[owner-qa]`: mở Cài đặt, kéo một thư mục từ Explorer thả vào cửa sổ ⇒ trang Gửi tệp, khay chờ có thư mục đó.
- C2 `[owner-qa]`: đang ở bước chọn nơi gửi, thả thêm tệp ⇒ về trang Gửi, khay có cả tệp cũ lẫn mới.
- C3 `[owner-qa]`: trang thư viện điện thoại, thả tệp ⇒ vẫn gửi vào thư mục đang mở (không đổi trang).

## 9. Ghi chép

- `on_drop` gắn ở khung gốc của cửa sổ (`MainWindow::drop_anywhere`); GPUI phát sự kiện thả ở pha bubble và phần tử
  trong cùng lấy `active_drag` trước ⇒ vùng thả của trang Gửi và trang thư viện vẫn tự xử lý, khung gốc chỉ nhận phần
  còn lại. Bỏ `on_drop` trùng ở khung trang Gửi.
- D-31: `main_window.rs` đang ở đúng mốc ⇒ tách `Route`, `plan_restore`, `window_state` (+ test) sang
  `main_window/route.rs`; mốc hạ 993 ⇒ 936.
