use crate::config::{
    Config,
    app_proxy::{AppProxyOverlayPosition, AppProxyRule, AppProxyRuleMode},
};
use crate::core::app_proxy::AppProxyFlowView;
use clash_verge_logging::{Type, logging};
use dark_light::{Mode as SystemTheme, detect as detect_system_theme};
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter as _, Manager as _};
use tokio::sync::Notify;

pub(crate) const OVERLAY_EVENT_NAME: &str = "app-proxy://overlay-state";
pub(crate) const MAX_OVERLAY_WINDOWS: usize = 6;
pub(crate) const OVERLAY_WINDOW_LABELS: [&str; MAX_OVERLAY_WINDOWS] = [
    "app-proxy-overlay-0",
    "app-proxy-overlay-1",
    "app-proxy-overlay-2",
    "app-proxy-overlay-3",
    "app-proxy-overlay-4",
    "app-proxy-overlay-5",
];

const OVERLAY_LOGICAL_WIDTH: f64 = 368.0;
const OVERLAY_LOGICAL_HEIGHT: f64 = 38.0;
const OVERLAY_EXPANDED_HEIGHT: f64 = 292.0;
const OVERLAY_SHADOW_PAD_LOGICAL: f64 = 5.0;
const EDGE_GAP_LOGICAL: f64 = 4.0;
const EDGE_ALIGN_INSET_LOGICAL: f64 = 8.0;

#[derive(Debug, Clone, Serialize, PartialEq, specta::Type)]
pub struct AppProxyOverlayStateView {
    pub rule_id: String,
    pub process_name: String,
    pub mode: AppProxyRuleMode,
    pub target_node: Option<String>,
    pub up_bps: f64,
    pub down_bps: f64,
    pub total_sent: f64,
    pub total_received: f64,
    pub active_connections: u32,
    pub background_color: String,
    pub opacity: u8,
    pub align_h: String,
    pub pop_direction: String,
    pub theme: String,
    pub locale: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Rect {
    const fn width(self) -> i32 {
        self.right.saturating_sub(self.left)
    }

    const fn height(self) -> i32 {
        self.bottom.saturating_sub(self.top)
    }

    const fn intersection_area(self, other: Self) -> i64 {
        let x1 = if self.left > other.left { self.left } else { other.left };
        let y1 = if self.top > other.top { self.top } else { other.top };
        let x2 = if self.right < other.right {
            self.right
        } else {
            other.right
        };
        let y2 = if self.bottom < other.bottom {
            self.bottom
        } else {
            other.bottom
        };
        let w = (x2 as i64) - (x1 as i64);
        let h = (y2 as i64) - (y1 as i64);
        if w > 0 && h > 0 { w * h } else { 0 }
    }

    const fn contains_point(self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct RuleTrafficSnapshot {
    up_bps: f64,
    down_bps: f64,
    total_sent: u64,
    total_received: u64,
    active_connections: u32,
}

#[derive(Default)]
struct TrafficAggregator {
    prev_flows: HashMap<u64, (u64, u64)>,
    totals_by_rule: HashMap<String, (u64, u64)>,
    last_sample_at: Option<Instant>,
}

impl TrafficAggregator {
    fn update(
        &mut self,
        flows: &[AppProxyFlowView],
        rules: &[AppProxyRule],
        now: Instant,
    ) -> HashMap<String, RuleTrafficSnapshot> {
        let is_first_sample = self.last_sample_at.is_none();
        let dt_secs = self
            .last_sample_at
            .map_or(1.0, |prev| now.saturating_duration_since(prev).as_secs_f64())
            .clamp(0.15, 10.0);
        self.last_sample_at = Some(now);

        let mut next_flows: HashMap<u64, (u64, u64)> = HashMap::with_capacity(flows.len());
        let mut delta_by_rule: HashMap<&str, (u64, u64, u32)> = HashMap::new();

        for flow in flows {
            let flow_id = flow.id.parse::<u64>().unwrap_or(0);
            let sent = flow.sent.max(0.0) as u64;
            let recv = flow.received.max(0.0) as u64;

            let (delta_sent, delta_recv) = if flow_id != 0 {
                let prev = self.prev_flows.get(&flow_id).copied();
                next_flows.insert(flow_id, (sent, recv));
                match prev {
                    Some((prev_s, prev_r)) => (sent.saturating_sub(prev_s), recv.saturating_sub(prev_r)),
                    None => (sent, recv),
                }
            } else {
                (0, 0)
            };

            if let Some(rule) = rules
                .iter()
                .find(|r| r.enabled && match_process_pattern(&r.process_name, &flow.process_name))
            {
                let entry = delta_by_rule.entry(rule.id.as_str()).or_insert((0, 0, 0));
                entry.0 = entry.0.saturating_add(delta_sent);
                entry.1 = entry.1.saturating_add(delta_recv);
                entry.2 = entry.2.saturating_add(1);
            }
        }

        self.prev_flows = next_flows;

        let active_rule_ids: HashSet<&str> = rules.iter().map(|r| r.id.as_str()).collect();
        self.totals_by_rule
            .retain(|rule_id, _| active_rule_ids.contains(rule_id.as_str()));

        let mut result = HashMap::with_capacity(rules.len());
        for rule in rules {
            let (ds, dr, conns) = delta_by_rule.get(rule.id.as_str()).copied().unwrap_or((0, 0, 0));
            let totals = self.totals_by_rule.entry(rule.id.clone()).or_insert((0, 0));
            totals.0 = totals.0.saturating_add(ds);
            totals.1 = totals.1.saturating_add(dr);
            // Avoid a fake speed spike on the very first sample from pre-existing long-lived flows.
            let (up_bps, down_bps) = if is_first_sample {
                (0.0, 0.0)
            } else {
                ((ds as f64) / dt_secs, (dr as f64) / dt_secs)
            };
            result.insert(
                rule.id.clone(),
                RuleTrafficSnapshot {
                    up_bps,
                    down_bps,
                    total_sent: totals.0,
                    total_received: totals.1,
                    active_connections: conns,
                },
            );
        }

        result
    }

    fn reset(&mut self) {
        self.prev_flows.clear();
        self.totals_by_rule.clear();
        self.last_sample_at = None;
    }
}

const fn wildcard_match_ascii_ci(pattern: &[u8], text: &[u8]) -> bool {
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_idx: Option<usize> = None;
    let mut match_idx = 0usize;

    while ti < text.len() {
        if pi < pattern.len() && (pattern[pi] == b'?' || pattern[pi].eq_ignore_ascii_case(&text[ti])) {
            pi += 1;
            ti += 1;
        } else if pi < pattern.len() && pattern[pi] == b'*' {
            star_idx = Some(pi);
            match_idx = ti;
            pi += 1;
        } else if let Some(star) = star_idx {
            pi = star + 1;
            match_idx += 1;
            ti = match_idx;
        } else {
            return false;
        }
    }

    while pi < pattern.len() && pattern[pi] == b'*' {
        pi += 1;
    }

    pi == pattern.len()
}

pub(crate) fn match_process_pattern(pattern: &str, process_name: &str) -> bool {
    let candidate = process_name.trim();
    if candidate.is_empty() {
        return false;
    }
    let candidate_bytes = candidate.as_bytes();
    pattern
        .split([';', ','])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .any(|part| wildcard_match_ascii_ci(part.as_bytes(), candidate_bytes))
}

/// Computes overlay window origin `(x, y)` in physical pixels and horizontal content alignment
/// (`"start"` | `"center"` | `"end"`):
/// - Prefers hugging the OUTSIDE edge of the target window (zero overlap with app content).
/// - When outside space is insufficient within `bounds` (e.g. maximized / fullscreen / near screen edge),
///   falls back to hugging the INSIDE edge tightly.
fn compute_overlay_origin(
    target: Rect,
    bounds: Rect,
    overlay_w: i32,
    overlay_h: i32,
    dpi_scale: f64,
    position: AppProxyOverlayPosition,
) -> (i32, i32, &'static str) {
    let pad = (OVERLAY_SHADOW_PAD_LOGICAL * dpi_scale).round() as i32;
    let gap = (EDGE_GAP_LOGICAL * dpi_scale).round() as i32;
    let align_inset = (EDGE_ALIGN_INSET_LOGICAL * dpi_scale).round() as i32;
    let target_w = target.width();
    let target_h = target.height();

    // Visible capsule dimensions (excluding transparent shadow padding on all sides).
    let visible_w = (overlay_w - 2 * pad).max(1);
    let visible_h = (overlay_h - 2 * pad).max(1);

    let align_x = match position {
        AppProxyOverlayPosition::TopLeft | AppProxyOverlayPosition::BottomLeft => target.left + align_inset - pad,
        AppProxyOverlayPosition::TopCenter | AppProxyOverlayPosition::BottomCenter => {
            target.left + (target_w - overlay_w) / 2
        }
        AppProxyOverlayPosition::TopRight | AppProxyOverlayPosition::BottomRight => {
            target.right - align_inset - visible_w - pad
        }
        AppProxyOverlayPosition::MiddleLeft | AppProxyOverlayPosition::MiddleRight => 0,
    };

    let (raw_x, raw_y, align_h) = match position {
        AppProxyOverlayPosition::TopLeft | AppProxyOverlayPosition::TopCenter | AppProxyOverlayPosition::TopRight => {
            let outer_y = target.top - gap - visible_h - pad;
            let y = if outer_y + pad >= bounds.top {
                outer_y
            } else {
                target.top + gap - pad
            };
            let align = match position {
                AppProxyOverlayPosition::TopLeft => "start",
                AppProxyOverlayPosition::TopRight => "end",
                _ => "center",
            };
            (align_x, y, align)
        }
        AppProxyOverlayPosition::BottomLeft
        | AppProxyOverlayPosition::BottomCenter
        | AppProxyOverlayPosition::BottomRight => {
            let outer_y = target.bottom + gap - pad;
            let y = if outer_y + pad + visible_h <= bounds.bottom {
                outer_y
            } else {
                target.bottom - gap - visible_h - pad
            };
            let align = match position {
                AppProxyOverlayPosition::BottomLeft => "start",
                AppProxyOverlayPosition::BottomRight => "end",
                _ => "center",
            };
            (align_x, y, align)
        }
        AppProxyOverlayPosition::MiddleLeft => {
            let outer_x = target.left - gap - visible_w - pad;
            let (x, align) = if outer_x + pad >= bounds.left {
                (outer_x, "end")
            } else {
                (target.left + gap - pad, "start")
            };
            (x, target.top + (target_h - overlay_h) / 2, align)
        }
        AppProxyOverlayPosition::MiddleRight => {
            let outer_x = target.right + gap - pad;
            let (x, align) = if outer_x + pad + visible_w <= bounds.right {
                (outer_x, "start")
            } else {
                (target.right - gap - visible_w - pad, "end")
            };
            (x, target.top + (target_h - overlay_h) / 2, align)
        }
    };

    let min_x = bounds.left - pad;
    let max_x = (bounds.right - visible_w - pad).max(min_x);
    let min_y = bounds.top - pad;
    let max_y = (bounds.bottom - visible_h - pad).max(min_y);

    (raw_x.clamp(min_x, max_x), raw_y.clamp(min_y, max_y), align_h)
}

fn resolve_theme(theme_mode: Option<&str>) -> String {
    match theme_mode {
        Some("dark") => "dark".to_owned(),
        Some("light") => "light".to_owned(),
        _ => match detect_system_theme().ok() {
            Some(SystemTheme::Light) => "light".to_owned(),
            _ => "dark".to_owned(),
        },
    }
}

struct OverlayManager {
    started: AtomicBool,
    stopped: AtomicBool,
    notify: Arc<Notify>,
    states: Mutex<HashMap<String, AppProxyOverlayStateView>>,
    expanded_labels: Mutex<HashSet<String>>,
    style_preview: Mutex<Option<(String, u8)>>,
}

static OVERLAY_MANAGER: LazyLock<OverlayManager> = LazyLock::new(|| OverlayManager {
    started: AtomicBool::new(false),
    stopped: AtomicBool::new(false),
    notify: Arc::new(Notify::new()),
    states: Mutex::new(HashMap::new()),
    expanded_labels: Mutex::new(HashSet::new()),
    style_preview: Mutex::new(None),
});

pub(crate) fn start() {
    #[cfg(target_os = "windows")]
    {
        if OVERLAY_MANAGER.started.swap(true, Ordering::SeqCst) {
            notify_refresh();
            return;
        }
        OVERLAY_MANAGER.stopped.store(false, Ordering::SeqCst);
        crate::process::AsyncHandler::spawn(|| async {
            win32::run_loop().await;
        });
    }
}

pub(crate) fn notify_refresh() {
    OVERLAY_MANAGER.notify.notify_one();
}

pub(crate) fn shutdown() {
    OVERLAY_MANAGER.stopped.store(true, Ordering::SeqCst);
    OVERLAY_MANAGER.notify.notify_waiters();
    #[cfg(target_os = "windows")]
    {
        if let Some(app_handle) = crate::APP_HANDLE.get() {
            for label in OVERLAY_WINDOW_LABELS {
                if let Some(window) = app_handle.get_webview_window(label) {
                    let _ = window.hide();
                    let _ = window.close();
                }
            }
        }
    }
}

pub(crate) fn current_state_for_label(label: &str) -> Option<AppProxyOverlayStateView> {
    OVERLAY_MANAGER.states.lock().get(label).cloned()
}

pub(crate) fn set_expanded_for_label(label: &str, expanded: bool) {
    {
        let mut set = OVERLAY_MANAGER.expanded_labels.lock();
        if expanded {
            set.insert(label.to_owned());
        } else {
            set.remove(label);
        }
    }
    notify_refresh();
}

pub(crate) fn preview_style(background_color: String, opacity: u8) {
    let clamped = opacity.clamp(20, 100);
    *OVERLAY_MANAGER.style_preview.lock() = Some((background_color.clone(), clamped));

    let updates: Vec<(String, AppProxyOverlayStateView)> = {
        let mut states = OVERLAY_MANAGER.states.lock();
        states
            .iter_mut()
            .map(|(label, state)| {
                state.background_color.clone_from(&background_color);
                state.opacity = clamped;
                (label.clone(), state.clone())
            })
            .collect()
    };

    if let Some(app_handle) = crate::APP_HANDLE.get() {
        let handle = app_handle.clone();
        let _ = app_handle.run_on_main_thread(move || {
            for (label, state) in updates {
                let _ = handle.emit_to(&label, OVERLAY_EVENT_NAME, &state);
            }
        });
    }
}

pub(crate) fn clear_style_preview() {
    *OVERLAY_MANAGER.style_preview.lock() = None;
}

fn active_style_preview() -> Option<(String, u8)> {
    OVERLAY_MANAGER.style_preview.lock().clone()
}

fn is_label_expanded(label: &str) -> bool {
    OVERLAY_MANAGER.expanded_labels.lock().contains(label)
}

fn set_state_for_label(label: &str, state: AppProxyOverlayStateView) {
    OVERLAY_MANAGER.states.lock().insert(label.to_owned(), state);
}

fn clear_state_for_label(label: &str) {
    OVERLAY_MANAGER.states.lock().remove(label);
    OVERLAY_MANAGER.expanded_labels.lock().remove(label);
}

#[cfg(target_os = "windows")]
mod win32 {
    use super::*;
    use crate::config::app_proxy::{AppProxyOverlayVisibility, AppProxySettings};
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt as _;
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, EnumWindows, GA_ROOTOWNER, GW_HWNDPREV, GW_OWNER, GWL_EXSTYLE, GetAncestor, GetClassNameW,
        GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, HWND_TOP,
        HWND_TOPMOST, IsIconic, IsWindow, IsWindowVisible, SW_HIDE, SWP_NOACTIVATE, SWP_NOZORDER, SWP_SHOWWINDOW,
        SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_EX_TOPMOST,
    };
    use windows_sys::core::BOOL;

    const MIN_TARGET_WIDTH: i32 = 260;
    const MIN_TARGET_HEIGHT: i32 = 120;
    const TRACK_INTERVAL: Duration = Duration::from_millis(80);
    const TRAFFIC_INTERVAL: Duration = Duration::from_millis(500);

    #[derive(Debug, Clone)]
    struct TrackedWindow {
        hwnd: isize,
        rule_id: String,
        process_name: String,
        overlay_x: i32,
        overlay_y: i32,
        overlay_w: i32,
        overlay_h: i32,
        expanded_h: i32,
        align_h: &'static str,
        pop_up: bool,
        force_topmost: bool,
    }

    #[derive(Default)]
    struct SlotState {
        target_hwnd: Option<isize>,
        overlay_hwnd: Option<isize>,
        visible: bool,
        expanded: bool,
        last_rect: Option<(i32, i32, i32, i32)>,
        last_emitted: Option<AppProxyOverlayStateView>,
    }

    fn is_window_cloaked(hwnd: HWND) -> bool {
        let mut cloaked: u32 = 0;
        let hr = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED as u32,
                (&raw mut cloaked).cast(),
                std::mem::size_of::<u32>() as u32,
            )
        };
        hr == 0 && cloaked != 0
    }

    fn get_window_visual_rect(hwnd: HWND) -> Option<Rect> {
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let hr = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                (&raw mut rect).cast(),
                std::mem::size_of::<RECT>() as u32,
            )
        };
        if hr != 0 && unsafe { GetWindowRect(hwnd, &raw mut rect) } == 0 {
            return None;
        }
        Some(Rect {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        })
    }

    fn get_window_dpi_scale(hwnd: HWND) -> f64 {
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        if dpi == 0 {
            1.0
        } else {
            (f64::from(dpi) / 96.0).clamp(1.0, 4.0)
        }
    }

    fn is_topmost(hwnd: HWND) -> bool {
        let ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
        (ex & WS_EX_TOPMOST) != 0
    }

    fn is_tool_or_owned(hwnd: HWND) -> bool {
        let ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
        if (ex & WS_EX_TOOLWINDOW) != 0 {
            return true;
        }
        let owner = unsafe { GetWindow(hwnd, GW_OWNER) };
        !owner.is_null()
    }

    fn get_window_class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 128];
        let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len <= 0 {
            return String::new();
        }
        OsString::from_wide(&buf[..len as usize]).to_string_lossy().into_owned()
    }

    fn query_process_basename(pid: u32) -> Option<String> {
        if pid <= 4 {
            return None;
        }
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &raw mut len) } != 0;
        unsafe {
            CloseHandle(handle);
        }
        if !ok || len == 0 {
            return None;
        }
        let full = OsString::from_wide(&buf[..len as usize]).to_string_lossy().into_owned();
        full.rsplit(['\\', '/'])
            .next()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    }

    fn resolve_uwp_child_pid(hwnd: HWND, host_pid: u32) -> Option<u32> {
        struct SearchCtx {
            host_pid: u32,
            found_pid: Option<u32>,
        }

        unsafe extern "system" fn enum_child(child: HWND, lparam: LPARAM) -> BOOL {
            let ctx = unsafe { &mut *(lparam as *mut SearchCtx) };
            let mut child_pid = 0u32;
            unsafe {
                GetWindowThreadProcessId(child, &raw mut child_pid);
            }
            if child_pid != 0 && child_pid != ctx.host_pid {
                ctx.found_pid = Some(child_pid);
                return 0;
            }
            1
        }

        let mut ctx = SearchCtx {
            host_pid,
            found_pid: None,
        };
        unsafe {
            EnumChildWindows(hwnd, Some(enum_child), (&raw mut ctx) as LPARAM);
        }
        ctx.found_pid
    }

    fn get_hwnd_process_name(hwnd: HWND, pid_cache: &mut HashMap<u32, Option<String>>) -> Option<(u32, String)> {
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, &raw mut pid);
        }
        if pid == 0 {
            return None;
        }
        let base = pid_cache
            .entry(pid)
            .or_insert_with(|| query_process_basename(pid))
            .clone()?;

        if base.eq_ignore_ascii_case("ApplicationFrameHost.exe")
            && let Some(child_pid) = resolve_uwp_child_pid(hwnd, pid)
            && let Some(child_name) = pid_cache
                .entry(child_pid)
                .or_insert_with(|| query_process_basename(child_pid))
                .clone()
        {
            return Some((child_pid, child_name));
        }

        Some((pid, base))
    }

    fn is_overlay_occluded(overlay_rect: Rect, occluders: &[Rect]) -> bool {
        let overlay_area = i64::from(overlay_rect.width()) * i64::from(overlay_rect.height());
        if overlay_area <= 0 {
            return true;
        }
        let cx = overlay_rect.left + overlay_rect.width() / 2;
        let cy = overlay_rect.top + overlay_rect.height() / 2;
        for occ in occluders {
            if occ.contains_point(cx, cy) {
                return true;
            }
            let covered = overlay_rect.intersection_area(*occ);
            if covered * 10 >= overlay_area * 6 {
                return true;
            }
        }
        false
    }

    fn get_monitor_bounds_for_window(hwnd: HWND, target: Rect) -> Rect {
        let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        if monitor.is_null() {
            return target;
        }
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            rcMonitor: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            rcWork: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            dwFlags: 0,
        };
        if unsafe { GetMonitorInfoW(monitor, &raw mut info) } == 0 {
            return target;
        }
        let full = Rect {
            left: info.rcMonitor.left,
            top: info.rcMonitor.top,
            right: info.rcMonitor.right,
            bottom: info.rcMonitor.bottom,
        };
        let work = Rect {
            left: info.rcWork.left,
            top: info.rcWork.top,
            right: info.rcWork.right,
            bottom: info.rcWork.bottom,
        };
        // Fullscreen apps cover the entire monitor (including taskbar); use full monitor bounds for them.
        if target.left <= full.left
            && target.top <= full.top
            && target.right >= full.right
            && target.bottom >= full.bottom
        {
            full
        } else {
            work
        }
    }

    fn build_tracked_window(
        hwnd: HWND,
        rule: &AppProxyRule,
        process_name: String,
        position: AppProxyOverlayPosition,
        force_topmost: bool,
    ) -> Option<TrackedWindow> {
        let rect = get_window_visual_rect(hwnd)?;
        if rect.width() < MIN_TARGET_WIDTH || rect.height() < MIN_TARGET_HEIGHT {
            return None;
        }
        let bounds = get_monitor_bounds_for_window(hwnd, rect);
        let dpi_scale = get_window_dpi_scale(hwnd);
        let ow = (OVERLAY_LOGICAL_WIDTH * dpi_scale).round() as i32;
        let oh = (OVERLAY_LOGICAL_HEIGHT * dpi_scale).round() as i32;
        let expanded_h = (OVERLAY_EXPANDED_HEIGHT * dpi_scale).round() as i32;
        let (ox, oy, align_h) = compute_overlay_origin(rect, bounds, ow, oh, dpi_scale, position);
        let pop_up = oy + expanded_h > bounds.bottom && oy - (expanded_h - oh) >= bounds.top - 12;
        Some(TrackedWindow {
            hwnd: hwnd as isize,
            rule_id: rule.id.clone(),
            process_name,
            overlay_x: ox,
            overlay_y: oy,
            overlay_w: ow,
            overlay_h: oh,
            expanded_h,
            align_h,
            pop_up,
            force_topmost: force_topmost || is_topmost(hwnd),
        })
    }

    fn is_valid_candidate_hwnd(hwnd: HWND, own_pid: u32, overlay_hwnds: &HashSet<isize>) -> bool {
        if hwnd.is_null() || overlay_hwnds.contains(&(hwnd as isize)) {
            return false;
        }
        if unsafe { IsWindow(hwnd) } == 0 || unsafe { IsWindowVisible(hwnd) } == 0 || unsafe { IsIconic(hwnd) } != 0 {
            return false;
        }
        if is_window_cloaked(hwnd) {
            return false;
        }
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, &raw mut pid);
        }
        pid != 0 && pid != own_pid
    }

    fn find_active_target(
        overlay_rules: &[&AppProxyRule],
        position: AppProxyOverlayPosition,
        own_pid: u32,
        overlay_hwnds: &HashSet<isize>,
        last_active_target: Option<isize>,
        pid_cache: &mut HashMap<u32, Option<String>>,
    ) -> Vec<TrackedWindow> {
        let fg = unsafe { GetForegroundWindow() };
        if fg.is_null() {
            return Vec::new();
        }

        let target_hwnd = if overlay_hwnds.contains(&(fg as isize)) {
            match last_active_target {
                Some(prev) if is_valid_candidate_hwnd(prev as HWND, own_pid, overlay_hwnds) => prev as HWND,
                _ => return Vec::new(),
            }
        } else {
            let root = unsafe { GetAncestor(fg, GA_ROOTOWNER) };
            let candidate = if !root.is_null() { root } else { fg };
            if !is_valid_candidate_hwnd(candidate, own_pid, overlay_hwnds) {
                return Vec::new();
            }
            candidate
        };

        let Some((pid, proc_name)) = get_hwnd_process_name(target_hwnd, pid_cache) else {
            return Vec::new();
        };
        if pid == own_pid {
            return Vec::new();
        }
        let Some(rule) = overlay_rules
            .iter()
            .copied()
            .find(|r| match_process_pattern(&r.process_name, &proc_name))
        else {
            return Vec::new();
        };

        build_tracked_window(target_hwnd, rule, proc_name, position, true)
            .into_iter()
            .collect()
    }

    fn find_all_visible_targets(
        overlay_rules: &[&AppProxyRule],
        position: AppProxyOverlayPosition,
        own_pid: u32,
        overlay_hwnds: &HashSet<isize>,
        pid_cache: &mut HashMap<u32, Option<String>>,
    ) -> Vec<TrackedWindow> {
        let mut raw_hwnds: Vec<isize> = Vec::with_capacity(64);
        unsafe extern "system" fn collect_hwnds(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let list = unsafe { &mut *(lparam as *mut Vec<isize>) };
            list.push(hwnd as isize);
            1
        }
        unsafe {
            EnumWindows(Some(collect_hwnds), (&raw mut raw_hwnds) as LPARAM);
        }

        let mut results = Vec::new();
        let mut occluders: Vec<Rect> = Vec::new();

        for raw in raw_hwnds {
            if results.len() >= MAX_OVERLAY_WINDOWS {
                break;
            }
            let hwnd = raw as HWND;
            if overlay_hwnds.contains(&raw) {
                continue;
            }
            if unsafe { IsWindowVisible(hwnd) } == 0
                || unsafe { IsIconic(hwnd) } != 0
                || is_window_cloaked(hwnd)
                || is_tool_or_owned(hwnd)
            {
                continue;
            }
            let Some(rect) = get_window_visual_rect(hwnd) else {
                continue;
            };
            if rect.width() < MIN_TARGET_WIDTH || rect.height() < MIN_TARGET_HEIGHT {
                continue;
            }

            let class_name = get_window_class_name(hwnd);
            if matches!(
                class_name.as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            ) {
                continue;
            }

            let matched = if let Some((pid, proc_name)) = get_hwnd_process_name(hwnd, pid_cache)
                && pid != own_pid
                && let Some(rule) = overlay_rules
                    .iter()
                    .copied()
                    .find(|r| match_process_pattern(&r.process_name, &proc_name))
                && let Some(tracked) = build_tracked_window(hwnd, rule, proc_name, position, false)
            {
                let overlay_rect = Rect {
                    left: tracked.overlay_x,
                    top: tracked.overlay_y,
                    right: tracked.overlay_x + tracked.overlay_w,
                    bottom: tracked.overlay_y + tracked.overlay_h,
                };
                if !is_overlay_occluded(overlay_rect, &occluders) {
                    results.push(tracked);
                }
                true
            } else {
                false
            };

            if matched || !is_topmost(hwnd) {
                occluders.push(rect);
            }
        }

        results
    }

    fn apply_overlay_ex_style(hwnd: HWND, interactive: bool) {
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let desired = if interactive {
                (ex | (WS_EX_TOOLWINDOW as isize)) & !(WS_EX_NOACTIVATE as isize)
            } else {
                ex | (WS_EX_NOACTIVATE as isize) | (WS_EX_TOOLWINDOW as isize)
            };
            if desired != ex {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
            }
        }
    }

    fn position_overlay_hwnd(
        overlay_hwnd: HWND,
        tracked: &TrackedWindow,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        force_topmost: bool,
    ) {
        let target_hwnd = tracked.hwnd as HWND;
        let (insert_after, mut flags) = if force_topmost {
            (HWND_TOPMOST, SWP_NOACTIVATE | SWP_SHOWWINDOW)
        } else {
            let prev = unsafe { GetWindow(target_hwnd, GW_HWNDPREV) };
            if prev == overlay_hwnd {
                (HWND_TOP, SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOZORDER)
            } else if prev.is_null() || is_topmost(prev) {
                (HWND_TOP, SWP_NOACTIVATE | SWP_SHOWWINDOW)
            } else {
                (prev, SWP_NOACTIVATE | SWP_SHOWWINDOW)
            }
        };

        if !force_topmost && is_topmost(overlay_hwnd) {
            // Demote from topmost back into the normal z-order band when switching modes.
            flags &= !SWP_NOZORDER;
        }

        unsafe {
            SetWindowPos(overlay_hwnd, insert_after, x, y, w, h, flags);
        }
    }

    fn hide_overlay_hwnd(overlay_hwnd: HWND) {
        unsafe {
            ShowWindow(overlay_hwnd, SW_HIDE);
        }
    }

    fn ensure_overlay_window(
        app_handle: &AppHandle,
        label: &str,
        interactive: bool,
    ) -> Option<(tauri::WebviewWindow, isize)> {
        if let Some(existing) = app_handle.get_webview_window(label) {
            let hwnd = existing.hwnd().ok()?.0 as isize;
            apply_overlay_ex_style(hwnd as HWND, interactive);
            return Some((existing, hwnd));
        }

        let built = tauri::WebviewWindowBuilder::new(app_handle, label, tauri::WebviewUrl::App("overlay.html".into()))
            .title("Clash Verge Overlay")
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .resizable(false)
            .skip_taskbar(true)
            .always_on_top(false)
            .focused(false)
            .visible(false)
            .inner_size(OVERLAY_LOGICAL_WIDTH, OVERLAY_LOGICAL_HEIGHT)
            .background_color(tauri::utils::config::Color(0, 0, 0, 0))
            .build();

        match built {
            Ok(window) => {
                let hwnd = window.hwnd().ok()?.0 as isize;
                apply_overlay_ex_style(hwnd as HWND, interactive);
                Some((window, hwnd))
            }
            Err(err) => {
                logging!(warn, Type::Window, "Failed to create overlay window {label}: {err}");
                None
            }
        }
    }

    fn hide_all_slots(slots: &mut [SlotState]) {
        for (idx, slot) in slots.iter_mut().enumerate() {
            if slot.visible
                && let Some(hwnd) = slot.overlay_hwnd
            {
                hide_overlay_hwnd(hwnd as HWND);
            }
            slot.visible = false;
            slot.expanded = false;
            slot.target_hwnd = None;
            slot.last_rect = None;
            slot.last_emitted = None;
            clear_state_for_label(OVERLAY_WINDOW_LABELS[idx]);
        }
    }

    fn emit_overlay_state(app_handle: &AppHandle, label: &str, state: AppProxyOverlayStateView) {
        set_state_for_label(label, state.clone());
        let handle = app_handle.clone();
        let owned_label = label.to_owned();
        let _ = app_handle.run_on_main_thread(move || {
            let _ = handle.emit_to(&owned_label, OVERLAY_EVENT_NAME, &state);
        });
    }

    async fn load_overlay_context() -> (AppProxySettings, String, String) {
        let verge = Config::verge().await;
        let latest = verge.latest_arc();
        let settings = latest.app_proxy.clone().unwrap_or_default();
        let theme = resolve_theme(latest.theme_mode.as_deref());
        let locale = latest.language.as_deref().unwrap_or("zh").to_owned();
        (settings, theme, locale)
    }

    #[allow(clippy::too_many_arguments)]
    fn sync_slots(
        app_handle: &AppHandle,
        slots: &mut [SlotState],
        tracked: &[TrackedWindow],
        rules_by_id: &HashMap<&str, &AppProxyRule>,
        traffic_by_rule: &HashMap<String, RuleTrafficSnapshot>,
        background_color: &str,
        opacity: u8,
        theme: &str,
        locale: &str,
    ) {
        let wanted_hwnds: HashSet<isize> = tracked.iter().map(|t| t.hwnd).collect();

        // Hide slots whose target windows disappeared or were occluded.
        for (idx, slot) in slots.iter_mut().enumerate() {
            if let Some(target) = slot.target_hwnd
                && !wanted_hwnds.contains(&target)
            {
                if let Some(overlay_hwnd) = slot.overlay_hwnd {
                    hide_overlay_hwnd(overlay_hwnd as HWND);
                }
                slot.visible = false;
                slot.expanded = false;
                slot.target_hwnd = None;
                slot.last_rect = None;
                slot.last_emitted = None;
                clear_state_for_label(OVERLAY_WINDOW_LABELS[idx]);
            }
        }

        // Assign each tracked window to its existing slot or a free slot.
        for target in tracked {
            let slot_idx = if let Some(idx) = slots.iter().position(|s| s.target_hwnd == Some(target.hwnd)) {
                idx
            } else if let Some(idx) = slots.iter().position(|s| s.target_hwnd.is_none()) {
                idx
            } else {
                continue;
            };

            let label = OVERLAY_WINDOW_LABELS[slot_idx];
            let expanded = is_label_expanded(label);
            let Some((_, overlay_hwnd)) = ensure_overlay_window(app_handle, label, expanded) else {
                continue;
            };

            let slot = &mut slots[slot_idx];
            slot.target_hwnd = Some(target.hwnd);
            slot.overlay_hwnd = Some(overlay_hwnd);

            let (draw_x, draw_y, draw_w, draw_h) = if expanded {
                let y = if target.pop_up {
                    target.overlay_y - (target.expanded_h - target.overlay_h)
                } else {
                    target.overlay_y
                };
                (target.overlay_x, y, target.overlay_w, target.expanded_h)
            } else {
                (target.overlay_x, target.overlay_y, target.overlay_w, target.overlay_h)
            };

            let effective_topmost = target.force_topmost || expanded;
            let rect_tuple = (draw_x, draw_y, draw_w, draw_h);
            let was_expanded = slot.expanded;
            if !slot.visible || was_expanded != expanded || slot.last_rect != Some(rect_tuple) || !effective_topmost {
                position_overlay_hwnd(
                    overlay_hwnd as HWND,
                    target,
                    draw_x,
                    draw_y,
                    draw_w,
                    draw_h,
                    effective_topmost,
                );
                if !was_expanded && expanded {
                    unsafe {
                        SetForegroundWindow(overlay_hwnd as HWND);
                    }
                } else if was_expanded && !expanded {
                    unsafe {
                        if GetForegroundWindow() == overlay_hwnd as HWND {
                            SetForegroundWindow(target.hwnd as HWND);
                        }
                    }
                }
                slot.visible = true;
                slot.expanded = expanded;
                slot.last_rect = Some(rect_tuple);
            }

            if let Some(rule) = rules_by_id.get(target.rule_id.as_str()) {
                let stats = traffic_by_rule.get(&rule.id).copied().unwrap_or_default();
                let preview = active_style_preview();
                let (effective_color, effective_opacity) = match preview {
                    Some((color, op)) => (color, op),
                    None => (background_color.to_owned(), opacity),
                };
                let state = AppProxyOverlayStateView {
                    rule_id: rule.id.clone(),
                    process_name: target.process_name.clone(),
                    mode: rule.mode,
                    target_node: rule.target_node.clone(),
                    up_bps: stats.up_bps,
                    down_bps: stats.down_bps,
                    total_sent: stats.total_sent as f64,
                    total_received: stats.total_received as f64,
                    active_connections: stats.active_connections,
                    background_color: effective_color,
                    opacity: effective_opacity,
                    align_h: target.align_h.to_owned(),
                    pop_direction: if target.pop_up {
                        "up".to_owned()
                    } else {
                        "down".to_owned()
                    },
                    theme: theme.to_owned(),
                    locale: locale.to_owned(),
                };
                if slot.last_emitted.as_ref() != Some(&state) {
                    slot.last_emitted = Some(state.clone());
                    emit_overlay_state(app_handle, label, state);
                }
            }
        }
    }

    pub(super) async fn run_loop() {
        let own_pid = std::process::id();
        let mut slots: Vec<SlotState> = (0..MAX_OVERLAY_WINDOWS).map(|_| SlotState::default()).collect();
        let mut aggregator = TrafficAggregator::default();
        let mut traffic_by_rule: HashMap<String, RuleTrafficSnapshot> = HashMap::new();
        let mut last_traffic_poll = Instant::now()
            .checked_sub(TRAFFIC_INTERVAL)
            .unwrap_or_else(Instant::now);
        let mut last_active_target: Option<isize> = None;

        while !OVERLAY_MANAGER.stopped.load(Ordering::SeqCst) {
            let (settings, theme, locale) = load_overlay_context().await;
            let overlay_rules: Vec<&AppProxyRule> = settings
                .rules
                .iter()
                .filter(|r| r.enabled && r.show_overlay && !r.process_name.trim().is_empty())
                .collect();

            if !settings.enabled || !settings.overlay.enabled || overlay_rules.is_empty() {
                hide_all_slots(&mut slots);
                aggregator.reset();
                traffic_by_rule.clear();
                last_active_target = None;
                OVERLAY_MANAGER.notify.notified().await;
                continue;
            }

            let Some(app_handle) = crate::APP_HANDLE.get() else {
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            };

            let now = Instant::now();
            if now.saturating_duration_since(last_traffic_poll) >= TRAFFIC_INTERVAL {
                last_traffic_poll = now;
                let flows = crate::core::app_proxy::flows().await.unwrap_or_default();
                traffic_by_rule = aggregator.update(&flows, &settings.rules, now);
            }

            let overlay_hwnds: HashSet<isize> = slots.iter().filter_map(|s| s.overlay_hwnd).collect();
            let mut pid_cache: HashMap<u32, Option<String>> = HashMap::new();
            let tracked = match settings.overlay.visibility {
                AppProxyOverlayVisibility::ActiveOnly => find_active_target(
                    &overlay_rules,
                    settings.overlay.position,
                    own_pid,
                    &overlay_hwnds,
                    last_active_target,
                    &mut pid_cache,
                ),
                AppProxyOverlayVisibility::Always => find_all_visible_targets(
                    &overlay_rules,
                    settings.overlay.position,
                    own_pid,
                    &overlay_hwnds,
                    &mut pid_cache,
                ),
            };

            if settings.overlay.visibility == AppProxyOverlayVisibility::ActiveOnly {
                last_active_target = tracked.first().map(|t| t.hwnd);
            } else {
                last_active_target = None;
            }

            let rules_by_id: HashMap<&str, &AppProxyRule> = settings.rules.iter().map(|r| (r.id.as_str(), r)).collect();

            sync_slots(
                app_handle,
                &mut slots,
                &tracked,
                &rules_by_id,
                &traffic_by_rule,
                &settings.overlay.background_color,
                settings.overlay.opacity,
                &theme,
                &locale,
            );

            tokio::select! {
                () = tokio::time::sleep(TRACK_INTERVAL) => {}
                () = OVERLAY_MANAGER.notify.notified() => {
                    last_traffic_poll = Instant::now().checked_sub(TRAFFIC_INTERVAL).unwrap_or_else(Instant::now);
                }
            }
        }

        hide_all_slots(&mut slots);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::app_proxy::AppProxyProtocol;

    fn sample_rule(id: &str, proc_name: &str) -> AppProxyRule {
        AppProxyRule {
            id: id.to_owned(),
            process_name: proc_name.to_owned(),
            enabled: true,
            mode: AppProxyRuleMode::Rules,
            target_node: None,
            last_proxy_mode: None,
            show_overlay: true,
            protocol: AppProxyProtocol::Both,
            target_hosts: None,
            target_ports: None,
            target_domains: None,
            localhost_via_proxy: false,
            note: None,
        }
    }

    #[test]
    fn wildcard_process_matching_handles_case_and_lists() {
        assert!(match_process_pattern("chrome.exe", "CHROME.EXE"));
        assert!(match_process_pattern("*code*.exe", "Code.exe"));
        assert!(match_process_pattern("git.exe; ssh.exe", "SSH.exe"));
        assert!(!match_process_pattern("firefox.exe", "chrome.exe"));
        assert!(!match_process_pattern("", "chrome.exe"));
    }

    #[test]
    fn eight_grid_positions_snap_outside_when_windowed_and_inside_when_fullscreen() {
        let screen = Rect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        let windowed = Rect {
            left: 400,
            top: 200,
            right: 1400,
            bottom: 850,
        };
        let (ow, oh) = (320, 38); // pad=5 -> visible 310x28, gap=4

        // Windowed: enough room outside every edge -> hugs OUTSIDE!
        let tc = compute_overlay_origin(windowed, screen, ow, oh, 1.0, AppProxyOverlayPosition::TopCenter);
        let bc = compute_overlay_origin(windowed, screen, ow, oh, 1.0, AppProxyOverlayPosition::BottomCenter);
        let ml = compute_overlay_origin(windowed, screen, ow, oh, 1.0, AppProxyOverlayPosition::MiddleLeft);
        let mr = compute_overlay_origin(windowed, screen, ow, oh, 1.0, AppProxyOverlayPosition::MiddleRight);

        // Top outside: visible bottom = tc.1 + 5 + 28 == windowed.top - 4 (196)
        assert_eq!(tc.1 + 33, windowed.top - 4);
        assert_eq!(tc.2, "center");
        // Bottom outside: visible top = bc.1 + 5 == windowed.bottom + 4 (854)
        assert_eq!(bc.1 + 5, windowed.bottom + 4);
        assert_eq!(bc.2, "center");
        // Left outside: visible right = ml.0 + 5 + 310 == windowed.left - 4 (396)
        assert_eq!(ml.0 + 315, windowed.left - 4);
        assert_eq!(ml.2, "end");
        // Right outside: visible left = mr.0 + 5 == windowed.right + 4 (1404)
        assert_eq!(mr.0 + 5, windowed.right + 4);
        assert_eq!(mr.2, "start");

        // Fullscreen / maximized: no room outside -> falls back tightly INSIDE each edge!
        let fs_tc = compute_overlay_origin(screen, screen, ow, oh, 1.0, AppProxyOverlayPosition::TopCenter);
        let fs_bc = compute_overlay_origin(screen, screen, ow, oh, 1.0, AppProxyOverlayPosition::BottomCenter);
        let fs_ml = compute_overlay_origin(screen, screen, ow, oh, 1.0, AppProxyOverlayPosition::MiddleLeft);
        let fs_mr = compute_overlay_origin(screen, screen, ow, oh, 1.0, AppProxyOverlayPosition::MiddleRight);

        // Top inside: visible top = fs_tc.1 + 5 == screen.top + 4 (4)
        assert_eq!(fs_tc.1 + 5, screen.top + 4);
        // Bottom inside: visible bottom = fs_bc.1 + 33 == screen.bottom - 4 (1036)
        assert_eq!(fs_bc.1 + 33, screen.bottom - 4);
        // Left inside: visible left = fs_ml.0 + 5 == screen.left + 4 (4)
        assert_eq!(fs_ml.0 + 5, screen.left + 4);
        assert_eq!(fs_ml.2, "start");
        // Right inside: visible right = fs_mr.0 + 315 == screen.right - 4 (1916)
        assert_eq!(fs_mr.0 + 315, screen.right - 4);
        assert_eq!(fs_mr.2, "end");
    }

    #[test]
    fn traffic_aggregator_calculates_deltas_and_preserves_totals() {
        let mut agg = TrafficAggregator::default();
        let rules = vec![sample_rule("r1", "chrome.exe")];
        let t0 = Instant::now();
        let flows1 = vec![AppProxyFlowView {
            id: "101".to_owned(),
            pid: 1000,
            proxy_config_id: 1,
            rule_id: 1,
            age_ms: 100,
            sent: 1000.0,
            received: 4000.0,
            port: 443,
            is_udp: false,
            is_ipv6: false,
            process_name: "chrome.exe".to_owned(),
            host: "example.com".to_owned(),
        }];
        let s1 = agg.update(&flows1, &rules, t0);
        assert_eq!(s1["r1"].total_sent, 1000);
        assert_eq!(s1["r1"].total_received, 4000);
        assert_eq!(s1["r1"].active_connections, 1);

        let flows2 = vec![AppProxyFlowView {
            sent: 3000.0,
            received: 10000.0,
            ..flows1[0].clone()
        }];
        let s2 = agg.update(&flows2, &rules, t0 + Duration::from_secs(2));
        assert_eq!(s2["r1"].total_sent, 3000);
        assert_eq!(s2["r1"].total_received, 10000);
        assert!((s2["r1"].up_bps - 1000.0).abs() < 1.0);
        assert!((s2["r1"].down_bps - 3000.0).abs() < 1.0);

        // Flow closes: speed drops to 0, totals remain cumulative.
        let s3 = agg.update(&[], &rules, t0 + Duration::from_secs(3));
        assert_eq!(s3["r1"].total_sent, 3000);
        assert_eq!(s3["r1"].total_received, 10000);
        assert_eq!(s3["r1"].active_connections, 0);
        assert!((s3["r1"].up_bps).abs() < 0.01);
    }
}
