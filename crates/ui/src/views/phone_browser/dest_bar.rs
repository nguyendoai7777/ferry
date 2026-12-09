//! Thanh dưới của chế độ chọn đích (PROTOCOL 4.6): "Thư mục mới", tóm tắt "Gửi … vào: …", Huỷ, "Gửi vào đây". Cùng thanh
//! cho chọn chỗ đặt thư mục đồng bộ (W-14, `sync`). Tách từ `mod.rs` (D-31).

use materiant::button::{Button, Size};
use materiant::gpui_kit::prelude::*;
use materiant::gpui_kit::{AnyElement, Context, IntoElement, SharedString, div};
use materiant::theme::ActiveTheme;

use super::{BrowserEvent, Location, PhoneBrowser};
use crate::fmt;

impl PhoneBrowser {
    pub(super) fn dest_bar(&self, what: &str, bytes: Option<u64>, sync: bool, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors().clone();
        let dest = self.destination_label();
        let summary = match (sync, bytes) {
            (true, _) => self.i18n.t_args("browser.sync_summary", &[("what", what), ("dest", &dest)]),
            (false, Some(b)) => self.i18n.t_args(
                "browser.send_summary_size",
                &[("what", what), ("size", &fmt::size(b, self.i18n.language())), ("dest", &dest)],
            ),
            (false, None) => self.i18n.t_args("browser.send_summary", &[("what", what), ("dest", &dest)]),
        };
        let can_send = self.at.is_destination() && !self.offline;
        let in_other = !self.at.is_destination();
        let left = Button::new("br-new-folder", self.i18n.t("browser.new_folder"))
            .size(Size::Sm)
            .outlined()
            .disabled(in_other)
            .on_click(cx.listener(|this, _, window, cx| {
                if let Location::Dir(p) = this.at.clone() {
                    this.start_new_folder(p, true, window, cx);
                }
            }));
        let text = if in_other { self.i18n.t("browser.no_dest_here").to_owned() } else { summary };
        div()
            .flex()
            .items_center()
            .gap_3()
            .px_4()
            .py_2()
            .border_t_1()
            .border_color(c.border)
            .child(left)
            .child(div().flex_1().min_w_0().truncate().text_sm().text_color(c.muted).child(SharedString::from(text)))
            .child(
                Button::new("br-cancel", self.i18n.t("browser.cancel"))
                    .size(Size::Sm)
                    .outlined()
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(BrowserEvent::Cancel))),
            )
            .child(
                Button::new("br-send", self.i18n.t(if sync { "browser.sync_here" } else { "browser.send_here" }))
                    .size(Size::Sm)
                    .disabled(!can_send)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(dest) = this.destination() {
                            let dest_dir = dest.to_owned();
                            cx.emit(BrowserEvent::Send { dest_dir });
                        }
                    })),
            )
            .into_any_element()
    }
}
