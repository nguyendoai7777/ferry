//! Cột trái của cửa sổ chính + hàng cập nhật (ferry-gd2_01). Tách từ `main_window.rs` (D-31).

use std::rc::Rc;

use ferry_core::ipc::UpdateView;
use materiant::gpui_kit::{AnyElement, Context, IntoElement};

use super::MainWindow;
use crate::views::side_nav::{NavItem, SideNav, UpdateRow};

impl MainWindow {
    /// Cột trái. Vùng kéo cửa sổ của đầu cột nằm ở [`Render::render`] (dải sau cột), không trong cột.
    pub(super) fn render_nav(&self, cx: &mut Context<Self>) -> AnyElement {
        let (w1, w2) = (cx.weak_entity(), cx.weak_entity());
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
