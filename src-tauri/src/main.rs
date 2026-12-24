#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use tauri::{LogicalSize, WebviewWindow};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClickPointPayload {
    x: i32,
    y: i32,
    mouse_btn: u32,
    click_count: u32,
    #[serde(default)]
    delay_ms: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EnginePayload {
    interval_ms: f64,
    hold_ms: f64,
    start_delay_ms: f64,
    repeat_max: u64,
    flags: u32,
    mouse_btn: u32,
    click_count: u32,
    fixed_x: i32,
    fixed_y: i32,
    target_vk: u32,
    text_payload: String,
    legacy_api: bool,
    #[serde(default)]
    cursor_drift_px: i32,
    #[serde(default)]
    click_points: Vec<ClickPointPayload>,
    #[serde(default)]
    lock_enabled: bool,
    #[serde(default)]
    stop_if_closed: bool,
    #[serde(default)]
    lock_kind: String,
    #[serde(default)]
    lock_text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct EngineStatus {
    running: bool,
    count: u64,
    action_req: i32,
    waiting_for_window: bool,
    target_closed: bool,
    active_point_idx: i32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CapturedSpot {
    x: i32,
    y: i32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CaptureRectPayload {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SequenceCapturePayload {
    #[serde(default = "default_capture_count")]
    count: usize,
    #[serde(default)]
    drift_px: i32,
    #[serde(default)]
    lock_enabled: bool,
    #[serde(default)]
    lock_kind: String,
    #[serde(default)]
    lock_text: String,
    #[serde(default)]
    target_hwnd: Option<isize>,
    #[serde(default)]
    monitor_rect: Option<CaptureRectPayload>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct WindowShareItem {
    hwnd: isize,
    title: String,
    exe: String,
    minimized: bool,
    width: i32,
    height: i32,
    thumb_data_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScreenShareItem {
    id: String,
    label: String,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    is_primary: bool,
    thumb_data_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ShareSourcesResult {
    windows: Vec<WindowShareItem>,
    screens: Vec<ScreenShareItem>,
}

fn default_capture_count() -> usize {
    3
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SequenceCaptureResult {
    status: String,
    points: Vec<CapturedSpot>,
    target_label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CursorPos {
    x: i32,
    y: i32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct WindowInfo {
    hwnd: isize,
    title: String,
    exe: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RecordedEvent {
    kind: String,
    value: String,
    x: Option<i32>,
    y: Option<i32>,
    delay_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RecorderStatus {
    recording: bool,
    elapsed_ms: u64,
    events: Vec<RecordedEvent>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AhkStatus {
    alive: bool,
    pid: u32,
    docked: bool,
    has_window: bool,
    win_width: i32,
    win_height: i32,
    message: String,
    exit_code: Option<i32>,
    error_dialog_text: String,
    window_hung: bool,
}

#[cfg(windows)]
mod native {
    use super::{
        AhkStatus, CapturedSpot, CursorPos, EnginePayload, EngineStatus, RecordedEvent,
        RecorderStatus, ScreenShareItem, SequenceCapturePayload, SequenceCaptureResult,
        ShareSourcesResult, WindowInfo, WindowShareItem,
    };
    use std::mem::size_of;
    use std::path::PathBuf;
    use std::process::{Child, Command};
    use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
    use std::sync::{Mutex, OnceLock};
    use std::thread;
    use std::time::{Duration, Instant};

    const INPUT_MOUSE: u32 = 0;
    const INPUT_KEYBOARD: u32 = 1;
    const KEYEVENTF_EXTENDEDKEY: u32 = 0x0001;
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const KEYEVENTF_UNICODE: u32 = 0x0004;
    const MOUSEEVENTF_MOVE: u32 = 0x0001;
    const MOUSEEVENTF_VIRTUALDESK: u32 = 0x4000;
    const MOUSEEVENTF_ABSOLUTE: u32 = 0x8000;

    const FLAG_KEY_MODE: u32 = 1 << 0;
    const FLAG_TEXT_MODE: u32 = 1 << 1;
    const FLAG_PRESS_ENTER: u32 = 1 << 2;
    const FLAG_FIXED_CURSOR: u32 = 1 << 3;
    const FLAG_MOD_CTRL: u32 = 1 << 4;
    const FLAG_MOD_SHIFT: u32 = 1 << 5;
    const FLAG_MOD_ALT: u32 = 1 << 6;
    const FLAG_MOD_WIN: u32 = 1 << 7;
    const FLAG_SEQUENCE_CURSOR: u32 = 1 << 8;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

    use std::collections::HashSet;

    const GWL_STYLE: i32 = -16;
    const GWL_EXSTYLE: i32 = -20;
    const GWLP_HWNDPARENT: i32 = -8;
    const WS_CHILD: isize = 0x4000_0000;
    const WS_VISIBLE: isize = 0x1000_0000;
    const WS_CLIPSIBLINGS: isize = 0x0400_0000;
    const WS_POPUP: isize = 0x8000_0000u32 as isize;
    const WS_CAPTION: isize = 0x00C0_0000;
    const WS_THICKFRAME: isize = 0x0004_0000;
    const WS_SYSMENU: isize = 0x0008_0000;
    const WS_MINIMIZEBOX: isize = 0x0002_0000;
    const WS_MAXIMIZEBOX: isize = 0x0001_0000;
    const WS_EX_TOPMOST: isize = 0x0000_0008;

    const HWND_TOPMOST: isize = -1;
    const HWND_NOTOPMOST: isize = -2;
    const HWND_TOP: isize = 0;

    const SW_HIDE: i32 = 0;
    const SW_SHOWNA: i32 = 8;

    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_FRAMECHANGED: u32 = 0x0020;
    const SWP_SHOWWINDOW: u32 = 0x0040;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOZORDER: u32 = 0x0004;

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct MouseInput {
        dx: i32,
        dy: i32,
        mouse_data: u32,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct KeybdInput {
        w_vk: u16,
        w_scan: u16,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct HardwareInput {
        u_msg: u32,
        w_param_l: u16,
        w_param_h: u16,
    }

    #[repr(C)]
    #[derive(Copy, Clone)]
    union InputUnion {
        mi: MouseInput,
        ki: KeybdInput,
        hi: HardwareInput,
    }

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct Input {
        kind: u32,
        u: InputUnion,
    }

    #[link(name = "user32")]
    extern "system" {
        fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
        fn mouse_event(dw_flags: u32, dx: i32, dy: i32, dw_data: u32, dw_extra_info: usize);
        fn keybd_event(b_vk: u8, b_scan: u8, dw_flags: u32, dw_extra_info: usize);
        fn SetCursorPos(x: i32, y: i32) -> i32;
        fn GetCursorPos(lp_point: *mut Point) -> i32;
        fn GetForegroundWindow() -> isize;
        fn GetAsyncKeyState(v_key: i32) -> i16;
        fn MapVirtualKeyW(u_code: u32, u_map_type: u32) -> u32;
        fn GetSystemMetrics(n_index: i32) -> i32;
        fn EnumWindows(cb: extern "system" fn(isize, isize) -> i32, lparam: isize) -> i32;
        fn EnumChildWindows(
            hwnd_parent: isize,
            cb: extern "system" fn(isize, isize) -> i32,
            lparam: isize,
        ) -> i32;
        fn GetWindowThreadProcessId(hwnd: isize, lpdw_process_id: *mut u32) -> u32;
        fn IsWindow(hwnd: isize) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn IsHungAppWindow(hwnd: isize) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
        fn ClientToScreen(hwnd: isize, lp_point: *mut Point) -> i32;
        fn GetWindowRect(hwnd: isize, lp_rect: *mut Rect) -> i32;
        fn GetClientRect(hwnd: isize, lp_rect: *mut Rect) -> i32;
        fn GetClassNameW(hwnd: isize, lp_class_name: *mut u16, n_max_count: i32) -> i32;
        fn GetWindowTextW(hwnd: isize, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn RedrawWindow(hwnd: isize, lprc_update: isize, hrgn_update: isize, flags: u32) -> i32;
        fn SetWindowPos(
            hwnd: isize,
            hwnd_insert_after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            u_flags: u32,
        ) -> i32;
        fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
        fn SetWindowRgn(hwnd: isize, h_rgn: isize, b_redraw: i32) -> i32;
        fn MonitorFromWindow(hwnd: isize, dw_flags: u32) -> isize;
        fn GetMonitorInfoW(hmonitor: isize, lpmi: *mut MonitorInfo) -> i32;
        fn GetDC(hwnd: isize) -> isize;
        fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
        fn RegisterClassW(wc: *const WndClassW) -> u16;
        fn CreateWindowExW(
            dw_ex_style: u32,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: u32,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            hwnd_parent: isize,
            hmenu: isize,
            hinstance: isize,
            lpparam: isize,
        ) -> isize;
        fn DestroyWindow(hwnd: isize) -> i32;
        fn DefWindowProcW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn SetForegroundWindow(hwnd: isize) -> i32;
        fn SetFocus(hwnd: isize) -> isize;
        fn SetTimer(hwnd: isize, n_id_event: usize, u_elapse: u32, lp_timer_func: isize) -> usize;
        fn KillTimer(hwnd: isize, u_id_event: usize) -> i32;
        fn GetMessageW(lp_msg: *mut WinMsg, hwnd: isize, min: u32, max: u32) -> i32;
        fn TranslateMessage(lp_msg: *const WinMsg) -> i32;
        fn DispatchMessageW(lp_msg: *const WinMsg) -> isize;
        fn PostQuitMessage(n_exit_code: i32);
        fn BeginPaint(hwnd: isize, lp_paint: *mut PaintStruct) -> isize;
        fn EndPaint(hwnd: isize, lp_paint: *const PaintStruct) -> i32;
        fn InvalidateRect(hwnd: isize, lp_rect: isize, b_erase: i32) -> i32;
        fn LoadCursorW(hinstance: isize, lp_cursor_name: *const u16) -> isize;
        fn SetCursor(hcursor: isize) -> isize;
        fn FillRect(hdc: isize, lprc: *const Rect, hbr: isize) -> i32;
        fn FrameRect(hdc: isize, lprc: *const Rect, hbr: isize) -> i32;
        fn DrawTextW(
            hdc: isize,
            lpch_text: *const u16,
            cch_text: i32,
            lprc: *mut Rect,
            format: u32,
        ) -> i32;
        fn PrintWindow(hwnd: isize, hdc_blt: isize, n_flags: u32) -> i32;
        fn EnumDisplayMonitors(
            hdc: isize,
            lprc_clip: isize,
            lpfn_enum: extern "system" fn(isize, isize, *mut Rect, isize) -> i32,
            dw_data: isize,
        ) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateRectRgn(x1: i32, y1: i32, x2: i32, y2: i32) -> isize;
        fn CreateRoundRectRgn(x1: i32, y1: i32, x2: i32, y2: i32, w: i32, h: i32) -> isize;
        fn CombineRgn(hrgn_dst: isize, hrgn_src1: isize, hrgn_src2: isize, i_mode: i32) -> i32;
        fn DeleteObject(ho: isize) -> i32;
        fn CreateCompatibleDC(hdc: isize) -> isize;
        fn DeleteDC(hdc: isize) -> i32;
        fn CreateCompatibleBitmap(hdc: isize, cx: i32, cy: i32) -> isize;
        fn SelectObject(hdc: isize, ho: isize) -> isize;
        fn BitBlt(
            hdc: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            hdc_src: isize,
            x1: i32,
            y1: i32,
            rop: u32,
        ) -> i32;
        fn CreateSolidBrush(color: u32) -> isize;
        fn CreatePen(i_style: i32, c_width: i32, color: u32) -> isize;
        fn MoveToEx(hdc: isize, x: i32, y: i32, lp_pt: isize) -> i32;
        fn LineTo(hdc: isize, x: i32, y: i32) -> i32;
        fn Ellipse(hdc: isize, left: i32, top: i32, right: i32, bottom: i32) -> i32;
        fn SetBkMode(hdc: isize, mode: i32) -> i32;
        fn SetTextColor(hdc: isize, color: u32) -> u32;
        fn GetStockObject(i: i32) -> isize;
        fn CreateFontW(
            c_height: i32,
            c_width: i32,
            c_escapement: i32,
            c_orientation: i32,
            c_weight: i32,
            b_italic: u32,
            b_underline: u32,
            b_strike_out: u32,
            i_char_set: u32,
            i_out_precision: u32,
            i_clip_precision: u32,
            i_quality: u32,
            i_pitch_and_family: u32,
            psz_face_name: *const u16,
        ) -> isize;
        fn SetStretchBltMode(hdc: isize, mode: i32) -> i32;
        fn SetBrushOrgEx(hdc: isize, x: i32, y: i32, lp_pt: isize) -> i32;
        fn StretchBlt(
            hdc_dest: isize,
            x_dest: i32,
            y_dest: i32,
            w_dest: i32,
            h_dest: i32,
            hdc_src: isize,
            x_src: i32,
            y_src: i32,
            w_src: i32,
            h_src: i32,
            rop: u32,
        ) -> i32;
        fn GetDIBits(
            hdc: isize,
            hbm: isize,
            start: u32,
            c_lines: u32,
            lpv_bits: *mut u8,
            lpbmi: *mut BitmapInfoHeader,
            usage: u32,
        ) -> i32;
    }

    #[repr(C)]
    #[derive(Copy, Clone, Default)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    const HALFTONE: i32 = 4;
    const PW_RENDERFULLCONTENT: u32 = 2;
    const MONITORINFOF_PRIMARY: u32 = 1;
    const THUMB_W: i32 = 240;
    const THUMB_H: i32 = 135;

    const RGN_OR: i32 = 2;

    const RDW_INVALIDATE: u32 = 0x0001;
    const RDW_ERASE: u32 = 0x0004;
    const RDW_ALLCHILDREN: u32 = 0x0080;
    const RDW_UPDATENOW: u32 = 0x0100;

    const WM_DESTROY: u32 = 0x0002;
    const WM_MOVE: u32 = 0x0003;
    const WM_WINDOWPOSCHANGED: u32 = 0x0047;
    const DOCK_SUBCLASS_ID: usize = 0x4558_5049;

    #[link(name = "comctl32")]
    extern "system" {
        fn SetWindowSubclass(
            hwnd: isize,
            pfn_subclass: extern "system" fn(isize, u32, usize, isize, usize, usize) -> isize,
            u_id_subclass: usize,
            dw_ref_data: usize,
        ) -> i32;
        fn RemoveWindowSubclass(
            hwnd: isize,
            pfn_subclass: extern "system" fn(isize, u32, usize, isize, usize, usize) -> isize,
            u_id_subclass: usize,
        ) -> i32;
        fn DefSubclassProc(hwnd: isize, u_msg: u32, w_param: usize, l_param: isize) -> isize;
    }

    #[repr(C)]
    #[derive(Copy, Clone, Default)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Copy, Clone, Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn QueryPerformanceCounter(lp_performance_count: *mut i64) -> i32;
        fn QueryPerformanceFrequency(lp_frequency: *mut i64) -> i32;
        fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> isize;
        fn CloseHandle(h_object: isize) -> i32;
        fn QueryFullProcessImageNameW(
            h_process: isize,
            dw_flags: u32,
            lp_exe_name: *mut u16,
            lpdw_size: *mut u32,
        ) -> i32;
        fn GetModuleHandleW(lp_module_name: *const u16) -> isize;
    }

    #[repr(C)]
    #[derive(Copy, Clone, Default)]
    struct MonitorInfo {
        cb_size: u32,
        rc_monitor: Rect,
        rc_work: Rect,
        dw_flags: u32,
    }

    #[repr(C)]
    struct WndClassW {
        style: u32,
        lpfn_wnd_proc: extern "system" fn(isize, u32, usize, isize) -> isize,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: isize,
        h_icon: isize,
        h_cursor: isize,
        hbr_background: isize,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }

    #[repr(C)]
    #[derive(Default)]
    struct WinMsg {
        hwnd: isize,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: Point,
    }

    #[repr(C)]
    struct PaintStruct {
        hdc: isize,
        f_erase: i32,
        rc_paint: Rect,
        f_restore: i32,
        f_inc_update: i32,
        rgb_reserved: [u8; 32],
    }

    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    const SRCCOPY: u32 = 0x00CC_0020;
    const CAPTUREBLT: u32 = 0x4000_0000;
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const WS_EX_TOPMOST_U32: u32 = 0x0000_0008;
    const WS_POPUP_U32: u32 = 0x8000_0000;
    const WS_VISIBLE_U32: u32 = 0x1000_0000;
    const SW_SHOW_WIN: i32 = 5;
    const WM_PAINT: u32 = 0x000F;
    const WM_ERASEBKGND: u32 = 0x0014;
    const WM_KEYDOWN: u32 = 0x0100;
    const WM_MOUSEMOVE: u32 = 0x0200;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_RBUTTONDOWN: u32 = 0x0204;
    const WM_TIMER: u32 = 0x0113;
    const WM_SETCURSOR: u32 = 0x0020;
    const IDC_CROSS: usize = 32515;
    const PS_SOLID: i32 = 0;
    const PS_DASH: i32 = 1;
    const NULL_BRUSH: i32 = 5;
    const TRANSPARENT_BK: i32 = 1;
    const DT_CENTER: u32 = 0x0001;
    const DT_VCENTER: u32 = 0x0004;
    const DT_SINGLELINE: u32 = 0x0020;
    const TIMER_WATCH_TARGET: usize = 1;
    const TIMER_FINISH_BEAT: usize = 2;

    #[link(name = "winmm")]
    extern "system" {
        fn timeBeginPeriod(u_period: u32) -> u32;
        fn timeEndPeriod(u_period: u32) -> u32;
    }

    static RUNNING: AtomicBool = AtomicBool::new(false);
    static COUNT: AtomicU64 = AtomicU64::new(0);
    static WAITING_FOR_WINDOW: AtomicBool = AtomicBool::new(false);
    static TARGET_CLOSED: AtomicBool = AtomicBool::new(false);
    static ACTIVE_POINT_IDX: AtomicI32 = AtomicI32::new(-1);
    static HOT_VK: AtomicI32 = AtomicI32::new(0x75); // F6
    static KILL_VK: AtomicI32 = AtomicI32::new(0x77); // F8
    static OVERLAY_BUSY: AtomicBool = AtomicBool::new(false);

    use std::sync::atomic::AtomicIsize;

    // Lock-free coordinates read directly inside the Win32 drag loop (zero mutex contention)
    static DOCK_ACTIVE: AtomicBool = AtomicBool::new(false);
    static DOCK_VISIBLE: AtomicBool = AtomicBool::new(true);
    static DOCK_HWND: AtomicIsize = AtomicIsize::new(0);
    static DOCK_PARENT_HWND: AtomicIsize = AtomicIsize::new(0);
    static DOCK_OFF_X: AtomicI32 = AtomicI32::new(0);
    static DOCK_OFF_Y: AtomicI32 = AtomicI32::new(0);
    static SUBCLASSED_PARENT: AtomicIsize = AtomicIsize::new(0);
    static HOLD_MODE: AtomicBool = AtomicBool::new(false);
    static HOTKEY_BLOCKED: AtomicBool = AtomicBool::new(false);
    static ACTION_REQ: AtomicI32 = AtomicI32::new(0); // 0=none, 1=start, 2=stop
    static WORKER_GEN: AtomicU64 = AtomicU64::new(0);

    #[inline(always)]
    fn qpc_now() -> i64 {
        let mut t = 0i64;
        unsafe { QueryPerformanceCounter(&mut t) };
        t
    }

    #[inline(always)]
    fn qpc_freq() -> f64 {
        let mut f = 1i64;
        unsafe { QueryPerformanceFrequency(&mut f) };
        f as f64
    }

    #[inline(always)]
    fn is_extended(vk: u16) -> bool {
        matches!(
            vk,
            0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0x5D | 0x6F | 0xA3 | 0xA5
        )
    }

    #[inline(always)]
    fn mouse_flags_for(btn: u32) -> (u32, u32, u32) {
        match btn {
            1 => (0x0008, 0x0010, 0),
            2 => (0x0020, 0x0040, 0),
            3 => (0x0080, 0x0100, 1),
            4 => (0x0080, 0x0100, 2),
            _ => (0x0002, 0x0004, 0),
        }
    }

    #[inline(always)]
    fn key_input(vk: u16, up: bool) -> Input {
        let scan = unsafe { MapVirtualKeyW(vk as u32, 0) as u16 };
        let mut flags = if up { KEYEVENTF_KEYUP } else { 0 };
        if is_extended(vk) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        Input {
            kind: INPUT_KEYBOARD,
            u: InputUnion {
                ki: KeybdInput {
                    w_vk: vk,
                    w_scan: scan,
                    dw_flags: flags,
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        }
    }

    #[inline(always)]
    fn send_legacy_key(vk: u16, up: bool) {
        let scan = unsafe { MapVirtualKeyW(vk as u32, 0) as u8 };
        let mut flags = if up { KEYEVENTF_KEYUP } else { 0 };
        if is_extended(vk) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        unsafe { keybd_event(vk as u8, scan, flags, 0) };
    }

    #[inline(always)]
    fn mouse_input(dx: i32, dy: i32, data: u32, flags: u32) -> Input {
        Input {
            kind: INPUT_MOUSE,
            u: InputUnion {
                mi: MouseInput {
                    dx,
                    dy,
                    mouse_data: data,
                    dw_flags: flags,
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        }
    }

    #[inline(always)]
    fn norm_xy(x: i32, y: i32) -> (i32, i32) {
        unsafe {
            let l = GetSystemMetrics(76);
            let t = GetSystemMetrics(77);
            let w = (GetSystemMetrics(78) - 1).max(1) as i64;
            let h = (GetSystemMetrics(79) - 1).max(1) as i64;
            (
                (((x - l) as i64 * 65535) / w) as i32,
                (((y - t) as i64 * 65535) / h) as i32,
            )
        }
    }

    #[inline(always)]
    fn send_unicode_utf16(units: &[u16], running: &AtomicBool) {
        let sz = size_of::<Input>() as i32;
        for &unit in units {
            if !running.load(Ordering::Relaxed) {
                return;
            }
            let pair = [
                Input {
                    kind: INPUT_KEYBOARD,
                    u: InputUnion {
                        ki: KeybdInput {
                            w_vk: 0,
                            w_scan: unit,
                            dw_flags: KEYEVENTF_UNICODE,
                            time: 0,
                            dw_extra_info: 0,
                        },
                    },
                },
                Input {
                    kind: INPUT_KEYBOARD,
                    u: InputUnion {
                        ki: KeybdInput {
                            w_vk: 0,
                            w_scan: unit,
                            dw_flags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                            time: 0,
                            dw_extra_info: 0,
                        },
                    },
                },
            ];
            unsafe { SendInput(2, pair.as_ptr(), sz) };
        }
    }

    #[inline(always)]
    fn wait_until(target_ticks: i64, freq: f64) {
        loop {
            if !RUNNING.load(Ordering::Relaxed) {
                return;
            }
            let rem = target_ticks - qpc_now();
            if rem <= 0 {
                return;
            }
            let rem_ms = (rem as f64) * 1000.0 / freq;
            if rem_ms > 2.2 {
                thread::sleep(Duration::from_millis((rem_ms - 1.5).min(15.0) as u64));
            } else {
                std::hint::spin_loop();
            }
        }
    }

    pub fn spawn_hotkey_watcher() {
        thread::spawn(|| {
            let mut prev_hot = false;
            let mut prev_kill = false;
            loop {
                let blocked = HOTKEY_BLOCKED.load(Ordering::Relaxed);
                let kill = KILL_VK.load(Ordering::Relaxed);
                let hot = HOT_VK.load(Ordering::Relaxed);
                let hold = HOLD_MODE.load(Ordering::Relaxed);

                let kill_down = kill > 0 && unsafe { GetAsyncKeyState(kill) } < 0;
                if kill_down && !prev_kill {
                    RUNNING.store(false, Ordering::SeqCst);
                    ACTION_REQ.store(2, Ordering::SeqCst);
                }
                prev_kill = kill_down;

                if !blocked && hot > 0 && hot != kill {
                    let hot_down = unsafe { GetAsyncKeyState(hot) } < 0;
                    if hold {
                        if hot_down && !prev_hot {
                            ACTION_REQ.store(1, Ordering::SeqCst);
                        } else if !hot_down && prev_hot {
                            RUNNING.store(false, Ordering::SeqCst);
                            ACTION_REQ.store(2, Ordering::SeqCst);
                        }
                    } else if hot_down && !prev_hot {
                        if RUNNING.load(Ordering::Relaxed) {
                            RUNNING.store(false, Ordering::SeqCst);
                            ACTION_REQ.store(2, Ordering::SeqCst);
                        } else {
                            ACTION_REQ.store(1, Ordering::SeqCst);
                        }
                    }
                    prev_hot = hot_down;
                } else {
                    prev_hot = false;
                }

                thread::sleep(Duration::from_millis(6));
            }
        });
    }

    pub fn sync_hotkeys(hot_vk: i32, kill_vk: i32, hold_mode: bool, blocked: bool) {
        HOT_VK.store(hot_vk, Ordering::Relaxed);
        KILL_VK.store(kill_vk, Ordering::Relaxed);
        HOLD_MODE.store(hold_mode, Ordering::Relaxed);
        HOTKEY_BLOCKED.store(blocked, Ordering::Relaxed);
    }

    fn xorshift64(state: &mut u64) -> u64 {
        let mut x = *state;
        if x == 0 {
            x = 0x9e37_79b9_7f4a_7c15;
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *state = x;
        x
    }

    fn apply_drift(x: i32, y: i32, radius: i32, rng: &mut u64) -> (i32, i32) {
        if radius <= 0 {
            return (x, y);
        }
        let r = radius.min(50) as f64;
        let u1 = (xorshift64(rng) as f64) / (u64::MAX as f64);
        let u2 = (xorshift64(rng) as f64) / (u64::MAX as f64);
        let angle = u1 * std::f64::consts::TAU;
        let dist = u2.sqrt() * r;
        (
            x + (angle.cos() * dist).round() as i32,
            y + (angle.sin() * dist).round() as i32,
        )
    }

    fn read_window_title(hwnd: isize) -> String {
        if hwnd == 0 {
            return String::new();
        }
        let mut buf = [0u16; 512];
        let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..len as usize])
    }

    fn read_window_exe(hwnd: isize) -> String {
        if hwnd == 0 {
            return String::new();
        }
        let mut pid: u32 = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid == 0 {
            return String::new();
        }
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if h == 0 {
            return String::new();
        }
        let mut buf = [0u16; 512];
        let mut size = buf.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut size) };
        unsafe { CloseHandle(h) };
        if ok == 0 || size == 0 {
            return String::new();
        }
        let full = String::from_utf16_lossy(&buf[..size as usize]);
        full.rsplit(['\\', '/']).next().unwrap_or(&full).to_string()
    }

    pub fn get_cursor_pos() -> CursorPos {
        let mut pt = Point::default();
        unsafe { GetCursorPos(&mut pt) };
        CursorPos { x: pt.x, y: pt.y }
    }

    pub fn get_foreground_window() -> WindowInfo {
        let hwnd = unsafe { GetForegroundWindow() };
        WindowInfo {
            hwnd,
            title: read_window_title(hwnd),
            exe: read_window_exe(hwnd),
        }
    }

    extern "system" fn list_win_cb(hwnd: isize, lparam: isize) -> i32 {
        if unsafe { IsWindowVisible(hwnd) } == 0 {
            return 1;
        }
        let title = read_window_title(hwnd);
        if title.trim().is_empty() {
            return 1;
        }
        let out = unsafe { &mut *(lparam as *mut Vec<WindowInfo>) };
        if out.len() < 48 {
            out.push(WindowInfo {
                hwnd,
                title,
                exe: read_window_exe(hwnd),
            });
        }
        1
    }

    pub fn list_open_windows() -> Vec<WindowInfo> {
        let mut out: Vec<WindowInfo> = Vec::new();
        let ptr = &mut out as *mut Vec<WindowInfo> as isize;
        unsafe { EnumWindows(list_win_cb, ptr) };
        out
    }

    fn b64_encode(input: &[u8]) -> String {
        const LUT: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
        let mut i = 0;
        while i < input.len() {
            let b0 = input[i];
            let b1 = if i + 1 < input.len() { input[i + 1] } else { 0 };
            let b2 = if i + 2 < input.len() { input[i + 2] } else { 0 };
            out.push(LUT[(b0 >> 2) as usize] as char);
            out.push(LUT[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
            if i + 1 < input.len() {
                out.push(LUT[(((b1 & 0x0F) << 2) | (b2 >> 6)) as usize] as char);
            } else {
                out.push('=');
            }
            if i + 2 < input.len() {
                out.push(LUT[(b2 & 0x3F) as usize] as char);
            } else {
                out.push('=');
            }
            i += 3;
        }
        out
    }

    fn encode_bmp_data_url(dc: isize, bmp: isize, w: i32, h: i32) -> String {
        if dc == 0 || bmp == 0 || w <= 0 || h <= 0 {
            return String::new();
        }
        let stride = ((w * 3 + 3) & !3) as usize;
        let pixel_bytes = stride * (h as usize);
        let mut bmi = BitmapInfoHeader {
            bi_size: size_of::<BitmapInfoHeader>() as u32,
            bi_width: w,
            bi_height: h,
            bi_planes: 1,
            bi_bit_count: 24,
            bi_compression: 0,
            bi_size_image: pixel_bytes as u32,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        };
        let mut pixels = vec![0u8; pixel_bytes];
        let got = unsafe {
            GetDIBits(
                dc,
                bmp,
                0,
                h as u32,
                pixels.as_mut_ptr(),
                &mut bmi,
                0,
            )
        };
        if got == 0 {
            return String::new();
        }
        let file_size = (54 + pixel_bytes) as u32;
        let mut buf = Vec::with_capacity(file_size as usize);
        // 14-byte BITMAPFILEHEADER
        buf.extend_from_slice(b"BM");
        buf.extend_from_slice(&file_size.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&54u32.to_le_bytes());
        // 40-byte BITMAPINFOHEADER
        buf.extend_from_slice(&bmi.bi_size.to_le_bytes());
        buf.extend_from_slice(&bmi.bi_width.to_le_bytes());
        buf.extend_from_slice(&bmi.bi_height.to_le_bytes());
        buf.extend_from_slice(&bmi.bi_planes.to_le_bytes());
        buf.extend_from_slice(&bmi.bi_bit_count.to_le_bytes());
        buf.extend_from_slice(&bmi.bi_compression.to_le_bytes());
        buf.extend_from_slice(&bmi.bi_size_image.to_le_bytes());
        buf.extend_from_slice(&bmi.bi_x_pels_per_meter.to_le_bytes());
        buf.extend_from_slice(&bmi.bi_y_pels_per_meter.to_le_bytes());
        buf.extend_from_slice(&bmi.bi_clr_used.to_le_bytes());
        buf.extend_from_slice(&bmi.bi_clr_important.to_le_bytes());
        buf.extend_from_slice(&pixels);
        format!("data:image/bmp;base64,{}", b64_encode(&buf))
    }

    fn blit_letterbox_thumb(src_dc: isize, src_x: i32, src_y: i32, src_w: i32, src_h: i32) -> String {
        if src_dc == 0 || src_w <= 0 || src_h <= 0 {
            return String::new();
        }
        unsafe {
            let screen_dc = GetDC(0);
            if screen_dc == 0 {
                return String::new();
            }
            let dst_dc = CreateCompatibleDC(screen_dc);
            let dst_bmp = CreateCompatibleBitmap(screen_dc, THUMB_W, THUMB_H);
            ReleaseDC(0, screen_dc);
            if dst_dc == 0 || dst_bmp == 0 {
                if dst_bmp != 0 {
                    DeleteObject(dst_bmp);
                }
                if dst_dc != 0 {
                    DeleteDC(dst_dc);
                }
                return String::new();
            }
            let old_bmp = SelectObject(dst_dc, dst_bmp);
            let bg = CreateSolidBrush(0x0018_1311);
            let full_rc = Rect {
                left: 0,
                top: 0,
                right: THUMB_W,
                bottom: THUMB_H,
            };
            FillRect(dst_dc, &full_rc, bg);
            DeleteObject(bg);

            let scale_x = (THUMB_W as f64) / (src_w as f64);
            let scale_y = (THUMB_H as f64) / (src_h as f64);
            let scale = scale_x.min(scale_y);
            let dw = ((src_w as f64) * scale).round().max(1.0) as i32;
            let dh = ((src_h as f64) * scale).round().max(1.0) as i32;
            let dx = (THUMB_W - dw) / 2;
            let dy = (THUMB_H - dh) / 2;

            SetStretchBltMode(dst_dc, HALFTONE);
            SetBrushOrgEx(dst_dc, 0, 0, 0);
            StretchBlt(dst_dc, dx, dy, dw, dh, src_dc, src_x, src_y, src_w, src_h, SRCCOPY);

            let url = encode_bmp_data_url(dst_dc, dst_bmp, THUMB_W, THUMB_H);
            SelectObject(dst_dc, old_bmp);
            DeleteObject(dst_bmp);
            DeleteDC(dst_dc);
            url
        }
    }

    fn capture_window_thumb(hwnd: isize, w: i32, h: i32, left: i32, top: i32) -> String {
        if w < 16 || h < 16 {
            return String::new();
        }
        unsafe {
            let screen_dc = GetDC(0);
            if screen_dc == 0 {
                return String::new();
            }
            let src_dc = CreateCompatibleDC(screen_dc);
            let src_bmp = CreateCompatibleBitmap(screen_dc, w, h);
            if src_dc == 0 || src_bmp == 0 {
                if src_bmp != 0 {
                    DeleteObject(src_bmp);
                }
                if src_dc != 0 {
                    DeleteDC(src_dc);
                }
                ReleaseDC(0, screen_dc);
                return String::new();
            }
            let old = SelectObject(src_dc, src_bmp);
            let printed = PrintWindow(hwnd, src_dc, PW_RENDERFULLCONTENT) != 0;
            if !printed {
                BitBlt(src_dc, 0, 0, w, h, screen_dc, left, top, SRCCOPY | CAPTUREBLT);
            }
            ReleaseDC(0, screen_dc);
            let url = blit_letterbox_thumb(src_dc, 0, 0, w, h);
            SelectObject(src_dc, old);
            DeleteObject(src_bmp);
            DeleteDC(src_dc);
            url
        }
    }

    struct ShareWinCollect {
        exclude_hwnd: isize,
        out: Vec<WindowShareItem>,
    }

    extern "system" fn share_win_cb(hwnd: isize, lparam: isize) -> i32 {
        let ctx = unsafe { &mut *(lparam as *mut ShareWinCollect) };
        if ctx.out.len() >= 18 || hwnd == 0 || hwnd == ctx.exclude_hwnd {
            return 1;
        }
        if unsafe { IsWindowVisible(hwnd) } == 0 {
            return 1;
        }
        let ex_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
        // Skip hidden tool windows
        if (ex_style & 0x80) != 0 && (ex_style & 0x0004_0000) == 0 {
            return 1;
        }
        let title = read_window_title(hwnd);
        let trimmed = title.trim();
        if trimmed.is_empty()
            || matches!(
                trimmed,
                "Program Manager"
                    | "Windows Input Experience"
                    | "Microsoft Text Input Application"
                    | "ExpieTask Screen Picker"
            )
        {
            return 1;
        }
        let minimized = unsafe { IsIconic(hwnd) } != 0;
        let mut rc = Rect::default();
        let (w, h, left, top) = if !minimized && unsafe { GetWindowRect(hwnd, &mut rc) } != 0 {
            (
                (rc.right - rc.left).max(0),
                (rc.bottom - rc.top).max(0),
                rc.left,
                rc.top,
            )
        } else {
            (0, 0, 0, 0)
        };
        if !minimized && (w < 80 || h < 60) {
            return 1;
        }
        let thumb_data_url = if minimized {
            String::new()
        } else {
            capture_window_thumb(hwnd, w, h, left, top)
        };
        ctx.out.push(WindowShareItem {
            hwnd,
            title: trimmed.to_string(),
            exe: read_window_exe(hwnd),
            minimized,
            width: w,
            height: h,
            thumb_data_url,
        });
        1
    }

    extern "system" fn share_mon_cb(
        hmon: isize,
        _hdc: isize,
        _rc: *mut Rect,
        lparam: isize,
    ) -> i32 {
        let out = unsafe { &mut *(lparam as *mut Vec<ScreenShareItem>) };
        let mut mi = MonitorInfo {
            cb_size: size_of::<MonitorInfo>() as u32,
            rc_monitor: Rect::default(),
            rc_work: Rect::default(),
            dw_flags: 0,
        };
        if unsafe { GetMonitorInfoW(hmon, &mut mi) } == 0 {
            return 1;
        }
        let x = mi.rc_monitor.left;
        let y = mi.rc_monitor.top;
        let width = (mi.rc_monitor.right - mi.rc_monitor.left).max(1);
        let height = (mi.rc_monitor.bottom - mi.rc_monitor.top).max(1);
        let is_primary = (mi.dw_flags & MONITORINFOF_PRIMARY) != 0;
        let screen_dc = unsafe { GetDC(0) };
        let thumb_data_url = if screen_dc != 0 {
            let url = blit_letterbox_thumb(screen_dc, x, y, width, height);
            unsafe { ReleaseDC(0, screen_dc) };
            url
        } else {
            String::new()
        };
        let idx = out.len() + 1;
        out.push(ScreenShareItem {
            id: format!("screen-{idx}"),
            label: if is_primary {
                format!("Screen {idx} (Primary)")
            } else {
                format!("Screen {idx}")
            },
            x,
            y,
            width,
            height,
            is_primary,
            thumb_data_url,
        });
        1
    }

    pub fn list_share_sources(main_hwnd: isize) -> ShareSourcesResult {
        let mut win_ctx = ShareWinCollect {
            exclude_hwnd: main_hwnd,
            out: Vec::new(),
        };
        let w_ptr = &mut win_ctx as *mut ShareWinCollect as isize;
        unsafe { EnumWindows(share_win_cb, w_ptr) };

        let mut screens: Vec<ScreenShareItem> = Vec::new();
        let s_ptr = &mut screens as *mut Vec<ScreenShareItem> as isize;
        unsafe { EnumDisplayMonitors(0, 0, share_mon_cb, s_ptr) };

        ShareSourcesResult {
            windows: win_ctx.out,
            screens,
        }
    }

    fn matches_window_lock(kind: &str, needle_low: &str) -> bool {
        if needle_low.is_empty() {
            return true;
        }
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd == 0 {
            return false;
        }
        if kind == "exe" {
            read_window_exe(hwnd).to_lowercase().contains(needle_low)
        } else {
            read_window_title(hwnd).to_lowercase().contains(needle_low)
        }
    }

    struct TargetSearch {
        exclude_hwnd: isize,
        is_exe: bool,
        needle_low: String,
        found_hwnd: isize,
    }

    extern "system" fn find_target_cb(hwnd: isize, lparam: isize) -> i32 {
        let ctx = unsafe { &mut *(lparam as *mut TargetSearch) };
        if hwnd == 0 || hwnd == ctx.exclude_hwnd {
            return 1;
        }
        if unsafe { IsWindowVisible(hwnd) } == 0 {
            return 1;
        }
        let matched = if ctx.is_exe {
            let exe = read_window_exe(hwnd);
            !exe.is_empty() && exe.to_lowercase().contains(&ctx.needle_low)
        } else {
            let title = read_window_title(hwnd);
            !title.is_empty() && title.to_lowercase().contains(&ctx.needle_low)
        };
        if matched {
            ctx.found_hwnd = hwnd;
            return 0;
        }
        1
    }

    fn find_target_window(kind: &str, needle_low: &str, exclude_hwnd: isize) -> isize {
        if needle_low.is_empty() {
            return 0;
        }
        let mut ctx = TargetSearch {
            exclude_hwnd,
            is_exe: kind == "exe",
            needle_low: needle_low.to_string(),
            found_hwnd: 0,
        };
        let ptr = &mut ctx as *mut TargetSearch as isize;
        unsafe { EnumWindows(find_target_cb, ptr) };
        ctx.found_hwnd
    }

    fn to_wide_z(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct RestoreGuard {
        main_hwnd: isize,
        was_main_visible: bool,
        was_dock_visible: bool,
    }

    impl Drop for RestoreGuard {
        fn drop(&mut self) {
            if self.was_dock_visible {
                set_ahk_dock_visible(true);
            }
            if self.main_hwnd != 0 && self.was_main_visible {
                unsafe {
                    ShowWindow(self.main_hwnd, SW_SHOW_WIN);
                    SetForegroundWindow(self.main_hwnd);
                }
            }
        }
    }

    struct OverlayData {
        mon_x: i32,
        mon_y: i32,
        width: i32,
        height: i32,
        shot_dc: isize,
        back_dc: isize,
        target_count: usize,
        drift_px: i32,
        target_hwnd: isize,
        target_label: String,
        mouse_x: i32,
        mouse_y: i32,
        has_mouse: bool,
        points: Vec<CapturedSpot>,
        finishing: bool,
        status: String,
        crosshair_cursor: isize,
        font_ui: isize,
        font_mono: isize,
    }

    std::thread_local! {
        static CUR_OVERLAY: std::cell::RefCell<Option<OverlayData>> = const { std::cell::RefCell::new(None) };
    }

    fn paint_overlay(hwnd: isize) {
        let mut ps = PaintStruct {
            hdc: 0,
            f_erase: 0,
            rc_paint: Rect::default(),
            f_restore: 0,
            f_inc_update: 0,
            rgb_reserved: [0u8; 32],
        };
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        if hdc == 0 {
            return;
        }
        CUR_OVERLAY.with(|cell| {
            let borrow = cell.borrow();
            let Some(d) = borrow.as_ref() else { return };
            unsafe {
                let dst = d.back_dc;
                BitBlt(dst, 0, 0, d.width, d.height, d.shot_dc, 0, 0, SRCCOPY);
                SetBkMode(dst, TRANSPARENT_BK);

                // Precision crosshair hairlines with subtle dark backing
                if d.has_mouse {
                    let dark_pen = CreatePen(PS_SOLID, 3, 0x0000_0000);
                    let old_p = SelectObject(dst, dark_pen);
                    MoveToEx(dst, d.mouse_x, 0, 0);
                    LineTo(dst, d.mouse_x, d.height);
                    MoveToEx(dst, 0, d.mouse_y, 0);
                    LineTo(dst, d.width, d.mouse_y);
                    SelectObject(dst, old_p);
                    DeleteObject(dark_pen);

                    let light_pen = CreatePen(PS_SOLID, 1, 0x00FF_FFFF);
                    let old_p = SelectObject(dst, light_pen);
                    MoveToEx(dst, d.mouse_x, 0, 0);
                    LineTo(dst, d.mouse_x, d.height);
                    MoveToEx(dst, 0, d.mouse_y, 0);
                    LineTo(dst, d.width, d.mouse_y);
                    SelectObject(dst, old_p);
                    DeleteObject(light_pen);
                }

                // Placed numbered markers + optional drift preview ring
                let accent_bgr: u32 = 0x00FF_A85E; // #5ea8ff
                let accent_brush = CreateSolidBrush(accent_bgr);
                let ring_pen = CreatePen(PS_SOLID, 2, 0x0000_0000);
                let drift_pen = CreatePen(PS_DASH, 1, accent_bgr);
                let null_brush = GetStockObject(NULL_BRUSH);
                let old_f_num = SelectObject(dst, d.font_mono);

                for (idx, pt) in d.points.iter().enumerate() {
                    let lx = pt.x - d.mon_x;
                    let ly = pt.y - d.mon_y;

                    if d.drift_px > 0 {
                        let r = d.drift_px;
                        let ob = SelectObject(dst, null_brush);
                        let op = SelectObject(dst, drift_pen);
                        Ellipse(dst, lx - r, ly - r, lx + r, ly + r);
                        SelectObject(dst, op);
                        SelectObject(dst, ob);
                    }

                    let ob = SelectObject(dst, accent_brush);
                    let op = SelectObject(dst, ring_pen);
                    Ellipse(dst, lx - 14, ly - 14, lx + 14, ly + 14);
                    SelectObject(dst, op);
                    SelectObject(dst, ob);

                    let num_w = to_wide_z(&(idx + 1).to_string());
                    let mut rc = Rect {
                        left: lx - 14,
                        top: ly - 14,
                        right: lx + 14,
                        bottom: ly + 14,
                    };
                    SetTextColor(dst, 0x0018_100C);
                    DrawTextW(
                        dst,
                        num_w.as_ptr(),
                        -1,
                        &mut rc,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    );
                }

                SelectObject(dst, old_f_num);
                DeleteObject(accent_brush);
                DeleteObject(ring_pen);
                DeleteObject(drift_pen);

                // Floating top-center guide bar
                let bar_w = 430.min(d.width - 24).max(220);
                let bar_h = 36;
                let bar_x = (d.width - bar_w) / 2;
                let bar_y = 18;
                let mut bar_rc = Rect {
                    left: bar_x,
                    top: bar_y,
                    right: bar_x + bar_w,
                    bottom: bar_y + bar_h,
                };
                let bar_bg = CreateSolidBrush(0x0024_1811); // dark slate
                let bar_bdr = CreateSolidBrush(0x0052_4236);
                FillRect(dst, &bar_rc, bar_bg);
                FrameRect(dst, &bar_rc, bar_bdr);
                DeleteObject(bar_bg);
                DeleteObject(bar_bdr);

                let label_prefix = if d.target_label.is_empty() {
                    "Click 3 spots".to_string()
                } else {
                    d.target_label.clone()
                };
                let guide = format!(
                    "{}  ·  {}/{}   |   Right-click Undo   |   Esc Cancel",
                    label_prefix,
                    d.points.len().min(d.target_count),
                    d.target_count
                );
                let guide_w = to_wide_z(&guide);
                let old_f = SelectObject(dst, d.font_ui);
                SetTextColor(dst, 0x00F8_F4F2);
                DrawTextW(
                    dst,
                    guide_w.as_ptr(),
                    -1,
                    &mut bar_rc,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
                SelectObject(dst, old_f);

                // Live coordinate readout near cursor
                if d.has_mouse {
                    let gx = d.mon_x + d.mouse_x;
                    let gy = d.mon_y + d.mouse_y;
                    let coord = format!("{}, {}", gx, gy);
                    let coord_w = to_wide_z(&coord);
                    let rw = 96;
                    let rh = 24;
                    let rx = if d.mouse_x > d.width - rw - 18 {
                        d.mouse_x - rw - 12
                    } else {
                        d.mouse_x + 14
                    };
                    let ry = if d.mouse_y < 42 {
                        d.mouse_y + 14
                    } else {
                        d.mouse_y - rh - 10
                    };
                    let mut c_rc = Rect {
                        left: rx,
                        top: ry,
                        right: rx + rw,
                        bottom: ry + rh,
                    };
                    let c_bg = CreateSolidBrush(0x0024_1811);
                    let c_bdr = CreateSolidBrush(0x0052_4236);
                    FillRect(dst, &c_rc, c_bg);
                    FrameRect(dst, &c_rc, c_bdr);
                    DeleteObject(c_bg);
                    DeleteObject(c_bdr);

                    let old_f2 = SelectObject(dst, d.font_mono);
                    SetTextColor(dst, 0x00FF_FFFF);
                    DrawTextW(
                        dst,
                        coord_w.as_ptr(),
                        -1,
                        &mut c_rc,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    );
                    SelectObject(dst, old_f2);
                }

                BitBlt(hdc, 0, 0, d.width, d.height, dst, 0, 0, SRCCOPY);
            }
        });
        unsafe { EndPaint(hwnd, &ps) };
    }

    extern "system" fn overlay_wnd_proc(
        hwnd: isize,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        match msg {
            WM_ERASEBKGND => 1,
            WM_SETCURSOR => {
                CUR_OVERLAY.with(|cell| {
                    if let Some(d) = cell.borrow().as_ref() {
                        if d.crosshair_cursor != 0 {
                            unsafe { SetCursor(d.crosshair_cursor) };
                        }
                    }
                });
                1
            }
            WM_PAINT => {
                paint_overlay(hwnd);
                0
            }
            WM_MOUSEMOVE => {
                let x = (lparam & 0xFFFF) as i16 as i32;
                let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                CUR_OVERLAY.with(|cell| {
                    if let Some(d) = cell.borrow_mut().as_mut() {
                        d.mouse_x = x;
                        d.mouse_y = y;
                        d.has_mouse = true;
                    }
                });
                unsafe { InvalidateRect(hwnd, 0, 0) };
                0
            }
            WM_LBUTTONDOWN => {
                let x = (lparam & 0xFFFF) as i16 as i32;
                let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                let start_finish = CUR_OVERLAY.with(|cell| {
                    let mut borrow = cell.borrow_mut();
                    let Some(d) = borrow.as_mut() else {
                        return false;
                    };
                    if d.finishing {
                        return false;
                    }
                    d.points.push(CapturedSpot {
                        x: d.mon_x + x,
                        y: d.mon_y + y,
                    });
                    if d.points.len() >= d.target_count {
                        d.finishing = true;
                        d.status = "picked".into();
                        return true;
                    }
                    false
                });
                unsafe { InvalidateRect(hwnd, 0, 0) };
                if start_finish {
                    unsafe { SetTimer(hwnd, TIMER_FINISH_BEAT, 150, 0) };
                }
                0
            }
            WM_RBUTTONDOWN => {
                CUR_OVERLAY.with(|cell| {
                    if let Some(d) = cell.borrow_mut().as_mut() {
                        if !d.finishing {
                            d.points.pop();
                        }
                    }
                });
                unsafe { InvalidateRect(hwnd, 0, 0) };
                0
            }
            WM_KEYDOWN => {
                if wparam == 0x1B {
                    // Escape cancels capture
                    CUR_OVERLAY.with(|cell| {
                        if let Some(d) = cell.borrow_mut().as_mut() {
                            d.status = "cancelled".into();
                            d.points.clear();
                        }
                    });
                    unsafe {
                        DestroyWindow(hwnd);
                        PostQuitMessage(0);
                    }
                    return 0;
                }
                if wparam == 0x08 {
                    // Backspace undoes last spot
                    CUR_OVERLAY.with(|cell| {
                        if let Some(d) = cell.borrow_mut().as_mut() {
                            if !d.finishing {
                                d.points.pop();
                            }
                        }
                    });
                    unsafe { InvalidateRect(hwnd, 0, 0) };
                    return 0;
                }
                0
            }
            WM_TIMER => {
                if wparam == TIMER_FINISH_BEAT {
                    unsafe {
                        KillTimer(hwnd, TIMER_FINISH_BEAT);
                        DestroyWindow(hwnd);
                        PostQuitMessage(0);
                    }
                    return 0;
                }
                if wparam == TIMER_WATCH_TARGET {
                    let target_gone = CUR_OVERLAY.with(|cell| {
                        let mut borrow = cell.borrow_mut();
                        let Some(d) = borrow.as_mut() else {
                            return false;
                        };
                        if d.target_hwnd != 0
                            && unsafe {
                                IsWindow(d.target_hwnd) == 0 || IsWindowVisible(d.target_hwnd) == 0
                            }
                        {
                            d.status = "target_closed".into();
                            d.points.clear();
                            return true;
                        }
                        false
                    });
                    if target_gone {
                        unsafe {
                            KillTimer(hwnd, TIMER_WATCH_TARGET);
                            DestroyWindow(hwnd);
                            PostQuitMessage(0);
                        }
                    }
                    return 0;
                }
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    pub fn capture_sequence_spots(
        main_hwnd: isize,
        payload: SequenceCapturePayload,
    ) -> SequenceCaptureResult {
        if OVERLAY_BUSY.swap(true, Ordering::SeqCst) {
            return SequenceCaptureResult {
                status: "cancelled".into(),
                points: Vec::new(),
                target_label: String::new(),
            };
        }
        struct BusyReset;
        impl Drop for BusyReset {
            fn drop(&mut self) {
                OVERLAY_BUSY.store(false, Ordering::SeqCst);
            }
        }
        let _busy = BusyReset;

        let target_count = payload.count.clamp(1, 12);
        let drift_px = payload.drift_px.clamp(0, 50);
        let raw_label = payload.lock_text.trim().to_string();
        let needle_low = raw_label.to_lowercase();

        // Pre-flight explicit monitor / target window check before hiding ExpieTask
        let mut target_hwnd: isize = 0;
        let (mon_x, mon_y, mon_w, mon_h) = if let Some(mr) = payload.monitor_rect.as_ref() {
            (mr.x, mr.y, mr.width.max(1), mr.height.max(1))
        } else {
            let monitor = if let Some(explicit) = payload.target_hwnd.filter(|&h| h != 0) {
                if unsafe { IsWindow(explicit) } == 0 {
                    return SequenceCaptureResult {
                        status: "not_found".into(),
                        points: Vec::new(),
                        target_label: raw_label,
                    };
                }
                if unsafe { IsIconic(explicit) } != 0 {
                    return SequenceCaptureResult {
                        status: "minimized".into(),
                        points: Vec::new(),
                        target_label: raw_label,
                    };
                }
                target_hwnd = explicit;
                unsafe { MonitorFromWindow(explicit, MONITOR_DEFAULTTONEAREST) }
            } else if payload.lock_enabled && !needle_low.is_empty() {
                target_hwnd = find_target_window(&payload.lock_kind, &needle_low, main_hwnd);
                if target_hwnd == 0 {
                    return SequenceCaptureResult {
                        status: "not_found".into(),
                        points: Vec::new(),
                        target_label: raw_label,
                    };
                }
                if unsafe { IsIconic(target_hwnd) } != 0 {
                    return SequenceCaptureResult {
                        status: "minimized".into(),
                        points: Vec::new(),
                        target_label: raw_label,
                    };
                }
                unsafe { MonitorFromWindow(target_hwnd, MONITOR_DEFAULTTONEAREST) }
            } else {
                unsafe { MonitorFromWindow(main_hwnd, MONITOR_DEFAULTTONEAREST) }
            };

            let mut mi = MonitorInfo {
                cb_size: size_of::<MonitorInfo>() as u32,
                rc_monitor: Rect::default(),
                rc_work: Rect::default(),
                dw_flags: 0,
            };
            if monitor == 0 || unsafe { GetMonitorInfoW(monitor, &mut mi) } == 0 {
                return SequenceCaptureResult {
                    status: "error".into(),
                    points: Vec::new(),
                    target_label: raw_label,
                };
            }
            (
                mi.rc_monitor.left,
                mi.rc_monitor.top,
                (mi.rc_monitor.right - mi.rc_monitor.left).max(1),
                (mi.rc_monitor.bottom - mi.rc_monitor.top).max(1),
            )
        };

        // Hide ExpieTask (and docked AHK window) with guaranteed restoration on exit
        let was_main_visible = main_hwnd != 0 && unsafe { IsWindowVisible(main_hwnd) } != 0;
        let was_dock_visible = DOCK_ACTIVE.load(Ordering::Relaxed) && DOCK_VISIBLE.load(Ordering::Relaxed);
        let _restore = RestoreGuard {
            main_hwnd,
            was_main_visible,
            was_dock_visible,
        };
        if was_dock_visible {
            set_ahk_dock_visible(false);
        }
        if main_hwnd != 0 && was_main_visible {
            unsafe { ShowWindow(main_hwnd, SW_HIDE) };
        }
        thread::sleep(Duration::from_millis(180));

        // Capture live monitor framebuffer via GDI BitBlt
        let screen_dc = unsafe { GetDC(0) };
        if screen_dc == 0 {
            return SequenceCaptureResult {
                status: "error".into(),
                points: Vec::new(),
                target_label: raw_label,
            };
        }
        let shot_dc = unsafe { CreateCompatibleDC(screen_dc) };
        let shot_bmp = unsafe { CreateCompatibleBitmap(screen_dc, mon_w, mon_h) };
        let back_dc = unsafe { CreateCompatibleDC(screen_dc) };
        let back_bmp = unsafe { CreateCompatibleBitmap(screen_dc, mon_w, mon_h) };
        if shot_dc == 0 || shot_bmp == 0 || back_dc == 0 || back_bmp == 0 {
            unsafe {
                if shot_bmp != 0 {
                    DeleteObject(shot_bmp);
                }
                if shot_dc != 0 {
                    DeleteDC(shot_dc);
                }
                if back_bmp != 0 {
                    DeleteObject(back_bmp);
                }
                if back_dc != 0 {
                    DeleteDC(back_dc);
                }
                ReleaseDC(0, screen_dc);
            }
            return SequenceCaptureResult {
                status: "error".into(),
                points: Vec::new(),
                target_label: raw_label,
            };
        }
        let old_shot = unsafe { SelectObject(shot_dc, shot_bmp) };
        let old_back = unsafe { SelectObject(back_dc, back_bmp) };
        unsafe {
            BitBlt(shot_dc, 0, 0, mon_w, mon_h, screen_dc, mon_x, mon_y, SRCCOPY | CAPTUREBLT);
            ReleaseDC(0, screen_dc);
        }

        let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
        let cls_name = to_wide_z("ExpieTaskFreezePickerClass");
        let crosshair = unsafe { LoadCursorW(0, IDC_CROSS as *const u16) };
        let wc = WndClassW {
            style: 0,
            lpfn_wnd_proc: overlay_wnd_proc,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: hinst,
            h_icon: 0,
            h_cursor: crosshair,
            hbr_background: 0,
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: cls_name.as_ptr(),
        };
        unsafe { RegisterClassW(&wc) };

        let ui_face = to_wide_z("Segoe UI");
        let mono_face = to_wide_z("Consolas");
        let font_ui = unsafe { CreateFontW(-13, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, ui_face.as_ptr()) };
        let font_mono = unsafe { CreateFontW(-13, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 5, 0, mono_face.as_ptr()) };

        CUR_OVERLAY.with(|cell| {
            *cell.borrow_mut() = Some(OverlayData {
                mon_x,
                mon_y,
                width: mon_w,
                height: mon_h,
                shot_dc,
                back_dc,
                target_count,
                drift_px,
                target_hwnd,
                target_label: raw_label.clone(),
                mouse_x: mon_w / 2,
                mouse_y: mon_h / 2,
                has_mouse: false,
                points: Vec::with_capacity(target_count),
                finishing: false,
                status: "cancelled".into(),
                crosshair_cursor: crosshair,
                font_ui,
                font_mono,
            });
        });

        let title = to_wide_z("ExpieTask Screen Picker");
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST_U32 | WS_EX_TOOLWINDOW,
                cls_name.as_ptr(),
                title.as_ptr(),
                WS_POPUP_U32 | WS_VISIBLE_U32,
                mon_x,
                mon_y,
                mon_w,
                mon_h,
                0,
                0,
                hinst,
                0,
            )
        };

        if hwnd != 0 {
            unsafe {
                SetForegroundWindow(hwnd);
                SetFocus(hwnd);
                if target_hwnd != 0 {
                    SetTimer(hwnd, TIMER_WATCH_TARGET, 140, 0);
                }
            }
            let mut msg = WinMsg::default();
            while unsafe { GetMessageW(&mut msg, 0, 0, 0) } > 0 {
                unsafe {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }

        let (status, points) = CUR_OVERLAY.with(|cell| {
            if let Some(d) = cell.borrow_mut().take() {
                (d.status, d.points)
            } else {
                ("error".into(), Vec::new())
            }
        });

        unsafe {
            if font_ui != 0 {
                DeleteObject(font_ui);
            }
            if font_mono != 0 {
                DeleteObject(font_mono);
            }
            SelectObject(shot_dc, old_shot);
            SelectObject(back_dc, old_back);
            DeleteObject(shot_bmp);
            DeleteObject(back_bmp);
            DeleteDC(shot_dc);
            DeleteDC(back_dc);
        }

        SequenceCaptureResult {
            status,
            points,
            target_label: raw_label,
        }
    }

    struct RecorderState {
        recording: bool,
        started: Option<Instant>,
        events: Vec<RecordedEvent>,
        gen: u64,
    }

    fn recorder_state() -> &'static Mutex<RecorderState> {
        static REC: OnceLock<Mutex<RecorderState>> = OnceLock::new();
        REC.get_or_init(|| {
            Mutex::new(RecorderState {
                recording: false,
                started: None,
                events: Vec::new(),
                gen: 0,
            })
        })
    }

    fn vk_to_ahk_label(vk: i32) -> String {
        match vk {
            0x08 => "Backspace".into(),
            0x09 => "Tab".into(),
            0x0D => "Enter".into(),
            0x10 | 0xA0 | 0xA1 => "Shift".into(),
            0x11 | 0xA2 | 0xA3 => "Ctrl".into(),
            0x12 | 0xA4 | 0xA5 => "Alt".into(),
            0x1B => "Escape".into(),
            0x20 => "Space".into(),
            0x21 => "PgUp".into(),
            0x22 => "PgDn".into(),
            0x23 => "End".into(),
            0x24 => "Home".into(),
            0x25 => "Left".into(),
            0x26 => "Up".into(),
            0x27 => "Right".into(),
            0x28 => "Down".into(),
            0x2D => "Insert".into(),
            0x2E => "Delete".into(),
            0x30..=0x39 => ((vk as u8) as char).to_string(),
            0x41..=0x5A => (((vk as u8) + 32) as char).to_string(),
            0x70..=0x7B => format!("F{}", vk - 0x6F),
            _ => format!("vk{:02X}", vk),
        }
    }

    pub fn start_recorder(capture_clicks: bool, capture_keys: bool, stop_vk: i32) -> bool {
        let gen = {
            let mut st = recorder_state().lock().unwrap();
            st.gen += 1;
            st.recording = true;
            st.started = Some(Instant::now());
            st.events.clear();
            st.gen
        };

        thread::spawn(move || {
            let mut prev = [false; 256];
            // Seed current key state so held trigger keys do not emit false events
            for vk in 1..255i32 {
                prev[vk as usize] = unsafe { GetAsyncKeyState(vk) } < 0;
            }
            let mut last_ev = Instant::now();
            let stop_key = if stop_vk > 0 && stop_vk < 255 {
                stop_vk
            } else {
                0x77 // F8
            };

            loop {
                thread::sleep(Duration::from_millis(8));
                let still_on = {
                    let st = recorder_state().lock().unwrap();
                    st.recording && st.gen == gen
                };
                if !still_on {
                    break;
                }

                let stop_down = unsafe { GetAsyncKeyState(stop_key) } < 0;
                if stop_down && !prev[stop_key as usize] {
                    let mut st = recorder_state().lock().unwrap();
                    if st.gen == gen {
                        st.recording = false;
                    }
                    break;
                }
                prev[stop_key as usize] = stop_down;

                if capture_clicks {
                    for &(vk, btn) in &[(0x01i32, "left"), (0x02, "right"), (0x04, "middle")] {
                        let down = unsafe { GetAsyncKeyState(vk) } < 0;
                        if down && !prev[vk as usize] {
                            let pt = get_cursor_pos();
                            let delay = last_ev.elapsed().as_millis().max(30) as u64;
                            last_ev = Instant::now();
                            let mut st = recorder_state().lock().unwrap();
                            if st.recording && st.gen == gen && st.events.len() < 200 {
                                st.events.push(RecordedEvent {
                                    kind: "click".into(),
                                    value: btn.into(),
                                    x: Some(pt.x),
                                    y: Some(pt.y),
                                    delay_ms: delay,
                                });
                            }
                        }
                        prev[vk as usize] = down;
                    }
                }

                if capture_keys {
                    for vk in 0x08..=0x7B {
                        if vk == stop_key || vk == 0x10 || vk == 0x11 || vk == 0x12 {
                            continue;
                        }
                        let down = unsafe { GetAsyncKeyState(vk) } < 0;
                        if down && !prev[vk as usize] {
                            let delay = last_ev.elapsed().as_millis().max(30) as u64;
                            last_ev = Instant::now();
                            let mut st = recorder_state().lock().unwrap();
                            if st.recording && st.gen == gen && st.events.len() < 200 {
                                st.events.push(RecordedEvent {
                                    kind: "key".into(),
                                    value: vk_to_ahk_label(vk),
                                    x: None,
                                    y: None,
                                    delay_ms: delay,
                                });
                            }
                        }
                        prev[vk as usize] = down;
                    }
                }
            }
        });

        true
    }

    pub fn stop_recorder() -> RecorderStatus {
        let mut st = recorder_state().lock().unwrap();
        st.recording = false;
        let elapsed_ms = st.started.map(|t| t.elapsed().as_millis() as u64).unwrap_or(0);
        RecorderStatus {
            recording: false,
            elapsed_ms,
            events: st.events.clone(),
        }
    }

    pub fn poll_recorder() -> RecorderStatus {
        let st = recorder_state().lock().unwrap();
        let elapsed_ms = st.started.map(|t| t.elapsed().as_millis() as u64).unwrap_or(0);
        RecorderStatus {
            recording: st.recording,
            elapsed_ms,
            events: st.events.clone(),
        }
    }

    pub fn start_engine(cfg: EnginePayload) -> bool {
        let gen = WORKER_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        RUNNING.store(false, Ordering::SeqCst);
        COUNT.store(0, Ordering::SeqCst);
        ACTION_REQ.store(0, Ordering::SeqCst);
        WAITING_FOR_WINDOW.store(false, Ordering::Relaxed);
        TARGET_CLOSED.store(false, Ordering::SeqCst);
        ACTIVE_POINT_IDX.store(-1, Ordering::Relaxed);
        thread::sleep(Duration::from_millis(4));

        if WORKER_GEN.load(Ordering::SeqCst) != gen {
            return false;
        }
        RUNNING.store(true, Ordering::SeqCst);

        thread::spawn(move || {
            unsafe { timeBeginPeriod(1) };
            let freq = qpc_freq();
            let sz = size_of::<Input>() as i32;
            let mut rng_state = qpc_now() as u64 ^ 0xA5A5_5A5A_1234_5678;

            if cfg.start_delay_ms > 0.0 {
                let target = qpc_now() + ((cfg.start_delay_ms / 1000.0) * freq) as i64;
                wait_until(target, freq);
            }

            let is_key = (cfg.flags & FLAG_KEY_MODE) != 0;
            let is_text = (cfg.flags & FLAG_TEXT_MODE) != 0;
            let press_enter = (cfg.flags & FLAG_PRESS_ENTER) != 0;
            let fixed_cursor = (cfg.flags & FLAG_FIXED_CURSOR) != 0;
            let seq_cursor = (cfg.flags & FLAG_SEQUENCE_CURSOR) != 0 && !cfg.click_points.is_empty();
            let mod_ctrl = (cfg.flags & FLAG_MOD_CTRL) != 0;
            let mod_shift = (cfg.flags & FLAG_MOD_SHIFT) != 0;
            let mod_alt = (cfg.flags & FLAG_MOD_ALT) != 0;
            let mod_win = (cfg.flags & FLAG_MOD_WIN) != 0;
            let drift_px = cfg.cursor_drift_px.clamp(0, 50);
            let lock_needle = cfg.lock_text.trim().to_lowercase();
            let lock_focus = cfg.lock_enabled && !lock_needle.is_empty();
            let stop_if_closed = cfg.stop_if_closed && !lock_needle.is_empty();
            let lock_kind = cfg.lock_kind.clone();
            let mut last_exist_check = Instant::now() - Duration::from_secs(1);

            let mut mods = Vec::with_capacity(4);
            if mod_ctrl {
                mods.push(0xA2u16);
            }
            if mod_shift {
                mods.push(0xA0u16);
            }
            if mod_alt {
                mods.push(0xA4u16);
            }
            if mod_win {
                mods.push(0x5Bu16);
            }

            let text_utf16: Vec<u16> = cfg.text_payload.encode_utf16().collect();
            let (base_down, base_up, base_data) = mouse_flags_for(cfg.mouse_btn);
            let base_clicks = cfg.click_count.clamp(1, 3);
            let hold_ticks = if cfg.hold_ms > 0.0 {
                ((cfg.hold_ms / 1000.0) * freq) as i64
            } else {
                0
            };
            let base_interval_ticks = ((cfg.interval_ms.max(0.0) / 1000.0) * freq) as i64;
            let mut seq_idx: usize = 0;

            let mut next_tick = qpc_now();
            while RUNNING.load(Ordering::Relaxed) && WORKER_GEN.load(Ordering::SeqCst) == gen {
                if stop_if_closed && last_exist_check.elapsed() >= Duration::from_millis(160) {
                    last_exist_check = Instant::now();
                    if find_target_window(&lock_kind, &lock_needle, 0) == 0 {
                        TARGET_CLOSED.store(true, Ordering::SeqCst);
                        WAITING_FOR_WINDOW.store(false, Ordering::Relaxed);
                        RUNNING.store(false, Ordering::SeqCst);
                        break;
                    }
                }
                if lock_focus && !matches_window_lock(&lock_kind, &lock_needle) {
                    WAITING_FOR_WINDOW.store(true, Ordering::Relaxed);
                    thread::sleep(Duration::from_millis(80));
                    next_tick = qpc_now();
                    continue;
                }
                WAITING_FOR_WINDOW.store(false, Ordering::Relaxed);

                let mut step_interval_ticks = base_interval_ticks;

                if is_key {
                    ACTIVE_POINT_IDX.store(-1, Ordering::Relaxed);
                    if is_text {
                        send_unicode_utf16(&text_utf16, &RUNNING);
                        if press_enter && RUNNING.load(Ordering::Relaxed) {
                            if cfg.legacy_api {
                                send_legacy_key(0x0D, false);
                                send_legacy_key(0x0D, true);
                            } else {
                                let pair = [key_input(0x0D, false), key_input(0x0D, true)];
                                unsafe { SendInput(2, pair.as_ptr(), sz) };
                            }
                        }
                    } else if cfg.target_vk > 0 {
                        let vk = cfg.target_vk as u16;
                        if cfg.legacy_api {
                            for &m in &mods {
                                send_legacy_key(m, false);
                            }
                            send_legacy_key(vk, false);
                            if hold_ticks > 0 {
                                wait_until(qpc_now() + hold_ticks, freq);
                            }
                            send_legacy_key(vk, true);
                            for &m in mods.iter().rev() {
                                send_legacy_key(m, true);
                            }
                        } else {
                            let mut downs = Vec::with_capacity(mods.len() + 1);
                            for &m in &mods {
                                downs.push(key_input(m, false));
                            }
                            downs.push(key_input(vk, false));
                            unsafe { SendInput(downs.len() as u32, downs.as_ptr(), sz) };
                            if hold_ticks > 0 {
                                wait_until(qpc_now() + hold_ticks, freq);
                            }
                            let mut ups = Vec::with_capacity(mods.len() + 1);
                            ups.push(key_input(vk, true));
                            for &m in mods.iter().rev() {
                                ups.push(key_input(m, true));
                            }
                            unsafe { SendInput(ups.len() as u32, ups.as_ptr(), sz) };
                        }
                    }
                    COUNT.fetch_add(1, Ordering::Relaxed);
                } else {
                    let (down_flag, up_flag, mouse_data, clicks) = if seq_cursor {
                        let pt = &cfg.click_points[seq_idx % cfg.click_points.len()];
                        ACTIVE_POINT_IDX.store((seq_idx % cfg.click_points.len()) as i32, Ordering::Relaxed);
                        seq_idx = (seq_idx + 1) % cfg.click_points.len();
                        let (tx, ty) = apply_drift(pt.x, pt.y, drift_px, &mut rng_state);
                        if cfg.legacy_api {
                            unsafe { SetCursorPos(tx, ty) };
                        } else {
                            let (nx, ny) = norm_xy(tx, ty);
                            let mv = mouse_input(
                                nx,
                                ny,
                                0,
                                MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                            );
                            unsafe { SendInput(1, &mv, sz) };
                        }
                        if pt.delay_ms > 0 {
                            step_interval_ticks = ((pt.delay_ms as f64 / 1000.0) * freq) as i64;
                        }
                        let (df, uf, md) = mouse_flags_for(pt.mouse_btn);
                        (df, uf, md, pt.click_count.clamp(1, 3))
                    } else {
                        ACTIVE_POINT_IDX.store(-1, Ordering::Relaxed);
                        if fixed_cursor {
                            let (tx, ty) = apply_drift(cfg.fixed_x, cfg.fixed_y, drift_px, &mut rng_state);
                            if cfg.legacy_api {
                                unsafe { SetCursorPos(tx, ty) };
                            } else {
                                let (nx, ny) = norm_xy(tx, ty);
                                let mv = mouse_input(
                                    nx,
                                    ny,
                                    0,
                                    MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                                );
                                unsafe { SendInput(1, &mv, sz) };
                            }
                        }
                        (base_down, base_up, base_data, base_clicks)
                    };

                    for _ in 0..clicks {
                        if !RUNNING.load(Ordering::Relaxed) {
                            break;
                        }
                        if cfg.legacy_api {
                            unsafe { mouse_event(down_flag, 0, 0, mouse_data, 0) };
                            if hold_ticks > 0 {
                                wait_until(qpc_now() + hold_ticks, freq);
                            }
                            unsafe { mouse_event(up_flag, 0, 0, mouse_data, 0) };
                        } else {
                            let down = mouse_input(0, 0, mouse_data, down_flag);
                            unsafe { SendInput(1, &down, sz) };
                            if hold_ticks > 0 {
                                wait_until(qpc_now() + hold_ticks, freq);
                            }
                            let up = mouse_input(0, 0, mouse_data, up_flag);
                            unsafe { SendInput(1, &up, sz) };
                        }
                        COUNT.fetch_add(1, Ordering::Relaxed);
                    }
                }

                if cfg.repeat_max > 0 && COUNT.load(Ordering::Relaxed) >= cfg.repeat_max {
                    break;
                }

                if step_interval_ticks > 0 {
                    next_tick += step_interval_ticks;
                    let now = qpc_now();
                    if next_tick < now {
                        next_tick = now;
                    }
                    wait_until(next_tick, freq);
                } else {
                    thread::yield_now();
                }
            }

            if WORKER_GEN.load(Ordering::SeqCst) == gen {
                RUNNING.store(false, Ordering::SeqCst);
                WAITING_FOR_WINDOW.store(false, Ordering::Relaxed);
                ACTIVE_POINT_IDX.store(-1, Ordering::Relaxed);
            }
            unsafe { timeEndPeriod(1) };
        });

        true
    }

    pub fn stop_engine() {
        RUNNING.store(false, Ordering::SeqCst);
        ACTION_REQ.store(0, Ordering::SeqCst);
        WAITING_FOR_WINDOW.store(false, Ordering::Relaxed);
        TARGET_CLOSED.store(false, Ordering::SeqCst);
        ACTIVE_POINT_IDX.store(-1, Ordering::Relaxed);
    }

    pub fn poll_engine() -> EngineStatus {
        let req = ACTION_REQ.swap(0, Ordering::SeqCst);
        EngineStatus {
            running: RUNNING.load(Ordering::Relaxed),
            count: COUNT.load(Ordering::Relaxed),
            action_req: req,
            waiting_for_window: WAITING_FOR_WINDOW.load(Ordering::Relaxed),
            target_closed: TARGET_CLOSED.load(Ordering::Relaxed),
            active_point_idx: ACTIVE_POINT_IDX.load(Ordering::Relaxed),
        }
    }

    struct AhkState {
        child: Option<Child>,
        pid: u32,
        hwnd: isize,
        parent_hwnd: isize,
        hwnd_score: i64,
        orig_style: isize,
        orig_exstyle: isize,
        orig_client_w: i32,
        orig_client_h: i32,
        docked: bool,
        dock_visible: bool,
        rect: (i32, i32, i32, i32),
        clip_rect: Option<(i32, i32, i32, i32)>,
        corner_radius: i32,
        last_applied_region: Option<(Option<(i32, i32, i32, i32)>, i32, i32, i32)>,
        pre_existing_guis: HashSet<isize>,
        script_name: String,
        message: String,
    }

    impl Default for AhkState {
        fn default() -> Self {
            Self {
                child: None,
                pid: 0,
                hwnd: 0,
                parent_hwnd: 0,
                hwnd_score: 0,
                orig_style: 0,
                orig_exstyle: 0,
                orig_client_w: 0,
                orig_client_h: 0,
                docked: true,
                dock_visible: true,
                rect: (24, 100, 640, 320),
                clip_rect: None,
                corner_radius: 9,
                last_applied_region: None,
                pre_existing_guis: HashSet::new(),
                script_name: String::new(),
                message: String::new(),
            }
        }
    }

    fn ahk_state() -> &'static Mutex<AhkState> {
        static STATE: OnceLock<Mutex<AhkState>> = OnceLock::new();
        STATE.get_or_init(|| Mutex::new(AhkState::default()))
    }

    struct EnumSnapshot {
        guis: HashSet<isize>,
    }

    extern "system" fn snapshot_cb(hwnd: isize, lparam: isize) -> i32 {
        unsafe {
            let ctx = &mut *(lparam as *mut EnumSnapshot);
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let mut cls_buf = [0u16; 64];
            let len = GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
            if len > 0 {
                let cls = String::from_utf16_lossy(&cls_buf[..len as usize]);
                if cls == "AutoHotkeyGUI" {
                    ctx.guis.insert(hwnd);
                }
            }
        }
        1
    }

    fn snapshot_existing_ahk_guis() -> HashSet<isize> {
        let mut ctx = EnumSnapshot {
            guis: HashSet::new(),
        };
        unsafe {
            EnumWindows(snapshot_cb, (&mut ctx as *mut EnumSnapshot) as isize);
        }
        ctx.guis
    }

    struct EnumSearch {
        target_pid: u32,
        exclude_hwnd: isize,
        pre_existing: *const HashSet<isize>,
        best_hwnd: isize,
        best_score: i64,
    }

    extern "system" fn enum_cb(hwnd: isize, lparam: isize) -> i32 {
        unsafe {
            let ctx = &mut *(lparam as *mut EnumSearch);
            if hwnd == ctx.exclude_hwnd || IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);

            let mut rect = Rect::default();
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return 1;
            }
            let w = (rect.right - rect.left) as i64;
            let h = (rect.bottom - rect.top) as i64;
            if w < 80 || h < 50 {
                return 1;
            }

            let mut cls_buf = [0u16; 64];
            let len = GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
            let cls = if len > 0 {
                String::from_utf16_lossy(&cls_buf[..len as usize])
            } else {
                String::new()
            };
            if matches!(
                cls.as_str(),
                "tooltips_class32" | "SysShadow" | "MSCTFIME UI" | "IME"
            ) {
                return 1;
            }

            let is_ahk_gui = cls == "AutoHotkeyGUI";
            let same_pid = ctx.target_pid != 0 && pid == ctx.target_pid;
            let is_new_gui = is_ahk_gui && !(*ctx.pre_existing).contains(&hwnd);

            // Match either:
            // 1) A window belonging to our spawned AutoHotkey PID, OR
            // 2) Any brand-new AutoHotkeyGUI (handles AHK launcher stubs, relaunch-as-admin, #SingleInstance Force)
            if !same_pid && !is_new_gui {
                return 1;
            }

            let area = w * h;
            let score = area
                + if is_ahk_gui { 50_000_000 } else { 0 }
                + if same_pid { 10_000_000 } else { 0 }
                + if is_new_gui { 5_000_000 } else { 0 };

            if score > ctx.best_score {
                ctx.best_score = score;
                ctx.best_hwnd = hwnd;
            }
        }
        1
    }

    fn find_best_ahk_window(
        pid: u32,
        exclude_hwnd: isize,
        pre_existing: &HashSet<isize>,
    ) -> (isize, i64) {
        let mut ctx = EnumSearch {
            target_pid: pid,
            exclude_hwnd,
            pre_existing,
            best_hwnd: 0,
            best_score: 0,
        };
        unsafe {
            EnumWindows(enum_cb, (&mut ctx as *mut EnumSearch) as isize);
        }
        (ctx.best_hwnd, ctx.best_score)
    }

    struct DialogChildCollect {
        parts: Vec<String>,
    }

    extern "system" fn dialog_child_cb(hwnd: isize, lparam: isize) -> i32 {
        unsafe {
            let ctx = &mut *(lparam as *mut DialogChildCollect);
            let mut cls_buf = [0u16; 32];
            let clen = GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
            if clen <= 0 {
                return 1;
            }
            let cls = String::from_utf16_lossy(&cls_buf[..clen as usize]);
            if cls != "Static" {
                return 1;
            }
            let mut txt_buf = [0u16; 512];
            let tlen = GetWindowTextW(hwnd, txt_buf.as_mut_ptr(), txt_buf.len() as i32);
            if tlen > 0 {
                let text = String::from_utf16_lossy(&txt_buf[..tlen as usize])
                    .trim()
                    .to_string();
                if !text.is_empty() {
                    ctx.parts.push(text);
                }
            }
        }
        1
    }

    struct DialogSearch {
        target_pid: u32,
        script_name_lower: String,
        found_text: String,
    }

    extern "system" fn dialog_enum_cb(hwnd: isize, lparam: isize) -> i32 {
        unsafe {
            let ctx = &mut *(lparam as *mut DialogSearch);
            if !ctx.found_text.is_empty() || IsWindowVisible(hwnd) == 0 {
                return if ctx.found_text.is_empty() { 1 } else { 0 };
            }
            let mut cls_buf = [0u16; 32];
            let clen = GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
            if clen <= 0 {
                return 1;
            }
            let cls = String::from_utf16_lossy(&cls_buf[..clen as usize]);
            if cls != "#32770" {
                return 1;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            let mut title_buf = [0u16; 256];
            let tlen = GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32);
            let title = if tlen > 0 {
                String::from_utf16_lossy(&title_buf[..tlen as usize])
                    .trim()
                    .to_string()
            } else {
                String::new()
            };
            let same_pid = ctx.target_pid != 0 && pid == ctx.target_pid;
            let name_match = !ctx.script_name_lower.is_empty()
                && title.to_ascii_lowercase().contains(&ctx.script_name_lower);
            if !same_pid && !name_match {
                return 1;
            }

            let mut children = DialogChildCollect { parts: Vec::new() };
            EnumChildWindows(
                hwnd,
                dialog_child_cb,
                (&mut children as *mut DialogChildCollect) as isize,
            );
            let mut combined = String::new();
            if !title.is_empty() {
                combined.push_str(&title);
            }
            for part in children.parts {
                if !combined.is_empty() {
                    combined.push_str(" — ");
                }
                combined.push_str(&part.replace(['\r', '\n'], " "));
            }
            let normalized = combined
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if !normalized.is_empty() {
                ctx.found_text = normalized.chars().take(400).collect();
                return 0;
            }
        }
        1
    }

    fn find_ahk_error_dialog(target_pid: u32, script_name: &str) -> String {
        if target_pid == 0 && script_name.trim().is_empty() {
            return String::new();
        }
        let mut ctx = DialogSearch {
            target_pid,
            script_name_lower: script_name.trim().to_ascii_lowercase(),
            found_text: String::new(),
        };
        unsafe {
            EnumWindows(dialog_enum_cb, (&mut ctx as *mut DialogSearch) as isize);
        }
        ctx.found_text
    }

    fn measure_client_size(hwnd: isize) -> (i32, i32) {
        unsafe {
            let mut r = Rect::default();
            if GetClientRect(hwnd, &mut r) != 0 {
                let w = (r.right - r.left).max(0);
                let h = (r.bottom - r.top).max(0);
                if w >= 80 && h >= 50 {
                    return (w, h);
                }
            }
            if GetWindowRect(hwnd, &mut r) != 0 {
                let w = (r.right - r.left).max(0);
                let h = (r.bottom - r.top).max(0);
                if w >= 80 && h >= 50 {
                    return (w, h);
                }
            }
        }
        (0, 0)
    }

    fn apply_clip_region(
        hwnd: isize,
        rect: (i32, i32, i32, i32),
        clip: Option<(i32, i32, i32, i32)>,
        bottom_radius: i32,
    ) {
        if hwnd == 0 {
            return;
        }
        unsafe {
            if IsWindow(hwnd) == 0 {
                return;
            }
            let (win_w, win_h) = (rect.2.max(1), rect.3.max(1));
            let (l, t, r, b) = match clip {
                Some((cl, ct, cr, cb)) if cr > cl && cb > ct => (
                    cl.max(0),
                    ct.max(0),
                    cr.min(win_w),
                    cb.min(win_h),
                ),
                Some(_) => {
                    // Completely clipped out of view — hide overlay cleanly without resetting style
                    ShowWindow(hwnd, SW_HIDE);
                    return;
                }
                None => (0, 0, win_w, win_h),
            };
            if r <= l || b <= t {
                ShowWindow(hwnd, SW_HIDE);
                return;
            }

            let rad = bottom_radius
                .max(0)
                .min((r - l) / 2)
                .min((b - t) / 2);
            let touches_bottom = b >= win_h - 1;

            if touches_bottom && rad >= 2 {
                // Round bottom corners to match the curved UI bezel while keeping the top edge square
                let hrgn = CreateRoundRectRgn(l, t, r + 1, b + 1, rad * 2, rad * 2);
                if hrgn != 0 {
                    let top_cut = (t + rad).min(b + 1);
                    let top_rgn = CreateRectRgn(l, t, r + 1, top_cut);
                    if top_rgn != 0 {
                        CombineRgn(hrgn, hrgn, top_rgn, RGN_OR);
                        DeleteObject(top_rgn);
                    }
                    // Keep horizontally clipped edges square so only actual bezel corners curve
                    if l > 1 {
                        let left_rgn =
                            CreateRectRgn(l, (b - rad).max(t), (l + rad).min(r + 1), b + 1);
                        if left_rgn != 0 {
                            CombineRgn(hrgn, hrgn, left_rgn, RGN_OR);
                            DeleteObject(left_rgn);
                        }
                    }
                    if r < win_w - 1 {
                        let right_rgn =
                            CreateRectRgn((r - rad).max(l), (b - rad).max(t), r + 1, b + 1);
                        if right_rgn != 0 {
                            CombineRgn(hrgn, hrgn, right_rgn, RGN_OR);
                            DeleteObject(right_rgn);
                        }
                    }
                    // SetWindowRgn takes ownership of hrgn on success
                    if SetWindowRgn(hwnd, hrgn, 1) == 0 {
                        DeleteObject(hrgn);
                    }
                }
            } else {
                let hrgn = CreateRectRgn(l, t, r + 1, b + 1);
                if hrgn != 0 {
                    if SetWindowRgn(hwnd, hrgn, 1) == 0 {
                        DeleteObject(hrgn);
                    }
                }
            }
        }
    }

    fn sync_dock_atomics(
        hwnd: isize,
        parent_hwnd: isize,
        docked: bool,
        dock_visible: bool,
        rect: (i32, i32, i32, i32),
    ) {
        DOCK_OFF_X.store(rect.0, Ordering::Relaxed);
        DOCK_OFF_Y.store(rect.1, Ordering::Relaxed);
        DOCK_PARENT_HWND.store(parent_hwnd, Ordering::Relaxed);
        DOCK_HWND.store(hwnd, Ordering::Relaxed);
        DOCK_VISIBLE.store(dock_visible, Ordering::Release);
        DOCK_ACTIVE.store(
            docked && dock_visible && hwnd != 0 && parent_hwnd != 0,
            Ordering::Release,
        );
    }

    fn fast_move_overlay(parent_hwnd: isize) {
        if !DOCK_ACTIVE.load(Ordering::Acquire) || !DOCK_VISIBLE.load(Ordering::Acquire) {
            return;
        }
        let hwnd = DOCK_HWND.load(Ordering::Relaxed);
        if hwnd == 0 || parent_hwnd == 0 {
            return;
        }
        unsafe {
            if IsWindow(hwnd) == 0 {
                return;
            }
            if IsIconic(parent_hwnd) != 0 {
                ShowWindow(hwnd, SW_HIDE);
                return;
            }
            let mut pt = Point {
                x: DOCK_OFF_X.load(Ordering::Relaxed),
                y: DOCK_OFF_Y.load(Ordering::Relaxed),
            };
            ClientToScreen(parent_hwnd, &mut pt);
            // Pure GPU-composited move: zero resize, zero Z-order churn, zero RedrawWindow stall
            SetWindowPos(
                hwnd,
                0,
                pt.x,
                pt.y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    extern "system" fn dock_subclass_proc(
        hwnd: isize,
        u_msg: u32,
        w_param: usize,
        l_param: isize,
        u_id_subclass: usize,
        _dw_ref_data: usize,
    ) -> isize {
        let res = unsafe { DefSubclassProc(hwnd, u_msg, w_param, l_param) };
        match u_msg {
            WM_MOVE | WM_WINDOWPOSCHANGED => {
                fast_move_overlay(hwnd);
            }
            WM_DESTROY => {
                DOCK_ACTIVE.store(false, Ordering::Release);
                DOCK_HWND.store(0, Ordering::Relaxed);
                DOCK_PARENT_HWND.store(0, Ordering::Relaxed);
                let _ = SUBCLASSED_PARENT.compare_exchange(
                    hwnd,
                    0,
                    Ordering::SeqCst,
                    Ordering::SeqCst,
                );
                unsafe {
                    RemoveWindowSubclass(hwnd, dock_subclass_proc, u_id_subclass);
                }
            }
            _ => {}
        }
        res
    }

    fn ensure_dock_subclass(parent_hwnd: isize) {
        if parent_hwnd == 0 {
            return;
        }
        let prev = SUBCLASSED_PARENT.load(Ordering::SeqCst);
        if prev == parent_hwnd {
            return;
        }
        unsafe {
            if prev != 0 && IsWindow(prev) != 0 {
                RemoveWindowSubclass(prev, dock_subclass_proc, DOCK_SUBCLASS_ID);
            }
            if SetWindowSubclass(parent_hwnd, dock_subclass_proc, DOCK_SUBCLASS_ID, 0) != 0 {
                SUBCLASSED_PARENT.store(parent_hwnd, Ordering::SeqCst);
            }
        }
    }

    /// Positions an owned borderless WS_POPUP window directly over the monitor glass
    /// in screen coordinates so WebView2's DirectComposition compositor can NEVER cover it.
    fn position_owned_overlay(
        hwnd: isize,
        parent_hwnd: isize,
        rect: (i32, i32, i32, i32),
        clip_rect: Option<(i32, i32, i32, i32)>,
        dock_visible: bool,
        force_redraw: bool,
        sync_zorder: bool,
    ) {
        if hwnd == 0 || parent_hwnd == 0 {
            return;
        }
        unsafe {
            if IsWindow(hwnd) == 0 || IsWindow(parent_hwnd) == 0 {
                return;
            }
            let clipped_empty = matches!(clip_rect, Some((l, t, r, b)) if r <= l || b <= t);
            if !dock_visible || clipped_empty || IsIconic(parent_hwnd) != 0 {
                ShowWindow(hwnd, SW_HIDE);
                return;
            }
            let mut pt = Point {
                x: rect.0,
                y: rect.1,
            };
            ClientToScreen(parent_hwnd, &mut pt);
            let w = rect.2.max(80);
            let h = rect.3.max(50);
            let parent_topmost = (GetWindowLongPtrW(parent_hwnd, GWL_EXSTYLE) & WS_EX_TOPMOST) != 0;
            let overlay_topmost = (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_TOPMOST) != 0;
            let topmost_changed = parent_topmost != overlay_topmost;
            let is_vis = IsWindowVisible(hwnd) != 0;

            let mut cur = Rect::default();
            let got_rect = GetWindowRect(hwnd, &mut cur) != 0;
            let same_pos = got_rect && cur.left == pt.x && cur.top == pt.y;
            let same_size = got_rect && (cur.right - cur.left) == w && (cur.bottom - cur.top) == h;

            if same_pos && same_size && is_vis && !topmost_changed && !sync_zorder && !force_redraw {
                return;
            }

            // Fast move-only path: never trigger control resize or forced repaint when dragging
            if same_size && is_vis && !topmost_changed && !sync_zorder && !force_redraw {
                SetWindowPos(
                    hwnd,
                    0,
                    pt.x,
                    pt.y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
                return;
            }

            let insert_after = if parent_topmost {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            };
            let mut flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
            if !sync_zorder && !topmost_changed {
                flags |= SWP_NOZORDER;
            }
            if same_size {
                flags |= SWP_NOSIZE;
            }
            SetWindowPos(hwnd, insert_after, pt.x, pt.y, w, h, flags);
            if !is_vis {
                ShowWindow(hwnd, SW_SHOWNA);
            }
            if force_redraw {
                RedrawWindow(
                    hwnd,
                    0,
                    0,
                    RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
                );
            }
        }
    }

    fn dock_hwnd(
        hwnd: isize,
        parent_hwnd: isize,
        rect: (i32, i32, i32, i32),
        clip_rect: Option<(i32, i32, i32, i32)>,
        dock_visible: bool,
    ) -> (isize, isize) {
        ensure_dock_subclass(parent_hwnd);
        unsafe {
            let orig_style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            let orig_exstyle = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let clipped_empty = matches!(clip_rect, Some((l, t, r, b)) if r <= l || b <= t);
            let show_now = dock_visible && !clipped_empty;
            let base_style = (orig_style
                & !(WS_CAPTION
                    | WS_THICKFRAME
                    | WS_SYSMENU
                    | WS_MINIMIZEBOX
                    | WS_MAXIMIZEBOX
                    | WS_CHILD
                    | WS_VISIBLE))
                | WS_POPUP
                | WS_CLIPSIBLINGS;
            let popup_style = if show_now {
                base_style | WS_VISIBLE
            } else {
                base_style
            };
            let exstyle = orig_exstyle & !WS_EX_TOPMOST;
            SetWindowLongPtrW(hwnd, GWL_STYLE, popup_style);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, exstyle);
            // Set owner (NOT SetParent) so the real AHK GUI always renders ABOVE WebView2
            // while still minimizing/restoring and layering tightly with ExpieTask.
            SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, parent_hwnd);
            let mut swp_flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED;
            if show_now {
                swp_flags |= SWP_SHOWWINDOW;
            }
            SetWindowPos(hwnd, HWND_TOP, 0, 0, 0, 0, swp_flags);
            sync_dock_atomics(hwnd, parent_hwnd, true, dock_visible, rect);
            let corner_rad = ahk_state().lock().unwrap().corner_radius;
            apply_clip_region(hwnd, rect, clip_rect, corner_rad);
            if show_now {
                position_owned_overlay(hwnd, parent_hwnd, rect, clip_rect, true, true, true);
            } else {
                ShowWindow(hwnd, SW_HIDE);
            }
            (orig_style, orig_exstyle)
        }
    }

    fn undock_hwnd(hwnd: isize, orig_style: isize, orig_exstyle: isize) {
        sync_dock_atomics(0, 0, false, false, (0, 0, 0, 0));
        unsafe {
            // Clear any viewport clip region so the standalone window renders fully unclipped
            SetWindowRgn(hwnd, 0, 1);
            SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, 0);
            if orig_style != 0 {
                SetWindowLongPtrW(hwnd, GWL_STYLE, orig_style);
            }
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, orig_exstyle);
            SetWindowPos(
                hwnd,
                0,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
            );
        }
    }

    pub fn sync_dock_position(parent_hwnd: isize) {
        // Fast path during dragging — avoids mutex lock completely
        if DOCK_ACTIVE.load(Ordering::Acquire)
            && DOCK_VISIBLE.load(Ordering::Acquire)
            && DOCK_PARENT_HWND.load(Ordering::Relaxed) == parent_hwnd
        {
            fast_move_overlay(parent_hwnd);
            return;
        }
        let (hwnd, docked, dock_visible, rect, clip_rect) = {
            let st = ahk_state().lock().unwrap();
            (st.hwnd, st.docked, st.dock_visible, st.rect, st.clip_rect)
        };
        if docked && hwnd != 0 && parent_hwnd != 0 {
            position_owned_overlay(hwnd, parent_hwnd, rect, clip_rect, dock_visible, false, false);
        }
    }

    #[derive(Copy, Clone, PartialEq, Eq)]
    enum AhkVersion {
        V1,
        V2,
        Auto,
    }

    fn detect_ahk_version(script: &str) -> AhkVersion {
        let mut v1_score: i32 = 0;
        let mut v2_score: i32 = 0;

        for raw in script.lines() {
            let trimmed = raw.trim().trim_start_matches('\u{FEFF}');
            if trimmed.is_empty() || trimmed.starts_with(';') {
                continue;
            }
            let code_only = trimmed.split(" ;").next().unwrap_or(trimmed);
            let lower = code_only.to_ascii_lowercase();

            if let Some(rest) = lower.strip_prefix("#requires autohotkey") {
                if rest.contains("v2") || rest.trim_start().starts_with('2') {
                    return AhkVersion::V2;
                }
                if rest.contains("v1") || rest.trim_start().starts_with('1') {
                    return AhkVersion::V1;
                }
            }

            // Strong AutoHotkey v1-only directives / comma-command syntax
            if lower.starts_with("#noenv")
                || lower.starts_with("setbatchlines")
                || lower.starts_with("setkeydelay,")
                || lower.starts_with("setmousedelay,")
                || lower.starts_with("setcontroldelay,")
                || lower.starts_with("setwindelay,")
                || lower.starts_with("setdefaultmousespeed,")
                || lower.starts_with("setworkingdir,")
                || lower.starts_with("setworkingdir ")
                || lower.starts_with("sendmode,")
                || lower.starts_with("coordmode,")
                || lower.starts_with("gui,")
                || lower.starts_with("gui ")
                || lower.starts_with("msgbox,")
                || lower.starts_with("gosub,")
                || lower.starts_with("gosub ")
                || lower.starts_with("stringreplace,")
                || lower.starts_with("stringsplit,")
                || lower.starts_with("stringtrim")
                || lower.starts_with("ifwinexist")
                || lower.starts_with("ifwinactive")
                || lower.starts_with("ifeq,")
                || lower.starts_with("ifneq,")
                || lower.starts_with("ifgreater,")
                || lower.starts_with("ifless,")
                || lower.starts_with("ifinstring,")
                || lower.starts_with("ifnotexist,")
                || lower.starts_with("winget,")
                || lower.starts_with("winmove,")
                || lower.starts_with("controlsend,")
                || lower.starts_with("controlclick,")
                || lower.starts_with("imagesearch,")
                || lower.starts_with("pixelsearch,")
                || lower.starts_with("pixelgetcolor,")
                || lower.starts_with("iniread,")
                || lower.starts_with("iniwrite,")
                || lower.starts_with("fileappend,")
                || lower.starts_with("fileread,")
                || lower.starts_with("settimer,")
            {
                v1_score += 2;
            }

            // Strong AutoHotkey v2-only syntax
            if lower.contains(":= gui(")
                || lower.contains(":=gui(")
                || lower.starts_with("gui(")
                || lower.contains(":= map(")
                || lower.contains(":= array(")
                || lower.contains(":= buffer(")
                || lower.contains("a_clipboard")
                || lower.starts_with("setkeydelay(")
                || lower.starts_with("setmousedelay(")
                || lower.starts_with("sendmode(")
                || lower.starts_with("coordmode(")
                || lower.starts_with("msgbox(")
                || lower.starts_with("settimer(")
                || lower.starts_with("iniread(")
                || lower.starts_with("iniwrite(")
                || lower.starts_with("fileappend(")
                || lower.starts_with("fileread(")
                || lower.starts_with("pixelsearch(")
                || lower.starts_with("imagesearch(")
                || lower.starts_with("controlsend(")
                || lower.starts_with("controlclick(")
                || lower.starts_with("wingettitle(")
                || lower.starts_with("winactivate(")
            {
                v2_score += 2;
            }
        }

        if v1_score > v2_score && v1_score > 0 {
            AhkVersion::V1
        } else if v2_score > v1_score && v2_score > 0 {
            AhkVersion::V2
        } else {
            AhkVersion::Auto
        }
    }

    fn ahk_install_roots() -> Vec<PathBuf> {
        let mut roots = vec![
            PathBuf::from(r"C:\Program Files\AutoHotkey"),
            PathBuf::from(r"C:\Program Files (x86)\AutoHotkey"),
        ];
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            roots.push(PathBuf::from(format!(r"{local}\Programs\AutoHotkey")));
        }
        roots
    }

    fn find_versioned_exe(prefix: &str, exe_names: &[&str]) -> Option<PathBuf> {
        for root in ahk_install_roots() {
            if !root.exists() {
                continue;
            }
            // Scan versioned subfolders like v1.1.37.02 or v2.0.18 (newest first)
            if let Ok(entries) = std::fs::read_dir(&root) {
                let mut subdirs: Vec<(String, PathBuf)> = entries
                    .flatten()
                    .filter_map(|e| {
                        let p = e.path();
                        if !p.is_dir() {
                            return None;
                        }
                        let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                        if name.starts_with(prefix) {
                            Some((name, p))
                        } else {
                            None
                        }
                    })
                    .collect();
                subdirs.sort_by(|a, b| b.0.cmp(&a.0));
                for (_, dir) in subdirs {
                    for exe in exe_names {
                        let candidate = dir.join(exe);
                        if candidate.exists() {
                            return Some(candidate);
                        }
                    }
                }
            }
            // Fallback to legacy root executables
            for exe in exe_names {
                let candidate = root.join(exe);
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
        None
    }

    fn find_ux_exe() -> Option<PathBuf> {
        for root in ahk_install_roots() {
            let ux = root.join("UX").join("AutoHotkeyUX.exe");
            if ux.exists() {
                return Some(ux);
            }
        }
        None
    }

    fn resolve_ahk_exe(custom: &str, script_text: &str) -> Result<PathBuf, String> {
        let trimmed = custom.trim().trim_matches('"');
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.exists() {
                return Ok(p);
            }
            return Err(format!("AutoHotkey executable not found at: {trimmed}"));
        }

        let v1_names = [
            "AutoHotkeyU64.exe",
            "AutoHotkeyU32.exe",
            "AutoHotkeyA32.exe",
        ];
        let v2_names = ["AutoHotkey64.exe", "AutoHotkey32.exe", "AutoHotkey.exe"];

        match detect_ahk_version(script_text) {
            AhkVersion::V1 => {
                if let Some(p) = find_versioned_exe("v1", &v1_names) {
                    return Ok(p);
                }
                if let Some(p) = find_ux_exe() {
                    return Ok(p);
                }
                // Check legacy root AutoHotkey.exe only if v1 subfolder doesn't exist
                for root in ahk_install_roots() {
                    let legacy = root.join("AutoHotkey.exe");
                    if legacy.exists() {
                        return Ok(legacy);
                    }
                }
                Err("This script uses AutoHotkey v1 syntax, but AutoHotkey v1.1 was not found. Install AutoHotkey v1.1 or set its path in Details → AHK path.".into())
            }
            AhkVersion::V2 => {
                if let Some(p) = find_versioned_exe("v2", &v2_names) {
                    return Ok(p);
                }
                if let Some(p) = find_ux_exe() {
                    return Ok(p);
                }
                Err("This script uses AutoHotkey v2 syntax, but AutoHotkey v2 was not found. Install AutoHotkey v2 or set its path in Details → AHK path.".into())
            }
            AhkVersion::Auto => {
                if let Some(p) = find_ux_exe() {
                    return Ok(p);
                }
                if let Some(p) = find_versioned_exe("v2", &v2_names) {
                    return Ok(p);
                }
                if let Some(p) = find_versioned_exe("v1", &v1_names) {
                    return Ok(p);
                }
                Err("AutoHotkey executable not found. Install AutoHotkey v2/v1 or set its path in Details → AHK path.".into())
            }
        }
    }

    fn stop_locked(st: &mut AhkState) {
        sync_dock_atomics(0, 0, false, false, (0, 0, 0, 0));
        if st.hwnd != 0 && unsafe { IsWindow(st.hwnd) } != 0 {
            undock_hwnd(st.hwnd, st.orig_style, st.orig_exstyle);
        }
        if let Some(mut child) = st.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        st.pid = 0;
        st.hwnd = 0;
        st.parent_hwnd = 0;
        st.hwnd_score = 0;
        st.orig_style = 0;
        st.orig_exstyle = 0;
        st.orig_client_w = 0;
        st.orig_client_h = 0;
        st.clip_rect = None;
        st.last_applied_region = None;
        st.pre_existing_guis.clear();
        st.script_name.clear();
        st.message.clear();
    }

    pub fn launch_ahk(
        parent_hwnd: isize,
        script: String,
        exe_path: String,
        script_path_opt: Option<String>,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> AhkStatus {
        let mut st = ahk_state().lock().unwrap();
        stop_locked(&mut st);

        let explicit_path = script_path_opt
            .unwrap_or_default()
            .trim()
            .trim_matches('"')
            .to_string();

        let (target_script, work_dir, script_text_for_detect) = if !explicit_path.is_empty() {
            let p = PathBuf::from(&explicit_path);
            if !p.exists() {
                return AhkStatus {
                    alive: false,
                    pid: 0,
                    docked: true,
                    has_window: false,
                    win_width: 0,
                    win_height: 0,
                    message: format!("Script file not found: {}", explicit_path),
                    exit_code: None,
                    error_dialog_text: String::new(),
                    window_hung: false,
                };
            }
            let file_text = std::fs::read_to_string(&p).unwrap_or_else(|_| script.clone());
            let dir = p.parent().map(|d| d.to_path_buf());
            (p, dir, file_text)
        } else {
            let temp_path = std::env::temp_dir().join("expietask_run.ahk");
            // Prepend UTF-8 BOM so AutoHotkey v1 preserves Unicode icons/emojis cleanly
            let content = if script.starts_with('\u{FEFF}') {
                script.clone()
            } else {
                format!("\u{FEFF}{script}")
            };
            if let Err(err) = std::fs::write(&temp_path, content) {
                return AhkStatus {
                    alive: false,
                    pid: 0,
                    docked: true,
                    has_window: false,
                    win_width: 0,
                    win_height: 0,
                    message: format!("Failed to write temp script: {err}"),
                    exit_code: None,
                    error_dialog_text: String::new(),
                    window_hung: false,
                };
            }
            (temp_path, None, script)
        };

        let exe = match resolve_ahk_exe(&exe_path, &script_text_for_detect) {
            Ok(p) => p,
            Err(msg) => {
                return AhkStatus {
                    alive: false,
                    pid: 0,
                    docked: true,
                    has_window: false,
                    win_width: 0,
                    win_height: 0,
                    message: msg,
                    exit_code: None,
                    error_dialog_text: String::new(),
                    window_hung: false,
                };
            }
        };

        let pre_guis = snapshot_existing_ahk_guis();

        let mut cmd = Command::new(&exe);
        cmd.arg(&target_script);
        if let Some(dir) = work_dir {
            cmd.current_dir(dir);
        }

        let child = match cmd.spawn() {
            Ok(c) => c,
            Err(err) => {
                return AhkStatus {
                    alive: false,
                    pid: 0,
                    docked: true,
                    has_window: false,
                    win_width: 0,
                    win_height: 0,
                    message: format!("Failed to start AutoHotkey: {err}"),
                    exit_code: None,
                    error_dialog_text: String::new(),
                    window_hung: false,
                };
            }
        };

        st.pid = child.id();
        st.child = Some(child);
        st.parent_hwnd = parent_hwnd;
        st.docked = true;
        st.dock_visible = true;
        st.rect = (x, y, width.max(120), height.max(90));
        st.clip_rect = None;
        st.last_applied_region = None;
        st.pre_existing_guis = pre_guis;
        st.script_name = target_script
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        st.message = "Waiting for script window…".into();

        // Give AutoHotkey scripts time to spawn their real AutoHotkeyGUI window
        for _ in 0..20 {
            thread::sleep(Duration::from_millis(65));
            let (found, score) =
                find_best_ahk_window(st.pid, parent_hwnd, &st.pre_existing_guis);
            if found != 0 && score >= 50_000_000 {
                st.hwnd = found;
                st.hwnd_score = score;
                let (cw, ch) = measure_client_size(found);
                st.orig_client_w = cw;
                st.orig_client_h = ch;
                let dock_rect = if cw >= 80 && ch >= 50 {
                    (st.rect.0, st.rect.1, cw, ch)
                } else {
                    st.rect
                };
                st.rect = dock_rect;
                let (os, oe) = dock_hwnd(found, parent_hwnd, dock_rect, st.clip_rect, st.dock_visible);
                st.orig_style = os;
                st.orig_exstyle = oe;
                st.message = "Docked live inside monitor".into();
                break;
            }
        }

        let err_dialog = find_ahk_error_dialog(st.pid, &st.script_name);
        AhkStatus {
            alive: true,
            pid: st.pid,
            docked: st.docked,
            has_window: st.hwnd != 0,
            win_width: st.orig_client_w,
            win_height: st.orig_client_h,
            message: st.message.clone(),
            exit_code: None,
            error_dialog_text: err_dialog,
            window_hung: false,
        }
    }

    pub fn move_ahk_dock(
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        clip_rect: Option<(i32, i32, i32, i32)>,
        visible: Option<bool>,
        corner_radius: Option<i32>,
    ) {
        let (hwnd, parent_hwnd, docked, dock_visible, rect, next_clip, eff_radius, region_changed) = {
            let mut st = ahk_state().lock().unwrap();
            st.rect = (x, y, width.max(120), height.max(90));
            if let Some(vis) = visible {
                st.dock_visible = vis;
            }
            if let Some(rad) = corner_radius {
                st.corner_radius = rad.max(0).min(48);
            }
            st.clip_rect = clip_rect;
            let region_key = (clip_rect, st.rect.2, st.rect.3, st.corner_radius);
            let changed = st.last_applied_region != Some(region_key);
            if changed {
                st.last_applied_region = Some(region_key);
            }
            (
                st.hwnd,
                st.parent_hwnd,
                st.docked,
                st.dock_visible,
                st.rect,
                st.clip_rect,
                st.corner_radius,
                changed,
            )
        };
        let clipped_empty = matches!(next_clip, Some((l, t, r, b)) if r <= l || b <= t);
        let eff_visible = dock_visible && !clipped_empty;
        sync_dock_atomics(hwnd, parent_hwnd, docked, eff_visible, rect);
        if docked && hwnd != 0 && parent_hwnd != 0 {
            if region_changed && !clipped_empty {
                apply_clip_region(hwnd, rect, next_clip, eff_radius);
            }
            position_owned_overlay(hwnd, parent_hwnd, rect, next_clip, dock_visible, false, false);
        }
    }

    pub fn set_ahk_dock_visible(visible: bool) {
        let (hwnd, parent_hwnd, docked, rect, clip_rect, eff_radius) = {
            let mut st = ahk_state().lock().unwrap();
            st.dock_visible = visible;
            (st.hwnd, st.parent_hwnd, st.docked, st.rect, st.clip_rect, st.corner_radius)
        };
        let clipped_empty = matches!(clip_rect, Some((l, t, r, b)) if r <= l || b <= t);
        let eff_visible = visible && !clipped_empty;
        sync_dock_atomics(hwnd, parent_hwnd, docked, eff_visible, rect);
        if docked && hwnd != 0 && unsafe { IsWindow(hwnd) } != 0 {
            if !eff_visible {
                unsafe { ShowWindow(hwnd, SW_HIDE) };
            } else if parent_hwnd != 0 {
                apply_clip_region(hwnd, rect, clip_rect, eff_radius);
                position_owned_overlay(hwnd, parent_hwnd, rect, clip_rect, true, false, true);
            }
        }
    }

    pub fn set_ahk_docked(
        parent_hwnd: isize,
        docked: bool,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) {
        let mut st = ahk_state().lock().unwrap();
        st.parent_hwnd = parent_hwnd;
        st.docked = docked;
        st.rect = (x, y, width.max(120), height.max(90));
        if st.hwnd == 0 || unsafe { IsWindow(st.hwnd) } == 0 {
            return;
        }
        if docked {
            if st.orig_client_w == 0 || st.orig_client_h == 0 {
                let (cw, ch) = measure_client_size(st.hwnd);
                st.orig_client_w = cw;
                st.orig_client_h = ch;
            }
            let (os, oe) = dock_hwnd(st.hwnd, parent_hwnd, st.rect, st.clip_rect, st.dock_visible);
            if st.orig_style == 0 {
                st.orig_style = os;
                st.orig_exstyle = oe;
            }
            st.message = "Docked live inside monitor".into();
        } else {
            st.clip_rect = None;
            st.last_applied_region = None;
            undock_hwnd(st.hwnd, st.orig_style, st.orig_exstyle);
            st.message = "Popped out".into();
        }
    }

    pub fn poll_ahk(parent_hwnd: isize) -> AhkStatus {
        let mut st = ahk_state().lock().unwrap();
        st.parent_hwnd = parent_hwnd;

        // Nothing launched — never scan or steal unrelated AutoHotkey windows on the user's PC
        if st.pid == 0 && st.child.is_none() && st.hwnd == 0 {
            return AhkStatus {
                alive: false,
                pid: 0,
                docked: st.docked,
                has_window: false,
                win_width: 0,
                win_height: 0,
                message: String::new(),
                exit_code: None,
                error_dialog_text: String::new(),
                window_hung: false,
            };
        }

        let mut hwnd_still_alive = st.hwnd != 0 && unsafe { IsWindow(st.hwnd) } != 0;
        let (child_exited, exit_code) = if let Some(child) = st.child.as_mut() {
            match child.try_wait() {
                Ok(Some(status)) => (true, status.code()),
                Ok(None) => (false, None),
                Err(_) => (true, None),
            }
        } else {
            (true, None)
        };

        let mut just_attached = false;

        // Keep running if EITHER the spawned process is still running OR a real GUI window
        // (e.g. from an AHK launcher stub / relaunch) is still alive!
        if child_exited && !hwnd_still_alive {
            // One final check in case the launcher stub spawned a brand-new AutoHotkeyGUI
            let (late_hwnd, late_score) =
                find_best_ahk_window(st.pid, parent_hwnd, &st.pre_existing_guis);
            if late_hwnd != 0 && late_score >= 50_000_000 {
                st.hwnd = late_hwnd;
                st.hwnd_score = late_score;
                hwnd_still_alive = true;
                just_attached = true;
                let (cw, ch) = measure_client_size(late_hwnd);
                st.orig_client_w = cw;
                st.orig_client_h = ch;
                if st.docked {
                    let dock_rect = if cw >= 80 && ch >= 50 {
                        (st.rect.0, st.rect.1, cw, ch)
                    } else {
                        st.rect
                    };
                    st.rect = dock_rect;
                    let (os, oe) =
                        dock_hwnd(late_hwnd, parent_hwnd, dock_rect, st.clip_rect, st.dock_visible);
                    st.orig_style = os;
                    st.orig_exstyle = oe;
                    st.message = "Docked live inside monitor".into();
                }
            } else {
                let had_process = st.child.is_some();
                let err_dialog = find_ahk_error_dialog(st.pid, &st.script_name);
                stop_locked(&mut st);
                let msg = if !err_dialog.is_empty() {
                    "Script error dialog detected".into()
                } else if let Some(code) = exit_code {
                    if code != 0 {
                        format!("Script exited (code {code})")
                    } else {
                        "Script exited".into()
                    }
                } else if had_process {
                    "Script exited".into()
                } else {
                    String::new()
                };
                return AhkStatus {
                    alive: false,
                    pid: 0,
                    docked: st.docked,
                    has_window: false,
                    win_width: 0,
                    win_height: 0,
                    message: msg,
                    exit_code,
                    error_dialog_text: err_dialog,
                    window_hung: false,
                };
            }
        }

        // Continuously upgrade if a larger/real AutoHotkeyGUI replaces a splash or dialog!
        // Require score >= 50_000_000 (AutoHotkeyGUI only) so error popups (#32770) stay visible.
        if !just_attached {
            let (cand_hwnd, cand_score) =
                find_best_ahk_window(st.pid, parent_hwnd, &st.pre_existing_guis);
            let should_attach = cand_hwnd != 0
                && cand_score >= 50_000_000
                && (!hwnd_still_alive
                    || (cand_hwnd != st.hwnd && cand_score > st.hwnd_score + 20_000));

            if should_attach {
                if hwnd_still_alive {
                    undock_hwnd(st.hwnd, st.orig_style, st.orig_exstyle);
                }
                st.hwnd = cand_hwnd;
                st.hwnd_score = cand_score;
                let (cw, ch) = measure_client_size(cand_hwnd);
                st.orig_client_w = cw;
                st.orig_client_h = ch;
                if st.docked {
                    let dock_rect = if cw >= 80 && ch >= 50 {
                        (st.rect.0, st.rect.1, cw, ch)
                    } else {
                        st.rect
                    };
                    st.rect = dock_rect;
                    let (os, oe) =
                        dock_hwnd(cand_hwnd, parent_hwnd, dock_rect, st.clip_rect, st.dock_visible);
                    st.orig_style = os;
                    st.orig_exstyle = oe;
                    st.message = "Docked live inside monitor".into();
                }
            } else if st.docked && hwnd_still_alive {
                position_owned_overlay(
                    st.hwnd,
                    parent_hwnd,
                    st.rect,
                    st.clip_rect,
                    st.dock_visible,
                    false,
                    false,
                );
            }
        }

        let has_win = st.hwnd != 0 && unsafe { IsWindow(st.hwnd) } != 0;
        let window_hung = has_win && unsafe { IsHungAppWindow(st.hwnd) != 0 };
        let error_dialog_text = find_ahk_error_dialog(st.pid, &st.script_name);

        AhkStatus {
            alive: true,
            pid: st.pid,
            docked: st.docked,
            has_window: has_win,
            win_width: st.orig_client_w,
            win_height: st.orig_client_h,
            message: st.message.clone(),
            exit_code: None,
            error_dialog_text,
            window_hung,
        }
    }

    pub fn stop_ahk() {
        let mut st = ahk_state().lock().unwrap();
        stop_locked(&mut st);
    }
}

#[cfg(not(windows))]
mod native {
    use super::{
        AhkStatus, CursorPos, EnginePayload, EngineStatus, RecorderStatus, SequenceCapturePayload,
        SequenceCaptureResult, WindowInfo,
    };

    pub fn spawn_hotkey_watcher() {}
    pub fn sync_hotkeys(_hot_vk: i32, _kill_vk: i32, _hold_mode: bool, _blocked: bool) {}
    pub fn get_cursor_pos() -> CursorPos {
        CursorPos { x: 0, y: 0 }
    }
    pub fn get_foreground_window() -> WindowInfo {
        WindowInfo {
            hwnd: 0,
            title: String::new(),
            exe: String::new(),
        }
    }
    pub fn list_open_windows() -> Vec<WindowInfo> {
        Vec::new()
    }
    pub fn list_share_sources(_main_hwnd: isize) -> super::ShareSourcesResult {
        super::ShareSourcesResult {
            windows: Vec::new(),
            screens: Vec::new(),
        }
    }
    pub fn start_recorder(_capture_clicks: bool, _capture_keys: bool, _stop_vk: i32) -> bool {
        false
    }
    pub fn stop_recorder() -> RecorderStatus {
        RecorderStatus {
            recording: false,
            elapsed_ms: 0,
            events: Vec::new(),
        }
    }
    pub fn poll_recorder() -> RecorderStatus {
        RecorderStatus {
            recording: false,
            elapsed_ms: 0,
            events: Vec::new(),
        }
    }
    pub fn capture_sequence_spots(
        _main_hwnd: isize,
        _payload: SequenceCapturePayload,
    ) -> SequenceCaptureResult {
        SequenceCaptureResult {
            status: "error".into(),
            points: Vec::new(),
            target_label: String::new(),
        }
    }
    pub fn start_engine(_cfg: EnginePayload) -> bool {
        false
    }
    pub fn stop_engine() {}
    pub fn poll_engine() -> EngineStatus {
        EngineStatus {
            running: false,
            count: 0,
            action_req: 0,
            waiting_for_window: false,
            target_closed: false,
            active_point_idx: -1,
        }
    }
    pub fn launch_ahk(
        _parent_hwnd: isize,
        _script: String,
        _exe_path: String,
        _script_path_opt: Option<String>,
        _x: i32,
        _y: i32,
        _width: i32,
        _height: i32,
    ) -> AhkStatus {
        AhkStatus {
            alive: false,
            pid: 0,
            docked: true,
            has_window: false,
            win_width: 0,
            win_height: 0,
            message: "AutoHotkey docking is available on Windows only.".into(),
            exit_code: None,
            error_dialog_text: String::new(),
            window_hung: false,
        }
    }
    pub fn move_ahk_dock(
        _x: i32,
        _y: i32,
        _width: i32,
        _height: i32,
        _clip_rect: Option<(i32, i32, i32, i32)>,
        _visible: Option<bool>,
        _corner_radius: Option<i32>,
    ) {
    }
    pub fn set_ahk_dock_visible(_visible: bool) {}
    pub fn set_ahk_docked(
        _parent_hwnd: isize,
        _docked: bool,
        _x: i32,
        _y: i32,
        _width: i32,
        _height: i32,
    ) {
    }
    pub fn poll_ahk(_parent_hwnd: isize) -> AhkStatus {
        AhkStatus {
            alive: false,
            pid: 0,
            docked: true,
            has_window: false,
            win_width: 0,
            win_height: 0,
            message: String::new(),
            exit_code: None,
            error_dialog_text: String::new(),
            window_hung: false,
        }
    }
    pub fn stop_ahk() {}
    pub fn sync_dock_position(_parent_hwnd: isize) {}
}

fn get_hwnd(window: &WebviewWindow) -> isize {
    #[cfg(windows)]
    {
        if let Ok(hwnd) = window.hwnd() {
            return hwnd.0 as isize;
        }
    }
    let _ = window;
    0
}

#[tauri::command]
fn set_always_on_top(window: WebviewWindow, pinned: bool) {
    let _ = window.set_always_on_top(pinned);
}

#[tauri::command]
fn resize_window(window: WebviewWindow, width: f64, height: f64) {
    let _ = window.set_size(LogicalSize::new(width.max(360.0), height.max(460.0)));
    native::sync_dock_position(get_hwnd(&window));
}

#[tauri::command]
fn minimize_window(window: WebviewWindow) {
    let _ = window.minimize();
}

#[tauri::command]
fn close_window(window: WebviewWindow) {
    native::stop_engine();
    native::stop_ahk();
    let _ = window.close();
}

#[tauri::command]
fn start_dragging(window: WebviewWindow) {
    let _ = window.start_dragging();
}

#[tauri::command]
fn sync_hotkeys(hot_vk: i32, kill_vk: i32, hold_mode: bool, blocked: bool) {
    native::sync_hotkeys(hot_vk, kill_vk, hold_mode, blocked);
}

#[tauri::command]
fn start_engine(payload: EnginePayload) -> bool {
    native::start_engine(payload)
}

#[tauri::command]
fn stop_engine() {
    native::stop_engine();
}

#[tauri::command]
fn poll_engine() -> EngineStatus {
    native::poll_engine()
}

#[tauri::command]
fn launch_ahk(
    window: WebviewWindow,
    script: String,
    exe_path: String,
    script_path: Option<String>,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> AhkStatus {
    native::launch_ahk(
        get_hwnd(&window),
        script,
        exe_path,
        script_path,
        x,
        y,
        width,
        height,
    )
}

#[tauri::command]
fn move_ahk_dock(
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    clip_left: Option<i32>,
    clip_top: Option<i32>,
    clip_right: Option<i32>,
    clip_bottom: Option<i32>,
    visible: Option<bool>,
    corner_radius: Option<i32>,
) {
    let clip_rect = match (clip_left, clip_top, clip_right, clip_bottom) {
        (Some(l), Some(t), Some(r), Some(b)) => Some((l, t, r, b)),
        _ => None,
    };
    native::move_ahk_dock(x, y, width, height, clip_rect, visible, corner_radius);
}

#[tauri::command]
fn set_ahk_dock_visible(visible: bool) {
    native::set_ahk_dock_visible(visible);
}

#[tauri::command]
fn set_ahk_docked(window: WebviewWindow, docked: bool, x: i32, y: i32, width: i32, height: i32) {
    native::set_ahk_docked(get_hwnd(&window), docked, x, y, width, height);
}

#[tauri::command]
fn poll_ahk(window: WebviewWindow) -> AhkStatus {
    native::poll_ahk(get_hwnd(&window))
}

#[tauri::command]
fn stop_ahk() {
    native::stop_ahk();
}

#[tauri::command]
fn get_cursor_pos() -> CursorPos {
    native::get_cursor_pos()
}

#[tauri::command]
fn get_foreground_window() -> WindowInfo {
    native::get_foreground_window()
}

#[tauri::command]
fn list_open_windows() -> Vec<WindowInfo> {
    native::list_open_windows()
}

#[tauri::command]
fn start_recorder(capture_clicks: bool, capture_keys: bool, stop_vk: i32) -> bool {
    native::start_recorder(capture_clicks, capture_keys, stop_vk)
}

#[tauri::command]
fn stop_recorder() -> RecorderStatus {
    native::stop_recorder()
}

#[tauri::command]
fn poll_recorder() -> RecorderStatus {
    native::poll_recorder()
}

#[tauri::command]
async fn list_share_sources(window: WebviewWindow) -> ShareSourcesResult {
    let main_hwnd = get_hwnd(&window);
    tauri::async_runtime::spawn_blocking(move || native::list_share_sources(main_hwnd))
        .await
        .unwrap_or(ShareSourcesResult {
            windows: Vec::new(),
            screens: Vec::new(),
        })
}

#[tauri::command]
async fn capture_sequence_spots(
    window: WebviewWindow,
    payload: SequenceCapturePayload,
) -> SequenceCaptureResult {
    let main_hwnd = get_hwnd(&window);
    tauri::async_runtime::spawn_blocking(move || native::capture_sequence_spots(main_hwnd, payload))
        .await
        .unwrap_or(SequenceCaptureResult {
            status: "error".into(),
            points: Vec::new(),
            target_label: String::new(),
        })
}

fn main() {
    tauri::Builder::default()
        .setup(|_app| {
            native::spawn_hotkey_watcher();
            Ok(())
        })
        .on_window_event(|window, event| {
            match event {
                tauri::WindowEvent::CloseRequested { .. } => {
                    native::stop_engine();
                    native::stop_ahk();
                }
                tauri::WindowEvent::Moved(_)
                | tauri::WindowEvent::Resized(_)
                | tauri::WindowEvent::Focused(_) => {
                    #[cfg(windows)]
                    {
                        if let Ok(hwnd) = window.hwnd() {
                            native::sync_dock_position(hwnd.0 as isize);
                        }
                    }
                    let _ = window;
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            set_always_on_top,
            resize_window,
            minimize_window,
            close_window,
            start_dragging,
            sync_hotkeys,
            start_engine,
            stop_engine,
            poll_engine,
            get_cursor_pos,
            get_foreground_window,
            list_open_windows,
            list_share_sources,
            start_recorder,
            stop_recorder,
            poll_recorder,
            capture_sequence_spots,
            launch_ahk,
            move_ahk_dock,
            set_ahk_dock_visible,
            set_ahk_docked,
            poll_ahk,
            stop_ahk
        ])
        .run(tauri::generate_context!())
        .expect("error while running ExpieTask");
}
