//! So hai cây + sổ ⇒ việc cần làm cho một lần đồng bộ (W-14). Hàm thuần, không I/O.
//!
//! Mỗi tệp trên máy (khoá = đường đã làm sạch, chữ thường):
//! - điện thoại chưa có ⇒ gửi;
//! - có, sổ ghi đúng cỡ + mtime hiện tại và điện thoại đúng cỡ đó ⇒ giữ nguyên;
//! - có, không có trong sổ (cặp mới, sổ mất) mà cỡ bằng nhau ⇒ coi là đã có (nhận vào sổ);
//! - còn lại (sửa trên máy, hoặc bản trên điện thoại khác cỡ) ⇒ xoá bản điện thoại rồi gửi lại.
//!
//! Mục chỉ có trên điện thoại: xoá khi sổ ghi Ferry đã gửi nó (tệp) / nó có trên máy lần trước (thư mục, và mọi thứ bên
//! trong cũng thuộc sổ); không thì để nguyên — đồng bộ không bao giờ xoá thứ người dùng tự đặt trên điện thoại.

use std::collections::{HashMap, HashSet};

use super::key;
use super::manifest::{Manifest, Synced};
use super::scan::{LocalTree, RemoteTree};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncPlan {
    /// Chỉ số trong `LocalTree::files` cần gửi (mới + thay), theo thứ tự cây.
    pub send: Vec<usize>,
    /// `(chỉ số tệp máy, đường trên điện thoại)`: bản cũ phải xoá trước khi gửi lại (điện thoại không ghi đè).
    pub replace: Vec<(usize, String)>,
    /// Đường trên điện thoại cần xoá (tệp, hoặc thư mục cả cây) vì đã xoá trên máy.
    pub remove: Vec<String>,
    /// Thư mục rỗng trên máy chưa có trên điện thoại (thư mục có tệp tự có khi gửi, §6.9).
    pub make_dirs: Vec<String>,
    pub unchanged: usize,
}

impl SyncPlan {
    pub fn is_empty(&self) -> bool {
        self.send.is_empty() && self.remove.is_empty() && self.make_dirs.is_empty()
    }
}

pub fn plan(local: &LocalTree, remote: &RemoteTree, manifest: &Manifest) -> SyncPlan {
    let remote_files: HashMap<String, &super::scan::RemoteFile> =
        remote.files.iter().map(|f| (key(&f.rel), f)).collect();
    let remote_dirs: HashSet<String> = remote.dirs.iter().map(|d| key(d)).collect();
    let local_files: HashSet<String> = local.files.iter().map(|f| key(&f.rel)).collect();
    let local_dirs: HashSet<String> = local.dirs.iter().map(|d| key(d)).collect();

    let mut out = SyncPlan::default();
    for (i, f) in local.files.iter().enumerate() {
        let k = key(&f.rel);
        let Some(r) = remote_files.get(&k) else {
            out.send.push(i);
            continue;
        };
        let same = match manifest.files.get(&k) {
            Some(m) => m.size == f.size && m.mtime == f.mtime && r.size == m.size,
            None => r.size == f.size,
        };
        if same {
            out.unchanged += 1;
        } else {
            out.send.push(i);
            out.replace.push((i, r.rel.clone()));
        }
    }

    out.remove = removals(remote, manifest, &local_files, &local_dirs);
    out.make_dirs = local
        .dirs
        .iter()
        .filter(|d| !remote_dirs.contains(&key(d)))
        .filter(|d| {
            let prefix = format!("{}/", key(d));
            !local.dirs.iter().any(|o| key(o).starts_with(&prefix))
                && !local_files.iter().any(|f| f.starts_with(&prefix))
        })
        .cloned()
        .collect();
    out
}

/// Mục trên điện thoại cần xoá: thư mục cao nhất mà cả cây thuộc sổ, rồi tệp lẻ thuộc sổ không nằm trong các thư mục đó.
fn removals(
    remote: &RemoteTree,
    manifest: &Manifest,
    local_files: &HashSet<String>,
    local_dirs: &HashSet<String>,
) -> Vec<String> {
    let owned_gone = |k: &String| !local_files.contains(k) && manifest.files.contains_key(k);
    let under = |k: &str, d: &str| k.len() > d.len() && k.starts_with(d) && k.as_bytes()[d.len()] == b'/';
    let mut dirs: Vec<&String> = remote
        .dirs
        .iter()
        .filter(|d| {
            let dk = key(d);
            !local_dirs.contains(&dk)
                && manifest.dirs.contains(&dk)
                && remote.files.iter().all(|f| {
                    let fk = key(&f.rel);
                    !under(&fk, &dk) || owned_gone(&fk)
                })
                && remote.dirs.iter().all(|o| {
                    let ok = key(o);
                    !under(&ok, &dk) || manifest.dirs.contains(&ok)
                })
        })
        .collect();
    dirs.sort_by_key(|d| d.matches('/').count());
    let mut top: Vec<String> = Vec::new();
    for d in dirs {
        let dk = key(d);
        if !top.iter().any(|t| under(&dk, &key(t))) {
            top.push(d.clone());
        }
    }
    let mut out = top.clone();
    for f in &remote.files {
        let fk = key(&f.rel);
        if owned_gone(&fk) && !top.iter().any(|t| under(&fk, &key(t))) {
            out.push(f.rel.clone());
        }
    }
    out
}

/// Sổ sau lần đồng bộ: mọi tệp trên máy (đã có hoặc vừa xếp gửi) trừ tệp `kept_old` — bản cũ trên điện thoại xoá không
/// được nên chưa gửi lại; tệp đó giữ dòng sổ cũ để lần sau thử lại.
pub fn next_manifest(local: &LocalTree, old: &Manifest, kept_old: &HashSet<usize>) -> Manifest {
    let mut m = Manifest::default();
    for (i, f) in local.files.iter().enumerate() {
        let k = key(&f.rel);
        if kept_old.contains(&i) {
            if let Some(s) = old.files.get(&k) {
                m.files.insert(k, *s);
            }
        } else {
            m.files.insert(k, Synced { size: f.size, mtime: f.mtime });
        }
    }
    m.dirs = local.dirs.iter().map(|d| key(d)).collect();
    m
}

#[cfg(test)]
mod tests {
    use super::super::scan::{LocalFile, RemoteFile};
    use super::*;
    use std::path::PathBuf;

    fn lf(rel: &str, size: u64, mtime: i64) -> LocalFile {
        LocalFile { rel: rel.into(), path: PathBuf::from(rel), size, mtime: Some(mtime) }
    }

    fn rf(rel: &str, size: u64) -> RemoteFile {
        RemoteFile { rel: rel.into(), size }
    }

    fn tree(files: Vec<LocalFile>, dirs: &[&str]) -> LocalTree {
        LocalTree { files, dirs: dirs.iter().map(|d| d.to_string()).collect(), skipped: 0 }
    }

    fn remote(files: Vec<RemoteFile>, dirs: &[&str]) -> RemoteTree {
        RemoteTree { files, dirs: dirs.iter().map(|d| d.to_string()).collect() }
    }

    #[test]
    fn first_sync_sends_missing_and_adopts_same_size() {
        let local = tree(vec![lf("a.mp3", 10, 1), lf("b.mp3", 20, 1), lf("c.mp3", 30, 1)], &[]);
        let phone = remote(vec![rf("A.mp3", 10), rf("c.mp3", 31), rf("mine.txt", 5)], &[]);
        let p = plan(&local, &phone, &Manifest::default());
        assert_eq!(p.send, [1, 2]);
        assert_eq!(p.replace, [(2, "c.mp3".to_owned())]);
        assert_eq!(p.unchanged, 1);
        // Tệp người dùng tự đặt trên điện thoại không bị đụng.
        assert!(p.remove.is_empty());
    }

    #[test]
    fn edited_same_size_is_resent_by_mtime() {
        let local = tree(vec![lf("song.mp3", 100, 2)], &[]);
        let phone = remote(vec![rf("song.mp3", 100)], &[]);
        let old = next_manifest(&tree(vec![lf("song.mp3", 100, 1)], &[]), &Manifest::default(), &HashSet::new());
        let p = plan(&local, &phone, &old);
        assert_eq!(p.send, [0]);
        assert_eq!(p.replace, [(0, "song.mp3".to_owned())]);
        // Không đổi gì ⇒ giữ nguyên.
        let now = next_manifest(&local, &old, &HashSet::new());
        let p = plan(&local, &phone, &now);
        assert!(p.is_empty());
        assert_eq!(p.unchanged, 1);
    }

    #[test]
    fn deleted_on_pc_removes_only_what_ferry_sent() {
        let before = tree(
            vec![lf("x/1.mp3", 1, 1), lf("x/y/2.mp3", 1, 1), lf("keep.mp3", 1, 1), lf("z/3.mp3", 1, 1)],
            &["x", "x/y", "z"],
        );
        let old = next_manifest(&before, &Manifest::default(), &HashSet::new());
        // Máy: xoá cả `x`, xoá `z/3.mp3` (giữ `z`), xoá `keep.mp3`.
        let local = tree(vec![], &["z"]);
        let phone = remote(
            vec![rf("x/1.mp3", 1), rf("x/y/2.mp3", 1), rf("keep.mp3", 1), rf("z/3.mp3", 1), rf("z/mine.jpg", 4)],
            &["x", "x/y", "z", "phone-only"],
        );
        let mut r = plan(&local, &phone, &old).remove;
        r.sort();
        assert_eq!(r, ["keep.mp3", "x", "z/3.mp3"]);
    }

    #[test]
    fn dir_with_phone_only_content_is_kept() {
        let old = next_manifest(&tree(vec![lf("d/a.mp3", 1, 1)], &["d"]), &Manifest::default(), &HashSet::new());
        let phone = remote(vec![rf("d/a.mp3", 1), rf("d/b.jpg", 1)], &["d"]);
        assert_eq!(plan(&tree(vec![], &[]), &phone, &old).remove, ["d/a.mp3"]);
    }

    #[test]
    fn empty_leaf_dirs_are_made() {
        let local = tree(vec![lf("a/f.mp3", 1, 1)], &["a", "e", "e/f", "g"]);
        let phone = remote(vec![], &["g"]);
        assert_eq!(plan(&local, &phone, &Manifest::default()).make_dirs, ["e/f"]);
    }

    #[test]
    fn failed_replace_keeps_the_old_entry() {
        let before = tree(vec![lf("s.mp3", 1, 1)], &[]);
        let old = next_manifest(&before, &Manifest::default(), &HashSet::new());
        let now = tree(vec![lf("s.mp3", 2, 2)], &[]);
        let m = next_manifest(&now, &old, &HashSet::from([0]));
        assert_eq!(m.files["s.mp3"], Synced { size: 1, mtime: Some(1) });
    }
}
