//! Cột trái của cửa sổ chính + hàng cập nhật (ferry-gd2_01). Tách từ `main_window.rs` (D-31).

use std::collections::HashSet;
use std::rc::Rc;

use ferry_core::ipc::{Snapshot, SyncState, UpdateView};
use ferry_core::queue::BatchId;
use materiant::gpui_kit::{AnyElement, Context, IntoElement};

use super::MainWindow;
use crate::views::side_nav::{NavItem, SideNav, UpdateRow};

impl MainWindow {
    /// Cột trái. Vùng kéo cửa sổ của đầu cột nằm ở [`Render::render`] (dải sau cột), không trong cột.
    pub(super) fn render_nav(&self, cx: &mut Context<Self>) -> AnyElement {
        let (w1, w2) = (cx.weak_entity(), cx.weak_entity());
        let (progress, syncing) = {
            let s = &self.model.read(cx).snapshot;
            (send_progress(s), is_syncing(s))
        };
        SideNav::new(
            self.t("app.name"),
            self.page.active(),
            NavItem::ALL.iter().map(|item| self.t(item.label_key())).collect(),
            self.t("nav.settings"),
            move |item, window, cx| {
                let _ = w1.update(cx, |this, cx| this.navigate(item, window, cx));
            },
            move |window, cx| {
                let _ = w2.update(cx, |this, cx| this.open_settings(window, cx));
            },
        )
        .send_progress(progress)
        .syncing(syncing)
        .update(self.update_row(cx))
        .into_any_element()
    }

    /// ferry-gd2_01: hàng "Cập nhật lên v<x>" trên Cài đặt ở đáy cột trái khi có bản mới (đang tải: %, lỗi: thử lại).
    fn update_row(&self, cx: &mut Context<Self>) -> Option<UpdateRow> {
        let view = self.model.read(cx).snapshot.update.clone();
        let version = view.version()?.to_owned();
        let label = match &view {
            UpdateView::Downloading { percent, .. } => {
                self.i18n.t_args("update.downloading", &[("percent", &percent.to_string())])
            }
            UpdateView::Installing { .. } => self.i18n.t("update.installing").to_owned(),
            UpdateView::Failed { .. } => self.i18n.t("update.failed").to_owned(),
            _ => self.i18n.t_args("update.nav", &[("version", &version)]),
        };
        let idle = matches!(view, UpdateView::Available { .. } | UpdateView::Failed { .. });
        let model = self.model.clone();
        Some(UpdateRow {
            label: label.into(),
            shortcut: idle.then(|| crate::update::shortcut_label().into()),
            on_click: Rc::new(move |_, cx| model.update(cx, |m, _| m.install_update())),
        })
    }
}

/// Có cặp thư mục đồng bộ nào đang quét hoặc còn tệp đang gửi trong lô của nó.
pub(crate) fn is_syncing(snapshot: &Snapshot) -> bool {
    snapshot.syncs.iter().any(|s| {
        s.state == SyncState::Scanning
            || s.batch.as_ref().is_some_and(|id| {
                snapshot.batches.iter().find(|b| &b.info.id == id).is_some_and(|b| {
                    let p = &b.progress;
                    p.files > p.finished_files + p.failed_files + p.cancelled_files
                })
            })
    })
}

/// Tổng tiến độ 0..=1 của mọi mục đang truyền trong hàng đợi (lô còn mục chưa xong + tệp lẻ + tải về); rảnh ⇒ `None`.
pub(crate) fn send_progress(snapshot: &Snapshot) -> Option<f32> {
    let sent_of = |id: i64, base: u64, size: u64| {
        snapshot.progress.iter().find(|p| p.id == id).map_or(base, |p| p.sent.max(base)).min(size)
    };
    let (mut done, mut total, mut any_live) = (0u64, 0u64, false);
    let mut live_batches: HashSet<&BatchId> = HashSet::new();
    for b in &snapshot.batches {
        let p = &b.progress;
        let remaining = p.files.saturating_sub(p.finished_files + p.failed_files + p.cancelled_files);
        if remaining == 0 {
            continue;
        }
        live_batches.insert(&b.info.id);
        any_live = true;
        let inflight: u64 = snapshot
            .uploads
            .iter()
            .filter(|u| u.batch_id.as_ref() == Some(&b.info.id))
            .map(|u| {
                let base = u.state.bytes_done(u.size);
                sent_of(u.id, base, u.size).saturating_sub(base)
            })
            .sum();
        total = total.saturating_add(p.total_bytes);
        done = done.saturating_add((p.done_bytes + inflight).min(p.total_bytes));
    }
    for u in &snapshot.uploads {
        if u.state.is_terminal() || u.batch_id.as_ref().is_some_and(|id| live_batches.contains(id)) {
            continue;
        }
        any_live = true;
        total = total.saturating_add(u.size);
        done = done.saturating_add(sent_of(u.id, u.state.bytes_done(u.size), u.size));
    }
    for d in &snapshot.downloads {
        if d.state.is_terminal() {
            continue;
        }
        any_live = true;
        total = total.saturating_add(d.size);
        done = done.saturating_add(sent_of(d.id, d.state.bytes_done(d.size), d.size));
    }
    (any_live && total > 0).then(|| (done as f32 / total as f32).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use ferry_core::device::DeviceId;
    use ferry_core::ipc::{BatchView, ItemProgress};
    use ferry_core::queue::state::UploadState;
    use ferry_core::queue::store::{BatchInfo, BatchProgress, UploadItem};

    use super::*;

    #[test]
    fn send_progress_combines_live_batches_and_hides_when_idle() {
        assert_eq!(send_progress(&Snapshot::default()), None);
        let snap = Snapshot {
            batches: vec![BatchView {
                info: BatchInfo {
                    id: BatchId("b1".into()),
                    device_id: DeviceId("p".into()),
                    dest_dir: String::new(),
                    label: None,
                    created: 0,
                },
                progress: BatchProgress {
                    files: 2,
                    finished_files: 1,
                    total_bytes: 1000,
                    done_bytes: 600,
                    ..Default::default()
                },
            }],
            uploads: vec![UploadItem {
                id: 5,
                device_id: DeviceId("p".into()),
                batch_id: Some(BatchId("b1".into())),
                path: "/a".into(),
                name: "a.mp3".into(),
                dir: String::new(),
                size: 500,
                mtime: None,
                state: UploadState::Sending { uid: "u".into(), offset: 100 },
                failures: 0,
                created: 0,
                updated: 0,
            }],
            progress: vec![ItemProgress { id: 5, sent: 250, size: 500, bytes_per_sec: 100 }],
            ..Default::default()
        };
        let p = send_progress(&snap).unwrap();
        assert!((p - 0.75).abs() < 1e-5, "got {p}");
    }
}
