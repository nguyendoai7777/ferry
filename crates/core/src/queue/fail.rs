//! Lý do mục upload Failed (`PROTOCOL.md` 5) — tách khỏi `state` (D-31). Tên snake_case cũng là khoá i18n
//! `state.failed_<tên>` ([`FailReason::i18n_key`]).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailReason {
    /// `415`: app điện thoại không nhận loại tệp này (§6.6).
    Unsupported,
    /// `403`: điện thoại không cho ghi vào thư mục đích (vùng cấm, app thiếu quyền bộ nhớ — §6.11). Trước 08/12/2026 gộp
    /// nhầm vào [`FailReason::BadRequest`] ("tên thư mục không hợp lệ").
    Forbidden,
    /// `413`: khúc vượt `Upload-Length`.
    TooLarge,
    /// `400`: `X-File-Dir` / header sai (§6.9).
    BadRequest,
    /// Cỡ / mtime của tệp nguồn khác lúc thả vào.
    SourceChanged,
    /// Tệp nguồn không còn.
    SourceMissing,
    /// `410`: người dùng từ chối lô trên điện thoại (§6.5, §6.10) — cả lô dừng, không tự thử lại.
    Declined,
}

impl FailReason {
    /// `400` / `403` khi tạo upload. `403` ngoài route `pair` là không có quyền ghi (§6.11), không phải sai PIN.
    pub fn rejected_by(err: &crate::client::ClientError) -> FailReason {
        if matches!(err, crate::client::ClientError::WrongPin) { FailReason::Forbidden } else { FailReason::BadRequest }
    }

    /// Khoá chữ hiển thị `state.failed_<tên snake_case>` trong `i18n/*.toml`.
    pub fn i18n_key(self) -> String {
        let name = serde_json::to_value(self).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
        format!("state.failed_{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i18n_keys_follow_snake_case_names() {
        assert_eq!(FailReason::Forbidden.i18n_key(), "state.failed_forbidden");
        assert_eq!(FailReason::SourceMissing.i18n_key(), "state.failed_source_missing");
        let vi = include_str!("../../../../i18n/vi.toml");
        for r in [
            FailReason::Unsupported,
            FailReason::Forbidden,
            FailReason::TooLarge,
            FailReason::BadRequest,
            FailReason::SourceChanged,
            FailReason::SourceMissing,
            FailReason::Declined,
        ] {
            let key = r.i18n_key();
            let leaf = key.strip_prefix("state.").unwrap();
            assert!(vi.contains(&format!("\n{leaf} = ")), "{key}");
        }
    }
}
