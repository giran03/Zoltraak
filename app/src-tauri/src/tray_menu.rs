//! Native Win32 Layered Window tray menu (zero WebView, theme-synced, DPI-aware).
//!
//! Replaces the WebView2 popup so opening the tray menu takes < 2 ms, uses < 1 MB
//! while open and 0 MB when closed, never wakes `msedgewebview2.exe`, and mirrors
//! the main app's exact appearance tokens, corner radius, density, and font mode.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{OnceLock, RwLock};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, PhysicalPosition, Rect};
use zoltraak_core::Supervisor;

/// Logical dimensions; scaled per-monitor by `dpi / 96.0`.
const WIDTH: f64 = 240.0;
const PAD: f64 = 6.0;
const HEADER_H: f64 = 24.0;
const SEP_H: f64 = 9.0;
const GAP: f64 = 8.0;
/// Guard against immediate reopen when the user clicks the tray icon to dismiss.
const REOPEN_GUARD_MS: u64 = 250;

static CLOSED_AT_MS: AtomicU64 = AtomicU64::new(0);
static MENU_OPEN: AtomicBool = AtomicBool::new(false);
static MENU_HWND: AtomicIsize = AtomicIsize::new(0);
static THEME_STATE: OnceLock<RwLock<TrayTheme>> = OnceLock::new();
static THEME_PATH: OnceLock<PathBuf> = OnceLock::new();

fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

/// A rectangle in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Area {
    fn right(&self) -> f64 {
        self.x + self.w
    }
    fn bottom(&self) -> f64 {
        self.y + self.h
    }
    fn cx(&self) -> f64 {
        self.x + self.w / 2.0
    }
    fn cy(&self) -> f64 {
        self.y + self.h / 2.0
    }
}

fn clamp(value: f64, low: f64, high: f64) -> f64 {
    if high < low { low } else { value.max(low).min(high) }
}

/// Top-left corner for a menu of `size`, opened from `icon`.
///
/// `work` is the monitor area the taskbar leaves free. The menu sits against
/// that edge and its near corner lines up with the icon, extending toward
/// whichever side has room, so it can never land on top of the icon.
pub fn place(icon: Area, work: Area, size: (f64, f64), gap: f64) -> (f64, f64) {
    let (w, h) = size;
    let (x, y);
    if icon.cy() >= work.bottom() {
        y = work.bottom().min(icon.y) - h - gap;
        x = horizontal(icon, work, w);
    } else if icon.cy() <= work.y {
        y = work.y.max(icon.bottom()) + gap;
        x = horizontal(icon, work, w);
    } else if icon.cx() >= work.right() {
        x = work.right().min(icon.x) - w - gap;
        y = vertical(icon, work, h);
    } else if icon.cx() <= work.x {
        x = work.x.max(icon.right()) + gap;
        y = vertical(icon, work, h);
    } else {
        y = icon.y - h - gap;
        x = horizontal(icon, work, w);
    }
    (
        clamp(x, work.x + gap, work.right() - w - gap),
        clamp(y, work.y + gap, work.bottom() - h - gap),
    )
}

fn horizontal(icon: Area, work: Area, w: f64) -> f64 {
    if icon.cx() + w <= work.right() { icon.cx() } else { icon.cx() - w }
}

fn vertical(icon: Area, work: Area, h: f64) -> f64 {
    if icon.cy() + h <= work.bottom() { icon.cy() } else { icon.cy() - h }
}

fn physical_area(rect: &Rect) -> Area {
    let position = rect.position.to_physical::<f64>(1.0);
    let size = rect.size.to_physical::<f64>(1.0);
    Area { x: position.x, y: position.y, w: size.width, h: size.height }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Rgb(u8, u8, u8);

impl Rgb {
    fn parse_hex(hex: &str) -> Option<Self> {
        let s = hex.trim().strip_prefix('#')?;
        if s.len() != 6 {
            return None;
        }
        let r = u8::from_str_radix(&s[0..2], 16).ok()?;
        let g = u8::from_str_radix(&s[2..4], 16).ok()?;
        let b = u8::from_str_radix(&s[4..6], 16).ok()?;
        Some(Self(r, g, b))
    }

    fn blend(self, fg: Self, alpha: f64) -> Self {
        let a = alpha.clamp(0.0, 1.0);
        let inv = 1.0 - a;
        Self(
            (self.0 as f64 * inv + fg.0 as f64 * a).round() as u8,
            (self.1 as f64 * inv + fg.1 as f64 * a).round() as u8,
            (self.2 as f64 * inv + fg.2 as f64 * a).round() as u8,
        )
    }

    fn colorref(self) -> u32 {
        (self.0 as u32) | ((self.1 as u32) << 8) | ((self.2 as u32) << 16)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct TrayPalette {
    panel: Rgb,
    panel_face: Rgb,
    edge: Rgb,
    edge_strong: Rgb,
    ink: Rgb,
    ink_faint: Rgb,
    route: Rgb,
    clear: Rgb,
    caution: Rgb,
    danger: Rgb,
}

impl TrayPalette {
    fn default_dark() -> Self {
        Self {
            panel: Rgb(0x16, 0x1a, 0x17),
            panel_face: Rgb(0x1e, 0x23, 0x20),
            edge: Rgb(0x33, 0x3b, 0x35),
            edge_strong: Rgb(0x4c, 0x56, 0x4e),
            ink: Rgb(0xe9, 0xed, 0xe7),
            ink_faint: Rgb(0x86, 0x8e, 0x84),
            route: Rgb(0x56, 0xa2, 0xf0),
            clear: Rgb(0x35, 0xc4, 0x6f),
            caution: Rgb(0xe8, 0xa3, 0x17),
            danger: Rgb(0xf1, 0x59, 0x5e),
        }
    }

    fn default_light() -> Self {
        Self {
            panel: Rgb(0xd7, 0xdc, 0xd2),
            panel_face: Rgb(0xe6, 0xea, 0xe0),
            edge: Rgb(0xa7, 0xaf, 0xa0),
            edge_strong: Rgb(0x7b, 0x84, 0x76),
            ink: Rgb(0x16, 0x1a, 0x14),
            ink_faint: Rgb(0x4f, 0x57, 0x49),
            route: Rgb(0x15, 0x60, 0xc4),
            clear: Rgb(0x08, 0x66, 0x33),
            caution: Rgb(0x7a, 0x4c, 0x00),
            danger: Rgb(0xb0, 0x1b, 0x18),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct TrayTheme {
    palette: TrayPalette,
    radius: String,
    density: String,
    font_mode: String,
    theme_mode: String,
    from_frontend: bool,
}

impl Default for TrayTheme {
    fn default() -> Self {
        Self {
            palette: TrayPalette::default_dark(),
            radius: "bevel".into(),
            density: "default".into(),
            font_mode: "default".into(),
            theme_mode: "system".into(),
            from_frontend: false,
        }
    }
}

impl TrayTheme {
    fn item_height(&self) -> f64 {
        match self.density.as_str() {
            "compact" => 30.0,
            "comfortable" => 38.0,
            _ => 34.0,
        }
    }

    fn card_radius(&self) -> f64 {
        match self.radius.as_str() {
            "sharp" => 0.0,
            "modern" => 12.0,
            "rounded" => 16.0,
            _ => 8.0,
        }
    }

    fn item_radius(&self) -> f64 {
        match self.radius.as_str() {
            "sharp" => 0.0,
            "modern" => 6.0,
            "rounded" => 9.0,
            _ => 3.0,
        }
    }
}

fn theme_lock() -> &'static RwLock<TrayTheme> {
    THEME_STATE.get_or_init(|| RwLock::new(TrayTheme::default()))
}

pub fn init(app: &AppHandle) {
    if let Ok(dir) = app.path().app_data_dir() {
        let path = dir.join("tray-theme.json");
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(saved) = serde_json::from_str::<TrayTheme>(&raw) {
                if let Ok(mut guard) = theme_lock().write() {
                    *guard = saved;
                }
            }
        }
        let _ = THEME_PATH.set(path);
    }
}

pub fn sync_theme(guide_theme: &serde_json::Value) {
    let Some(obj) = guide_theme.as_object() else { return };
    let colors = obj.get("colors").and_then(|v| v.as_object());
    let geometry = obj.get("geometry").and_then(|v| v.as_object());

    let mut next = theme_lock().read().map(|g| g.clone()).unwrap_or_default();
    if let Some(c) = colors {
        let hex = |k: &str, fallback: Rgb| -> Rgb {
            c.get(k).and_then(|v| v.as_str()).and_then(Rgb::parse_hex).unwrap_or(fallback)
        };
        next.palette = TrayPalette {
            panel: hex("panel", next.palette.panel),
            panel_face: hex("panelFace", next.palette.panel_face),
            edge: hex("edge", next.palette.edge),
            edge_strong: hex("edgeStrong", next.palette.edge_strong),
            ink: hex("ink", next.palette.ink),
            ink_faint: hex("inkFaint", next.palette.ink_faint),
            route: hex("route", next.palette.route),
            clear: hex("clear", next.palette.clear),
            caution: hex("caution", next.palette.caution),
            danger: hex("danger", next.palette.danger),
        };
        next.from_frontend = true;
    }
    if let Some(g) = geometry {
        if let Some(r) = g.get("radius").and_then(|v| v.as_str()) {
            next.radius = r.to_string();
        }
        if let Some(d) = g.get("density").and_then(|v| v.as_str()) {
            next.density = d.to_string();
        }
        if let Some(f) = g.get("fontMode").and_then(|v| v.as_str()) {
            next.font_mode = f.to_string();
        }
        if let Some(m) = g.get("themeMode").and_then(|v| v.as_str()) {
            next.theme_mode = m.to_string();
        }
    }

    if let Ok(mut guard) = theme_lock().write() {
        *guard = next.clone();
    }
    if let Some(path) = THEME_PATH.get() {
        if let Ok(json) = serde_json::to_string(&next) {
            let _ = std::fs::write(path, json);
        }
    }
    refresh_open();
}

pub fn refresh_open() {
    #[cfg(windows)]
    {
        let hwnd = MENU_HWND.load(Ordering::SeqCst);
        if hwnd != 0 && MENU_OPEN.load(Ordering::SeqCst) {
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                    hwnd as windows_sys::Win32::Foundation::HWND,
                    win32::WM_APP_REFRESH,
                    0,
                    0,
                );
            }
        }
    }
}

pub fn dismiss_open() {
    #[cfg(windows)]
    {
        let hwnd = MENU_HWND.load(Ordering::SeqCst);
        if hwnd != 0 && MENU_OPEN.load(Ordering::SeqCst) {
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                    hwnd as windows_sys::Win32::Foundation::HWND,
                    windows_sys::Win32::UI::WindowsAndMessaging::WM_CLOSE,
                    0,
                    0,
                );
            }
        }
    }
}

/// Entry point for a right-click on the tray icon. `cursor` stands in for
/// icons Windows reports no usable rect for (e.g. in the overflow flyout).
pub fn toggle(app: &AppHandle, rect: &Rect, cursor: PhysicalPosition<f64>) {
    if MENU_OPEN.load(Ordering::SeqCst) {
        dismiss_open();
        return;
    }
    let closed = CLOSED_AT_MS.load(Ordering::Relaxed);
    if closed != 0 && now_ms().saturating_sub(closed) < REOPEN_GUARD_MS {
        return;
    }

    let mut icon = physical_area(rect);
    if icon.w < 1.0 || icon.h < 1.0 {
        icon = Area { x: cursor.x, y: cursor.y, w: 1.0, h: 1.0 };
    }

    #[cfg(windows)]
    {
        let app = app.clone();
        std::thread::spawn(move || win32::run_menu(app, icon));
    }
    #[cfg(not(windows))]
    {
        let _ = (app, icon);
    }
}

#[cfg(windows)]
mod win32 {
    use super::*;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{BOOL, COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CLEARTYPE_QUALITY,
        CLIP_DEFAULT_PRECIS, CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET,
        DEFAULT_PITCH, DIB_RGB_COLORS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER,
        DeleteDC, DeleteObject, DrawTextW, FF_DONTCARE, FW_MEDIUM, FW_SEMIBOLD, GdiFlush, HBITMAP,
        HFONT, HGDIOBJ, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, OUT_TT_PRECIS,
        SelectObject, SetBkMode, SetTextColor, TRANSPARENT, GetMonitorInfoW,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, KEY_READ, REG_DWORD, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
    };
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_DOWN,
        VK_ESCAPE, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON, VK_RETURN, VK_SPACE, VK_UP,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
        GetWindowLongPtrW, GWLP_USERDATA, KillTimer, MSG, PostQuitMessage, RegisterClassExW,
        SPI_GETCLIENTAREAANIMATION, SW_SHOW, SetForegroundWindow, SetTimer,
        SetWindowLongPtrW, ShowWindow, SystemParametersInfoW, TranslateMessage, ULW_ALPHA,
        UpdateLayeredWindow, WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CLOSE, WM_DESTROY, WM_KEYDOWN,
        WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCCREATE,
        WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_POPUP,
    };

    pub const WM_APP_REFRESH: u32 = WM_APP + 1;
    const WM_MOUSELEAVE: u32 = 0x02A3;
    const TIMER_OUTSIDE_CLICK: usize = 1;
    const TIMER_FADE: usize = 2;

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum IconKind {
        Window,
        Folder,
        Throttle,
        Quit,
    }

    struct MenuItem {
        action: &'static str,
        label: String,
        badge: Option<String>,
        icon: IconKind,
        danger: bool,
        separator_before: bool,
        rect: RECT,
    }

    struct MenuState {
        app: AppHandle,
        hwnd: HWND,
        icon: Area,
        scale: f64,
        theme: TrayTheme,
        throttled: bool,
        width_px: i32,
        height_px: i32,
        items: Vec<MenuItem>,
        hovered: Option<usize>,
        pressed: Option<usize>,
        focused_idx: Option<usize>,
        tracking_mouse: bool,
        activated: bool,
        opened_at: Instant,
        fade_alpha: u8,
        animate_fade: bool,
        selected_action: Option<&'static str>,
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn system_uses_light_theme() -> bool {
        unsafe {
            let subkey = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
            let value_name = wide("AppsUseLightTheme");
            let mut hkey = null_mut();
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
                return false;
            }
            let mut data: u32 = 0;
            let mut data_len: u32 = size_of::<u32>() as u32;
            let mut reg_type: u32 = 0;
            let status = RegQueryValueExW(
                hkey,
                value_name.as_ptr(),
                null(),
                &mut reg_type,
                &mut data as *mut u32 as *mut u8,
                &mut data_len,
            );
            RegCloseKey(hkey);
            status == 0 && reg_type == REG_DWORD && data != 0
        }
    }

    fn effective_theme() -> TrayTheme {
        let mut t = theme_lock().read().map(|g| g.clone()).unwrap_or_default();
        if t.theme_mode == "system" || !t.from_frontend {
            if !t.from_frontend {
                t.palette = if system_uses_light_theme() {
                    TrayPalette::default_light()
                } else {
                    TrayPalette::default_dark()
                };
            }
        }
        t
    }

    fn is_throttled(app: &AppHandle) -> bool {
        app.try_state::<Supervisor>()
            .and_then(|s| s.settings().bandwidth_limit_bytes_per_sec)
            .is_some()
    }

    fn animations_enabled() -> bool {
        let mut enabled: BOOL = 1;
        unsafe {
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut enabled as *mut _ as *mut c_void, 0);
        }
        enabled != 0
    }

    fn monitor_metrics(icon: Area) -> (Area, f64) {
        unsafe {
            let pt = POINT { x: icon.cx().round() as i32, y: icon.cy().round() as i32 };
            let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..std::mem::zeroed() };
            let work = if GetMonitorInfoW(hmon, &mut mi) != 0 {
                let r = mi.rcWork;
                Area {
                    x: r.left as f64,
                    y: r.top as f64,
                    w: (r.right - r.left) as f64,
                    h: (r.bottom - r.top) as f64,
                }
            } else {
                Area { x: 0.0, y: 0.0, w: 1920.0, h: 1040.0 }
            };
            let mut dpi_x: u32 = 96;
            let mut dpi_y: u32 = 96;
            let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
            let scale = (dpi_x.max(96) as f64) / 96.0;
            (work, scale)
        }
    }

    fn build_items(throttled: bool) -> Vec<MenuItem> {
        let zero = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        vec![
            MenuItem {
                action: "show",
                label: "Show Zoltraak".into(),
                badge: None,
                icon: IconKind::Window,
                danger: false,
                separator_before: false,
                rect: zero,
            },
            MenuItem {
                action: "folder",
                label: "Open Downloads Folder".into(),
                badge: None,
                icon: IconKind::Folder,
                danger: false,
                separator_before: false,
                rect: zero,
            },
            MenuItem {
                action: "throttle",
                label: if throttled { "Remove 5 MB/s Cap" } else { "Limit to 5 MB/s" }.into(),
                badge: if throttled { Some("ON".into()) } else { None },
                icon: IconKind::Throttle,
                danger: false,
                separator_before: false,
                rect: zero,
            },
            MenuItem {
                action: "quit",
                label: "Quit Zoltraak".into(),
                badge: None,
                icon: IconKind::Quit,
                danger: true,
                separator_before: true,
                rect: zero,
            },
        ]
    }

    impl MenuState {
        fn layout(&mut self) {
            let s = self.scale;
            let pad = (PAD * s).round() as i32;
            let header_h = (HEADER_H * s).round() as i32;
            let item_h = (self.theme.item_height() * s).round() as i32;
            let sep_h = (SEP_H * s).round() as i32;
            let width = (WIDTH * s).round() as i32;

            let mut y = pad + header_h + (2.0 * s).round() as i32;
            for item in &mut self.items {
                if item.separator_before {
                    y += sep_h;
                }
                item.rect = RECT {
                    left: pad,
                    top: y,
                    right: width - pad,
                    bottom: y + item_h,
                };
                y += item_h + (2.0 * s).round() as i32;
            }
            self.width_px = width;
            self.height_px = y + pad - (2.0 * s).round() as i32;
        }

        fn hit_test(&self, x: i32, y: i32) -> Option<usize> {
            self.items.iter().position(|item| {
                x >= item.rect.left && x < item.rect.right && y >= item.rect.top && y < item.rect.bottom
            })
        }
    }

    fn sd_rounded_rect(px: f64, py: f64, rx0: f64, ry0: f64, rx1: f64, ry1: f64, radius: f64) -> f64 {
        let cx = (rx0 + rx1) * 0.5;
        let cy = (ry0 + ry1) * 0.5;
        let hw = (rx1 - rx0) * 0.5;
        let hh = (ry1 - ry0) * 0.5;
        let r = radius.min(hw).min(hh).max(0.0);
        let qx = (px - cx).abs() - (hw - r);
        let qy = (py - cy).abs() - (hh - r);
        let ox = qx.max(0.0);
        let oy = qy.max(0.0);
        (ox * ox + oy * oy).sqrt() + qx.min(0.0).max(qy.min(0.0)) - r
    }

    fn dist_to_segment(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
        let dx = bx - ax;
        let dy = by - ay;
        let len_sq = dx * dx + dy * dy;
        if len_sq <= 1e-6 {
            return ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
        }
        let t = (((px - ax) * dx + (py - ay) * dy) / len_sq).clamp(0.0, 1.0);
        let proj_x = ax + t * dx;
        let proj_y = ay + t * dy;
        ((px - proj_x).powi(2) + (py - proj_y).powi(2)).sqrt()
    }

    fn blend_pixel(pixels: &mut [u32], w: i32, h: i32, x: i32, y: i32, fg: Rgb, alpha: f64) {
        if x < 0 || y < 0 || x >= w || y >= h || alpha <= 0.0 {
            return;
        }
        let idx = (y * w + x) as usize;
        let bg_px = pixels[idx];
        let bg = Rgb(((bg_px >> 16) & 0xff) as u8, ((bg_px >> 8) & 0xff) as u8, (bg_px & 0xff) as u8);
        let out = bg.blend(fg, alpha);
        pixels[idx] = 0xff00_0000 | ((out.0 as u32) << 16) | ((out.1 as u32) << 8) | (out.2 as u32);
    }

    fn draw_line_aa(pixels: &mut [u32], w: i32, h: i32, ax: f64, ay: f64, bx: f64, by: f64, stroke: f64, color: Rgb) {
        let half = stroke * 0.5;
        let min_x = (ax.min(bx) - half - 1.5).floor() as i32;
        let max_x = (ax.max(bx) + half + 1.5).ceil() as i32;
        let min_y = (ay.min(by) - half - 1.5).floor() as i32;
        let max_y = (ay.max(by) + half + 1.5).ceil() as i32;
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let d = dist_to_segment(x as f64 + 0.5, y as f64 + 0.5, ax, ay, bx, by) - half;
                let a = (0.5 - d).clamp(0.0, 1.0);
                if a > 0.0 {
                    blend_pixel(pixels, w, h, x, y, color, a);
                }
            }
        }
    }

    fn draw_circle_fill(pixels: &mut [u32], w: i32, h: i32, cx: f64, cy: f64, r: f64, color: Rgb) {
        let min_x = (cx - r - 1.5).floor() as i32;
        let max_x = (cx + r + 1.5).ceil() as i32;
        let min_y = (cy - r - 1.5).floor() as i32;
        let max_y = (cy + r + 1.5).ceil() as i32;
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let d = ((x as f64 + 0.5 - cx).powi(2) + (y as f64 + 0.5 - cy).powi(2)).sqrt() - r;
                let a = (0.5 - d).clamp(0.0, 1.0);
                if a > 0.0 {
                    blend_pixel(pixels, w, h, x, y, color, a);
                }
            }
        }
    }

    fn draw_rounded_box(
        pixels: &mut [u32],
        w: i32,
        h: i32,
        r: RECT,
        radius: f64,
        fill: Rgb,
        border: Option<(Rgb, f64)>,
    ) {
        let x0 = r.left as f64;
        let y0 = r.top as f64;
        let x1 = r.right as f64;
        let y1 = r.bottom as f64;
        let min_x = (r.left - 1).max(0);
        let max_x = (r.right + 1).min(w);
        let min_y = (r.top - 1).max(0);
        let max_y = (r.bottom + 1).min(h);
        for y in min_y..max_y {
            for x in min_x..max_x {
                let d = sd_rounded_rect(x as f64 + 0.5, y as f64 + 0.5, x0, y0, x1, y1, radius);
                let fill_a = (0.5 - d).clamp(0.0, 1.0);
                if fill_a > 0.0 {
                    blend_pixel(pixels, w, h, x, y, fill, fill_a);
                }
                if let Some((b_col, bw)) = border {
                    let bd = d.abs() - bw * 0.5;
                    let ba = (0.5 - bd).clamp(0.0, 1.0);
                    if ba > 0.0 && d <= 0.5 {
                        blend_pixel(pixels, w, h, x, y, b_col, ba);
                    }
                }
            }
        }
    }

    fn draw_icon(pixels: &mut [u32], w: i32, h: i32, kind: IconKind, cx: f64, cy: f64, s: f64, color: Rgb) {
        let stroke = (1.5 * s).max(1.2);
        let u = 5.5 * s;
        match kind {
            IconKind::Window => {
                let left = cx - u;
                let right = cx + u;
                let top = cy - u * 0.85;
                let bottom = cy + u * 0.85;
                let bar = top + u * 0.55;
                draw_line_aa(pixels, w, h, left, top, right, top, stroke, color);
                draw_line_aa(pixels, w, h, right, top, right, bottom, stroke, color);
                draw_line_aa(pixels, w, h, right, bottom, left, bottom, stroke, color);
                draw_line_aa(pixels, w, h, left, bottom, left, top, stroke, color);
                draw_line_aa(pixels, w, h, left, bar, right, bar, stroke, color);
            }
            IconKind::Folder => {
                let left = cx - u;
                let right = cx + u;
                let top = cy - u * 0.8;
                let bottom = cy + u * 0.85;
                let tab_x = cx - u * 0.15;
                let mid_y = top + u * 0.35;
                draw_line_aa(pixels, w, h, left, top, tab_x, top, stroke, color);
                draw_line_aa(pixels, w, h, tab_x, top, tab_x + u * 0.25, mid_y, stroke, color);
                draw_line_aa(pixels, w, h, tab_x + u * 0.25, mid_y, right, mid_y, stroke, color);
                draw_line_aa(pixels, w, h, right, mid_y, right, bottom, stroke, color);
                draw_line_aa(pixels, w, h, right, bottom, left, bottom, stroke, color);
                draw_line_aa(pixels, w, h, left, bottom, left, top, stroke, color);
            }
            IconKind::Throttle => {
                let r = u * 0.92;
                let inner = u * 0.42;
                for i in 0..8 {
                    let ang = (i as f64) * std::f64::consts::FRAC_PI_4;
                    let (sin_a, cos_a) = ang.sin_cos();
                    draw_line_aa(
                        pixels, w, h,
                        cx + cos_a * inner, cy + sin_a * inner,
                        cx + cos_a * r, cy + sin_a * r,
                        stroke * 0.9, color,
                    );
                }
            }
            IconKind::Quit => {
                let r = u * 0.85;
                let steps = 16;
                let start = -std::f64::consts::FRAC_PI_4;
                let end = std::f64::consts::PI * 1.25;
                for i in 0..steps {
                    let a0 = start + (end - start) * (i as f64 / steps as f64);
                    let a1 = start + (end - start) * ((i + 1) as f64 / steps as f64);
                    draw_line_aa(
                        pixels, w, h,
                        cx + a0.cos() * r, cy + a0.sin() * r,
                        cx + a1.cos() * r, cy + a1.sin() * r,
                        stroke, color,
                    );
                }
                draw_line_aa(pixels, w, h, cx, cy - r * 1.05, cx, cy - r * 0.05, stroke, color);
            }
        }
    }

    fn create_ui_font(height_px: i32, weight: i32, mono: bool) -> HFONT {
        let face = if mono {
            wide("Consolas")
        } else {
            wide("Segoe UI Variable Text")
        };
        unsafe {
            CreateFontW(
                -height_px,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_TT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                DEFAULT_PITCH as u32 | FF_DONTCARE as u32,
                face.as_ptr(),
            )
        }
    }

    fn render(state: &MenuState) {
        let w = state.width_px;
        let h = state.height_px;
        if w <= 0 || h <= 0 {
            return;
        }
        let s = state.scale;
        let p = &state.theme.palette;
        let card_r = state.theme.card_radius() * s;
        let item_r = state.theme.item_radius() * s;
        let pad = (PAD * s).round() as i32;

        unsafe {
            let hdc = CreateCompatibleDC(null_mut());
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..std::mem::zeroed()
                },
                bmiColors: [std::mem::zeroed()],
            };
            let mut bits: *mut c_void = null_mut();
            let hbmp: HBITMAP = CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if hbmp.is_null() || bits.is_null() {
                if !hbmp.is_null() {
                    DeleteObject(hbmp as HGDIOBJ);
                }
                DeleteDC(hdc);
                return;
            }
            let old_bmp = SelectObject(hdc, hbmp as HGDIOBJ);
            let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);

            // 1. Solid opaque card interior + crisp 1px edgeStrong border.
            let border_w = (1.0 * s).max(1.0);
            for y in 0..h {
                for x in 0..w {
                    let d = sd_rounded_rect(x as f64 + 0.5, y as f64 + 0.5, 0.0, 0.0, w as f64, h as f64, card_r);
                    let fill_a = (0.5 - d).clamp(0.0, 1.0);
                    if fill_a <= 0.0 {
                        pixels[(y * w + x) as usize] = 0;
                        continue;
                    }
                    let bd = (d + border_w * 0.5).abs() - border_w * 0.5;
                    let ba = (0.5 - bd).clamp(0.0, 1.0);
                    let col = p.panel.blend(p.edge_strong, ba);
                    pixels[(y * w + x) as usize] =
                        0xff00_0000 | ((col.0 as u32) << 16) | ((col.1 as u32) << 8) | (col.2 as u32);
                }
            }

            // 2. Header status dot.
            let header_cy = pad as f64 + (HEADER_H * s) * 0.5;
            let dot_cx = pad as f64 + 12.0 * s;
            let dot_col = if state.throttled { p.caution } else { p.clear };
            draw_circle_fill(pixels, w, h, dot_cx, header_cy, 3.0 * s, dot_col);

            // 3. Item pills, separators, and icons.
            for (idx, item) in state.items.iter().enumerate() {
                if item.separator_before {
                    let sep_y = item.rect.top - (SEP_H * s * 0.5).round() as i32;
                    draw_line_aa(
                        pixels, w, h,
                        (pad + (6.0 * s).round() as i32) as f64,
                        sep_y as f64 + 0.5,
                        (w - pad - (6.0 * s).round() as i32) as f64,
                        sep_y as f64 + 0.5,
                        1.0,
                        p.edge,
                    );
                }

                let is_pressed = state.pressed == Some(idx);
                let is_hovered = state.hovered == Some(idx);
                let is_focused = state.focused_idx == Some(idx);
                if is_pressed || is_hovered || is_focused {
                    let border = if is_pressed {
                        Some((p.edge_strong, (1.0 * s).max(1.0)))
                    } else if is_focused {
                        Some((p.route, (1.0 * s).max(1.0)))
                    } else {
                        None
                    };
                    draw_rounded_box(pixels, w, h, item.rect, item_r, p.panel_face, border);
                }

                let item_cy = (item.rect.top + item.rect.bottom) as f64 * 0.5;
                let icon_cx = item.rect.left as f64 + 18.0 * s;
                let icon_col = if item.danger { p.danger } else { p.ink };
                draw_icon(pixels, w, h, item.icon, icon_cx, item_cy, s, icon_col);
            }

            // 4. Crisp ClearType GDI text.
            SetBkMode(hdc, TRANSPARENT as i32);
            let is_mono = state.theme.font_mode == "mono";
            let header_font = create_ui_font((10.0 * s).round() as i32, FW_SEMIBOLD as i32, true);
            let item_font = create_ui_font((13.0 * s).round() as i32, FW_MEDIUM as i32, is_mono);
            let badge_font = create_ui_font((10.0 * s).round() as i32, FW_SEMIBOLD as i32, true);

            let old_font = SelectObject(hdc, header_font as HGDIOBJ);
            SetTextColor(hdc, p.ink_faint.colorref() as COLORREF);
            let mut header_rect = RECT {
                left: pad + (22.0 * s).round() as i32,
                top: pad,
                right: w - pad - (8.0 * s).round() as i32,
                bottom: pad + (HEADER_H * s).round() as i32,
            };
            let header_text = wide("ZOLTRAAK");
            DrawTextW(hdc, header_text.as_ptr(), -1, &mut header_rect, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);

            if state.throttled {
                SetTextColor(hdc, p.caution.colorref() as COLORREF);
                let cap_text = wide("5 MB/S CAP");
                DrawTextW(hdc, cap_text.as_ptr(), -1, &mut header_rect, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
            }

            SelectObject(hdc, item_font as HGDIOBJ);
            for item in &state.items {
                let text_col = if item.danger { p.danger } else { p.ink };
                SetTextColor(hdc, text_col.colorref() as COLORREF);
                let mut tr = RECT {
                    left: item.rect.left + (34.0 * s).round() as i32,
                    top: item.rect.top,
                    right: item.rect.right - (10.0 * s).round() as i32,
                    bottom: item.rect.bottom,
                };
                let label_w = wide(&item.label);
                DrawTextW(hdc, label_w.as_ptr(), -1, &mut tr, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);

                if let Some(badge) = &item.badge {
                    SelectObject(hdc, badge_font as HGDIOBJ);
                    SetTextColor(hdc, p.caution.colorref() as COLORREF);
                    let badge_w = wide(badge);
                    DrawTextW(hdc, badge_w.as_ptr(), -1, &mut tr, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
                    SelectObject(hdc, item_font as HGDIOBJ);
                }
            }

            GdiFlush();

            // 5. Restore alpha=255 on opaque interior (fixing GDI ClearType alpha=0)
            // and premultiply outer anti-aliased corner pixels.
            for y in 0..h {
                for x in 0..w {
                    let d = sd_rounded_rect(x as f64 + 0.5, y as f64 + 0.5, 0.0, 0.0, w as f64, h as f64, card_r);
                    let a = (0.5 - d).clamp(0.0, 1.0);
                    let idx = (y * w + x) as usize;
                    if a <= 0.0 {
                        pixels[idx] = 0;
                    } else if a >= 1.0 {
                        pixels[idx] |= 0xff00_0000;
                    } else {
                        let px = pixels[idx];
                        let r = (((px >> 16) & 0xff) as f64 * a).round() as u32;
                        let g = (((px >> 8) & 0xff) as f64 * a).round() as u32;
                        let b = ((px & 0xff) as f64 * a).round() as u32;
                        let au = (a * 255.0).round() as u32;
                        pixels[idx] = (au << 24) | (r << 16) | (g << 8) | b;
                    }
                }
            }

            let pt_src = POINT { x: 0, y: 0 };
            let sz = SIZE { cx: w, cy: h };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: state.fade_alpha,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            UpdateLayeredWindow(
                state.hwnd,
                null_mut(),
                null(),
                &sz,
                hdc,
                &pt_src,
                0,
                &blend,
                ULW_ALPHA,
            );

            SelectObject(hdc, old_font);
            DeleteObject(header_font as HGDIOBJ);
            DeleteObject(item_font as HGDIOBJ);
            DeleteObject(badge_font as HGDIOBJ);
            SelectObject(hdc, old_bmp);
            DeleteObject(hbmp as HGDIOBJ);
            DeleteDC(hdc);
        }
    }

    unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        unsafe {
            if msg == WM_NCCREATE {
                let cs = &*(lparam as *const windows_sys::Win32::UI::WindowsAndMessaging::CREATESTRUCTW);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }

            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut MenuState;
            if ptr.is_null() {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let state = &mut *ptr;

            match msg {
                WM_MOUSEMOVE => {
                    if !state.tracking_mouse {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        TrackMouseEvent(&mut tme);
                        state.tracking_mouse = true;
                    }
                    let x = (lparam & 0xffff) as i16 as i32;
                    let y = ((lparam >> 16) & 0xffff) as i16 as i32;
                    let hit = state.hit_test(x, y);
                    if hit != state.hovered {
                        state.hovered = hit;
                        state.focused_idx = None;
                        render(state);
                    }
                    0
                }
                WM_MOUSELEAVE => {
                    state.tracking_mouse = false;
                    if state.hovered.is_some() || state.pressed.is_some() {
                        state.hovered = None;
                        state.pressed = None;
                        render(state);
                    }
                    0
                }
                WM_LBUTTONDOWN => {
                    let x = (lparam & 0xffff) as i16 as i32;
                    let y = ((lparam >> 16) & 0xffff) as i16 as i32;
                    state.pressed = state.hit_test(x, y);
                    render(state);
                    0
                }
                WM_LBUTTONUP => {
                    let x = (lparam & 0xffff) as i16 as i32;
                    let y = ((lparam >> 16) & 0xffff) as i16 as i32;
                    let hit = state.hit_test(x, y);
                    let was = state.pressed.take();
                    if let (Some(a), Some(b)) = (was, hit) {
                        if a == b {
                            state.selected_action = Some(state.items[b].action);
                            DestroyWindow(hwnd);
                            return 0;
                        }
                    }
                    render(state);
                    0
                }
                WM_KEYDOWN => {
                    let vk = wparam as u16;
                    let count = state.items.len();
                    if vk == VK_ESCAPE {
                        DestroyWindow(hwnd);
                        return 0;
                    } else if vk == VK_DOWN && count > 0 {
                        let next = match state.focused_idx.or(state.hovered) {
                            Some(i) => (i + 1) % count,
                            None => 0,
                        };
                        state.focused_idx = Some(next);
                        state.hovered = None;
                        render(state);
                        return 0;
                    } else if vk == VK_UP && count > 0 {
                        let prev = match state.focused_idx.or(state.hovered) {
                            Some(i) => (i + count - 1) % count,
                            None => count - 1,
                        };
                        state.focused_idx = Some(prev);
                        state.hovered = None;
                        render(state);
                        return 0;
                    } else if (vk == VK_RETURN || vk == VK_SPACE) && count > 0 {
                        if let Some(i) = state.focused_idx.or(state.hovered) {
                            state.selected_action = Some(state.items[i].action);
                            DestroyWindow(hwnd);
                            return 0;
                        }
                    }
                    DefWindowProcW(hwnd, msg, wparam, lparam)
                }
                WM_ACTIVATE => {
                    let code = (wparam & 0xffff) as u32;
                    if code == WA_INACTIVE {
                        if state.activated {
                            DestroyWindow(hwnd);
                            return 0;
                        }
                    } else {
                        state.activated = true;
                    }
                    0
                }
                WM_KILLFOCUS => {
                    if state.activated {
                        DestroyWindow(hwnd);
                        return 0;
                    }
                    0
                }
                WM_TIMER => {
                    if wparam == TIMER_FADE {
                        if !state.animate_fade || state.fade_alpha >= 255 {
                            state.fade_alpha = 255;
                            KillTimer(hwnd, TIMER_FADE);
                        } else {
                            state.fade_alpha = state.fade_alpha.saturating_add(48);
                            if state.fade_alpha >= 255 {
                                state.fade_alpha = 255;
                                KillTimer(hwnd, TIMER_FADE);
                            }
                        }
                        render(state);
                        return 0;
                    }
                    if wparam == TIMER_OUTSIDE_CLICK && state.opened_at.elapsed().as_millis() > 120 {
                        let any_btn = ((GetAsyncKeyState(VK_LBUTTON as i32) as u16) & 0x8000 != 0)
                            || ((GetAsyncKeyState(VK_RBUTTON as i32) as u16) & 0x8000 != 0)
                            || ((GetAsyncKeyState(VK_MBUTTON as i32) as u16) & 0x8000 != 0);
                        if any_btn {
                            let mut pt = POINT { x: 0, y: 0 };
                            GetCursorPos(&mut pt);
                            let mut wr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut wr);
                            if pt.x < wr.left || pt.x >= wr.right || pt.y < wr.top || pt.y >= wr.bottom {
                                DestroyWindow(hwnd);
                                return 0;
                            }
                        }
                    }
                    0
                }
                WM_SETTINGCHANGE | WM_APP_REFRESH => {
                    state.theme = effective_theme();
                    state.throttled = is_throttled(&state.app);
                    state.items = build_items(state.throttled);
                    state.layout();
                    render(state);
                    0
                }
                WM_CLOSE => {
                    DestroyWindow(hwnd);
                    0
                }
                WM_DESTROY => {
                    KillTimer(hwnd, TIMER_OUTSIDE_CLICK);
                    KillTimer(hwnd, TIMER_FADE);
                    CLOSED_AT_MS.store(now_ms(), Ordering::Relaxed);
                    MENU_HWND.store(0, Ordering::SeqCst);
                    MENU_OPEN.store(false, Ordering::SeqCst);
                    PostQuitMessage(0);
                    0
                }
                _ => DefWindowProcW(hwnd, msg, wparam, lparam),
            }
        }
    }

    pub fn run_menu(app: AppHandle, icon: Area) {
        if MENU_OPEN.swap(true, Ordering::SeqCst) {
            return;
        }

        let (work, scale) = monitor_metrics(icon);
        let theme = effective_theme();
        let throttled = is_throttled(&app);
        let animate_fade = animations_enabled();

        let mut state = Box::new(MenuState {
            app: app.clone(),
            hwnd: null_mut(),
            icon,
            scale,
            theme,
            throttled,
            width_px: 0,
            height_px: 0,
            items: build_items(throttled),
            hovered: None,
            pressed: None,
            focused_idx: None,
            tracking_mouse: false,
            activated: false,
            opened_at: Instant::now(),
            fade_alpha: if animate_fade { 64 } else { 255 },
            animate_fade,
            selected_action: None,
        });
        state.layout();
        let (x, y) = place(state.icon, work, (state.width_px as f64, state.height_px as f64), GAP * scale);

        let class_name = wide("ZoltraakTrayMenuClass");
        unsafe {
            let hinst = GetModuleHandleW(null());
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: null_mut(),
                hCursor: windows_sys::Win32::UI::WindowsAndMessaging::LoadCursorW(
                    null_mut(),
                    windows_sys::Win32::UI::WindowsAndMessaging::IDC_ARROW,
                ),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: class_name.as_ptr(),
                hIconSm: null_mut(),
            };
            RegisterClassExW(&wc);

            let state_ptr = &mut *state as *mut MenuState;
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                class_name.as_ptr(),
                wide("Zoltraak Tray Menu").as_ptr(),
                WS_POPUP,
                x.round() as i32,
                y.round() as i32,
                state.width_px,
                state.height_px,
                null_mut(),
                null_mut(),
                hinst,
                state_ptr as *const c_void,
            );

            if hwnd.is_null() {
                MENU_OPEN.store(false, Ordering::SeqCst);
                return;
            }

            state.hwnd = hwnd;
            MENU_HWND.store(hwnd as isize, Ordering::SeqCst);

            // Render frame 0 before ShowWindow so there is zero wrong-theme flash.
            render(&state);
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
            SetFocus(hwnd);
            SetTimer(hwnd, TIMER_OUTSIDE_CLICK, 30, None);
            if state.animate_fade {
                SetTimer(hwnd, TIMER_FADE, 16, None);
            }

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        let action = state.selected_action.take();
        drop(state);
        if let Some(action) = action {
            crate::tray_action(&app, action);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Area = Area { x: 0.0, y: 0.0, w: 1920.0, h: 1040.0 };
    const SIZE: (f64, f64) = (240.0, 180.0);

    fn icon_at(x: f64, y: f64) -> Area {
        Area { x, y, w: 24.0, h: 24.0 }
    }

    #[test]
    fn bottom_taskbar_menu_sits_above_the_icon_with_its_right_corner_at_it() {
        let icon = icon_at(1800.0, 1050.0);
        let (x, y) = place(icon, WORK, SIZE, 8.0);
        assert_eq!(y, 1040.0 - 180.0 - 8.0);
        assert_eq!(x + SIZE.0, icon.cx());
    }

    #[test]
    fn bottom_taskbar_menu_extends_right_when_there_is_room() {
        let icon = icon_at(300.0, 1050.0);
        let (x, _) = place(icon, WORK, SIZE, 8.0);
        assert_eq!(x, icon.cx());
    }

    #[test]
    fn menu_never_overlaps_the_icon() {
        for (ix, iy) in [(1800.0, 1050.0), (10.0, 1050.0), (1000.0, 2.0), (1900.0, 500.0)] {
            let icon = icon_at(ix, iy);
            let work = if iy < 10.0 {
                Area { x: 0.0, y: 40.0, w: 1920.0, h: 1040.0 }
            } else if ix > 1880.0 {
                Area { x: 0.0, y: 0.0, w: 1860.0, h: 1080.0 }
            } else {
                WORK
            };
            let (x, y) = place(icon, work, SIZE, 8.0);
            let overlaps = x < icon.right() && x + SIZE.0 > icon.x && y < icon.bottom() && y + SIZE.1 > icon.y;
            assert!(!overlaps, "menu at ({x}, {y}) overlapped icon at ({ix}, {iy})");
        }
    }
}
