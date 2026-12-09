//! Sổ của một cặp đồng bộ (W-14): mỗi tệp Ferry đã xếp gửi lần trước (cỡ + mtime trên máy lúc đó) và mọi thư mục con
//! khi đó. Nhờ sổ: tệp sửa mà cỡ không đổi (thêm lời vào thẻ ID3 còn chỗ đệm) vẫn nhận ra qua mtime; tệp xoá trên máy chỉ
//! bị xoá trên điện thoại khi chính Ferry đã gửi nó. `<data_dir>/sync/<id>.json`; mất / hỏng ⇒ sổ rỗng (lần sau chỉ
//! gửi thiếu + thay tệp khác cỡ, không xoá gì).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::queue::UnixMs;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Synced {
    pub size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mtime: Option<UnixMs>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Manifest {
    /// Khoá = [`super::key`] của đường tương đối.
    pub files: BTreeMap<String, Synced>,
    pub dirs: BTreeSet<String>,
}

impl Manifest {
    pub fn load(path: &Path) -> Manifest {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
                log::warn!("sync: {} is damaged ({e}), starting over", path.display());
                Manifest::default()
            }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Manifest::default(),
            Err(e) => {
                log::warn!("sync: read {}: {e}", path.display());
                Manifest::default()
            }
        }
    }

    /// Ghi nguyên tử (tệp tạm cùng thư mục ⇒ đổi tên đè).
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let dir = path.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(dir)?;
        let tmp = path.with_extension("json.tmp");
        {
            let mut f = fs::File::create(&tmp)?;
            f.write_all(&serde_json::to_vec(self).map_err(io::Error::other)?)?;
            f.sync_all()?;
        }
        fs::rename(&tmp, path).inspect_err(|_| {
            let _ = fs::remove_file(&tmp);
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_damage() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("sync").join("x.json");
        assert_eq!(Manifest::load(&path), Manifest::default());
        let mut m = Manifest::default();
        m.files.insert("a/b.mp3".into(), Synced { size: 3, mtime: Some(9) });
        m.dirs.insert("a".into());
        m.save(&path).unwrap();
        assert_eq!(Manifest::load(&path), m);
        fs::write(&path, b"{not json").unwrap();
        assert_eq!(Manifest::load(&path), Manifest::default());
    }
}
