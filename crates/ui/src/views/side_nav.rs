//! Cột điều hướng trái của cửa sổ chính, theo cột trái của Groovex (`groove/crates/groove-app/src/views/side_nav.rs`):
//! đầu cột cao 36 px có tên app (vùng kéo cửa sổ nằm ở `MainWindow`, sau cột), các mục cao 42 px với vạch trái 3 px trượt
//! theo mục đang chọn (`materiant::tabs::InkBar`), Cài đặt ở đáy cột. Mỗi hàng là một nút: Tab đi qua từng hàng, Enter /
//! Space chọn, vòng focus khi đi bằng phím. Không có nút thu cột như Groovex: ferry chỉ có hai mục, cửa sổ nhỏ.

use std::rc::Rc;
use std::time::Duration;

use materiant::effect::ripple::{RippleConfig, RippleExt};
use materiant::gpui_kit::base::Button;
// `#[derive(IntoElement)]` trỏ crate `gpui`; bản không test chỉ có `materiant::gpui_kit`.
use materiant::gpui_kit as gpui;
use materiant::gpui_kit::prelude::*;
use materiant::gpui_kit::{
    Animation, AnimationExt, AnyElement, App, ClickEvent, ElementId, Hsla, IntoElement, ParentElement, RenderOnce,
    SharedString, Styled, Transformation, Window, div, percentage, px, relative, svg, transparent_black,
};
use materiant::style::ActiveTokens;
use materiant::tabs::InkBar;
use materiant::theme::color::hex;
use materiant::theme::{ActiveTheme, Neutral};

use crate::assets::FerryIcon;
use crate::platform::window_controls;

pub const WIDTH: f32 = 200.;
pub const HEADER_HEIGHT: f32 = 36.;
pub const ITEM_HEIGHT: f32 = 42.;
pub const ACTIVE_BAR: f32 = 3.;
const ICON_SIZE: f32 = 18.;

/// Mục điều hướng chính. Thêm điện thoại / chọn thư mục đích là luồng con mở từ trang Gửi (có nút lùi riêng) nên không
/// thành mục ở đây.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavItem {
    /// Vùng thả + khay chờ + hàng đợi (PROTOCOL 4.2).
    Send,
    /// Danh sách thiết bị: điện thoại đã ghép, ghép lại / đổi tên / xoá, duyệt tệp trên máy (4.3).
    Devices,
    /// Đồng bộ thư mục máy → điện thoại (W-14).
    Sync,
}

impl NavItem {
    pub const ALL: [NavItem; 3] = [NavItem::Send, NavItem::Devices, NavItem::Sync];

    pub fn icon(self) -> FerryIcon {
        match self {
            NavItem::Send => FerryIcon::Send,
            NavItem::Devices => FerryIcon::Phone,
            NavItem::Sync => FerryIcon::FolderSync,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            NavItem::Send => "nav.send",
            NavItem::Devices => "nav.devices",
            NavItem::Sync => "nav.sync",
        }
    }
}

/// Mục đang tô sáng.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Active {
    Item(NavItem),
    Settings,
}

type Handler<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;

/// ferry-gd2_01: hàng "Cập nhật lên v<x>" ngay trên Cài đặt, chỉ khi có bản mới. Chữ + phím tắt đã dịch ở cửa sổ chính.
pub struct UpdateRow {
    pub label: SharedString,
    /// "⌘D" / "Ctrl+D" — `None` khi đang tải / cài (bấm không làm gì thêm).
    pub shortcut: Option<SharedString>,
    pub on_click: Rc<dyn Fn(&mut Window, &mut App)>,
}

#[derive(IntoElement)]
pub struct SideNav {
    title: SharedString,
    active: Active,
    /// Nhãn đã dịch theo [`NavItem::ALL`], rồi nhãn Cài đặt.
    labels: Vec<SharedString>,
    settings_label: SharedString,
    on_select: Handler<NavItem>,
    on_settings: Handler<()>,
    update: Option<UpdateRow>,
    /// Tiến trình 0..=1 cho mục "Gửi tệp" khi đang có tệp truyền (tô nền nhẹ theo % bề ngang như taskbar Windows).
    send_progress: Option<f32>,
    /// Có cặp đồng bộ đang quét / gửi ⇒ mũi tên sync của mục "Đồng bộ thư mục" xoay tròn.
    syncing: bool,
}

impl SideNav {
    /// Hàng cập nhật (ferry-gd2_01); `None` ⇒ không có.
    pub fn update(mut self, row: Option<UpdateRow>) -> SideNav {
        self.update = row;
        self
    }

    /// Tiến trình truyền hiện tại (0..=1) cho mục Gửi tệp; `None` ⇒ không tô nền tiến trình.
    pub fn send_progress(mut self, progress: Option<f32>) -> SideNav {
        self.send_progress = progress;
        self
    }

    /// Đang có cặp thư mục đồng bộ ⇒ xoay phần mũi tên sync của icon Đồng bộ thư mục.
    pub fn syncing(mut self, syncing: bool) -> SideNav {
        self.syncing = syncing;
        self
    }

    pub fn new(
        title: SharedString,
        active: Active,
        labels: Vec<SharedString>,
        settings_label: SharedString,
        on_select: impl Fn(NavItem, &mut Window, &mut App) + 'static,
        on_settings: impl Fn(&mut Window, &mut App) + 'static,
    ) -> SideNav {
        SideNav {
            title,
            active,
            labels,
            settings_label,
            on_select: Rc::new(on_select),
            on_settings: Rc::new(move |(), window, cx| on_settings(window, cx)),
            update: None,
            send_progress: None,
            syncing: false,
        }
    }
}

impl RenderOnce for SideNav {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors().clone();
        let header = div()
            .h(px(HEADER_HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .px_4()
            // macOS: hàng này là chỗ của đèn giao thông (`window_controls::traffic_lights`), không lặp tên app — thanh menu
            // của hệ thống đã ghi "Ferry" (chủ dự án 11/11/2026).
            .when(!window_controls::NATIVE_CAPTION_BUTTONS, |d| {
                d.child(div().flex_1().min_w_0().truncate().text_color(c.text).child(self.title))
            });

        let (send_progress, syncing) = (self.send_progress, self.syncing);
        let items: Vec<AnyElement> = NavItem::ALL
            .iter()
            .enumerate()
            .map(|(ix, &item)| {
                let on_select = self.on_select.clone();
                let progress = (item == NavItem::Send).then_some(send_progress).flatten();
                let spin_sync = item == NavItem::Sync && syncing;
                let extra = (progress.is_some() || spin_sync)
                    .then_some(NavExtra { shortcut: None, accent: false, progress, spin_sync });
                nav_button(
                    ("side-nav-item", ix),
                    item.icon(),
                    self.labels.get(ix).cloned().unwrap_or_default(),
                    self.active == Active::Item(item),
                    Rc::new(move |(), window, cx| on_select(item, window, cx)),
                    extra,
                    window,
                    cx,
                )
            })
            .collect();
        // Vạch của mục đang chọn: một phần tử trượt giữa các hàng (hàng cao đều nên khỏi đo).
        let ink = NavItem::ALL.iter().position(|&item| self.active == Active::Item(item)).map(|ix| {
            InkBar::new("side-nav-ink", ix as f32 * ITEM_HEIGHT, ITEM_HEIGHT)
                .vertical()
                .thickness(ACTIVE_BAR)
                .color(c.primary)
                .build(window, cx)
        });
        let settings = nav_button(
            ("side-nav-settings", 0),
            FerryIcon::Settings,
            self.settings_label,
            self.active == Active::Settings,
            self.on_settings,
            None,
            window,
            cx,
        );
        // Bản mới: icon màu nhấn để dễ thấy, phím tắt mờ ở cuối hàng.
        let update = self.update.map(|row| {
            let on_click = row.on_click;
            nav_button(
                ("side-nav-update", 0),
                FerryIcon::Update,
                row.label,
                false,
                Rc::new(move |(), window, cx| on_click(window, cx)),
                Some(NavExtra { shortcut: row.shortcut, accent: true, progress: None, spin_sync: false }),
                window,
                cx,
            )
        });
        // Cài đặt ở đáy không dùng chung vạch trượt với các mục trên: tự vẽ vạch khi đang mở.
        let settings_bar = (self.active == Active::Settings)
            .then(|| div().absolute().top_0().left_0().bottom_0().w(px(ACTIVE_BAR)).bg(c.primary));

        div()
            .id("side-nav")
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(side_nav_surface(cx))
            .child(header)
            .child(div().relative().flex_1().flex().flex_col().overflow_hidden().children(items).children(ink))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .border_t_1()
                    .border_color(c.border.opacity(0.3))
                    .children(update)
                    .child(div().relative().child(settings).children(settings_bar)),
            )
    }
}

/// Nền cột trái: một bậc tối / sáng hơn nội dung (cửa sổ đục, không mờ như Groovex).
pub fn side_nav_surface(cx: &App) -> Hsla {
    cx.theme().colors().layer(Neutral::N50)
}

/// Màu một hàng như Groovex: đang chọn = icon màu nhấn + chữ chính; còn lại = `muted`, rê sáng lên, nền và vạch trái nhạt.
#[derive(Clone, Copy)]
struct NavInk {
    icon: Hsla,
    label: Hsla,
    hover: Hsla,
    hover_bar: Hsla,
    active_bg: Hsla,
    hover_bg: Hsla,
}

impl NavInk {
    fn resolve(active: bool, cx: &App) -> NavInk {
        let theme = cx.theme();
        let c = theme.colors();
        let secondary: Hsla = if theme.is_dark() { hex(0xd4d4d8).into() } else { c.text };
        NavInk {
            icon: if active { c.primary } else { c.muted },
            label: if active { c.text } else { c.muted },
            hover: secondary,
            hover_bar: c.border.opacity(0.7),
            active_bg: c.layer(Neutral::N200),
            hover_bg: c.layer(Neutral::N100),
        }
    }
}

/// Phần thêm của một hàng cột trái: phím tắt ở cuối, icon màu nhấn, dải nền tiến trình (0..=1), hoặc xoay mũi tên sync.
struct NavExtra {
    shortcut: Option<SharedString>,
    accent: bool,
    progress: Option<f32>,
    spin_sync: bool,
}

/// Một hàng cao 42 px toàn bề ngang, vạch trái 3 px: icon + chữ (+ phím tắt mờ ở cuối).
#[allow(clippy::too_many_arguments)]
fn nav_button(
    id: (&'static str, usize),
    icon: FerryIcon,
    label: SharedString,
    active: bool,
    on_click: Handler<()>,
    extra: Option<NavExtra>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let mut ink = NavInk::resolve(active, cx);
    if extra.as_ref().is_some_and(|e| e.accent) {
        ink.icon = cx.theme().colors().primary;
    }
    let spin_sync = extra.as_ref().is_some_and(|e| e.spin_sync) && !cx.reduce_motion();
    let progress = extra.as_ref().and_then(|e| e.progress).map(|p| p.clamp(0.0, 1.0)).filter(|&p| p > 0.0);
    let shortcut = extra.and_then(|e| e.shortcut);
    let primary = cx.theme().colors().primary;
    let progress_fill = primary.opacity(if cx.theme().is_dark() { 0.16 } else { 0.14 });
    let muted = cx.theme().colors().muted;
    let caption = cx.theme().caption_size();
    let element_id = ElementId::from((SharedString::from(id.0), id.1));
    let focus = window
        .use_keyed_state(ElementId::from((SharedString::from(format!("{}-focus", id.0)), id.1)), cx, |_, cx| {
            cx.focus_handle()
        })
        .read(cx)
        .clone();
    let ring = materiant::style::focus_visible(&focus, window, cx);
    let group = SharedString::from(format!("{}-{}-group", id.0, id.1));
    let glyph: AnyElement = if spin_sync {
        // Thư mục đứng yên; phần mũi tên sync tâm (17, 16) của lưới 24×24 dời về (12, 12) rồi đặt lệch (+5, +4) × 18/24
        // để xoay tròn đúng tâm mũi tên mà không lệch nét.
        let base = svg()
            .path(FerryIcon::FolderSyncBase.path())
            .size(px(ICON_SIZE))
            .text_color(ink.icon)
            .when(!active, |s| s.group_hover(group.clone(), move |s| s.text_color(ink.hover)));
        let arrows = svg()
            .path(FerryIcon::FolderSyncArrows.path())
            .absolute()
            .left(px(5.0 * ICON_SIZE / 24.0))
            .top(px(4.0 * ICON_SIZE / 24.0))
            .size(px(ICON_SIZE))
            .text_color(ink.icon)
            .when(!active, |s| s.group_hover(group.clone(), move |s| s.text_color(ink.hover)))
            .with_animation(
                "side-nav-sync-spin",
                Animation::new(Duration::from_millis(1200)).repeat(),
                |el, delta| el.with_transformation(Transformation::rotate(percentage(1.0 - delta))),
            );
        div().relative().flex_none().size(px(ICON_SIZE)).child(base).child(arrows).into_any_element()
    } else {
        svg()
            .path(icon.path())
            .flex_none()
            .size(px(ICON_SIZE))
            .text_color(ink.icon)
            .when(!active, |s| s.group_hover(group.clone(), move |s| s.text_color(ink.hover)))
            .into_any_element()
    };
    Button::new(element_id)
        .track_focus(&focus)
        .selected(active)
        .accessibility_label(label.clone())
        .relative()
        .overflow_hidden()
        .group(group.clone())
        .w_full()
        .h(px(ITEM_HEIGHT))
        .flex_none()
        .flex()
        .items_center()
        .cursor_pointer()
        .border_l(px(ACTIVE_BAR))
        .border_color(transparent_black())
        .justify_start()
        .gap(px(12.))
        .pl(px(13.))
        .pr_4()
        .when(active, |d| d.bg(ink.active_bg))
        .when(!active, |d| d.hover(move |s| s.bg(ink.hover_bg).border_color(ink.hover_bar)))
        .on_click(move |_: &ClickEvent, window, cx| on_click((), window, cx))
        .when_some(progress, |d, p| {
            d.child(div().absolute().top_0().bottom_0().left_0().w(relative(p)).bg(progress_fill))
        })
        .child(
            div()
                .id(ElementId::from((SharedString::from(format!("{}-ripple", id.0)), id.1)))
                .absolute()
                .inset_0()
                .ripple(RippleConfig::default()),
        )
        .child(glyph)
        .when(ring, |d| {
            d.child(
                div()
                    .absolute()
                    .top(px(2.))
                    .bottom(px(2.))
                    .left(px(2.))
                    .right(px(2.))
                    .border_2()
                    .rounded(px(4.))
                    .border_color(cx.focus_ring_color()),
            )
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_sm()
                .line_height(px(20.))
                .text_color(ink.label)
                .when(!active, |t| t.group_hover(group.clone(), move |s| s.text_color(ink.hover)))
                .child(label),
        )
        .children(shortcut.map(|k| div().flex_none().text_size(caption).text_color(muted).child(k)))
        .into_any_element()
}
