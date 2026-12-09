//! Đồng bộ thư mục (W-14, ferry-gd2_03): lệnh của cửa sổ + trạng thái trong ảnh chụp. Cặp thư mục lưu ở
//! `config.json` (`crate::sync::SyncFolder`); kết quả lần chạy gần nhất chỉ trong RAM của daemon.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::CommandError;
use crate::device::DeviceId;
use crate::queue::{BatchId, UnixMs};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum SyncOp {
    /// Thêm cặp: thư mục máy `local` ⇒ `<destDir>/<tên thư mục>` trên điện thoại `device`, rồi đồng bộ ngay. Trả
    /// `Done`; `InvalidInput` (không phải thư mục / đích có `..`), `Exists` (đã có cặp này).
    Add { device: DeviceId, local: PathBuf, dest_dir: String },
    /// Bỏ cặp (không xoá gì trên máy lẫn điện thoại). Trả `Done`; không có ⇒ `Missing`.
    Remove { id: String },
    /// Nút "Đồng bộ": quét khác biệt, xoá / tạo trên điện thoại, xếp tệp cần gửi vào hàng đợi. Trả `Done` khi đã bắt
    /// đầu (kết quả qua [`SyncView::state`]); `Offline`, `Forbidden` (điện thoại thiếu `browse` / `edit`), `Missing`.
    Run { id: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncView {
    pub id: String,
    pub device: DeviceId,
    pub local: PathBuf,
    /// Thư mục gốc trên điện thoại (đã gồm tên thư mục máy).
    pub remote: String,
    pub last_sync: Option<UnixMs>,
    pub state: SyncState,
    /// Lô hàng đợi của lượt đồng bộ gần nhất (nếu có gửi tệp) — UI đọc tiến trình tệp / % từ `Snapshot`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch: Option<BatchId>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum SyncState {
    /// Chưa chạy trong phiên daemon này.
    #[default]
    Idle,
    /// Đang so hai cây / xoá trên điện thoại.
    Scanning,
    /// Xong lượt quét: `queued` tệp vào hàng gửi (gồm `replaced` bản thay), `removed` mục xoá trên điện thoại,
    /// `unchanged` giữ nguyên, `skipped` tệp không gửi được (rỗng, quá sâu, không đọc được), `failed` lệnh xoá / tạo
    /// thư mục lỗi (lần sau thử lại).
    Done {
        queued: u64,
        replaced: u64,
        removed: u64,
        unchanged: u64,
        skipped: u64,
        failed: u64,
    },
    Failed {
        error: CommandError,
    },
}
