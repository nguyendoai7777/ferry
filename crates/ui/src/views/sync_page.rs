//! Trang "Đồng bộ thư mục" (W-14, ferry-gd2_03; mục cột trái): mỗi cặp = thư mục trên máy ⇒ thư mục trên điện thoại, nút
//! "Đồng bộ" quét khác biệt rồi gửi tệp mới / đã sửa, xoá trên điện thoại tệp đã xoá ở máy (daemon `engine/sync.rs`).
//! "Thêm thư mục" phát [`SyncEvent::Add`]: cửa sổ chính mở hộp chọn thư mục của OS rồi trình duyệt điện thoại ở chế độ
//! chọn chỗ đồng bộ. Trạng thái lấy từ `Snapshot::syncs`; lệnh qua [`Model::sync`].

use std::rc::Rc;

use ferry_core::i18n::I18n;
use ferry_core::ipc::{CommandError, DeviceView, Outcome, SyncOp, SyncState, SyncView};
use ferry_core::queue::now_ms;
use materiant::badge::Badge;
use materiant::button::{Button, Size};
use materiant::card::{CardGroup, CardItem};
use materiant::gpui_kit::prelude::*;
use materiant::gpui_kit::{
    AnyElement, ClickEvent, Context, Entity, EventEmitter, IntoElement, Render, SharedString, Subscription, Window,
    div, px,
};
use materiant::overlay::dialog::{Dialog, DialogHandle};
use materiant::scroll::ScrollArea;
use materiant::style::Accent;
use materiant::theme::ActiveTheme;
use materiant::toast::{Toast, ToastKind, ToastSpec};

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
                Button::new("sync-add", self.i18n.t("sync.add"))
                    .size(Size::Sm)
                    .tonal()
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(SyncEvent::Add))),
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
                    Button::new("sync-empty-add", self.i18n.t("sync.add"))
                        .size(Size::Sm)
                        .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(SyncEvent::Add))),
                ),
            )
            .into_any_element()
    }

    fn render_item(&self, ix: usize, view: &SyncView, phone: Option<&DeviceView>, cx: &mut Context<Self>) -> CardItem {
        let scanning = view.state == SyncState::Scanning;
        let online = phone.is_some_and(|d| d.state == ferry_core::device::DeviceState::Online);
        let badge = match (&view.state, online) {
            (SyncState::Scanning, _) => Badge::new(self.i18n.t("sync.badge_scanning").to_owned()).outline(),
            (SyncState::Failed { .. }, _) => {
                Badge::new(self.i18n.t("sync.badge_failed").to_owned()).tone(Accent::Warning)
            }
            (_, false) => Badge::new(self.i18n.t("sync.badge_offline").to_owned()).inactive(),
            _ => Badge::new(self.i18n.t("sync.badge_ready").to_owned()).tone(Accent::Success),
        };
        let phone_name = phone.map_or_else(|| self.i18n.t("sync.unknown_phone").to_owned(), |d| d.name.clone());
        let item = CardItem::new(folder_name(view))
            .adornment(badge)
            .line(self.i18n.t_args("sync.local", &[("path", &view.local.display().to_string())]))
            .line(self.i18n.t_args("sync.remote", &[("phone", &phone_name), ("path", &view.remote)]))
            .line(status_line(&self.i18n, view, now_ms()));
        let (run_id, remove) = (view.id.clone(), (view.id.clone(), folder_name(view)));
        let actions = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .child(
                Button::new(("sync-run", ix), self.i18n.t(if scanning { "sync.running" } else { "sync.run" }))
                    .size(Size::Sm)
                    .tonal()
                    .disabled(scanning || !online)
                    .on_click(cx.listener(move |page, _: &ClickEvent, window, cx| {
                        page.send(SyncOp::Run { id: run_id.clone() }, window, cx)
                    })),
            )
            .child(
                Button::new(("sync-remove", ix), self.i18n.t("sync.remove"))
                    .size(Size::Sm)
                    .text()
                    .danger()
                    .disabled(scanning)
                    .on_click(cx.listener(move |page, _: &ClickEvent, window, cx| {
                        page.remove_target = Some(remove.clone());
                        page.remove_dialog.open(window, cx);
                        cx.notify();
                    })),
            );
        item.trailing(actions)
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
        let (views, devices) = {
            let s = &self.model.read(cx).snapshot;
            (s.syncs.clone(), s.devices.clone())
        };
        let body = if views.is_empty() {
            self.render_empty(cx)
        } else {
            let items: Vec<CardItem> = views
                .iter()
                .enumerate()
                .map(|(ix, v)| {
                    let phone = devices.iter().find(|d| d.id == v.device);
                    self.render_item(ix, v, phone, cx)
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
