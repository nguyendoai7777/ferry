//! Trang Đồng bộ thư mục (W-14, ferry-gd2_03) trong cửa sổ chính: mở trang, luồng "Thêm thư mục" = hộp chọn thư mục của
//! OS ⇒ trình duyệt điện thoại ở chế độ chọn chỗ đồng bộ ⇒ `SyncOp::Add` (daemon so khác biệt và gửi ngay).

use std::path::PathBuf;

use ferry_core::device::DeviceState;
use ferry_core::ipc::SyncOp;
use materiant::gpui_kit::{AppContext, Context, PathPromptOptions, WeakEntity, Window};
use materiant::toast::{Toast, ToastKind, ToastSpec};

use super::{MainWindow, Page};
use crate::views::phone_browser::{BrowserEvent, BrowserMode, BrowserStart, PhoneBrowser};
use crate::views::sync_page::{SyncEvent, SyncPage};

impl MainWindow {
    pub(super) fn open_sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_sync_tracking(None, window, cx);
    }

    /// `added`: lệnh `SyncOp::Add` vừa gửi — trang báo kết quả khi daemon trả lời.
    fn open_sync_tracking(&mut self, added: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        let (model, i18n) = (self.model.clone(), self.i18n.clone());
        let view = cx.new(|cx| SyncPage::new(model, i18n, window, cx));
        if let Some(req) = added {
            view.update(cx, |page, _| page.track_add(req));
        }
        let sub = cx.subscribe_in(&view, window, |this, _, ev: &SyncEvent, window, cx| match ev {
            SyncEvent::Add => this.pick_sync_folder(window, cx),
        });
        self.show(Page::Sync { view, _sub: sub });
        cx.notify();
    }

    fn sync_toast(&self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        Toast::push(window, cx, ToastSpec::new(ToastKind::Danger, self.i18n.t(key).to_owned()));
    }

    fn pick_sync_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.model.read(cx).current().map(|d| d.state) {
            None => return self.sync_toast("sync.err_unknown_phone", window, cx),
            Some(DeviceState::Online) => {}
            Some(_) => return self.sync_toast("sync.err_offline", window, cx),
        }
        let picked =
            cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: None });
        let window_handle = window.window_handle();
        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let Some(local) = paths.into_iter().next() else { return };
            let _ = window_handle.update(cx, |_, window, cx| {
                let _ = this.update(cx, |this, cx| this.pick_sync_dest(local, window, cx));
            });
        })
        .detach();
    }

    fn pick_sync_dest(&mut self, local: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let (device, start) = {
            let m = self.model.read(cx);
            let Some(d) = m.current() else { return };
            (d.id.clone(), BrowserStart::Dir(m.last_dest(&d.id)))
        };
        let name = local.file_name().map_or_else(|| local.display().to_string(), |n| n.to_string_lossy().into_owned());
        let mode = BrowserMode::Destination { what: format!("“{name}”"), bytes: None, sync: true };
        let (model, i18n) = (self.model.clone(), self.i18n.clone());
        let browser = cx.new(|cx| PhoneBrowser::new(model, i18n, device.clone(), mode, start, window, cx));
        let sub = cx.subscribe_in(&browser, window, move |this, _, ev: &BrowserEvent, window, cx| match ev {
            BrowserEvent::Cancel => this.open_sync(window, cx),
            BrowserEvent::Send { dest_dir } => {
                let op = SyncOp::Add { device: device.clone(), local: local.clone(), dest_dir: dest_dir.clone() };
                let req = this.model.update(cx, |m, _| m.sync(op));
                if req.is_none() {
                    this.sync_toast("main.no_daemon", window, cx);
                }
                this.open_sync_tracking(req, window, cx);
            }
            BrowserEvent::PasteFiles { .. } => {}
        });
        self.show(Page::SyncDest { browser, _sub: sub });
        cx.notify();
    }
}
