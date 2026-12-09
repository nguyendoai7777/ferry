//! W-14: đồng bộ thư mục **một chiều** máy → điện thoại, chạy khi người dùng bấm "Đồng bộ" (không theo dõi đĩa).
//!
//! Một cặp ([`SyncFolder`], lưu ở `config.json` khoá `syncFolders`) = thư mục trên máy + thư mục gốc trên điện thoại
//! (`<nơi chọn>/<tên thư mục máy>`, như paste — §6.9). Mỗi lần đồng bộ: liệt kê cây máy ([`scan::scan_local`]) và cây
//! điện thoại (`GET /dirs`, [`scan::scan_remote`]), so với sổ lần trước ([`manifest::Manifest`]) ⇒ [`diff::plan`]:
//! tệp mới ⇒ gửi; tệp đã sửa trên máy (cỡ / mtime khác sổ, hoặc cỡ khác điện thoại) ⇒ xoá bản trên điện thoại rồi gửi
//! lại (điện thoại không ghi đè — trùng tên thì đổi `a (1)`, §6.9); tệp / thư mục đã xoá trên máy mà sổ ghi là Ferry gửi
//! ⇒ xoá trên điện thoại. Tệp chỉ có trên điện thoại (không do Ferry gửi) không bao giờ bị đụng. Chỉ dùng route sẵn có
//! (§6.11 `dirs`, §6.12 `DELETE /entries` + `POST /dirs`, §6.5 upload) ⇒ cần `features` `browse` + `edit`.

pub mod diff;
pub mod manifest;
pub mod scan;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::device::DeviceId;
use crate::queue::UnixMs;

/// Thư mục sổ đồng bộ trong `<data_dir>`: `<data_dir>/sync/<id>.json`.
pub const DIR_NAME: &str = "sync";

/// Một cặp thư mục đồng bộ (`config.json` → `syncFolders`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncFolder {
    /// UUID v4, tên tệp sổ.
    pub id: String,
    pub device: DeviceId,
    /// Thư mục trên máy.
    pub local: PathBuf,
    /// Thư mục gốc trên điện thoại (tương đối gốc bộ nhớ dùng chung, §6.11), đã gồm tên thư mục máy.
    pub remote: String,
    /// Lần đồng bộ xong gần nhất (đã xếp xong hàng gửi), mili giây Unix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_sync: Option<UnixMs>,
}

impl SyncFolder {
    /// Cặp mới: `dest_dir` = thư mục người dùng chọn trên điện thoại; gốc đồng bộ = `dest_dir/<tên thư mục máy>`.
    /// `None` khi `local` không có tên dùng được hoặc `dest_dir` có `..`.
    pub fn new(device: DeviceId, local: PathBuf, dest_dir: &str) -> Option<SyncFolder> {
        let name = local.file_name()?.to_str().map(phone_segment).filter(|n| !n.is_empty())?;
        let dest = crate::queue::batch::normalize_dir(dest_dir)?;
        let remote = if dest.is_empty() { name } else { format!("{dest}/{name}") };
        Some(SyncFolder { id: uuid::Uuid::new_v4().to_string(), device, local, remote, last_sync: None })
    }

    pub fn manifest_path(&self, sync_dir: &Path) -> PathBuf {
        sync_dir.join(format!("{}.json", self.id))
    }
}

/// Làm sạch một đoạn tên như điện thoại (§6.9, đang khai `browse` nên giữ `.` đầu): ký tự cấm + điều khiển ⇒ `_`, bỏ
/// khoảng trắng hai đầu. So hai cây bằng tên đã làm sạch để tệp tên lạ không bị gửi lại mãi.
pub fn phone_segment(name: &str) -> String {
    let cleaned: String =
        name.chars().map(|c| if c.is_control() || r#"\:*?"<>|"#.contains(c) { '_' } else { c }).collect();
    cleaned.trim().to_owned()
}

/// Khoá so sánh: hệ tệp điện thoại không phân biệt hoa thường (§6.12).
pub fn key(rel: &str) -> String {
    rel.to_lowercase()
}

/// Ghép đường điện thoại (`/`, gốc rỗng).
pub fn join(base: &str, name: &str) -> String {
    match (base.is_empty(), name.is_empty()) {
        (true, _) => name.to_owned(),
        (false, true) => base.to_owned(),
        (false, false) => format!("{base}/{name}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_pair_lands_under_the_chosen_dir() {
        let f = SyncFolder::new(DeviceId("p".into()), PathBuf::from("/home/a/Nhạc"), "Music/").unwrap();
        assert_eq!(f.remote, "Music/Nhạc");
        let f = SyncFolder::new(DeviceId("p".into()), PathBuf::from("/home/a/Nhạc"), "").unwrap();
        assert_eq!(f.remote, "Nhạc");
        assert!(SyncFolder::new(DeviceId("p".into()), PathBuf::from("/home/a/x"), "../up").is_none());
    }

    #[test]
    fn segments_are_cleaned_like_the_phone() {
        assert_eq!(phone_segment(" a:b?.mp3 "), "a_b_.mp3");
        assert_eq!(phone_segment(".hidden"), ".hidden");
    }
}
