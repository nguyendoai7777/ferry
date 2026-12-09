//! Trang ghi được vào lịch sử Lùi và cách mở lại cửa sổ như lần trước (tách từ `main_window.rs`, D-31).

use std::collections::HashSet;

use ferry_core::device::DeviceId;
use ferry_core::view::{PageState, ViewState, WindowState};
use materiant::gpui_kit::{Window, WindowBounds};

/// Trang ghi được vào lịch sử Lùi (như lịch sử của trình duyệt). Luồng tạm (chọn nơi gửi, Thêm điện thoại) không vào
/// lịch sử: xong / huỷ là về trang trước nó.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Route {
    Main,
    Devices,
    Library(DeviceId),
    Settings,
    Sync,
}

impl Route {
    pub(super) fn to_state(&self) -> PageState {
        match self {
            Route::Main => PageState::Main,
            Route::Devices => PageState::Devices,
            Route::Library(device) => PageState::Library { device: device.clone() },
            Route::Settings => PageState::Settings,
            Route::Sync => PageState::Sync,
        }
    }

    pub(super) fn from_state(p: &PageState) -> Option<Route> {
        match p {
            PageState::Main => Some(Route::Main),
            PageState::Devices => Some(Route::Devices),
            PageState::Library { device } => Some(Route::Library(device.clone())),
            PageState::Settings => Some(Route::Settings),
            PageState::Sync => Some(Route::Sync),
            PageState::Browse | PageState::AddPhone { .. } => None,
        }
    }
}

/// Trang mở lại + lịch sử Lùi: thư viện của máy không còn ghép ⇒ Danh sách thiết bị (và bỏ khỏi lịch sử); bước chọn
/// nơi gửi chỉ mở lại khi `can_browse` (còn khay chờ, đúng máy đang chọn), không thì trang Gửi.
pub(super) fn plan_restore(view: &ViewState, paired: &HashSet<DeviceId>, can_browse: bool) -> (PageState, Vec<Route>) {
    let usable = |p: &PageState| !matches!(p, PageState::Library { device } if !paired.contains(device));
    let mut page = if usable(&view.page) { view.page.clone() } else { PageState::Devices };
    if page == PageState::Browse && !can_browse {
        page = PageState::Main;
    }
    let mut history: Vec<Route> = view.history.iter().filter(|p| usable(p)).filter_map(Route::from_state).collect();
    history.dedup();
    let current = Route::from_state(&page);
    while current.is_some() && history.last() == current.as_ref() {
        history.pop();
    }
    (page, history)
}

/// Khung cửa sổ hiện tại (phóng to ⇒ khung khi khôi phục). Wayland không cho biết / đặt vị trí: chỉ cỡ có nghĩa.
pub(super) fn window_state(window: &Window) -> WindowState {
    let (b, maximized) = match window.window_bounds() {
        WindowBounds::Windowed(b) => (b, false),
        WindowBounds::Maximized(b) | WindowBounds::Fullscreen(b) => (b, true),
    };
    WindowState {
        x: b.origin.x.into(),
        y: b.origin.y.into(),
        width: b.size.width.into(),
        height: b.size.height.into(),
        maximized,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferry_core::view::PageState;

    fn dev(s: &str) -> DeviceId {
        DeviceId(s.into())
    }

    #[test]
    fn restore_keeps_pages_of_paired_phones() {
        let paired = HashSet::from([dev("p")]);
        let view = ViewState {
            page: PageState::Library { device: dev("p") },
            history: vec![PageState::Main, PageState::Settings, PageState::Devices],
            ..ViewState::default()
        };
        let (page, history) = plan_restore(&view, &paired, false);
        assert_eq!(page, PageState::Library { device: dev("p") });
        assert_eq!(history, [Route::Main, Route::Settings, Route::Devices]);
        for r in &history {
            assert_eq!(Route::from_state(&r.to_state()).as_ref(), Some(r));
        }
    }

    #[test]
    fn forgotten_phone_falls_back_to_the_devices_page() {
        let view = ViewState {
            page: PageState::Library { device: dev("gone") },
            history: vec![PageState::Main, PageState::Library { device: dev("gone") }, PageState::Devices],
            ..ViewState::default()
        };
        let (page, history) = plan_restore(&view, &HashSet::new(), false);
        assert_eq!(page, PageState::Devices);
        // Lùi không về chính trang đang đứng, không về thư viện đã mất.
        assert_eq!(history, [Route::Main]);
    }

    #[test]
    fn choosing_a_destination_reopens_only_with_a_tray() {
        let view = ViewState { page: PageState::Browse, history: vec![PageState::Main], ..ViewState::default() };
        assert_eq!(plan_restore(&view, &HashSet::new(), true).0, PageState::Browse);
        let (page, history) = plan_restore(&view, &HashSet::new(), false);
        assert_eq!(page, PageState::Main);
        assert!(history.is_empty());
    }
}
