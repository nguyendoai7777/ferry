//! Tự cập nhật (ferry-gd2_01): lệnh của cửa sổ + trạng thái trong ảnh chụp. Tách từ `ipc.rs` (D-31).

use serde::{Deserialize, Serialize};

/// Lệnh cập nhật của cửa sổ (ferry-gd2_01).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateOp {
    /// Hỏi server ngay (menu macOS "Check for Updates…", nút Kiểm tra ở Cài đặt).
    Check,
    /// Tải + cài bản đang có (nút Cập nhật, Cmd / Ctrl+D); bản major / không tự cài được ⇒ mở trang tải.
    Install,
}

/// Trạng thái tự cập nhật trong ảnh chụp (ferry-gd2_01). Daemon soát server, cửa sổ chỉ vẽ.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum UpdateView {
    #[default]
    Idle,
    Checking,
    UpToDate,
    /// Có bản mới. `opensPage`: bản major / bản không tự cài được (dev, `.deb`, `.zip`) ⇒ bấm mở trang tải.
    Available {
        version: String,
        opens_page: bool,
    },
    Downloading {
        version: String,
        percent: u8,
    },
    /// Đã tải + thay bản cài, app sắp thoát và bật lại.
    Installing {
        version: String,
    },
    /// Hỏi / tải / cài lỗi. `version` còn ⇒ bấm lại thử lại.
    Failed {
        version: Option<String>,
    },
}

impl UpdateView {
    /// Bản mới để vẽ nút Cập nhật (`None` ⇒ không có nút).
    pub fn version(&self) -> Option<&str> {
        match self {
            UpdateView::Available { version, .. }
            | UpdateView::Downloading { version, .. }
            | UpdateView::Installing { version }
            | UpdateView::Failed { version: Some(version) } => Some(version),
            _ => None,
        }
    }
}
