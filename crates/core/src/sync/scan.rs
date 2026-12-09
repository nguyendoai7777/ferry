//! Liệt kê hai cây của một cặp đồng bộ (W-14): thư mục trên máy (chỉ metadata) và thư mục gốc trên điện thoại (`GET
//! /dirs` từng cấp, §6.11). Đường tương đối dùng `/`, mỗi đoạn đã làm sạch như điện thoại ([`super::phone_segment`]).

use std::collections::VecDeque;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::{join, phone_segment};
use crate::client::{ClientError, PhoneClient};
use crate::queue::UnixMs;

/// Điện thoại nhận tối đa 8 cấp `dir` (§6.9).
pub const PHONE_MAX_DEPTH: usize = 8;
/// Trần số mục của một cây (máy hoặc điện thoại) — chặn chọn nhầm cả ổ đĩa.
pub const MAX_ENTRIES: usize = 50_000;
/// Tệp rác của trình quản lý tệp, không gửi (so không phân biệt hoa thường).
const JUNK: [&str; 3] = [".ds_store", "thumbs.db", "desktop.ini"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalFile {
    /// Đường tương đối (đã làm sạch), vd `Album/01 Bài.mp3`.
    pub rel: String,
    pub path: PathBuf,
    pub size: u64,
    pub mtime: Option<UnixMs>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalTree {
    pub files: Vec<LocalFile>,
    /// Mọi thư mục con (tương đối, cha trước con).
    pub dirs: Vec<String>,
    /// Không gửi được: không đọc được, tệp rỗng (`Upload-Length` > 0, §6.5), quá sâu so với trần 8 cấp.
    pub skipped: usize,
}

#[derive(Debug)]
pub enum ScanError {
    /// Thư mục gốc trên máy không còn / không đọc được.
    Local(io::Error),
    /// Cây quá [`MAX_ENTRIES`] mục.
    TooMany,
    Client(ClientError),
}

impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScanError::Local(e) => write!(f, "local folder: {e}"),
            ScanError::TooMany => write!(f, "more than {MAX_ENTRIES} entries"),
            ScanError::Client(e) => write!(f, "phone: {e}"),
        }
    }
}

/// Cây trên máy. `max_dir_depth`: số cấp thư mục con còn được phép (8 trừ số đoạn của gốc trên điện thoại); tệp sâu
/// hơn bị bỏ (đếm vào `skipped`). Không theo symlink thư mục.
pub fn scan_local(root: &Path, max_dir_depth: usize) -> Result<LocalTree, ScanError> {
    let meta = fs::metadata(root).map_err(ScanError::Local)?;
    if !meta.is_dir() {
        return Err(ScanError::Local(io::Error::new(io::ErrorKind::NotADirectory, "not a folder")));
    }
    let mut tree = LocalTree::default();
    let mut queue = VecDeque::from([(root.to_path_buf(), String::new(), 0usize)]);
    while let Some((dir, rel, depth)) = queue.pop_front() {
        let Ok(entries) = fs::read_dir(&dir) else {
            log::warn!("sync: cannot read {}", dir.display());
            tree.skipped += 1;
            continue;
        };
        for entry in entries.flatten() {
            let Some(name) = entry.file_name().to_str().map(phone_segment).filter(|n| !n.is_empty()) else {
                tree.skipped += 1;
                continue;
            };
            let path = entry.path();
            let Ok(link) = fs::symlink_metadata(&path) else {
                tree.skipped += 1;
                continue;
            };
            let child = join(&rel, &name);
            if link.is_dir() {
                if depth + 1 > max_dir_depth {
                    tree.skipped += 1;
                    continue;
                }
                tree.dirs.push(child.clone());
                queue.push_back((path, child, depth + 1));
            } else if !link.file_type().is_symlink() || fs::metadata(&path).is_ok_and(|m| m.is_file()) {
                if JUNK.contains(&name.to_lowercase().as_str()) {
                    continue;
                }
                match fs::metadata(&path) {
                    Ok(m) if m.is_file() && m.len() > 0 => tree.files.push(LocalFile {
                        rel: child,
                        path,
                        size: m.len(),
                        mtime: m.modified().ok().and_then(to_unix_ms),
                    }),
                    _ => tree.skipped += 1,
                }
            }
            if tree.files.len() + tree.dirs.len() > MAX_ENTRIES {
                return Err(ScanError::TooMany);
            }
        }
    }
    Ok(tree)
}

fn to_unix_ms(t: std::time::SystemTime) -> Option<UnixMs> {
    let d = t.duration_since(std::time::UNIX_EPOCH).ok()?;
    UnixMs::try_from(d.as_millis()).ok()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteFile {
    pub rel: String,
    pub size: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoteTree {
    pub files: Vec<RemoteFile>,
    pub dirs: Vec<String>,
}

/// Đọc một thư mục trên điện thoại: thử lại một lần khi vấp mạng / quá giờ ngắn để khỏi hỏng cả lượt quét.
async fn fetch_remote_dir(client: &PhoneClient, path: &str) -> Result<crate::protocol::DirListing, ClientError> {
    match client.dirs(path).await {
        Err(ClientError::Network(_)) => {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            client.dirs(path).await
        }
        other => other,
    }
}

/// Cây dưới `root` trên điện thoại (chiều rộng). Gốc chưa có (`404`, lần đồng bộ đầu) ⇒ cây rỗng.
pub async fn scan_remote(client: &PhoneClient, root: &str) -> Result<RemoteTree, ScanError> {
    let mut tree = RemoteTree::default();
    let mut queue = VecDeque::from([String::new()]);
    while let Some(rel) = queue.pop_front() {
        let listing = match fetch_remote_dir(client, &join(root, &rel)).await {
            Ok(l) => l,
            Err(ClientError::NotFound) if rel.is_empty() => return Ok(tree),
            // Thư mục vừa bị xoá giữa lúc liệt kê: coi như không có.
            Err(ClientError::NotFound) => continue,
            Err(e) => return Err(ScanError::Client(e)),
        };
        for d in &listing.dirs {
            let child = join(&rel, &d.name);
            tree.dirs.push(child.clone());
            queue.push_back(child);
        }
        tree.files.extend(listing.files.iter().map(|f| RemoteFile { rel: join(&rel, &f.name), size: f.size }));
        if tree.files.len() + tree.dirs.len() > MAX_ENTRIES {
            return Err(ScanError::TooMany);
        }
    }
    Ok(tree)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_tree_skips_empty_junk_and_too_deep() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("a/b/c")).unwrap();
        fs::create_dir_all(root.join("empty")).unwrap();
        fs::write(root.join("top.mp3"), b"xx").unwrap();
        fs::write(root.join("a/one.mp3"), b"x").unwrap();
        fs::write(root.join("a/b/c/deep.mp3"), b"x").unwrap();
        fs::write(root.join("zero.txt"), b"").unwrap();
        fs::write(root.join("Thumbs.db"), b"x").unwrap();

        let tree = scan_local(root, 2).unwrap();
        let mut files: Vec<_> = tree.files.iter().map(|f| f.rel.as_str()).collect();
        files.sort();
        assert_eq!(files, ["a/one.mp3", "top.mp3"]);
        let mut dirs = tree.dirs.clone();
        dirs.sort();
        assert_eq!(dirs, ["a", "a/b", "empty"]);
        // `c` quá sâu + tệp rỗng.
        assert_eq!(tree.skipped, 2);
        assert!(tree.files.iter().all(|f| f.mtime.is_some()));
    }

    #[test]
    fn missing_root_is_an_error() {
        assert!(matches!(scan_local(Path::new("/definitely/not/here"), 8), Err(ScanError::Local(_))));
    }
}
