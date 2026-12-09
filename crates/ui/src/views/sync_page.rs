//! Trang "Đồng bộ thư mục" (W-14, ferry-gd2_03; mục cột trái): mỗi cặp = thư mục trên máy ⇒ thư mục trên điện thoại, nút
//! "Đồng bộ" quét khác biệt rồi gửi tệp mới / đã sửa, xoá trên điện thoại tệp đã xoá ở máy (daemon `engine/sync.rs`).
//! "Thêm thư mục" phát [`SyncEvent::Add`]: cửa sổ chính mở hộp chọn thư mục của OS rồi trình duyệt điện thoại ở chế độ
//! chọn chỗ đồng bộ. Trạng thái lấy từ `Snapshot::syncs`; lệnh qua [`Model::sync`].

use std::rc::Rc;

use ferry_core::i18n::I18n;
use ferry_core::ipc::{CommandError, DeviceView, Outcome, Snapshot, SyncOp, SyncState, SyncView};
use ferry_core::queue::now_ms;
use ferry_core::queue::state::UploadState;
use ferry_core::queue::store::UploadItem;
use materiant::badge::Badge;
use materiant::button::{Button, IconButton, Size};
use materiant::card::CardGroup;
use materiant::gpui_kit::prelude::*;
use materiant::gpui_kit::{
    AnyElement, App, ClickEvent, Context, ElementId, Entity, EventEmitter, IntoElement, Render, SharedString,
    Subscription, Window, div, px, rems,
};
use materiant::icon::{Icon, IconName};
use materiant::overlay::dialog::{Dialog, DialogHandle};
use materiant::overlay::tooltip::TooltipExt;
use materiant::progress::ProgressBar;
use materiant::scroll::ScrollArea;
use materiant::style::Accent;
use materiant::theme::ActiveTheme;
use materiant::toast::{Toast, ToastKind, ToastSpec};

use crate::assets::FerryIcon;
use crate::fmt;
use crate::model::{Model, ModelEvent};

pub enum SyncEvent {
    /// "Thêm thư mục".
    Add,
}

// ---- Hàm thuần ----

/// Lỗi lệnh / lượt đồng bộ ⇒ khoá i18n nói việc cần làm (PROTOCOL 2.6).
pub fn error_key(error: &CommandError) -> &'static str {
    match error {
        CommandError::Offline => "sync.err_offline",
        CommandError::Forbidden => "sync.err_forbidden",
        CommandError::Missing => "sync.err_missing",
        CommandError::TooMany => "sync.err_too_many",
        CommandError::Exists => "sync.err_exists",
        CommandError::InvalidInput => "sync.err_invalid",
        CommandError::UnknownDevice | CommandError::NotPaired => "sync.err_unknown_phone",
        CommandError::Unreachable => "sync.err_unreachable",
        _ => "sync.err_internal",
    }
}

/// Tên hiện của cặp: tên thư mục trên máy.
pub fn folder_name(view: &SyncView) -> String {
    view.local.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| view.local.display().to_string())
}

/// Tiến trình lô đang gửi của một cặp đồng bộ, tính từ [`Snapshot`].
#[derive(Debug, Clone, PartialEq)]
pub struct SyncProgress {
    pub active: bool,
    pub done_files: u64,
    pub total_files: u64,
    pub failed_files: u64,
    pub paused_all: bool,
    pub current_file: Option<String>,
    pub fraction: f32,
    pub percent: u32,
    pub bytes_per_sec: u64,
}

fn item_sent_bytes(snapshot: &Snapshot, item: &UploadItem) -> u64 {
    let base = item.state.bytes_done(item.size);
    snapshot.progress.iter().find(|p| p.id == item.id).map_or(base, |p| p.sent.max(base)).min(item.size)
}

fn rel_file(remote_root: &str, item: &UploadItem) -> String {
    let root = remote_root.trim_matches('/');
    let dir = item.dir.trim_matches('/');
    let sub = if dir == root { "" } else { dir.strip_prefix(root).and_then(|s| s.strip_prefix('/')).unwrap_or(dir) };
    if sub.is_empty() { item.name.clone() } else { format!("{sub}/{}", item.name) }
}

/// Đọc tiến trình lô đồng bộ hiện tại từ `Snapshot::batches` + `uploads` + `progress`.
pub fn sync_progress(snapshot: &Snapshot, view: &SyncView) -> Option<SyncProgress> {
    let batch_id = view.batch.as_ref()?;
    let batch = snapshot.batches.iter().find(|b| &b.info.id == batch_id)?;
    let p = &batch.progress;
    let members: Vec<&UploadItem> = snapshot.uploads.iter().filter(|u| u.batch_id.as_ref() == Some(batch_id)).collect();
    let remaining = p.files.saturating_sub(p.finished_files + p.failed_files + p.cancelled_files);
    let inflight: u64 =
        members.iter().map(|u| item_sent_bytes(snapshot, u).saturating_sub(u.state.bytes_done(u.size))).sum();
    let done = (p.done_bytes + inflight).min(p.total_bytes);
    let bytes_per_sec: u64 = members
        .iter()
        .filter(|u| matches!(u.state, UploadState::Sending { .. }))
        .filter_map(|u| snapshot.progress.iter().find(|q| q.id == u.id))
        .map(|q| q.bytes_per_sec)
        .sum();
    let current_file = members.iter().find(|u| u.state.is_active()).map(|u| rel_file(&view.remote, u));
    Some(SyncProgress {
        active: remaining > 0,
        done_files: p.finished_files,
        total_files: p.files,
        failed_files: p.failed_files,
        paused_all: remaining > 0 && p.paused_files >= remaining,
        current_file,
        fraction: fmt::fraction(done, p.total_bytes),
        percent: fmt::percent(done, p.total_bytes),
        bytes_per_sec,
    })
}

/// Dòng tiến trình khi đang đẩy tệp đồng bộ (tên tệp, số tệp xong / tổng, %, tốc độ).
pub fn progress_line(i18n: &I18n, prog: &SyncProgress, online: bool) -> String {
    let done = prog.done_files.to_string();
    let total = prog.total_files.to_string();
    let pct = prog.percent.to_string();
    let mut line = if let Some(file) = &prog.current_file {
        i18n.t_args("sync.progress_file", &[("file", file), ("done", &done), ("total", &total), ("percent", &pct)])
    } else if !online {
        i18n.t_args("sync.progress_offline", &[("done", &done), ("total", &total), ("percent", &pct)])
    } else if prog.paused_all {
        i18n.t_args("sync.progress_paused", &[("done", &done), ("total", &total), ("percent", &pct)])
    } else {
        i18n.t_args("sync.progress_waiting", &[("done", &done), ("total", &total), ("percent", &pct)])
    };
    if prog.bytes_per_sec > 0 {
        let speed = i18n.t_args("queue.speed", &[("speed", &fmt::size(prog.bytes_per_sec, i18n.language()))]);
        line.push_str(" · ");
        line.push_str(&speed);
    }
    line
}

/// Dòng trạng thái của một cặp.
pub fn status_line(i18n: &I18n, view: &SyncView, now: i64) -> String {
    let when = view.last_sync.map(|t| fmt::date(t, now));
    match &view.state {
        SyncState::Scanning => i18n.t("sync.scanning").to_owned(),
        SyncState::Failed { error } => i18n.t(error_key(error)).to_owned(),
        SyncState::Done { queued: 0, removed: 0, failed: 0, .. } => {
            i18n.t_args("sync.up_to_date", &[("when", when.as_deref().unwrap_or_default())])
        }
        SyncState::Done { queued, replaced, removed, failed, .. } => {
            let mut parts = Vec::new();
            if *queued > 0 {
                parts.push(fmt::plural(i18n, "sync.sent", *queued, &[("count", &queued.to_string())]));
            }
            if *replaced > 0 {
                parts.push(fmt::plural(i18n, "sync.replaced", *replaced, &[("count", &replaced.to_string())]));
            }
            if *removed > 0 {
                parts.push(fmt::plural(i18n, "sync.removed", *removed, &[("count", &removed.to_string())]));
            }
            if *failed > 0 {
                parts.push(fmt::plural(i18n, "sync.failed", *failed, &[("count", &failed.to_string())]));
            }
            i18n.t_args("sync.done", &[("when", when.as_deref().unwrap_or_default()), ("what", &parts.join(" · "))])
        }
        SyncState::Idle => match when {
            Some(w) => i18n.t_args("sync.last", &[("when", &w)]),
            None => i18n.t("sync.never").to_owned(),
        },
    }
}

fn path_line(icon: FerryIcon, text: String, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (muted, caption) = (theme.colors().muted, theme.caption_size());
    div()
        .flex().items_center().gap(rems(6.0 / 16.0)).min_w_0().text_color(muted).text_size(caption)
        .child(Icon::new(icon).size(rems(14.0 / 16.0)).color(muted))
        .child(div().flex_1().min_w_0().truncate().child(text))
        .into_any_element()
}

pub struct SyncPage {
    model: Entity<Model>,
    i18n: Rc<I18n>,
    /// Lệnh đang chờ trả lời (Đồng bộ / Bỏ) — lỗi thì báo toast.
    pending: Vec<u64>,
    /// `SyncOp::Add` vừa gửi từ luồng Thêm thư mục — thành công thì báo "đã thêm".
    added: Option<u64>,
    remove_dialog: DialogHandle,
    remove_target: Option<(String, String)>,
    _sub: Subscription,
}

impl EventEmitter<SyncEvent> for SyncPage {}

impl SyncPage {
    pub fn new(model: Entity<Model>, i18n: Rc<I18n>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let sub = cx.subscribe_in(&model, window, |this, _, ev: &ModelEvent, window, cx| this.on_model(ev, window, cx));
        SyncPage {
            model,
            i18n,
            pending: Vec::new(),
            added: None,
            remove_dialog: DialogHandle::new(cx),
            remove_target: None,
            _sub: sub,
        }
    }

    pub fn track_add(&mut self, req: u64) {
        self.added = Some(req);
        self.pending.push(req);
    }

    fn t(&self, key: &str) -> SharedString {
        SharedString::from(self.i18n.t(key).to_owned())
    }

    fn on_model(&mut self, ev: &ModelEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            ModelEvent::Changed => cx.notify(),
            ModelEvent::Reply { req, outcome } => {
                let Some(ix) = self.pending.iter().position(|r| r == req) else { return };
                self.pending.remove(ix);
                let added = self.added.take_if(|r| r == req).is_some();
                if let Outcome::Failed { error } = outcome {
                    let text = self.i18n.t(error_key(error)).to_owned();
                    Toast::push(window, cx, ToastSpec::new(ToastKind::Danger, text));
                } else if added {
                    let text = self.i18n.t("sync.added").to_owned();
                    Toast::push(window, cx, ToastSpec::new(ToastKind::Success, text));
                }
                cx.notify();
            }
        }
    }

    fn send(&mut self, op: SyncOp, window: &mut Window, cx: &mut Context<Self>) {
        match self.model.update(cx, |m, _| m.sync(op)) {
            Some(req) => self.pending.push(req),
            None => {
                let text = self.i18n.t("main.no_daemon").to_owned();
                Toast::push(window, cx, ToastSpec::new(ToastKind::Danger, text));
            }
        }
        cx.notify();
    }

    fn confirm_remove(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, _)) = self.remove_target.take() else { return };
        self.remove_dialog.close(window, cx);
        self.send(SyncOp::Remove { id }, window, cx);
    }

    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors().clone();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px_4()
            .h(px(44.))
            .border_b_1()
            .border_color(c.border)
            .child(div().flex_none().font_weight(cx.theme().title_weight()).child(self.t("sync.title")))
            .child(div().flex_1().min_w_0().truncate().text_xs().text_color(c.muted).child(self.t("sync.hint")))
            .child(
                IconButton::new("sync-add", FerryIcon::FolderPlus)
                    .size(Size::Sm)
                    .tonal()
                    .accessibility_label(self.t("sync.add"))
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(SyncEvent::Add)))
                    .with_tooltip("sync-add-tip", self.t("sync.add")),
            )
            .into_any_element()
    }

    fn render_empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().colors().muted;
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .px_6()
            .child(div().font_weight(cx.theme().title_weight()).child(self.t("sync.empty")))
            .child(
                div()
                    .w_full()
                    .max_w(px(420.))
                    .text_center()
                    .text_sm()
                    .text_color(muted)
                    .child(self.t("sync.empty_hint")),
            )
            .child(
                div().pt_2().child(
                    IconButton::new("sync-empty-add", FerryIcon::FolderPlus)
                        .size(Size::Md)
                        .filled()
                        .accessibility_label(self.t("sync.add"))
                        .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(SyncEvent::Add)))
                        .with_tooltip("sync-empty-add-tip", self.t("sync.add")),
                ),
            )
            .into_any_element()
    }

    fn render_item_actions(&self, ix: usize, view: &SyncView, busy: bool, online: bool, cx: &mut Context<Self>) -> AnyElement {
        let (run_id, remove) = (view.id.clone(), (view.id.clone(), folder_name(view)));
        let run_tip = self.i18n.t(if busy { "sync.running" } else { "sync.run" }).to_owned();
        let remove_tip = self.i18n.t("sync.remove").to_owned();
        div()
            .flex().flex_none().items_center().gap_1()
            .child(
                IconButton::new(("sync-run", ix), IconName::Refresh)
                    .size(Size::Sm).tonal().loading(busy).disabled(busy || !online)
                    .accessibility_label(run_tip.clone())
                    .on_click(cx.listener(move |page, _: &ClickEvent, window, cx| {
                        page.send(SyncOp::Run { id: run_id.clone() }, window, cx)
                    }))
                    .with_tooltip(("sync-run-tip", ix), run_tip),
            )
            .child(
                IconButton::new(("sync-remove", ix), FerryIcon::Trash)
                    .size(Size::Sm).tonal().danger().disabled(busy)
                    .accessibility_label(remove_tip.clone())
                    .on_click(cx.listener(move |page, _: &ClickEvent, window, cx| {
                        page.remove_target = Some(remove.clone());
                        page.remove_dialog.open(window, cx);
                        cx.notify();
                    }))
                    .with_tooltip(("sync-remove-tip", ix), remove_tip),
            )
            .into_any_element()
    }

    fn render_item(
        &self,
        ix: usize,
        view: &SyncView,
        phone: Option<&DeviceView>,
        prog: Option<&SyncProgress>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scanning = view.state == SyncState::Scanning;
        let uploading = prog.is_some_and(|p| p.active);
        let busy = scanning || uploading;
        let failed_uploads = prog.map_or(0, |p| p.failed_files);
        let online = phone.is_some_and(|d| d.state == ferry_core::device::DeviceState::Online);
        let badge = match (&view.state, uploading, failed_uploads > 0, online) {
            (SyncState::Scanning, _, _, _) => Badge::new(self.i18n.t("sync.badge_scanning").to_owned()).outline(),
            (_, true, _, _) => Badge::new(self.i18n.t("sync.badge_syncing").to_owned()).outline(),
            (SyncState::Failed { .. }, _, _, _) | (_, false, true, _) => {
                Badge::new(self.i18n.t("sync.badge_failed").to_owned()).tone(Accent::Warning)
            }
            (_, _, _, false) => Badge::new(self.i18n.t("sync.badge_offline").to_owned()).inactive(),
            _ => Badge::new(self.i18n.t("sync.badge_ready").to_owned()).tone(Accent::Success),
        };
        let status = if let Some(p) = prog.filter(|p| p.active) {
            progress_line(&self.i18n, p, online)
        } else if failed_uploads > 0 && !scanning && !matches!(view.state, SyncState::Failed { .. }) {
            let base = status_line(&self.i18n, view, now_ms());
            let err = fmt::plural(&self.i18n, "sync.progress_failed", failed_uploads, &[("count", &failed_uploads.to_string())]);
            format!("{base} · {err}")
        } else {
            status_line(&self.i18n, view, now_ms())
        };
        let phone_name = phone.map_or_else(|| self.i18n.t("sync.unknown_phone").to_owned(), |d| d.name.clone());
        let local_path = view.local.display().to_string();
        let remote_path = self.i18n.t_args("sync.remote", &[("phone", &phone_name), ("path", &view.remote)]);
        let actions = self.render_item_actions(ix, view, busy, online, cx);
        let (muted, caption) = (cx.theme().colors().muted, cx.theme().caption_size());
        let header = div()
            .w_full().flex().items_center().justify_between().gap_x(rems(12.0 / 16.0))
            .child(
                div()
                    .flex().items_center().gap_x(rems(8.0 / 16.0)).min_w_0()
                    .child(div().truncate().child(folder_name(view)))
                    .child(div().flex_none().child(badge)),
            )
            .when(!status.is_empty(), |el| {
                el.child(div().flex_1().min_w_0().text_right().truncate().text_color(muted).text_size(caption).child(status))
            });
        let body = div()
            .flex().flex_wrap().items_center().gap_x(rems(1.0)).gap_y(rems(0.5))
            .child(
                div()
                    .flex_1().min_w(rems(200.0 / 16.0)).flex().flex_col().gap(rems(2.0 / 16.0))
                    .child(path_line(FerryIcon::Monitor, local_path, cx))
                    .child(path_line(FerryIcon::Phone, remote_path, cx)),
            )
            .child(div().flex_none().child(actions));
        let row = div()
            .w_full().flex().flex_col().gap(rems(4.0 / 16.0)).px(rems(12.0 / 16.0)).py(rems(10.0 / 16.0))
            .child(header)
            .child(body);
        let Some(p) = prog.filter(|p| p.active) else {
            return row.into_any_element();
        };
        div()
            .w_full().flex().flex_col().child(row)
            .child(
                div().px(px(12.)).pb(px(10.))
                    .child(ProgressBar::new(ElementId::Name(format!("sync-bar-{ix}").into())).value(p.fraction)),
            )
            .into_any_element()
    }

    fn render_dialog(&self, cx: &mut Context<Self>) -> Dialog {
        let muted = cx.theme().colors().muted;
        let name = self.remove_target.as_ref().map(|(_, n)| n.as_str()).unwrap_or_default();
        Dialog::new("sync-remove-dialog", &self.remove_dialog)
            .title(self.i18n.t_args("sync.remove_title", &[("name", name)]))
            .max_width(px(420.))
            .child(div().text_color(muted).child(self.t("sync.remove_body")))
            .actions([
                Button::new("sync-remove-cancel", self.i18n.t("sync.cancel"))
                    .text()
                    .base()
                    .on_click(cx.listener(|page, _: &ClickEvent, window, cx| {
                        page.remove_target = None;
                        page.remove_dialog.close(window, cx);
                    }))
                    .into_any_element(),
                Button::new("sync-remove-confirm", self.i18n.t("sync.remove_confirm"))
                    .danger()
                    .on_click(cx.listener(|page, _: &ClickEvent, window, cx| page.confirm_remove(window, cx)))
                    .into_any_element(),
            ])
    }
}

impl Render for SyncPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot = self.model.read(cx).snapshot.clone();
        let body = if snapshot.syncs.is_empty() {
            self.render_empty(cx)
        } else {
            let items: Vec<AnyElement> = snapshot
                .syncs
                .iter()
                .enumerate()
                .map(|(ix, v)| {
                    let phone = snapshot.devices.iter().find(|d| d.id == v.device);
                    let prog = sync_progress(&snapshot, v);
                    self.render_item(ix, v, phone, prog.as_ref(), cx)
                })
                .collect();
            // D-16: khung cuộn chạm mép; đệm ngang nằm trong nội dung.
            ScrollArea::new("sync-scroll")
                .vertical()
                .flex_1()
                .min_h_0()
                .padding_x(px(16.))
                .child(div().py_4().child(CardGroup::new().standalone().children(items)))
                .into_any_element()
        };
        div()
            .id("sync-page")
            .size_full()
            .flex()
            .flex_col()
            .child(self.render_header(cx))
            .child(body)
            .child(self.render_dialog(cx))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use ferry_core::device::DeviceId;
    use ferry_core::i18n::Language;

    use super::*;

    fn view(state: SyncState) -> SyncView {
        SyncView {
            id: "x".into(),
            device: DeviceId("p".into()),
            local: PathBuf::from("/home/a/Nhạc"),
            remote: "Music/Nhạc".into(),
            last_sync: Some(1_000),
            state,
            batch: None,
        }
    }

    #[test]
    fn sync_progress_tracks_active_file_and_percent() {
        use ferry_core::ipc::{BatchView, ItemProgress};
        use ferry_core::queue::BatchId;
        use ferry_core::queue::store::{BatchInfo, BatchProgress};

        let mut v = view(SyncState::Done { queued: 2, replaced: 0, removed: 0, unchanged: 0, skipped: 0, failed: 0 });
        v.batch = Some(BatchId("b1".into()));
        let snap = Snapshot {
            batches: vec![BatchView {
                info: BatchInfo {
                    id: BatchId("b1".into()),
                    device_id: DeviceId("p".into()),
                    dest_dir: "Music/Nhạc".into(),
                    label: Some("Nhạc".into()),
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
                id: 7,
                device_id: DeviceId("p".into()),
                batch_id: Some(BatchId("b1".into())),
                path: "/home/a/Nhạc/Album/song.mp3".into(),
                name: "song.mp3".into(),
                dir: "Music/Nhạc/Album".into(),
                size: 500,
                mtime: None,
                state: UploadState::Sending { uid: "u".into(), offset: 100 },
                failures: 0,
                created: 0,
                updated: 0,
            }],
            progress: vec![ItemProgress { id: 7, sent: 250, size: 500, bytes_per_sec: 1024 }],
            ..Default::default()
        };
        let p = sync_progress(&snap, &v).unwrap();
        assert!(p.active);
        assert_eq!(p.current_file.as_deref(), Some("Album/song.mp3"));
        assert_eq!((p.done_files, p.total_files, p.percent), (1, 2, 75));
        assert_eq!(p.bytes_per_sec, 1024);
        for lang in [Language::Vi, Language::En] {
            let line = progress_line(&I18n::new(lang), &p, true);
            assert!(line.contains("Album/song.mp3") && line.contains("75 %"), "{lang:?}: {line}");
        }
    }

    #[test]
    fn status_lines_are_translated() {
        let states = [
            SyncState::Idle,
            SyncState::Scanning,
            SyncState::Done { queued: 0, replaced: 0, removed: 0, unchanged: 3, skipped: 0, failed: 0 },
            SyncState::Done { queued: 2, replaced: 1, removed: 1, unchanged: 3, skipped: 0, failed: 1 },
            SyncState::Failed { error: CommandError::Forbidden },
        ];
        for lang in [Language::Vi, Language::En] {
            let i18n = I18n::new(lang);
            for s in &states {
                let line = status_line(&i18n, &view(s.clone()), 2_000);
                assert!(!line.contains("sync."), "{lang:?} {s:?}: {line}");
                assert!(!line.contains('{'), "{lang:?} {s:?}: {line}");
            }
        }
        assert_eq!(folder_name(&view(SyncState::Idle)), "Nhạc");
    }

    #[test]
    fn every_sync_key_is_translated() {
        let source = include_str!("sync_page.rs");
        let code = source.split_once("#[cfg(test)]").map_or(source, |(code, _)| code);
        let keys: Vec<String> = code
            .split("\"sync.")
            .skip(1)
            .filter_map(|p| p.split_once('"').map(|(k, _)| format!("sync.{k}")))
            .filter(|k| !k.ends_with('.'))
            .collect();
        assert!(keys.len() > 20, "scan found only {} keys", keys.len());
        for lang in [Language::Vi, Language::En] {
            let i18n = I18n::new(lang);
            for key in &keys {
                assert_ne!(i18n.t(key), key.as_str(), "missing `{key}` for {lang:?}");
            }
        }
    }
}
