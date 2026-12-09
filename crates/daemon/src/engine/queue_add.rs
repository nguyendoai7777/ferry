//! Xếp tệp vào hàng đợi (gửi: `AddFiles`; tải về: `Download`) và cắt danh sách tải về cho ảnh chụp. Tách từ
//! `engine.rs` (D-31).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use ferry_core::device::DeviceId;
use ferry_core::ipc::{CommandError, DOWNLOADS_IN_SNAPSHOT, Outcome};
use ferry_core::queue::store::{DownloadItem, NewDownload};
use ferry_core::queue::{now_ms, plan_batch};
use ferry_core::transfer::{SharedStore, download};

use super::{internal, lock};

/// Mục tải về chưa xong (đầu hàng trước) + xong mới nhất, tối đa [`DOWNLOADS_IN_SNAPSHOT`], xếp theo `id`.
pub(super) fn cap_downloads(all: Vec<DownloadItem>) -> (Vec<DownloadItem>, u64) {
    let total = all.len();
    let (mut live, mut finished): (Vec<DownloadItem>, Vec<DownloadItem>) =
        all.into_iter().partition(|d| !d.state.is_terminal());
    live.sort_by_key(|d| d.id);
    live.truncate(DOWNLOADS_IN_SNAPSHOT);
    finished.sort_by_key(|d| std::cmp::Reverse((d.updated, d.id)));
    finished.truncate(DOWNLOADS_IN_SNAPSHOT - live.len());
    let mut out = live;
    out.extend(finished);
    out.sort_by_key(|d| d.id);
    let omitted = (total - out.len()) as u64;
    (out, omitted)
}

/// Xếp `remote_ids` (theo `list` mới nhất) vào hàng tải về của `device`. Mục cùng `remoteId` đang có trong hàng (chưa
/// xong) bỏ qua; mục đã xong / lỗi / huỷ thì tải lại (người dùng bấm lần nữa).
pub(super) fn add_downloads(
    store: &SharedStore,
    device: &DeviceId,
    items: &[ferry_core::protocol::LibraryItem],
    remote_ids: &[String],
    download_dir: &Path,
) -> Result<Outcome, CommandError> {
    let mut store = lock(store);
    let queued: HashSet<String> = store
        .downloads()
        .map_err(internal)?
        .into_iter()
        .filter(|d| d.device_id == *device && !d.state.is_terminal())
        .map(|d| d.remote_id)
        .collect();
    let (mut added, mut already_queued, mut missing) = (0, 0, 0);
    let mut seen = HashSet::new();
    let now = now_ms();
    for rid in remote_ids {
        if !seen.insert(rid.as_str()) || queued.contains(rid) {
            already_queued += 1;
            continue;
        }
        let Some(item) = items.iter().find(|i| i.id == *rid) else {
            missing += 1;
            continue;
        };
        let d = NewDownload {
            remote_id: item.id.clone(),
            name: item.name.clone(),
            remote_dir: item.dir.clone(),
            size: item.size,
            dest: download::default_dest(download_dir, &item.name),
        };
        store.add_download(device, &d, now).map_err(internal)?;
        added += 1;
    }
    Ok(Outcome::DownloadsAdded { added, already_queued, missing })
}

pub(super) fn add_files(
    store: &SharedStore,
    device: &DeviceId,
    paths: &[PathBuf],
    dest_dir: &str,
) -> Result<Outcome, CommandError> {
    let plan = plan_batch(paths, dest_dir).map_err(|_| CommandError::InvalidInput)?;
    let (files, unreadable) = (plan.files.len() as u64, plan.unreadable as u64);
    let batch = if plan.files.is_empty() {
        None
    } else {
        let (batch, _) = lock(store).add_batch(device, &plan, now_ms()).map_err(internal)?;
        log::info!("engine: queued {files} file(s) for {device}");
        Some(batch)
    };
    Ok(Outcome::Added { batch, files, unreadable })
}
