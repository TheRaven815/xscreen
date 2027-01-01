use crate::{
    capture::Region,
    i18n::{Lang, Strings},
    png_image,
};
use eframe::egui;
use std::{path::PathBuf, sync::mpsc, thread};
use windows::{
    Win32::{
        Foundation::{self, *},
        Graphics::{Dwm::*, Gdi::*},
        System::SystemInformation::{GetLocalTime, GetSystemTime},
        System::Threading::{
            CreateMutexW, GetCurrentProcess, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
            ProcessPowerThrottling, SetProcessInformation,
        },
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree, CoUninitialize,
            },
            DataExchange::{
                CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
                IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
                SetClipboardData,
            },
            LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW},
            Memory::{
                GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
                SETPROCESSWORKINGSETSIZEEX_FLAGS, SetProcessWorkingSetSizeEx,
            },
        },
        UI::{
            HiDpi::*,
            Input::KeyboardAndMouse::*,
            Shell::{Common::COMDLG_FILTERSPEC, *},
            WindowsAndMessaging::*,
        },
    },
    core::{Result, w},
};

fn find_own_window(title: &str) -> Result<HWND> {
    let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let hwnd = FindWindowW(None, windows::core::PCWSTR(title.as_ptr()))?;
        let mut owner = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut owner));
        if owner != std::process::id() {
            return Err(windows::core::Error::from_win32());
        }
        Ok(hwnd)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayCursor {
    Default,
    Crosshair,
    TextPinpoint,
}

/// winit only hides the caption of an undecorated window: `WS_CAPTION` stays set and
/// `WM_NCCALCSIZE` reclaims its space. Some OpenGL presentation paths still leave room
/// for that frame, drawing the overlay (8, 31) px away from where it receives clicks.
/// Drop the frame styles for real, before the first buffer swap.
pub fn remove_overlay_frame(title: &str) -> Result<()> {
    unsafe { remove_frame(find_own_window(title)?) }
}

fn frameless_style(style: u32) -> u32 {
    (style & !(WS_CAPTION | WS_THICKFRAME | WS_SYSMENU).0) | WS_POPUP.0
}

unsafe fn remove_frame(hwnd: HWND) -> Result<()> {
    unsafe {
        // The subclass keeps winit from restoring the styles when it shows the window.
        SetWindowSubclass(hwnd, Some(overlay_subclass_proc), 1, 0).ok()?;
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        SetWindowLongW(hwnd, GWL_STYLE, frameless_style(style) as i32);
        SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        )
    }
}

pub fn fit_overlay(
    title: &str,
    bounds: Region,
    cursor: OverlayCursor,
    scale: f32,
) -> Result<()> {
    let hwnd = find_own_window(title)?;
    unsafe {
        let _ = SetWindowDisplayAffinity(hwnd, WDA_NONE);
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect)?;
        let transitions_disabled: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            &transitions_disabled as *const i32 as *const core::ffi::c_void,
            size_of::<i32>() as u32,
        );
        let aligned = rect.left == bounds.x && rect.top == bounds.y;
        let covers_monitor = rect.right - rect.left >= bounds.width as i32
            && rect.bottom - rect.top >= bounds.height as i32;
        if !aligned || !covers_monitor {
            SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                bounds.x,
                bounds.y,
                bounds.width as i32 + 1,
                bounds.height as i32 + 1,
                SWP_NOACTIVATE,
            )?;
        }
        let hcur_bits = match cursor {
            OverlayCursor::Default => 0,
            OverlayCursor::Crosshair => precision_hcursor_bits(scale),
            OverlayCursor::TextPinpoint => text_pinpoint_hcursor_bits(scale),
        };
        let _ = SetWindowSubclass(hwnd, Some(overlay_subclass_proc), 1, hcur_bits);
        if hcur_bits != 0
            && let Some((cx, cy)) = cursor_pos()
            && bounds.x <= cx
            && cx < bounds.x + bounds.width as i32
            && bounds.y <= cy
            && cy < bounds.y + bounds.height as i32
        {
            let _ = SetCursor(Some(HCURSOR(hcur_bits as *mut _)));
        }
        Ok(())
    }
}

/// Position a pinned screenshot window at exact physical desktop coordinates,
/// disable DWM corner rounding / transitions, and apply initial topmost ordering.
pub fn place_pin_window(title: &str, bounds: Region, always_on_top: bool) -> Result<()> {
    let hwnd = find_own_window(title)?;
    unsafe {
        let _ = SetWindowDisplayAffinity(hwnd, WDA_NONE);
        let transitions_disabled: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            &transitions_disabled as *const i32 as *const core::ffi::c_void,
            size_of::<i32>() as u32,
        );
        let corner_pref = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner_pref as *const DWM_WINDOW_CORNER_PREFERENCE as *const core::ffi::c_void,
            size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
        let z_order = if always_on_top {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        SetWindowPos(
            hwnd,
            Some(z_order),
            bounds.x,
            bounds.y,
            bounds.width.max(1) as i32,
            bounds.height.max(1) as i32,
            SWP_NOACTIVATE,
        )?;
        Ok(())
    }
}

/// Set whole-window alpha opacity (`0..=255`) for a pinned screenshot window via `WS_EX_LAYERED`.
pub fn set_pin_opacity(title: &str, alpha: u8) -> Result<()> {
    let hwnd = find_own_window(title)?;
    unsafe {
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let layered = WS_EX_LAYERED.0 as i32;
        if alpha == 255 {
            if (ex_style & layered) != 0 {
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
                SetWindowLongW(hwnd, GWL_EXSTYLE, ex_style & !layered);
            }
        } else {
            if (ex_style & layered) == 0 {
                SetWindowLongW(hwnd, GWL_EXSTYLE, ex_style | layered);
            }
            SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA)?;
        }
        Ok(())
    }
}

unsafe extern "system" fn overlay_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    uid: usize,
    dw_ref_data: usize,
) -> LRESULT {
    unsafe {
        if msg == WM_SETCURSOR && (lparam.0 as u32 & 0xffff) == HTCLIENT && dw_ref_data != 0 {
            let _ = SetCursor(Some(HCURSOR(dw_ref_data as *mut _)));
            return LRESULT(1);
        }
        if msg == WM_STYLECHANGING && wparam.0 as i32 == GWL_STYLE.0 {
            let styles = &mut *(lparam.0 as *mut STYLESTRUCT);
            styles.styleNew = frameless_style(styles.styleNew);
        }
        // Without DWM's frame, DefWindowProc answers activation by painting a classic
        // caption over the overlay. An lParam of -1 tells it to leave the frame alone.
        let lparam = if msg == WM_NCACTIVATE {
            LPARAM(-1)
        } else {
            lparam
        };
        if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(overlay_subclass_proc), uid);
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }
}

/// Generate a crisp 32-bit BGRA precision crosshair cursor (`(dim, center, bgra)`).
/// Features a 1px white core, 1px dark graphite halo for universal contrast on any wallpaper,
/// a clean transparent target gap around the center, and a 1px center pinpoint dot.
pub(crate) fn precision_crosshair_bgra(scale: f32) -> (u32, u32, Vec<u8>) {
    let (dim, gap, arm_end): (i32, i32, i32) = if scale <= 1.15 {
        (29, 5, 12)
    } else if scale <= 1.65 {
        (37, 6, 16)
    } else {
        (49, 8, 21)
    };
    let c = dim / 2;
    let mut bgra = vec![0u8; (dim * dim * 4) as usize];
    let mut put = |x: i32, y: i32, px: [u8; 4]| {
        if x >= 0 && x < dim && y >= 0 && y < dim {
            let i = ((y * dim + x) * 4) as usize;
            bgra[i..i + 4].copy_from_slice(&px);
        }
    };

    let halo = [22, 18, 15, 220]; // Dark graphite outline
    let core = [255, 255, 255, 252]; // Crisp white core

    // Pass 1: 1px dark graphite halo around all 4 crosshair arms (including end caps)
    for d in gap..=arm_end {
        for (ax, ay) in [(c - d, c), (c + d, c), (c, c - d), (c, c + d)] {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    put(ax + dx, ay + dy, halo);
                }
            }
        }
    }

    // Pass 2: 1px crisp white core along all 4 arms
    for d in gap..=arm_end {
        put(c - d, c, core);
        put(c + d, c, core);
        put(c, c - d, core);
        put(c, c + d, core);
    }

    // Center pinpoint dot + subtle 4-neighbor contrast ring (leaves transparent ring before `gap`)
    for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
        put(c + dx, c + dy, [22, 18, 15, 185]);
    }
    put(c, c, core);

    (dim as u32, c as u32, bgra)
}

/// Generate a minimal, mathematically centered pinpoint cursor (`(dim, center, bgra)`)
/// for Text placement mode, where the live canvas renders the exact font-height I-beam.
pub(crate) fn text_pinpoint_bgra(scale: f32) -> (u32, u32, Vec<u8>) {
    let dim: i32 = if scale <= 1.15 {
        9
    } else if scale <= 1.65 {
        11
    } else {
        15
    };
    let c = dim / 2;
    let mut bgra = vec![0u8; (dim * dim * 4) as usize];
    let mut put = |x: i32, y: i32, px: [u8; 4]| {
        if x >= 0 && x < dim && y >= 0 && y < dim {
            let i = ((y * dim + x) * 4) as usize;
            bgra[i..i + 4].copy_from_slice(&px);
        }
    };
    let halo = [22, 18, 15, 220];
    let core = [255, 255, 255, 252];
    for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
        put(c + dx, c + dy, halo);
    }
    put(c, c, core);
    (dim as u32, c as u32, bgra)
}

fn precision_hcursor_bits(scale: f32) -> usize {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<Vec<(u32, usize)>>> = OnceLock::new();
    let bucket = if scale <= 1.15 {
        100
    } else if scale <= 1.65 {
        150
    } else {
        200
    };
    let cache = CACHE.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(guard) = cache.lock()
        && let Some(&(_, bits)) = guard.iter().find(|&&(b, _)| b == bucket)
    {
        return bits;
    }

    let (dim, hotspot, bgra) = precision_crosshair_bgra(scale);
    let created = unsafe { create_alpha_cursor(dim, hotspot, &bgra) }.unwrap_or(0);
    if created != 0
        && let Ok(mut guard) = cache.lock()
    {
        guard.push((bucket, created));
    }
    created
}

fn text_pinpoint_hcursor_bits(scale: f32) -> usize {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<Vec<(u32, usize)>>> = OnceLock::new();
    let bucket = if scale <= 1.15 {
        100
    } else if scale <= 1.65 {
        150
    } else {
        200
    };
    let cache = CACHE.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(guard) = cache.lock()
        && let Some(&(_, bits)) = guard.iter().find(|&&(b, _)| b == bucket)
    {
        return bits;
    }

    let (dim, hotspot, bgra) = text_pinpoint_bgra(scale);
    let created = unsafe { create_alpha_cursor(dim, hotspot, &bgra) }.unwrap_or(0);
    if created != 0
        && let Ok(mut guard) = cache.lock()
    {
        guard.push((bucket, created));
    }
    created
}

unsafe fn create_alpha_cursor(dim: u32, hotspot: u32, bgra: &[u8]) -> Option<usize> {
    unsafe {
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = dim as i32;
        bmi.bmiHeader.biHeight = -(dim as i32); // top-down
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB.0;

        let mut bits_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let hbm_color =
            CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0).ok()?;
        if hbm_color.is_invalid() || bits_ptr.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits_ptr.cast::<u8>(), bgra.len());

        let mask_stride = (dim as usize).div_ceil(16) * 2;
        let mask_bytes = vec![0u8; mask_stride * dim as usize];
        let hbm_mask = CreateBitmap(
            dim as i32,
            dim as i32,
            1,
            1,
            Some(mask_bytes.as_ptr().cast()),
        );
        if hbm_mask.is_invalid() {
            let _ = DeleteObject(hbm_color.into());
            return None;
        }

        let info = ICONINFO {
            fIcon: Foundation::FALSE,
            xHotspot: hotspot,
            yHotspot: hotspot,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let hicon = CreateIconIndirect(&info).ok();
        let _ = DeleteObject(hbm_mask.into());
        let _ = DeleteObject(hbm_color.into());
        hicon.map(|ic| ic.0 as usize)
    }
}

/// Windows'un ortak denetimlerini ve tepsi menüsünü uygulama temasına çeker.
/// `SetPreferredAppMode`: 2 = ForceDark, 3 = ForceLight. Eski Windows'ta yok sayılır.
unsafe fn set_app_theme(light: bool) {
    unsafe {
        let Ok(uxtheme) = LoadLibraryW(w!("uxtheme.dll")) else {
            return;
        };
        let Some(proc) = GetProcAddress(uxtheme, windows::core::PCSTR(135usize as *const u8))
        else {
            return;
        };
        let set_mode: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(proc);
        let _ = set_mode(if light { 3 } else { 2 });
        if let Some(proc) = GetProcAddress(uxtheme, windows::core::PCSTR(136usize as *const u8)) {
            let flush: unsafe extern "system" fn() = std::mem::transmute(proc);
            flush();
        }
    }
}

pub fn monitor_scale(bounds: Region) -> f32 {
    unsafe {
        let monitor = MonitorFromPoint(
            POINT {
                x: bounds.x,
                y: bounds.y,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        let (mut x, mut y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        x as f32 / 96.0
    }
}

/// Return the physical work area of the monitor containing `point` (or the primary monitor).
pub fn monitor_work_area(point: Option<(i32, i32)>) -> Region {
    unsafe {
        let pt = point
            .map(|(x, y)| POINT { x, y })
            .unwrap_or(POINT { x: 0, y: 0 });
        let monitor = MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            let r = info.rcWork;
            let w = (r.right - r.left).max(1) as u32;
            let h = (r.bottom - r.top).max(1) as u32;
            return Region {
                x: r.left,
                y: r.top,
                width: w,
                height: h,
            };
        }
        Region {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        }
    }
}

const CF_DIB: u32 = 8;
const CF_DIBV5: u32 = 17;

/// Enable or disable Windows Efficiency Mode (EcoQoS) so the tray-idle process
/// runs on efficiency cores at minimal power without hurting active capture latency.
pub fn set_idle_power_mode(idle: bool) {
    unsafe {
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: if idle {
                PROCESS_POWER_THROTTLING_EXECUTION_SPEED
            } else {
                0
            },
        };
        let _ = SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            (&state as *const PROCESS_POWER_THROTTLING_STATE).cast(),
            size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        );
    }
}

/// Ask Windows to trim unused pages from this process's working set when entering tray idle.
pub fn trim_working_set() {
    unsafe {
        let _ = SetProcessWorkingSetSizeEx(
            GetCurrentProcess(),
            usize::MAX,
            usize::MAX,
            SETPROCESSWORKINGSETSIZEEX_FLAGS(0),
        );
    }
}

/// Monotonic Windows clipboard sequence counter; increments whenever any app updates the clipboard.
pub fn clipboard_sequence_number() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// Submit from the UI before rendering or encoding: preparation time must not
/// reorder a copy, a subsequent copy from another surface, or a paste.
pub fn queue_clipboard(job: impl FnOnce() + Send + 'static) {
    type Job = Box<dyn FnOnce() + Send>;
    static QUEUE: std::sync::OnceLock<mpsc::Sender<Job>> = std::sync::OnceLock::new();
    let tx = QUEUE.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Job>();
        thread::Builder::new()
            .name("xscreen-clipboard".into())
            .spawn(move || {
                let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
                for job in rx {
                    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).is_err() {
                        tracing::error!("Clipboard job panicked");
                    }
                }
                if initialized {
                    unsafe { CoUninitialize() };
                }
            })
            .expect("start clipboard worker");
        tx
    });
    tx.send(Box::new(job)).expect("clipboard worker stopped");
}

/// Copy `frame` to the Windows clipboard using already-encoded PNG bytes when available,
/// avoiding redundant re-encoding during copy+save or Album copy.
pub fn copy_to_clipboard_with_png(
    frame: &crate::capture::Frame,
    png: Option<Vec<u8>>,
) -> Result<()> {
    let width = frame.bounds.width as usize;
    let height = frame.bounds.height as usize;
    if width == 0 || height == 0 || frame.bgra.len() < width * height * 4 {
        return Ok(());
    }
    let dib = dibv5_bytes(width, height, &frame.bgra);
    set_clipboard(&dib, png.as_deref())
}

/// Read an image from the Windows clipboard (`PNG`, `CF_DIBV5`, or `CF_DIB`) as top-down BGRA.
pub fn read_clipboard_bgra(
    lang: crate::i18n::Lang,
) -> std::result::Result<(Vec<u8>, [u32; 2]), String> {
    let s = Strings::new(lang);
    let png = unsafe { RegisterClipboardFormatW(w!("PNG")) };
    let mut sequence = None;
    let mut formats = [png, CF_DIBV5, CF_DIB].into_iter();
    loop {
        let (format, bytes) = {
            let _guard =
                ClipboardGuard::open(None).map_err(|_| s.err_clipboard_busy().to_owned())?;
            // Retry another format only for the same clipboard contents. Don't
            // copy a second, potentially huge DIB when the PNG is valid.
            if sequence.is_some_and(|old| old != clipboard_sequence_number()) {
                return Err(s.err_clipboard_busy().into());
            }
            let Some(format) =
                formats.find(|&f| f != 0 && unsafe { IsClipboardFormatAvailable(f) }.is_ok())
            else {
                return Err(if sequence.is_some() {
                    s.err_clipboard_unsupported()
                } else {
                    s.err_clipboard_no_image()
                }
                .into());
            };
            let bytes = unsafe { read_clipboard_bytes(format) };
            sequence = Some(clipboard_sequence_number());
            (format, bytes)
        };
        if let Some(bytes) = bytes {
            let decoded = if format == png {
                png_image::decode_bytes(&bytes).ok()
            } else {
                parse_dib_to_bgra(&bytes)
            };
            if let Some(image) = decoded {
                return Ok(image);
            }
        }
    }
}

unsafe fn read_clipboard_bytes(format: u32) -> Option<Vec<u8>> {
    unsafe {
        let handle = GetClipboardData(format).ok()?;
        let hmem = Foundation::HGLOBAL(handle.0);
        let len = GlobalSize(hmem);
        if len == 0 || len > png_image::MAX_BYTES {
            return None;
        }
        let ptr = GlobalLock(hmem) as *const u8;
        if ptr.is_null() {
            return None;
        }
        let slice = std::slice::from_raw_parts(ptr, len);
        let out = slice.to_vec();
        let _ = GlobalUnlock(hmem);
        Some(out)
    }
}

fn parse_dib_to_bgra(bytes: &[u8]) -> Option<(Vec<u8>, [u32; 2])> {
    if bytes.len() < size_of::<BITMAPINFOHEADER>() {
        return None;
    }
    let header_size = u32::from_le_bytes(bytes[0..4].try_into().ok()?) as usize;
    if header_size < size_of::<BITMAPINFOHEADER>() || header_size > bytes.len() {
        return None;
    }
    let width = i32::from_le_bytes(bytes[4..8].try_into().ok()?);
    let height_raw = i32::from_le_bytes(bytes[8..12].try_into().ok()?);
    let bpp = u16::from_le_bytes(bytes[14..16].try_into().ok()?);
    let compression = u32::from_le_bytes(bytes[16..20].try_into().ok()?);
    if width <= 0 || height_raw == 0 || height_raw == i32::MIN {
        return None;
    }
    let top_down = height_raw < 0;
    let w = width as usize;
    let h = height_raw.unsigned_abs() as usize;
    if w * h > 40_000_000 {
        return None;
    }
    let mut offset = header_size;
    // BI_BITFIELDS (3) with 40-byte BITMAPINFOHEADER stores 3 color masks right after header.
    if compression == BI_BITFIELDS.0 && header_size == size_of::<BITMAPINFOHEADER>() {
        offset = offset.checked_add(12)?;
    } else if compression != BI_RGB.0 && compression != BI_BITFIELDS.0 {
        return None;
    }
    if offset > bytes.len() {
        return None;
    }
    let data = &bytes[offset..];
    let mut bgra = vec![0u8; w * h * 4];
    match bpp {
        32 => {
            // BI_RGB's high byte is padding; only trust an explicit BGRA alpha mask.
            let alpha = header_size >= 56
                && compression == BI_BITFIELDS.0
                && bytes[52..56] == 0xff00_0000u32.to_le_bytes();
            let stride = w * 4;
            if data.len() < stride * h {
                return None;
            }
            for row in 0..h {
                let src_row = if top_down { row } else { h - 1 - row };
                let src = &data[src_row * stride..(src_row + 1) * stride];
                let dst = &mut bgra[row * stride..(row + 1) * stride];
                for (s, d) in src
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(dst.as_chunks_mut::<4>().0)
                {
                    *d = [s[0], s[1], s[2], if alpha { s[3] } else { 255 }];
                }
            }
        }
        24 => {
            let stride = (w * 3).div_ceil(4) * 4;
            if data.len() < stride * h {
                return None;
            }
            for row in 0..h {
                let src_row = if top_down { row } else { h - 1 - row };
                let src = &data[src_row * stride..src_row * stride + w * 3];
                let dst = &mut bgra[row * w * 4..(row + 1) * w * 4];
                for (s, d) in src
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .zip(dst.as_chunks_mut::<4>().0)
                {
                    *d = [s[0], s[1], s[2], 255];
                }
            }
        }
        _ => return None,
    }
    Some((bgra, [w as u32, h as u32]))
}

// EmptyClipboard must have a window owner. Reuse our existing tray HWND.
static CLIPBOARD_OWNER: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
struct ClipboardGuard;

impl ClipboardGuard {
    fn open(owner: Option<HWND>) -> Result<Self> {
        for _ in 0..4 {
            if unsafe { OpenClipboard(owner) }.is_ok() {
                return Ok(Self);
            }
            thread::sleep(std::time::Duration::from_millis(5));
        }
        unsafe { OpenClipboard(owner) }?;
        Ok(Self)
    }
}

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

fn set_clipboard(dib: &[u8], png: Option<&[u8]>) -> Result<()> {
    let owner = CLIPBOARD_OWNER
        .get()
        .ok_or_else(|| windows::core::Error::from_hresult(E_HANDLE))?;
    unsafe {
        let dib_mem = moveable(dib)?;
        let png_mem = png.map(moveable).transpose().inspect_err(|_| {
            let _ = Foundation::GlobalFree(Some(dib_mem));
        })?;
        let format = png_mem.map(|_| RegisterClipboardFormatW(w!("PNG")));
        let _guard = ClipboardGuard::open(Some(HWND(*owner as *mut _)))
            .and_then(|guard| {
                EmptyClipboard()?;
                SetClipboardData(CF_DIBV5, Some(HANDLE(dib_mem.0)))?;
                Ok(guard)
            })
            .inspect_err(|_| {
                let _ = Foundation::GlobalFree(Some(dib_mem));
                if let Some(png_mem) = png_mem {
                    let _ = Foundation::GlobalFree(Some(png_mem));
                }
            })?;
        if let (Some(png_mem), Some(format)) = (png_mem, format)
            && (format == 0 || SetClipboardData(format, Some(HANDLE(png_mem.0))).is_err())
        {
            let _ = Foundation::GlobalFree(Some(png_mem));
        }
        Ok(())
    }
}

fn moveable(bytes: &[u8]) -> Result<windows::Win32::Foundation::HGLOBAL> {
    unsafe {
        let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let ptr = GlobalLock(hmem) as *mut u8;
        if ptr.is_null() {
            let _ = Foundation::GlobalFree(Some(hmem));
            return Err(windows::core::Error::from_win32());
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        let _ = GlobalUnlock(hmem);
        Ok(hmem)
    }
}

fn dibv5_bytes(width: usize, height: usize, bgra: &[u8]) -> Vec<u8> {
    let header_size = size_of::<BITMAPV5HEADER>();
    let image_size = width * height * 4;
    let mut out = vec![0u8; header_size + image_size];
    let header = BITMAPV5HEADER {
        bV5Size: header_size as u32,
        bV5Width: width as i32,
        bV5Height: height as i32,
        bV5Planes: 1,
        bV5BitCount: 32,
        bV5Compression: BI_BITFIELDS,
        bV5SizeImage: image_size as u32,
        bV5RedMask: 0x00ff_0000,
        bV5GreenMask: 0x0000_ff00,
        bV5BlueMask: 0x0000_00ff,
        bV5AlphaMask: 0xff00_0000,
        bV5CSType: 0x5769_6e20, // 'Win '
        ..Default::default()
    };
    out[..header_size].copy_from_slice(unsafe {
        std::slice::from_raw_parts(&header as *const _ as *const u8, header_size)
    });
    let stride = width * 4;
    for row in 0..height {
        let src = &bgra[row * stride..(row + 1) * stride];
        let dst = header_size + (height - 1 - row) * stride;
        out[dst..dst + stride].copy_from_slice(src);
    }
    out
}

pub fn encode_png(width: u32, height: u32, bgra: &[u8]) -> std::io::Result<Vec<u8>> {
    encode_png_with_compression(width, height, bgra, png::Compression::Fast)
}

/// Keep opaque captures compact while preserving alpha for imported images.
pub fn encode_png_for_disk(width: u32, height: u32, bgra: &[u8]) -> std::io::Result<Vec<u8>> {
    encode_png_with_compression(width, height, bgra, png::Compression::Balanced)
}

fn encode_png_with_compression(
    width: u32,
    height: u32,
    bgra: &[u8],
    compression: png::Compression,
) -> std::io::Result<Vec<u8>> {
    let pixel_count = (width as usize) * (height as usize);
    let src = bgra.get(..pixel_count.saturating_mul(4)).ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "Invalid BGRA size")
    })?;
    let alpha = crate::album::has_alpha(src);
    let mut rgb = Vec::with_capacity(pixel_count * if alpha { 4 } else { 3 });
    for px in src.as_chunks::<4>().0 {
        rgb.extend_from_slice(&[px[2], px[1], px[0]]);
        if alpha {
            rgb.push(px[3]);
        }
    }
    let mut out = Vec::with_capacity(rgb.len() / 4);
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(if alpha {
        png::ColorType::Rgba
    } else {
        png::ColorType::Rgb
    });
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(compression);
    let mut writer = encoder
        .write_header()
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    writer
        .write_image_data(&rgb)
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    writer
        .finish()
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(out)
}

#[cfg(test)]
pub fn pictures_dir() -> Option<PathBuf> {
    crate::storage::profile_dir().map(|dir| dir.join("Pictures").join("XScreen"))
}

#[cfg(not(test))]
pub fn pictures_dir() -> Option<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None).ok()?;
        let folder = PathBuf::from(path.to_string().unwrap_or_default()).join("XScreen");
        CoTaskMemFree(Some(path.0.cast()));
        Some(folder)
    }
}

/// Atomically write PNG bytes to an exact target path (overwriting if it exists).
pub fn save_png_at(bytes: &[u8], path: &std::path::Path) -> std::io::Result<()> {
    crate::storage::replace(path, bytes)
}

/// `YYYY-MM-DD_HH-mm-ss.png`, çakışırsa `_2`. Üzerine yazmaz. `folder` boşsa Resimler/XScreen.
pub fn save_png(bytes: &[u8], folder: Option<&std::path::Path>) -> std::io::Result<PathBuf> {
    let owned;
    let folder = if let Some(folder) = folder {
        folder
    } else {
        owned = pictures_dir().ok_or_else(|| std::io::Error::other("Pictures folder missing"))?;
        &owned
    };
    crate::storage::new_png(folder, &stamp_now(), bytes)
}

fn stamp_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_local(secs as i64)
}

fn format_local(unix: i64) -> String {
    let shifted = unix + i64::from(local_offset_secs());
    let days = shifted.div_euclid(86_400);
    let tod = shifted.rem_euclid(86_400) as u32;
    let (year, month, day) = civil_from_days(days);
    let (hour, minute, second) = (tod / 3600, (tod % 3600) / 60, tod % 60);
    format!("{year:04}-{month:02}-{day:02}_{hour:02}-{minute:02}-{second:02}")
}

fn local_offset_secs() -> i32 {
    unsafe {
        let utc = GetSystemTime();
        let local = GetLocalTime();
        let u = systemtime_to_unix(&utc);
        let l = systemtime_to_unix(&local);
        (l - u) as i32
    }
}

fn systemtime_to_unix(t: &Foundation::SYSTEMTIME) -> i64 {
    let days = days_from_civil(i32::from(t.wYear), u32::from(t.wMonth), u32::from(t.wDay));
    days * 86_400 + i64::from(t.wHour) * 3600 + i64::from(t.wMinute) * 60 + i64::from(t.wSecond)
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = year as i64 - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = (y - era * 400) as u32;
    let doy = (153 * (month as i32 + i32::from(month <= 2) * 12 - 3) + 2) / 5 + day as i32 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy as u32;
    era * 146_097 + i64::from(doe) - 719_468
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);
    (year as i32, month, day)
}

pub(crate) fn local_days(time: std::time::SystemTime) -> i64 {
    let secs = match time.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
    };
    (secs + i64::from(local_offset_secs())).div_euclid(86_400)
}

pub(crate) fn local_date(time: std::time::SystemTime) -> (i32, u32, u32) {
    civil_from_days(local_days(time))
}

pub(crate) fn today_local_days() -> i64 {
    local_days(std::time::SystemTime::now())
}

pub(crate) fn format_date_ymd(time: std::time::SystemTime) -> String {
    let (y, m, d) = local_date(time);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Parses a `YYYY-MM-DD` date string into civil days since Unix epoch.
pub(crate) fn parse_date_ymd_days(raw: &str) -> Option<i64> {
    let s = raw.trim();
    let mut parts = s.split('-');
    let y_str = parts.next()?;
    let m_str = parts.next()?;
    let d_str = parts.next()?;
    if parts.next().is_some() || y_str.len() != 4 || m_str.len() != 2 || d_str.len() != 2 {
        return None;
    }
    let y: i32 = y_str.parse().ok()?;
    let m: u32 = m_str.parse().ok()?;
    let d: u32 = d_str.parse().ok()?;
    if !(1970..=9999).contains(&y) || !(1..=12).contains(&m) || d == 0 {
        return None;
    }
    let days = days_from_civil(y, m, d);
    // Roundtrip check rejects invalid dates like 2026-02-30.
    if civil_from_days(days) != (y, m, d) {
        return None;
    }
    Some(days)
}

pub fn cursor_pos() -> Option<(i32, i32)> {
    let mut pt = POINT::default();
    unsafe {
        if GetCursorPos(&mut pt).is_ok() {
            Some((pt.x, pt.y))
        } else {
            None
        }
    }
}

pub fn capture_windows() -> Vec<Region> {
    struct Context {
        found: Vec<Region>,
        own_pid: u32,
    }
    let mut ctx = Context {
        found: Vec::new(),
        own_pid: std::process::id(),
    };
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
        unsafe {
            let ctx = &mut *(lparam.0 as *mut Context);
            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return TRUE;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == ctx.own_pid {
                return TRUE;
            }
            let mut rect = RECT::default();
            let hr = DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                &mut rect as *mut _ as *mut _,
                size_of::<RECT>() as u32,
            );
            if hr.is_err() {
                let _ = GetWindowRect(hwnd, &mut rect);
            }
            let mut cloaked = 0u32;
            let _ =
                DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), 4);
            if cloaked == 0 && rect.right > rect.left && rect.bottom > rect.top {
                let width = (rect.right - rect.left) as u32;
                let height = (rect.bottom - rect.top) as u32;
                if width >= 8 && height >= 8 {
                    ctx.found.push(Region {
                        x: rect.left,
                        y: rect.top,
                        width,
                        height,
                    });
                }
            }
            TRUE
        }
    }
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut _ as isize));
    }
    ctx.found
}

pub fn window_at(windows: &[Region], (x, y): (i32, i32)) -> Option<Region> {
    windows
        .iter()
        .copied()
        .find(|r| x >= r.x && y >= r.y && x < r.x + r.width as i32 && y < r.y + r.height as i32)
}

pub fn free_selection() -> bool {
    unsafe { GetAsyncKeyState(VK_SHIFT.0 as i32) < 0 }
}

pub fn snap_edge(start: i32, length: u32, targets: &[i32]) -> i32 {
    let end = start + length as i32;
    let a = snap_value(start, targets, 6) - start;
    let b = snap_value(end, targets, 6) - end;
    let cost = |edge: i32, delta: i32| {
        if delta == 0 && !targets.contains(&edge) {
            7
        } else {
            delta.abs()
        }
    };
    start + if cost(start, a) <= cost(end, b) { a } else { b }
}

pub const COUNTDOWN_TITLE: &str = "XScreen · Countdown";
pub const SCROLL_HUD_TITLE: &str = "XScreen · Scroll Capture";

/// Position the floating scrolling-capture HUD outside `capture_region` (preferably above or below)
/// without stealing focus from the scrolling target window.
pub fn place_scroll_hud_window(
    title: &str,
    capture_region: Region,
    work_area: Region,
    width_px: i32,
    height_px: i32,
) -> Result<()> {
    let hwnd = find_own_window(title)?;
    let (x, y) = scroll_hud_position(capture_region, work_area, width_px, height_px);
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let want = (ex | WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0)
            & !WS_EX_APPWINDOW.0;
        if want != ex {
            let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, want as i32);
        }
        let disabled = 1i32;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&disabled as *const i32).cast(),
            size_of::<i32>() as u32,
        );
        // Exclude the floating HUD from GDI/DXGI capture so full-screen scroll regions never include it.
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            x,
            y,
            width_px,
            height_px,
            SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
        );
    }
    Ok(())
}

/// Computes a screen position for the scrolling capture HUD that avoids overlapping
/// `capture_region` whenever space exists around it in `work_area`.
pub(crate) fn scroll_hud_position(
    capture_region: Region,
    work_area: Region,
    width_px: i32,
    height_px: i32,
) -> (i32, i32) {
    let gap = 12;
    let wa_right = work_area.x.saturating_add(work_area.width as i32);
    let wa_bottom = work_area.y.saturating_add(work_area.height as i32);
    let cap_right = capture_region.x.saturating_add(capture_region.width as i32);
    let cap_bottom = capture_region.y.saturating_add(capture_region.height as i32);
    let cap_cx = capture_region.x + capture_region.width as i32 / 2;

    let clamp_x = |cx: i32| -> i32 {
        let min_x = work_area.x + 8;
        let max_x = (wa_right - width_px - 8).max(min_x);
        (cx - width_px / 2).clamp(min_x, max_x)
    };
    let clamp_y = |y: i32| -> i32 {
        let min_y = work_area.y + 8;
        let max_y = (wa_bottom - height_px - 8).max(min_y);
        y.clamp(min_y, max_y)
    };

    // Prefer above the capture region
    if capture_region.y - height_px - gap >= work_area.y {
        return (clamp_x(cap_cx), capture_region.y - height_px - gap);
    }
    // Otherwise below the capture region
    if cap_bottom + gap + height_px <= wa_bottom {
        return (clamp_x(cap_cx), cap_bottom + gap);
    }
    // Otherwise to the right of the capture region
    if cap_right + gap + width_px <= wa_right {
        return (cap_right + gap, clamp_y(capture_region.y));
    }
    // Otherwise to the left of the capture region
    if capture_region.x - gap - width_px >= work_area.x {
        return (capture_region.x - gap - width_px, clamp_y(capture_region.y));
    }
    // Fallback: top-center of work area
    (clamp_x(work_area.x + work_area.width as i32 / 2), work_area.y + 12)
}

pub fn hide_scroll_hud() -> Option<isize> {
    let hwnd = find_own_window(SCROLL_HUD_TITLE).ok()?;
    unsafe {
        let disabled = 1i32;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&disabled as *const i32).cast(),
            size_of::<i32>() as u32,
        );
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
    Some(hwnd.0 as isize)
}

/// Position the floating countdown pill at top-center of `work_area` without stealing focus
/// from the menu or popup the user is preparing to capture.
pub fn place_countdown_window(
    title: &str,
    work_area: Region,
    width_px: i32,
    height_px: i32,
) -> Result<()> {
    let hwnd = find_own_window(title)?;
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let want = (ex | WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0)
            & !WS_EX_APPWINDOW.0;
        if want != ex {
            let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, want as i32);
        }
        let disabled = 1i32;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&disabled as *const i32).cast(),
            size_of::<i32>() as u32,
        );
        let x = work_area.x + (work_area.width as i32 - width_px) / 2;
        let y = work_area.y + 18;
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            x,
            y,
            width_px,
            height_px,
            SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
        );
    }
    Ok(())
}

pub fn hide_countdown() -> Option<isize> {
    let hwnd = find_own_window(COUNTDOWN_TITLE).ok()?;
    unsafe {
        let disabled = 1i32;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&disabled as *const i32).cast(),
            size_of::<i32>() as u32,
        );
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
    Some(hwnd.0 as isize)
}

pub fn wait_for_window_hidden(handle: Option<isize>, deadline: std::time::Instant) {
    let Some(bits) = handle else {
        return;
    };
    let hidden = || unsafe { !IsWindowVisible(HWND(bits as _)).as_bool() };
    if hidden() && unsafe { DwmFlush() }.is_ok() && hidden() {
        return;
    }
    thread::sleep(deadline.saturating_duration_since(std::time::Instant::now()));
}

pub fn escape_key_down() -> bool {
    #[cfg(test)]
    {
        false
    }
    #[cfg(not(test))]
    unsafe {
        (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0
    }
}

pub fn mouse_button_down() -> bool {
    #[cfg(test)]
    {
        false
    }
    #[cfg(not(test))]
    unsafe {
        (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(VK_RBUTTON.0 as i32) as u16 & 0x8000) != 0
    }
}

pub fn set_cursor_pos(x: i32, y: i32) -> bool {
    #[cfg(test)]
    {
        let _ = (x, y);
        true
    }
    #[cfg(not(test))]
    unsafe {
        SetCursorPos(x, y).is_ok()
    }
}

/// Sends a vertical downward mouse-wheel scroll (`notches` wheel clicks) at the current cursor position.
pub fn send_wheel_down(notches: i32) {
    #[cfg(test)]
    {
        let _ = notches;
    }
    #[cfg(not(test))]
    unsafe {
        let delta = -(WHEEL_DELTA as i32).saturating_mul(notches.max(1));
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: delta as u32,
                    dwFlags: MOUSEEVENTF_WHEEL,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let _ = SendInput(&[input], size_of::<INPUT>() as i32);
    }
}

pub fn hide_studio() -> Option<isize> {
    let hwnd = find_main_window()?;
    unsafe {
        let disabled = 1i32;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&disabled as *const i32).cast(),
            size_of::<i32>() as u32,
        );
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
    Some(hwnd.0 as isize)
}

/// Called on the capture worker after hiding Studio on its owning thread.
pub fn wait_for_desktop(handle: Option<isize>, deadline: std::time::Instant) -> bool {
    let hidden =
        || handle.is_some_and(|bits| unsafe { !IsWindowVisible(HWND(bits as _)).as_bool() });
    if hidden() && unsafe { DwmFlush() }.is_ok() && hidden() {
        return true;
    }
    thread::sleep(deadline.saturating_duration_since(std::time::Instant::now()));
    !find_main_window().is_some_and(|hwnd| unsafe { IsWindowVisible(hwnd).as_bool() })
}

/// Only reveal a fitted overlay after its first buffer swap. Waiting for the
/// next eframe command batch would add a second full pass over every monitor.
pub fn reveal_overlay(title: &str, first: bool) -> bool {
    find_own_window(title).is_ok_and(|hwnd| unsafe {
        if first {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        IsWindowVisible(hwnd).as_bool()
    })
}

pub fn snap_value(val: i32, targets: &[i32], threshold: i32) -> i32 {
    let mut best = val;
    let mut min_dist = threshold + 1;
    for &target in targets {
        let dist = (target - val).abs();
        if dist <= threshold && dist < min_dist {
            min_dist = dist;
            best = target;
        }
    }
    best
}

const TRAY: u32 = WM_APP + 1;
const SET_HOTKEY: u32 = WM_APP + 2;
const SET_THEME: u32 = WM_APP + 6;
const ACTIVATE: u32 = WM_APP + 7;
const PAUSE_HOTKEY: u32 = WM_APP + 8;
pub const NOTICE: u32 = WM_APP + 3;
pub const COPIED: u32 = WM_APP + 4;
pub const SAVED: u32 = WM_APP + 5;
pub const COPIED_AND_SAVED: u32 = WM_APP + 9;
const SET_REPEAT_HOTKEY: u32 = WM_APP + 10;
pub const NOTIFY_NO_LAST_REGION: u32 = WM_APP + 11;
pub const NOTIFY_LAYOUT_CHANGED: u32 = WM_APP + 12;

/// Called on an album worker. Unlike DeleteItem with undo flags, RecycleItem
/// fails rather than silently deleting a file on a volume without a bin.
pub fn recycle_file(path: &std::path::Path) -> Result<()> {
    let path = std::path::absolute(path)?;
    let name = windows::core::HSTRING::from(path.as_os_str());
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let result = (|| {
            let file: IShellItem = SHCreateItemFromParsingName(&name, None)?;
            let bin: IShellItem =
                SHGetKnownFolderItem(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT, None)?;
            let source: ITransferSource = file.GetParent()?.BindToHandler(None, &BHID_Transfer)?;
            source.RecycleItem(&file, &bin, TSF_NORMAL.0 as u32)?;
            Ok(())
        })();
        CoUninitialize();
        result
    }
}

/// Called on the export worker, which retains the flattened frame until the user decides.
pub fn retry_export(message: &str) -> bool {
    let text: Vec<u16> = message.encode_utf16().chain(Some(0)).collect();
    unsafe {
        MessageBoxW(
            None,
            windows::core::PCWSTR(text.as_ptr()),
            w!("XScreen"),
            MB_RETRYCANCEL | MB_ICONWARNING,
        ) == IDRETRY
    }
}

pub fn pick_open_project_path(
    initial_dir: Option<&std::path::Path>,
    filter_label: &str,
) -> Option<PathBuf> {
    let label_w: Vec<u16> = filter_label.encode_utf16().chain(Some(0)).collect();
    let spec_w: Vec<u16> = "*.xscreen".encode_utf16().chain(Some(0)).collect();
    let filters = [COMDLG_FILTERSPEC {
        pszName: windows::core::PCWSTR(label_w.as_ptr()),
        pszSpec: windows::core::PCWSTR(spec_w.as_ptr()),
    }];
    unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            return None;
        }
        let picked = (|| -> Result<PathBuf> {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let opts = dialog.GetOptions()?;
            dialog.SetOptions(opts | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST)?;
            dialog.SetFileTypes(&filters)?;
            dialog.SetDefaultExtension(w!("xscreen"))?;
            if let Some(dir) = initial_dir.filter(|p| p.is_dir()) {
                let wide = windows::core::HSTRING::from(dir.as_os_str());
                if let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(&wide, None) {
                    let _ = dialog.SetFolder(&folder);
                }
            }
            dialog.Show(find_main_window())?;
            let item = dialog.GetResult()?;
            let display = item.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = display.to_string().ok().map(PathBuf::from);
            CoTaskMemFree(Some(display.0.cast()));
            path.ok_or_else(|| windows::core::Error::from(ERROR_INVALID_DATA))
        })()
        .ok();
        CoUninitialize();
        picked
    }
}

pub fn pick_save_project_path(
    initial_dir: Option<&std::path::Path>,
    default_name: &str,
    filter_label: &str,
) -> Option<PathBuf> {
    let label_w: Vec<u16> = filter_label.encode_utf16().chain(Some(0)).collect();
    let spec_w: Vec<u16> = "*.xscreen".encode_utf16().chain(Some(0)).collect();
    let filters = [COMDLG_FILTERSPEC {
        pszName: windows::core::PCWSTR(label_w.as_ptr()),
        pszSpec: windows::core::PCWSTR(spec_w.as_ptr()),
    }];
    let default_w: Vec<u16> = default_name.encode_utf16().chain(Some(0)).collect();
    unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            return None;
        }
        let picked = (|| -> Result<PathBuf> {
            let dialog: IFileSaveDialog =
                CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
            let opts = dialog.GetOptions()?;
            dialog.SetOptions(opts | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT)?;
            dialog.SetFileTypes(&filters)?;
            dialog.SetDefaultExtension(w!("xscreen"))?;
            dialog.SetFileName(windows::core::PCWSTR(default_w.as_ptr()))?;
            if let Some(dir) = initial_dir.filter(|p| p.is_dir()) {
                let wide = windows::core::HSTRING::from(dir.as_os_str());
                if let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(&wide, None) {
                    let _ = dialog.SetFolder(&folder);
                }
            }
            dialog.Show(find_main_window())?;
            let item = dialog.GetResult()?;
            let display = item.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = display.to_string().ok().map(PathBuf::from);
            CoTaskMemFree(Some(display.0.cast()));
            path.map(crate::project::ensure_project_extension)
                .ok_or_else(|| windows::core::Error::from(ERROR_INVALID_DATA))
        })()
        .ok();
        CoUninitialize();
        picked
    }
}
pub fn pick_folder_path(
    initial_dir: Option<&std::path::Path>,
    title: &str,
) -> Option<PathBuf> {
    let title_w: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            return None;
        }
        let picked = (|| -> Result<PathBuf> {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let opts = dialog.GetOptions()?;
            dialog.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)?;
            dialog.SetTitle(windows::core::PCWSTR(title_w.as_ptr()))?;
            if let Some(dir) = initial_dir.filter(|p| p.is_dir()) {
                let wide = windows::core::HSTRING::from(dir.as_os_str());
                if let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(&wide, None) {
                    let _ = dialog.SetFolder(&folder);
                }
            }
            dialog.Show(find_main_window())?;
            let item = dialog.GetResult()?;
            let display = item.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = display.to_string().ok().map(PathBuf::from);
            CoTaskMemFree(Some(display.0.cast()));
            path.ok_or_else(|| windows::core::Error::from(ERROR_INVALID_DATA))
        })()
        .ok();
        CoUninitialize();
        picked
    }
}

const SINGLE_INSTANCE_MUTEX: &str = "Local\\xscreen.single_instance";
const TRAY_CLASS: &str = "xscreen.tray";
const TRAY_DISPLAY_NAME: &str = "XScreen";
pub const MAIN_WINDOW_PREFIX: &str = "XScreen — ";
const HOTKEY_CAPTURE_SUBCLASS_ID: usize = 2;
#[cfg(not(test))]
const PASTE_SHORTCUT_SUBCLASS_ID: usize = 3;

pub struct SingleInstance {
    handle: HANDLE,
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.handle);
            }
        }
    }
}

pub enum InstanceLock {
    Acquired(SingleInstance),
    AlreadyRunning,
}

impl SingleInstance {
    /// Ensure only one xscreen process runs per user session.
    /// If another instance is already running, grants it foreground permission,
    /// signals it to bring its window to the screen, and returns `AlreadyRunning`.
    pub fn acquire_or_activate() -> InstanceLock {
        const MAX_ATTEMPTS: usize = 60;
        const RETRY_DELAY: std::time::Duration = std::time::Duration::from_millis(50);

        for attempt in 0..MAX_ATTEMPTS {
            match Self::try_acquire_named(SINGLE_INSTANCE_MUTEX) {
                Ok(Some(guard)) => return InstanceLock::Acquired(guard),
                Ok(None) => {
                    if activate_existing_instance() {
                        return InstanceLock::AlreadyRunning;
                    }
                    if attempt + 1 < MAX_ATTEMPTS {
                        thread::sleep(RETRY_DELAY);
                    }
                }
                Err(error) => {
                    tracing::error!(%error, "single-instance mutex failed; continuing");
                    return InstanceLock::Acquired(Self {
                        handle: HANDLE::default(),
                    });
                }
            }
        }
        InstanceLock::AlreadyRunning
    }

    pub(crate) fn try_acquire_named(name: &str) -> Result<Option<Self>> {
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        unsafe {
            match CreateMutexW(None, false, windows::core::PCWSTR(wide.as_ptr())) {
                Ok(handle) => {
                    if GetLastError() == ERROR_ALREADY_EXISTS {
                        let _ = CloseHandle(handle);
                        Ok(None)
                    } else {
                        Ok(Some(Self { handle }))
                    }
                }
                Err(error) if error.code() == ERROR_ACCESS_DENIED.to_hresult() => Ok(None),
                Err(error) => Err(error),
            }
        }
    }
}

fn activate_existing_instance() -> bool {
    let class: Vec<u16> = TRAY_CLASS.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let Ok(hwnd) = FindWindowW(windows::core::PCWSTR(class.as_ptr()), None) else {
            return false;
        };
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == std::process::id() {
            return false;
        }
        if pid != 0 {
            let _ = AllowSetForegroundWindow(pid);
        } else {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }
        let mut result = 0usize;
        let sent = SendMessageTimeoutW(
            hwnd,
            ACTIVATE,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG | SMTO_NORMAL,
            2000,
            Some(&mut result),
        );
        if sent.0 != 0 {
            true
        } else {
            PostMessageW(Some(hwnd), ACTIVATE, WPARAM(0), LPARAM(0)).is_ok()
        }
    }
}

fn find_main_window() -> Option<HWND> {
    struct FindCtx {
        pid: u32,
        hwnd: Option<HWND>,
    }
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
        unsafe {
            let ctx = &mut *(lparam.0 as *mut FindCtx);
            let mut owner = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut owner));
            if owner != ctx.pid {
                return TRUE;
            }
            let mut buf = [0u16; 128];
            let len = GetWindowTextW(hwnd, &mut buf);
            if len > 0 {
                let title = String::from_utf16_lossy(&buf[..len as usize]);
                if title.starts_with(MAIN_WINDOW_PREFIX) {
                    ctx.hwnd = Some(hwnd);
                    return FALSE;
                }
            }
            TRUE
        }
    }
    let mut ctx = FindCtx {
        pid: std::process::id(),
        hwnd: None,
    };
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut _ as isize));
    }
    ctx.hwnd
}

pub fn focus_main_window() -> bool {
    let Some(hwnd) = find_main_window() else {
        return false;
    };
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let _ = BringWindowToTop(hwnd);
        if !SetForegroundWindow(hwnd).as_bool() {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_NOTOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
            let _ = SetForegroundWindow(hwnd);
        }
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyCaptureEvent {
    Captured(Hotkey),
    Cancelled,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HotkeyCapturePoll {
    pub attached: bool,
    pub live_modifiers: u32,
    pub event: Option<HotkeyCaptureEvent>,
}

#[derive(Default)]
struct HotkeyCaptureState {
    active: bool,
    hwnd: Option<HWND>,
    live_modifiers: u32,
    event: Option<HotkeyCaptureEvent>,
    ctx: Option<egui::Context>,
}

thread_local! {
    static HOTKEY_CAPTURE: std::cell::RefCell<HotkeyCaptureState> =
        std::cell::RefCell::new(HotkeyCaptureState::default());
}

fn is_modifier_vk(vk: u32) -> bool {
    matches!(vk, 0x10..=0x12 | 0x5B..=0x5C | 0xA0..=0xA5)
}

fn modifier_bit_for_vk(vk: u32) -> u32 {
    match vk {
        0x10 | 0xA0 | 0xA1 => MOD_SHIFT.0,
        0x11 | 0xA2 | 0xA3 => MOD_CONTROL.0,
        0x12 | 0xA4 | 0xA5 => MOD_ALT.0,
        0x5B | 0x5C => MOD_WIN.0,
        _ => 0,
    }
}

unsafe fn current_win32_modifiers() -> u32 {
    let down = |vk: VIRTUAL_KEY| unsafe { (GetKeyState(vk.0 as i32) as u16 & 0x8000) != 0 };
    let mut mods = 0u32;
    if down(VK_CONTROL) || down(VK_LCONTROL) || down(VK_RCONTROL) {
        mods |= MOD_CONTROL.0;
    }
    if down(VK_MENU) || down(VK_LMENU) || down(VK_RMENU) {
        mods |= MOD_ALT.0;
    }
    if down(VK_SHIFT) || down(VK_LSHIFT) || down(VK_RSHIFT) {
        mods |= MOD_SHIFT.0;
    }
    if down(VK_LWIN) || down(VK_RWIN) {
        mods |= MOD_WIN.0;
    }
    mods
}

pub fn begin_hotkey_capture(ctx: &egui::Context) -> bool {
    let Some(hwnd) = find_main_window() else {
        return false;
    };
    let installed = unsafe {
        SetWindowSubclass(
            hwnd,
            Some(hotkey_capture_subclass_proc),
            HOTKEY_CAPTURE_SUBCLASS_ID,
            0,
        )
        .as_bool()
    };
    if !installed {
        return false;
    }
    let live_modifiers = unsafe { current_win32_modifiers() };
    HOTKEY_CAPTURE.with(|cell| {
        let mut state = cell.borrow_mut();
        state.active = true;
        state.hwnd = Some(hwnd);
        state.live_modifiers = live_modifiers;
        state.event = None;
        state.ctx = Some(ctx.clone());
    });
    true
}

pub fn end_hotkey_capture() {
    let hwnd = HOTKEY_CAPTURE.with(|cell| {
        let mut state = cell.borrow_mut();
        state.active = false;
        state.live_modifiers = 0;
        state.event = None;
        state.ctx = None;
        state.hwnd.take()
    });
    if let Some(hwnd) = hwnd {
        unsafe {
            if IsWindow(Some(hwnd)).as_bool() {
                let _ = RemoveWindowSubclass(
                    hwnd,
                    Some(hotkey_capture_subclass_proc),
                    HOTKEY_CAPTURE_SUBCLASS_ID,
                );
            }
        }
    }
}

pub fn poll_hotkey_capture() -> HotkeyCapturePoll {
    HOTKEY_CAPTURE.with(|cell| {
        let mut state = cell.borrow_mut();
        HotkeyCapturePoll {
            attached: state.hwnd.is_some(),
            live_modifiers: state.live_modifiers,
            event: state.event.take(),
        }
    })
}

unsafe extern "system" fn hotkey_capture_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    uid: usize,
    _dw_ref_data: usize,
) -> LRESULT {
    unsafe {
        if msg == WM_NCDESTROY {
            HOTKEY_CAPTURE.with(|cell| {
                let mut state = cell.borrow_mut();
                if state.hwnd == Some(hwnd) {
                    state.active = false;
                    state.hwnd = None;
                    state.live_modifiers = 0;
                    state.ctx = None;
                }
            });
            let _ = RemoveWindowSubclass(hwnd, Some(hotkey_capture_subclass_proc), uid);
            return DefSubclassProc(hwnd, msg, wparam, lparam);
        }

        let is_active = HOTKEY_CAPTURE.with(|cell| {
            let state = cell.borrow();
            state.active && state.hwnd == Some(hwnd)
        });
        if !is_active {
            return DefSubclassProc(hwnd, msg, wparam, lparam);
        }

        match msg {
            WM_KILLFOCUS => {
                let ctx = HOTKEY_CAPTURE.with(|cell| {
                    let mut state = cell.borrow_mut();
                    state.active = false;
                    state.live_modifiers = 0;
                    state.event = Some(HotkeyCaptureEvent::Cancelled);
                    state.ctx.clone()
                });
                if let Some(ctx) = ctx {
                    ctx.request_repaint();
                }
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
            WM_ACTIVATE if (wparam.0 & 0xffff) == WA_INACTIVE as usize => {
                let ctx = HOTKEY_CAPTURE.with(|cell| {
                    let mut state = cell.borrow_mut();
                    state.active = false;
                    state.live_modifiers = 0;
                    state.event = Some(HotkeyCaptureEvent::Cancelled);
                    state.ctx.clone()
                });
                if let Some(ctx) = ctx {
                    ctx.request_repaint();
                }
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                let vk = wparam.0 as u32;
                let is_repeat = (lparam.0 & (1 << 30)) != 0;
                let mods = current_win32_modifiers();
                let ctx = if vk == VK_ESCAPE.0 as u32 && mods == 0 {
                    HOTKEY_CAPTURE.with(|cell| {
                        let mut state = cell.borrow_mut();
                        state.active = false;
                        state.live_modifiers = 0;
                        state.event = Some(HotkeyCaptureEvent::Cancelled);
                        state.ctx.clone()
                    })
                } else if is_modifier_vk(vk) {
                    let live = mods | modifier_bit_for_vk(vk);
                    HOTKEY_CAPTURE.with(|cell| {
                        let mut state = cell.borrow_mut();
                        state.live_modifiers = live;
                        state.ctx.clone()
                    })
                } else if !is_repeat && Hotkey::is_valid_key(vk) {
                    let hotkey = Hotkey {
                        modifiers: mods & Hotkey::MOD_MASK,
                        key: vk,
                    };
                    HOTKEY_CAPTURE.with(|cell| {
                        let mut state = cell.borrow_mut();
                        state.active = false;
                        state.live_modifiers = 0;
                        state.event = Some(HotkeyCaptureEvent::Captured(hotkey));
                        state.ctx.clone()
                    })
                } else {
                    None
                };
                if let Some(ctx) = ctx {
                    ctx.request_repaint();
                }
                LRESULT(0)
            }
            WM_KEYUP | WM_SYSKEYUP => {
                let vk = wparam.0 as u32;
                let mods = current_win32_modifiers();
                let ctx = if vk == VK_SNAPSHOT.0 as u32 {
                    let hotkey = Hotkey {
                        modifiers: mods & Hotkey::MOD_MASK,
                        key: vk,
                    };
                    HOTKEY_CAPTURE.with(|cell| {
                        let mut state = cell.borrow_mut();
                        state.active = false;
                        state.live_modifiers = 0;
                        state.event = Some(HotkeyCaptureEvent::Captured(hotkey));
                        state.ctx.clone()
                    })
                } else if is_modifier_vk(vk) {
                    HOTKEY_CAPTURE.with(|cell| {
                        let mut state = cell.borrow_mut();
                        state.live_modifiers = mods;
                        state.ctx.clone()
                    })
                } else {
                    None
                };
                if let Some(ctx) = ctx {
                    ctx.request_repaint();
                }
                LRESULT(0)
            }
            WM_CHAR | WM_SYSCHAR | WM_DEADCHAR | WM_SYSDEADCHAR => LRESULT(0),
            WM_SYSCOMMAND if (wparam.0 & 0xfff0) == SC_KEYMENU as usize => LRESULT(0),
            _ => DefSubclassProc(hwnd, msg, wparam, lparam),
        }
    }
}

#[derive(Default)]
struct PasteShortcutState {
    main_hwnd: Option<isize>,
    pending_hwnds: Vec<isize>,
    #[cfg(not(test))]
    ctx: Option<egui::Context>,
}

thread_local! {
    static PASTE_SHORTCUTS: std::cell::RefCell<PasteShortcutState> =
        std::cell::RefCell::new(PasteShortcutState::default());
}

/// Returns true when a Win32 `WM_KEYDOWN` represents a non-repeat paste shortcut
/// (`Ctrl+V` or `Shift+Insert`) without extra modifiers (such as Alt/AltGr or Win).
fn is_paste_keydown(vk: u32, mods: u32, is_repeat: bool) -> bool {
    if is_repeat {
        return false;
    }
    let clean_mods = mods & Hotkey::MOD_MASK;
    (vk == VK_V.0 as u32 && clean_mods == MOD_CONTROL.0)
        || (vk == VK_INSERT.0 as u32 && clean_mods == MOD_SHIFT.0)
}

/// Ensure the main window has a lightweight Win32 subclass that records `Ctrl+V` / `Shift+Insert`
/// keydowns. `egui-winit` swallows `Ctrl+V` without emitting `Event::Paste` or `Event::Key` when
/// its internal text clipboard is empty or the OS clipboard holds non-text data (such as an image).
pub fn ensure_main_paste_shortcut_hook(ctx: &egui::Context) {
    #[cfg(test)]
    {
        let _ = ctx;
    }
    #[cfg(not(test))]
    {
        let already_live = PASTE_SHORTCUTS.with(|cell| {
            let mut state = cell.borrow_mut();
            state.ctx = Some(ctx.clone());
            state.main_hwnd.is_some_and(|bits| unsafe {
                IsWindow(Some(HWND(bits as *mut _))).as_bool()
            })
        });
        if already_live {
            return;
        }
        let Some(hwnd) = find_main_window() else {
            return;
        };
        let installed = unsafe {
            SetWindowSubclass(
                hwnd,
                Some(paste_shortcut_subclass_proc),
                PASTE_SHORTCUT_SUBCLASS_ID,
                0,
            )
            .as_bool()
        };
        if installed {
            PASTE_SHORTCUTS.with(|cell| {
                let mut state = cell.borrow_mut();
                state.main_hwnd = Some(hwnd.0 as isize);
                state.ctx = Some(ctx.clone());
            });
        }
    }
}

/// Attach the Win32 paste-shortcut subclass to one of our secondary windows (e.g. capture overlay)
/// and return its HWND bits for per-viewport polling.
pub fn attach_paste_shortcut_hook(title: &str, ctx: &egui::Context) -> Option<isize> {
    #[cfg(test)]
    {
        let _ = (title, ctx);
        None
    }
    #[cfg(not(test))]
    {
        let hwnd = find_own_window(title).ok()?;
        let installed = unsafe {
            SetWindowSubclass(
                hwnd,
                Some(paste_shortcut_subclass_proc),
                PASTE_SHORTCUT_SUBCLASS_ID,
                0,
            )
            .as_bool()
        };
        if !installed {
            return None;
        }
        PASTE_SHORTCUTS.with(|cell| {
            cell.borrow_mut().ctx = Some(ctx.clone());
        });
        Some(hwnd.0 as isize)
    }
}

/// Consume any pending Win32 paste shortcut recorded on the main window.
pub fn take_main_paste_shortcut() -> bool {
    PASTE_SHORTCUTS.with(|cell| {
        let mut state = cell.borrow_mut();
        let Some(bits) = state.main_hwnd else {
            return false;
        };
        if let Some(pos) = state.pending_hwnds.iter().position(|&h| h == bits) {
            state.pending_hwnds.remove(pos);
            true
        } else {
            false
        }
    })
}

/// Consume any pending Win32 paste shortcut recorded on a specific secondary window HWND.
pub fn take_paste_shortcut_for_hwnd(hwnd_bits: isize) -> bool {
    PASTE_SHORTCUTS.with(|cell| {
        let mut state = cell.borrow_mut();
        if let Some(pos) = state.pending_hwnds.iter().position(|&h| h == hwnd_bits) {
            state.pending_hwnds.remove(pos);
            true
        } else {
            false
        }
    })
}

#[cfg(test)]
pub fn inject_test_main_paste_shortcut() {
    PASTE_SHORTCUTS.with(|cell| {
        let mut state = cell.borrow_mut();
        let bits = *state.main_hwnd.get_or_insert(0x1234);
        if !state.pending_hwnds.contains(&bits) {
            state.pending_hwnds.push(bits);
        }
    });
}

#[cfg(not(test))]
unsafe extern "system" fn paste_shortcut_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    uid: usize,
    _dw_ref_data: usize,
) -> LRESULT {
    unsafe {
        if msg == WM_NCDESTROY {
            let bits = hwnd.0 as isize;
            PASTE_SHORTCUTS.with(|cell| {
                let mut state = cell.borrow_mut();
                state.pending_hwnds.retain(|&h| h != bits);
                if state.main_hwnd == Some(bits) {
                    state.main_hwnd = None;
                }
            });
            let _ = RemoveWindowSubclass(hwnd, Some(paste_shortcut_subclass_proc), uid);
            return DefSubclassProc(hwnd, msg, wparam, lparam);
        }

        if msg == WM_KEYDOWN {
            let recording = HOTKEY_CAPTURE.with(|cell| cell.borrow().active);
            if !recording {
                let vk = wparam.0 as u32;
                let is_repeat = (lparam.0 & (1 << 30)) != 0;
                let mods = current_win32_modifiers();
                if is_paste_keydown(vk, mods, is_repeat) {
                    let bits = hwnd.0 as isize;
                    let ctx = PASTE_SHORTCUTS.with(|cell| {
                        let mut state = cell.borrow_mut();
                        if !state.pending_hwnds.contains(&bits) {
                            state.pending_hwnds.push(bits);
                        }
                        state.ctx.clone()
                    });
                    if let Some(ctx) = ctx {
                        ctx.request_repaint();
                    }
                }
            }
        }

        DefSubclassProc(hwnd, msg, wparam, lparam)
    }
}
const CAPTURE: u32 = 10;
const SETTINGS: u32 = 11;
const EXIT: u32 = 12;
const FOLDER: u32 = 14;
const ALBUM: u32 = 15;
const EDITOR: u32 = 16;
const REPEAT_LAST: u32 = 17;
const DELAY_3: u32 = 18;
const DELAY_5: u32 = 19;
const DELAY_10: u32 = 20;
const SCROLL_CAPTURE: u32 = 21;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: u32,
    pub key: u32,
}

impl Default for Hotkey {
    fn default() -> Self {
        Self {
            modifiers: 0,
            key: VK_SNAPSHOT.0 as u32,
        }
    }
}

impl Hotkey {
    pub const MOD_MASK: u32 = MOD_ALT.0 | MOD_CONTROL.0 | MOD_SHIFT.0 | MOD_WIN.0;

    pub const fn default_repeat() -> Self {
        Self {
            modifiers: MOD_SHIFT.0,
            key: VK_SNAPSHOT.0 as u32,
        }
    }

    pub fn is_valid_key(vk: u32) -> bool {
        if !(0x08..=0xFE).contains(&vk) {
            return false;
        }
        !is_modifier_vk(vk) && vk != VK_PACKET.0 as u32
    }

    pub fn is_valid(self) -> bool {
        (self.modifiers & !Self::MOD_MASK) == 0 && Self::is_valid_key(self.key)
    }

    pub fn modifiers_label(modifiers: u32) -> String {
        let mut label = String::new();
        for (flag, name) in [
            (MOD_WIN.0, "Win+"),
            (MOD_CONTROL.0, "Ctrl+"),
            (MOD_ALT.0, "Alt+"),
            (MOD_SHIFT.0, "Shift+"),
        ] {
            if modifiers & flag != 0 {
                label.push_str(name);
            }
        }
        label
    }

    pub fn key_label(vk: u32) -> String {
        match vk {
            0x08 => "Backspace".into(),
            0x09 => "Tab".into(),
            0x0C => "Clear".into(),
            0x0D => "Enter".into(),
            0x13 => "Pause".into(),
            0x14 => "Caps Lock".into(),
            0x1B => "Esc".into(),
            0x20 => "Space".into(),
            0x21 => "Page Up".into(),
            0x22 => "Page Down".into(),
            0x23 => "End".into(),
            0x24 => "Home".into(),
            0x25 => "Left".into(),
            0x26 => "Up".into(),
            0x27 => "Right".into(),
            0x28 => "Down".into(),
            0x2C => "Print Screen".into(),
            0x2D => "Insert".into(),
            0x2E => "Delete".into(),
            0x30..=0x39 => ((vk as u8) as char).to_string(),
            0x41..=0x5A => ((vk as u8) as char).to_string(),
            0x5D => "Menu".into(),
            0x60..=0x69 => format!("Num {}", vk - 0x60),
            0x6A => "Num *".into(),
            0x6B => "Num +".into(),
            0x6C => "Num Sep".into(),
            0x6D => "Num -".into(),
            0x6E => "Num .".into(),
            0x6F => "Num /".into(),
            0x70..=0x87 => format!("F{}", vk - 0x70 + 1),
            0x90 => "Num Lock".into(),
            0x91 => "Scroll Lock".into(),
            0xA6 => "Browser Back".into(),
            0xA7 => "Browser Forward".into(),
            0xA8 => "Browser Refresh".into(),
            0xA9 => "Browser Stop".into(),
            0xAA => "Browser Search".into(),
            0xAB => "Browser Favorites".into(),
            0xAC => "Browser Home".into(),
            0xAD => "Volume Mute".into(),
            0xAE => "Volume Down".into(),
            0xAF => "Volume Up".into(),
            0xB0 => "Media Next".into(),
            0xB1 => "Media Prev".into(),
            0xB2 => "Media Stop".into(),
            0xB3 => "Media Play/Pause".into(),
            0xB4 => "Launch Mail".into(),
            0xB5 => "Launch Media".into(),
            0xB6 => "App 1".into(),
            0xB7 => "App 2".into(),
            _ => os_key_name(vk).unwrap_or_else(|| format!("Key 0x{vk:02X}")),
        }
    }

    pub fn label(self) -> String {
        let mut label = Self::modifiers_label(self.modifiers);
        label.push_str(&Self::key_label(self.key));
        label
    }
}

fn os_key_name(vk: u32) -> Option<String> {
    unsafe {
        let scancode = MapVirtualKeyW(vk, MAPVK_VK_TO_VSC);
        if scancode != 0 {
            let mut buf = [0u16; 64];
            let len = GetKeyNameTextW((scancode << 16) as i32, &mut buf);
            if len > 0 {
                let text = String::from_utf16_lossy(&buf[..len as usize]);
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_owned());
                }
            }
        }
        let ch = MapVirtualKeyW(vk, MAPVK_VK_TO_CHAR) & 0x7fff;
        if let Some(c) = char::from_u32(ch)
            && !c.is_control()
            && !c.is_whitespace()
        {
            return Some(c.to_uppercase().to_string());
        }
    }
    None
}

pub fn egui_modifiers_to_win32(modifiers: egui::Modifiers) -> u32 {
    let mut out = 0u32;
    if modifiers.ctrl {
        out |= MOD_CONTROL.0;
    }
    if modifiers.alt {
        out |= MOD_ALT.0;
    }
    if modifiers.shift {
        out |= MOD_SHIFT.0;
    }
    if modifiers.mac_cmd || (modifiers.command && !modifiers.ctrl) {
        out |= MOD_WIN.0;
    }
    out
}

pub fn egui_key_to_vk(key: egui::Key) -> Option<u32> {
    use egui::Key;
    let vk = match key {
        Key::ArrowDown => VK_DOWN.0 as u32,
        Key::ArrowLeft => VK_LEFT.0 as u32,
        Key::ArrowRight => VK_RIGHT.0 as u32,
        Key::ArrowUp => VK_UP.0 as u32,
        Key::Escape => VK_ESCAPE.0 as u32,
        Key::Tab => VK_TAB.0 as u32,
        Key::Backspace => VK_BACK.0 as u32,
        Key::Enter => VK_RETURN.0 as u32,
        Key::Space => VK_SPACE.0 as u32,
        Key::Insert => VK_INSERT.0 as u32,
        Key::Delete => VK_DELETE.0 as u32,
        Key::Home => VK_HOME.0 as u32,
        Key::End => VK_END.0 as u32,
        Key::PageUp => VK_PRIOR.0 as u32,
        Key::PageDown => VK_NEXT.0 as u32,
        Key::Minus => VK_OEM_MINUS.0 as u32,
        Key::Plus | Key::Equals => VK_OEM_PLUS.0 as u32,
        Key::Comma => VK_OEM_COMMA.0 as u32,
        Key::Period => VK_OEM_PERIOD.0 as u32,
        Key::Semicolon | Key::Colon => VK_OEM_1.0 as u32,
        Key::Slash | Key::Questionmark => VK_OEM_2.0 as u32,
        Key::Backtick => VK_OEM_3.0 as u32,
        Key::OpenBracket | Key::OpenCurlyBracket => VK_OEM_4.0 as u32,
        Key::Backslash | Key::Pipe => VK_OEM_5.0 as u32,
        Key::CloseBracket | Key::CloseCurlyBracket => VK_OEM_6.0 as u32,
        Key::Quote => VK_OEM_7.0 as u32,
        Key::Num0 => 0x30,
        Key::Num1 => 0x31,
        Key::Num2 => 0x32,
        Key::Num3 => 0x33,
        Key::Num4 => 0x34,
        Key::Num5 => 0x35,
        Key::Num6 => 0x36,
        Key::Num7 => 0x37,
        Key::Num8 => 0x38,
        Key::Num9 => 0x39,
        Key::A => 0x41,
        Key::B => 0x42,
        Key::C => 0x43,
        Key::D => 0x44,
        Key::E => 0x45,
        Key::F => 0x46,
        Key::G => 0x47,
        Key::H => 0x48,
        Key::I => 0x49,
        Key::J => 0x4A,
        Key::K => 0x4B,
        Key::L => 0x4C,
        Key::M => 0x4D,
        Key::N => 0x4E,
        Key::O => 0x4F,
        Key::P => 0x50,
        Key::Q => 0x51,
        Key::R => 0x52,
        Key::S => 0x53,
        Key::T => 0x54,
        Key::U => 0x55,
        Key::V => 0x56,
        Key::W => 0x57,
        Key::X => 0x58,
        Key::Y => 0x59,
        Key::Z => 0x5A,
        Key::F1 => 0x70,
        Key::F2 => 0x71,
        Key::F3 => 0x72,
        Key::F4 => 0x73,
        Key::F5 => 0x74,
        Key::F6 => 0x75,
        Key::F7 => 0x76,
        Key::F8 => 0x77,
        Key::F9 => 0x78,
        Key::F10 => 0x79,
        Key::F11 => 0x7A,
        Key::F12 => 0x7B,
        Key::F13 => 0x7C,
        Key::F14 => 0x7D,
        Key::F15 => 0x7E,
        Key::F16 => 0x7F,
        Key::F17 => 0x80,
        Key::F18 => 0x81,
        Key::F19 => 0x82,
        Key::F20 => 0x83,
        Key::F21 => 0x84,
        Key::F22 => 0x85,
        Key::F23 => 0x86,
        Key::F24 => 0x87,
        _ => return None,
    };
    Some(vk)
}

pub enum Event {
    Activate,
    Toggle(std::time::Instant),
    RepeatCapture(std::time::Instant),
    DelayedCapture(u8),
    ScrollCapture,
    Cancel,
    Settings,
    Album,
    Editor,
    CaptureSaved,
    Quit,
    Hotkey(Option<Hotkey>),
    RepeatHotkey(Option<Hotkey>),
    Error(String),
}

pub struct Native {
    hwnd: HWND,
    thread: Option<thread::JoinHandle<()>>,
}

struct State {
    events: mpsc::Sender<Event>,
    context: egui::Context,
    hotkey: Option<Hotkey>,
    hotkey_id: i32,
    repeat_hotkey: Option<Hotkey>,
    repeat_hotkey_id: i32,
    hotkey_paused: bool,
    icon: HICON,
    taskbar_created: u32,
    last_tray_click: Option<std::time::Instant>,
}

impl State {
    fn send(&self, event: Event) {
        let _ = self.events.send(event);
        self.context.request_repaint();
    }

    unsafe fn register(&mut self, hwnd: HWND, hotkey: Hotkey) -> Result<()> {
        if !hotkey.is_valid() {
            return Err(windows::core::Error::from(ERROR_INVALID_PARAMETER));
        }
        let next_id = if self.hotkey_id == 1 { 2 } else { 1 };
        unsafe {
            RegisterHotKey(
                Some(hwnd),
                next_id,
                HOT_KEY_MODIFIERS(hotkey.modifiers | MOD_NOREPEAT.0),
                hotkey.key,
            )?;
            if !self.hotkey_paused && self.hotkey.is_some() {
                let _ = UnregisterHotKey(Some(hwnd), self.hotkey_id);
            }
        }
        self.hotkey_id = next_id;
        self.hotkey = Some(hotkey);
        self.hotkey_paused = false;
        self.send(Event::Hotkey(self.hotkey));
        Ok(())
    }

    unsafe fn register_repeat(&mut self, hwnd: HWND, hotkey: Option<Hotkey>) -> Result<()> {
        let Some(hotkey) = hotkey else {
            if !self.hotkey_paused && self.repeat_hotkey.is_some() {
                unsafe {
                    let _ = UnregisterHotKey(Some(hwnd), self.repeat_hotkey_id);
                }
            }
            self.repeat_hotkey = None;
            self.send(Event::RepeatHotkey(None));
            return Ok(());
        };
        if !hotkey.is_valid() || self.hotkey == Some(hotkey) {
            return Err(windows::core::Error::from(ERROR_INVALID_PARAMETER));
        }
        let next_id = if self.repeat_hotkey_id == 3 { 4 } else { 3 };
        unsafe {
            RegisterHotKey(
                Some(hwnd),
                next_id,
                HOT_KEY_MODIFIERS(hotkey.modifiers | MOD_NOREPEAT.0),
                hotkey.key,
            )?;
            if !self.hotkey_paused && self.repeat_hotkey.is_some() {
                let _ = UnregisterHotKey(Some(hwnd), self.repeat_hotkey_id);
            }
        }
        self.repeat_hotkey_id = next_id;
        self.repeat_hotkey = Some(hotkey);
        self.send(Event::RepeatHotkey(self.repeat_hotkey));
        Ok(())
    }

    unsafe fn pause_hotkey(&mut self, hwnd: HWND) {
        if !self.hotkey_paused {
            unsafe {
                if self.hotkey.is_some() {
                    let _ = UnregisterHotKey(Some(hwnd), self.hotkey_id);
                }
                if self.repeat_hotkey.is_some() {
                    let _ = UnregisterHotKey(Some(hwnd), self.repeat_hotkey_id);
                }
            }
            self.hotkey_paused = true;
        }
    }

    unsafe fn resume_hotkey(&mut self, hwnd: HWND) {
        if !self.hotkey_paused {
            return;
        }
        self.hotkey_paused = false;
        if let Some(hotkey) = self.hotkey {
            let ok = unsafe {
                RegisterHotKey(
                    Some(hwnd),
                    self.hotkey_id,
                    HOT_KEY_MODIFIERS(hotkey.modifiers | MOD_NOREPEAT.0),
                    hotkey.key,
                )
                .is_ok()
            };
            if !ok {
                self.hotkey = None;
                self.send(Event::Hotkey(None));
            }
        }
        if let Some(hotkey) = self.repeat_hotkey {
            let ok = unsafe {
                RegisterHotKey(
                    Some(hwnd),
                    self.repeat_hotkey_id,
                    HOT_KEY_MODIFIERS(hotkey.modifiers | MOD_NOREPEAT.0),
                    hotkey.key,
                )
                .is_ok()
            };
            if !ok {
                self.repeat_hotkey = None;
                self.send(Event::RepeatHotkey(None));
            }
        }
    }
}

impl Native {
    #[cfg(test)]
    pub(crate) fn stub() -> Self {
        Self {
            hwnd: HWND::default(),
            thread: None,
        }
    }

    pub fn open_folder(&self, folder: Option<&std::path::Path>) {
        if let Some(dir) = folder
            .map(std::path::Path::to_path_buf)
            .or_else(|| crate::config::Config::load().save_folder())
        {
            unsafe {
                reveal_folder(self.hwnd, &dir);
            }
        }
    }

    pub fn open_path(&self, path: &std::path::Path) {
        unsafe {
            open_file(self.hwnd, path);
        }
    }

    pub fn start(
        context: egui::Context,
        events: mpsc::Sender<Event>,
        launch_mode: crate::update::LaunchMode,
    ) -> std::result::Result<Self, String> {
        let (ready, result) = mpsc::sync_channel(1);
        let thread = thread::spawn(move || unsafe {
            let run = || -> Result<()> {
                let instance = GetModuleHandleW(None)?;
                let dpi = GetDpiForSystem();
                let icon = LoadImageW(
                    Some(instance.into()),
                    windows::core::PCWSTR(1u16 as _),
                    IMAGE_ICON,
                    GetSystemMetricsForDpi(SM_CXSMICON, dpi),
                    GetSystemMetricsForDpi(SM_CYSMICON, dpi),
                    LR_SHARED,
                )
                .map(|handle| HICON(handle.0))
                .or_else(|_| LoadIconW(None, IDI_APPLICATION))?;
                let class = WNDCLASSW {
                    lpfnWndProc: Some(window_proc),
                    hInstance: instance.into(),
                    lpszClassName: w!("xscreen.tray"),
                    ..Default::default()
                };
                if RegisterClassW(&class) == 0 {
                    return Err(windows::core::Error::from_win32());
                }
                let taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
                let mut state = Box::new(State {
                    events,
                    context,
                    hotkey: None,
                    hotkey_id: 0,
                    repeat_hotkey: None,
                    repeat_hotkey_id: 0,
                    hotkey_paused: false,
                    icon,
                    taskbar_created,
                    last_tray_click: None,
                });
                let config = crate::config::Config::load();
                set_app_theme(config.light_theme);
                let hwnd = CreateWindowExW(
                    WINDOW_EX_STYLE::default(),
                    w!("xscreen.tray"),
                    w!("XScreen"),
                    WINDOW_STYLE::default(),
                    0,
                    0,
                    0,
                    0,
                    None,
                    None,
                    Some(instance.into()),
                    Some((&mut *state as *mut State).cast()),
                )?;
                let _ = ChangeWindowMessageFilterEx(hwnd, ACTIVATE, MSGFLT_ALLOW, None);
                add_tray_icon(hwnd, icon);
                let hotkey = config.hotkey;
                let fallback = Hotkey {
                    modifiers: MOD_CONTROL.0,
                    ..Hotkey::default()
                };
                let hotkey_init = if state.register(hwnd, hotkey).is_ok() {
                    StartupHotkey::Primary(hotkey)
                } else if hotkey != fallback && state.register(hwnd, fallback).is_ok() {
                    StartupHotkey::Fallback(fallback)
                } else {
                    state.send(Event::Hotkey(None));
                    StartupHotkey::None
                };
                if let Some(repeat_hk) = config.repeat_hotkey
                    && state.register_repeat(hwnd, Some(repeat_hk)).is_err()
                {
                    state.send(Event::RepeatHotkey(None));
                }
                let s = Strings::new(config.lang);
                if let Some(message) = startup_notification(
                    launch_mode,
                    hotkey_init,
                    &s,
                    crate::update::CURRENT_VERSION,
                ) {
                    notify(hwnd, &message);
                }
                let _ = ready.send(Ok(hwnd.0 as usize));
                let mut message = MSG::default();
                loop {
                    let result = GetMessageW(&mut message, None, 0, 0).0;
                    if result <= 0 {
                        break;
                    }
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
                let _ = Shell_NotifyIconW(NIM_DELETE, &tray_data(hwnd));
                if !state.hotkey_paused && state.hotkey.is_some() {
                    let _ = UnregisterHotKey(Some(hwnd), state.hotkey_id);
                }
                if !state.hotkey_paused && state.repeat_hotkey.is_some() {
                    let _ = UnregisterHotKey(Some(hwnd), state.repeat_hotkey_id);
                }
                if IsWindow(Some(hwnd)).as_bool() {
                    let _ = DestroyWindow(hwnd);
                }
                Ok(())
            };
            if let Err(error) = run() {
                let _ = ready.send(Err(error.to_string()));
            }
        });
        let hwnd = result.recv().map_err(|error| error.to_string())??;
        let _ = CLIPBOARD_OWNER.set(hwnd);
        Ok(Self {
            hwnd: HWND(hwnd as *mut _),
            thread: Some(thread),
        })
    }

    pub fn set_hotkey(&self, hotkey: Hotkey) {
        unsafe {
            let _ = PostMessageW(
                Some(self.hwnd),
                SET_HOTKEY,
                WPARAM(hotkey.modifiers as usize),
                LPARAM(hotkey.key as isize),
            );
        }
    }

    pub fn set_repeat_hotkey(&self, hotkey: Option<Hotkey>) {
        let (mods, key) = hotkey.map_or((0usize, 0isize), |h| (h.modifiers as usize, h.key as isize));
        unsafe {
            let _ = PostMessageW(
                Some(self.hwnd),
                SET_REPEAT_HOTKEY,
                WPARAM(mods),
                LPARAM(key),
            );
        }
    }

    pub fn set_hotkey_paused(&self, paused: bool) {
        unsafe {
            let _ = PostMessageW(
                Some(self.hwnd),
                PAUSE_HOTKEY,
                WPARAM(usize::from(paused)),
                LPARAM(0),
            );
        }
    }

    pub fn set_theme(&self, light: bool) {
        unsafe {
            let _ = PostMessageW(
                Some(self.hwnd),
                SET_THEME,
                WPARAM(usize::from(light)),
                LPARAM(0),
            );
        }
    }

    pub fn error(&self) {
        Self::post(self.hwnd_bits(), NOTICE);
    }

    pub fn hwnd_bits(&self) -> usize {
        self.hwnd.0 as usize
    }

    pub fn post(hwnd: usize, message: u32) {
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd as *mut _)), message, WPARAM(0), LPARAM(0));
        }
    }
}

impl Drop for Native {
    fn drop(&mut self) {
        unsafe {
            let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
        if state.is_null() {
            return DefWindowProcW(hwnd, message, wparam, lparam);
        }
        let state = &mut *state;
        match message {
            WM_COMMAND => match wparam.0 as u32 & 0xffff {
                CAPTURE => state.send(Event::Toggle(std::time::Instant::now())),
                REPEAT_LAST => state.send(Event::RepeatCapture(std::time::Instant::now())),
                DELAY_3 => state.send(Event::DelayedCapture(3)),
                DELAY_5 => state.send(Event::DelayedCapture(5)),
                DELAY_10 => state.send(Event::DelayedCapture(10)),
                SETTINGS => state.send(Event::Settings),
                ALBUM => state.send(Event::Album),
                EDITOR => state.send(Event::Editor),
                EXIT => state.send(Event::Quit),
                _ => {}
            },
            WM_HOTKEY => {
                if wparam.0 as i32 == state.repeat_hotkey_id && state.repeat_hotkey.is_some() {
                    state.send(Event::RepeatCapture(std::time::Instant::now()));
                } else {
                    state.send(Event::Toggle(std::time::Instant::now()));
                }
            }
            WM_DISPLAYCHANGE => state.send(Event::Cancel),
            PAUSE_HOTKEY => {
                if wparam.0 != 0 {
                    state.pause_hotkey(hwnd);
                } else {
                    state.resume_hotkey(hwnd);
                }
            }
            SET_HOTKEY => {
                let hotkey = Hotkey {
                    modifiers: wparam.0 as u32,
                    key: lparam.0 as u32,
                };
                if !state.hotkey_paused && state.hotkey == Some(hotkey) {
                    state.send(Event::Hotkey(state.hotkey));
                } else if let Err(error) = state.register(hwnd, hotkey) {
                    tracing::error!(%error, "hotkey register failed");
                    state.resume_hotkey(hwnd);
                    let lang = crate::config::Config::load().lang;
                    let msg = if lang == Lang::Tr {
                        "Kısayol başka bir uygulama veya Windows tarafından kullanılıyor. Önceki kısayol korundu."
                    } else {
                        "Shortcut is in use by Windows or another app. Previous shortcut kept."
                    };
                    state.send(Event::Error(msg.into()));
                } else {
                    state.resume_hotkey(hwnd);
                }
            }
            SET_REPEAT_HOTKEY => {
                let target = if lparam.0 == 0 {
                    None
                } else {
                    Some(Hotkey {
                        modifiers: wparam.0 as u32,
                        key: lparam.0 as u32,
                    })
                };
                if !state.hotkey_paused && state.repeat_hotkey == target {
                    state.send(Event::RepeatHotkey(state.repeat_hotkey));
                } else if let Err(error) = state.register_repeat(hwnd, target) {
                    tracing::error!(%error, "repeat hotkey register failed");
                    state.resume_hotkey(hwnd);
                    let lang = crate::config::Config::load().lang;
                    let msg = if lang == Lang::Tr {
                        "Tekrar yakalama kısayolu kullanımda veya ana kısayolla çakışıyor. Önceki kısayol korundu."
                    } else {
                        "Repeat shortcut is in use or matches the main shortcut. Previous shortcut kept."
                    };
                    state.send(Event::Error(msg.into()));
                } else {
                    state.resume_hotkey(hwnd);
                }
            }
            NOTIFY_NO_LAST_REGION => {
                let s = Strings::new(crate::config::Config::load().lang);
                notify(hwnd, s.no_last_region());
            }
            NOTIFY_LAYOUT_CHANGED => {
                let s = Strings::new(crate::config::Config::load().lang);
                notify(hwnd, s.layout_changed_no_repeat());
            }
            SET_THEME => set_app_theme(wparam.0 != 0),
            ACTIVATE => state.send(Event::Activate),
            NOTICE => {
                let lang = crate::config::Config::load().lang;
                let msg = if lang == Lang::Tr {
                    "Yakalama başarısız oldu. Ayrıntılar: %APPDATA%\\xscreen\\error.log"
                } else {
                    "Capture failed. Leave the lock screen and try again. Details: %APPDATA%\\xscreen\\error.log"
                };
                notify(hwnd, msg);
            }
            COPIED => {
                let s = Strings::new(crate::config::Config::load().lang);
                notify(hwnd, s.copied_notice());
            }
            SAVED | COPIED_AND_SAVED => {
                let s = Strings::new(crate::config::Config::load().lang);
                let text = if message == COPIED_AND_SAVED {
                    s.copied_and_saved_notice()
                } else {
                    s.saved_notice()
                };
                notify(hwnd, text);
                state.send(Event::CaptureSaved);
            }
            TRAY => match lparam.0 as u32 {
                WM_LBUTTONUP => {
                    let now = std::time::Instant::now();
                    let debounced = state
                        .last_tray_click
                        .is_some_and(|t| now.duration_since(t) < std::time::Duration::from_millis(400));
                    if !debounced {
                        state.last_tray_click = Some(now);
                        state.send(Event::Toggle(std::time::Instant::now()));
                    }
                }
                WM_RBUTTONUP | WM_CONTEXTMENU => menu(hwnd, state),
                _ => {}
            },
            WM_QUERYENDSESSION => return LRESULT(1),
            WM_ENDSESSION => {
                if wparam.0 != 0 {
                    state.send(Event::Quit);
                }
            }
            WM_CLOSE => {
                let _ = DestroyWindow(hwnd);
            }
            WM_DESTROY => PostQuitMessage(0),
            WM_NCDESTROY => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
            other if state.taskbar_created != 0 && other == state.taskbar_created => {
                add_tray_icon(hwnd, state.icon);
            }
            _ => return DefWindowProcW(hwnd, message, wparam, lparam),
        }
        LRESULT(0)
    }
}

fn wide_into<const N: usize>(target: &mut [u16; N], text: &str) {
    target.fill(0);
    for (slot, ch) in target.iter_mut().take(N - 1).zip(text.encode_utf16()) {
        *slot = ch;
    }
}

fn tray_data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    }
}

unsafe fn add_tray_icon(hwnd: HWND, icon: HICON) {
    let mut data = tray_data(hwnd);
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    data.hIcon = icon;
    data.uCallbackMessage = TRAY;
    wide_into(&mut data.szTip, TRAY_DISPLAY_NAME);
    unsafe {
        if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
            tracing::warn!("Shell_NotifyIconW(NIM_ADD) deferred until TaskbarCreated");
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StartupHotkey {
    Primary(Hotkey),
    Fallback(Hotkey),
    None,
}

fn startup_notification(
    launch_mode: crate::update::LaunchMode,
    hotkey: StartupHotkey,
    s: &Strings,
    version: &str,
) -> Option<String> {
    use crate::update::LaunchMode;
    match launch_mode {
        LaunchMode::Updated => Some(s.notify_updated(version)),
        LaunchMode::Manual => Some(match hotkey {
            StartupHotkey::Primary(hk) => s.notify_started(&hk.label()),
            StartupHotkey::Fallback(hk) => s.notify_hotkey_fallback(&hk.label()),
            StartupHotkey::None => s.notify_hotkey_none().to_owned(),
        }),
        LaunchMode::Autostart | LaunchMode::UpdateRollback => match hotkey {
            StartupHotkey::Primary(_) => None,
            StartupHotkey::Fallback(hk) => Some(s.notify_hotkey_fallback(&hk.label())),
            StartupHotkey::None => Some(s.notify_hotkey_none().to_owned()),
        },
    }
}

unsafe fn notify(hwnd: HWND, text: &str) {
    let mut data = tray_data(hwnd);
    data.uFlags = NIF_INFO;
    data.dwInfoFlags = NIIF_INFO;
    wide_into(&mut data.szInfoTitle, TRAY_DISPLAY_NAME);
    wide_into(&mut data.szInfo, text);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
    }
}

fn tray_capture_label(base: &str, hotkey: Option<Hotkey>) -> String {
    match hotkey {
        Some(hk) => format!("{base}\t{}", hk.label()),
        None => base.to_owned(),
    }
}

unsafe fn configure_popup_menu(menu: HMENU) {
    let info = MENUINFO {
        cbSize: size_of::<MENUINFO>() as u32,
        fMask: MIM_STYLE,
        dwStyle: MNS_NOCHECK,
        ..Default::default()
    };
    unsafe {
        let _ = SetMenuInfo(menu, &info);
    }
}

unsafe fn menu(hwnd: HWND, state: &State) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        configure_popup_menu(menu);
        let cfg = crate::config::Config::load();
        let s = Strings::new(cfg.lang);
        let add = |id: u32, title: &str, flags: MENU_ITEM_FLAGS| {
            let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
            let _ = AppendMenuW(
                menu,
                flags,
                id as usize,
                windows::core::PCWSTR(title.as_ptr()),
            );
        };
        let capture_label = tray_capture_label(s.tray_capture(), state.hotkey);
        add(CAPTURE, &capture_label, MF_STRING);
        let repeat_label = tray_capture_label(s.repeat_last_region(), state.repeat_hotkey);
        let repeat_flags = if cfg.last_capture.is_some() {
            MF_STRING
        } else {
            MF_STRING | MF_GRAYED
        };
        add(REPEAT_LAST, &repeat_label, repeat_flags);
        if let Ok(delay_menu) = CreatePopupMenu() {
            configure_popup_menu(delay_menu);
            for (id, secs) in [(DELAY_3, 3u8), (DELAY_5, 5), (DELAY_10, 10)] {
                let label = s.delay_seconds(secs);
                let title: Vec<u16> = label.encode_utf16().chain(Some(0)).collect();
                let _ = AppendMenuW(
                    delay_menu,
                    MF_STRING,
                    id as usize,
                    windows::core::PCWSTR(title.as_ptr()),
                );
            }
            let delay_title: Vec<u16> = s.delayed_capture().encode_utf16().chain(Some(0)).collect();
            let _ = AppendMenuW(
                menu,
                MF_POPUP,
                delay_menu.0 as usize,
                windows::core::PCWSTR(delay_title.as_ptr()),
            );
        }
        add(SCROLL_CAPTURE, s.scroll_capture(), MF_STRING);
        add(0, "", MF_SEPARATOR);
        add(ALBUM, s.tray_studio(), MF_STRING);
        add(FOLDER, s.tray_folder(), MF_STRING);
        add(0, "", MF_SEPARATOR);
        add(SETTINGS, s.tray_settings(), MF_STRING);
        add(EXIT, s.tray_exit(), MF_STRING);
        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        let _ = SetForegroundWindow(hwnd);
        let selected = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            None,
            hwnd,
            None,
        )
        .0 as u32;
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        match selected {
            CAPTURE => state.send(Event::Toggle(std::time::Instant::now())),
            REPEAT_LAST => state.send(Event::RepeatCapture(std::time::Instant::now())),
            DELAY_3 => state.send(Event::DelayedCapture(3)),
            DELAY_5 => state.send(Event::DelayedCapture(5)),
            DELAY_10 => state.send(Event::DelayedCapture(10)),
            SCROLL_CAPTURE => state.send(Event::ScrollCapture),
            ALBUM => state.send(Event::Album),
            FOLDER => reveal_folder(hwnd, &cfg.save_folder().unwrap_or_default()),
            SETTINGS => state.send(Event::Settings),
            EXIT => state.send(Event::Quit),
            _ => {}
        }
    }
}

unsafe fn reveal_folder(hwnd: HWND, folder: &std::path::Path) {
    use std::os::windows::ffi::OsStrExt;
    let _ = std::fs::create_dir_all(folder);
    let path: Vec<u16> = folder.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        let result = ShellExecuteW(
            Some(hwnd),
            w!("explore"),
            windows::core::PCWSTR(path.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        );
        if result.0 as isize <= 32 {
            tracing::error!(code = result.0 as isize, "folder open failed");
            notify(hwnd, "Could not open the capture folder.");
        }
    }
}

unsafe fn open_file(hwnd: HWND, path: &std::path::Path) {
    use std::os::windows::ffi::OsStrExt;
    let path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        let result = ShellExecuteW(
            Some(hwnd),
            w!("open"),
            windows::core::PCWSTR(path.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        );
        if result.0 as isize <= 32 {
            tracing::error!(code = result.0 as isize, "capture open failed");
            notify(
                hwnd,
                "Could not open the capture. The file may have moved, or no app handles PNG.",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_frame_stays_removed_when_styles_are_restored() {
        unsafe {
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("XScreen frame test"),
                WS_CAPTION | WS_SYSMENU,
                0,
                0,
                300,
                200,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let client_size = || {
                let mut rect = RECT::default();
                GetClientRect(hwnd, &mut rect).unwrap();
                (rect.right, rect.bottom)
            };
            assert_ne!(client_size(), (300, 200));
            remove_frame(hwnd).unwrap();
            assert_eq!(client_size(), (300, 200));

            // winit rewrites the whole style whenever a window flag changes.
            SetWindowLongW(hwnd, GWL_STYLE, (WS_CAPTION | WS_SYSMENU).0 as i32);
            let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
            let _ = DestroyWindow(hwnd);
            assert_eq!(style & WS_CAPTION.0, 0);
            assert_ne!(style & WS_POPUP.0, 0);
        }
    }

    #[test]
    #[ignore = "shows small black/white test windows on a live Windows desktop"]
    fn studio_hide_pixel_probe() {
        use crate::capture::{Capture, DesktopCapture};
        use std::time::{Duration, Instant};
        const SS_BLACKRECT: u32 = 4;
        const SS_WHITERECT: u32 = 6;
        struct Probe(HWND);
        impl Drop for Probe {
            fn drop(&mut self) {
                unsafe {
                    let _ = DestroyWindow(self.0);
                }
            }
        }
        unsafe {
            let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let monitors = DesktopCapture.monitors().unwrap();
            assert!(!monitors.is_empty());
            for (i, monitor) in monitors.iter().enumerate() {
                let create = |title, fill, pad: i32| {
                    Probe(
                        CreateWindowExW(
                            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                            w!("STATIC"),
                            title,
                            WS_POPUP | WINDOW_STYLE(fill),
                            monitor.bounds.x + 64 - pad,
                            monitor.bounds.y + 64 - pad,
                            64 + pad * 2,
                            64 + pad * 2,
                            None,
                            None,
                            None,
                            None,
                        )
                        .unwrap(),
                    )
                };
                let background = create(w!("Probe backdrop"), SS_BLACKRECT, 24);
                let studio = create(w!("XScreen — Probe"), SS_WHITERECT, 8);
                let _ = ShowWindow(background.0, SW_SHOWNOACTIVATE);
                let _ = UpdateWindow(background.0);
                DwmFlush().unwrap();
                let sample = || {
                    let frame = DesktopCapture.frame(monitor).unwrap();
                    frame
                        .bgra
                        .chunks_exact(monitor.bounds.width as usize * 4)
                        .skip(64)
                        .take(64)
                        .flat_map(|row| row[64 * 4..128 * 4].as_chunks::<4>().0)
                        .filter(|p| p[0] > 128)
                        .count()
                };
                assert_eq!(sample(), 0, "invalid backdrop on display {i}");
                let count = (100 + monitors.len() - 1 - i) / monitors.len();
                for attempt in 0..count {
                    let _ = ShowWindow(studio.0, SW_SHOWNOACTIVATE);
                    let _ = UpdateWindow(studio.0);
                    DwmFlush().unwrap();
                    assert_eq!(
                        sample(),
                        4096,
                        "probe not visible on display {i}, attempt {attempt}"
                    );
                    let hwnd = hide_studio();
                    assert_eq!(hwnd, Some(studio.0.0 as isize));
                    assert!(wait_for_desktop(
                        hwnd,
                        Instant::now() + Duration::from_millis(180)
                    ));
                    assert_eq!(
                        sample(),
                        0,
                        "visible pixels on display {i}, attempt {attempt}"
                    );
                }
                println!("display {i}: {count} verified hides");
            }
        }
    }

    #[test]
    fn format_local_uses_offset_and_png_saves_skip_existing() {
        assert_eq!(
            format_local(0 - i64::from(local_offset_secs())),
            "1970-01-01_00-00-00"
        );
        let dir = std::env::temp_dir().join(format!("xscreen-name-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("2026-10-23_12-00-00.png"), b"a").unwrap();
        let path = crate::storage::new_png(&dir, "2026-10-23_12-00-00", b"b").unwrap();
        assert_eq!(path.file_name().unwrap(), "2026-10-23_12-00-00_2.png");
        let fresh = crate::storage::new_png(&dir, "2026-10-23_12-00-01", b"c").unwrap();
        assert_eq!(fresh.file_name().unwrap(), "2026-10-23_12-00-01.png");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clipboard_serializes_large_then_small_copy_before_paste() {
        // Only the final sink is in memory: no Win32 clipboard writes or reads.
        let slot = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (tx, rx) = mpsc::channel();
        let (release, wait) = mpsc::channel();
        for (edge, gate) in [(1024, Some(wait)), (1, None)] {
            let slot = slot.clone();
            let tx = tx.clone();
            queue_clipboard(move || {
                if let Some(gate) = gate {
                    gate.recv_timeout(std::time::Duration::from_secs(5))
                        .unwrap();
                }
                let pixels = vec![255; edge * edge * 4];
                *slot.lock().unwrap() = dibv5_bytes(edge, edge, &pixels);
                tx.send((thread::current().id(), edge)).unwrap();
            });
        }
        queue_clipboard(move || {
            let (_, size) = parse_dib_to_bgra(&slot.lock().unwrap()).unwrap();
            tx.send((thread::current().id(), size[0] as usize)).unwrap();
        });
        release.send(()).unwrap();
        let next = || rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        let (worker, first) = next();
        assert_eq!(first, 1024);
        assert_ne!(worker, thread::current().id());
        assert_eq!(next(), (worker, 1));
        assert_eq!(next(), (worker, 1));
    }

    #[test]
    fn encode_png_and_dib_roundtrip_keep_pixels() {
        let bgra = [
            10u8, 20, 250, 255, 30, 240, 40, 255, 220, 50, 60, 255, 0, 0, 0, 255,
        ];
        let bytes = encode_png(2, 2, &bgra).unwrap();
        assert!(bytes.starts_with(b"\x89PNG"));
        assert_eq!(bytes[25], png::ColorType::Rgb as u8);
        let (decoded_png, sz) = png_image::decode_bytes(&bytes).unwrap();
        assert_eq!(sz, [2, 2]);
        assert_eq!(decoded_png, bgra);

        let dib = dibv5_bytes(2, 2, &bgra);
        let (decoded_dib, sz2) = parse_dib_to_bgra(&dib).unwrap();
        assert_eq!(sz2, [2, 2]);
        assert_eq!(decoded_dib, bgra);
    }

    #[test]
    fn transparent_png_and_dibv5_roundtrip_without_exposing_hidden_rgb() {
        let bgra = [
            47, 15, 202, 0, 50, 45, 244, 128, 10, 20, 30, 255, 0, 0, 0, 0,
        ];
        for bytes in [encode_png(2, 2, &bgra), encode_png_for_disk(2, 2, &bgra)] {
            let bytes = bytes.unwrap();
            assert_eq!(bytes[25], png::ColorType::Rgba as u8);
            assert_eq!(png_image::decode_bytes(&bytes).unwrap().0, bgra);
        }
        let mut dib = dibv5_bytes(2, 2, &bgra);
        assert_eq!(parse_dib_to_bgra(&dib).unwrap().0, bgra);
        dib[52..56].fill(0);
        assert!(!crate::album::has_alpha(
            &parse_dib_to_bgra(&dib).unwrap().0
        ));
    }

    #[test]
    fn frozen_windows_keep_z_order_and_snap_the_nearest_edge() {
        let front = Region {
            x: -20,
            y: 10,
            width: 80,
            height: 100,
        };
        for n in [5, 50] {
            let mut windows = vec![
                Region {
                    x: -100,
                    y: 0,
                    width: 400,
                    height: 200
                };
                n
            ];
            windows[0] = front;
            for x in -20..60 {
                assert_eq!(window_at(&windows, (x, 30)), Some(front));
            }
            assert_eq!(window_at(&windows, (60, 30)), Some(windows[1]));
        }
        assert_eq!(snap_edge(4, 95, &[0, 100]), 5);
        assert_eq!(snap_edge(4, 95, &[]), 4);
        assert_eq!(snap_edge(0, 95, &[0, 100]), 0);
    }

    #[test]
    fn snap_value_snaps_within_threshold_and_leaves_others() {
        let targets = [0, 100, 500];
        assert_eq!(snap_value(5, &targets, 6), 0);
        assert_eq!(snap_value(-4, &targets, 6), 0);
        assert_eq!(snap_value(7, &targets, 6), 7);
        assert_eq!(snap_value(95, &targets, 6), 100);
        assert_eq!(snap_value(106, &targets, 6), 100);
        assert_eq!(snap_value(107, &targets, 6), 107);
    }

    #[test]
    fn precision_crosshair_has_symmetric_arms_and_transparent_target_gap() {
        for scale in [1.0, 1.5, 2.0] {
            let (dim, c, bgra) = precision_crosshair_bgra(scale);
            assert_eq!(dim % 2, 1);
            assert_eq!(c, dim / 2);
            let px = |x: u32, y: u32| -> [u8; 4] {
                let i = ((y * dim + x) * 4) as usize;
                bgra[i..i + 4].try_into().unwrap()
            };
            // Center hotspot has crisp opaque pinpoint
            assert!(px(c, c)[3] >= 240);
            // Ring at distance 2 from center is completely transparent so target pixel stays clear
            assert_eq!(px(c + 2, c)[3], 0);
            assert_eq!(px(c - 2, c)[3], 0);
            assert_eq!(px(c, c + 2)[3], 0);
            assert_eq!(px(c, c - 2)[3], 0);
            // Symmetric arms in all 4 directions
            assert_eq!(px(c + 8, c), px(c - 8, c));
            assert_eq!(px(c, c + 8), px(c, c - 8));
        }
    }

    #[test]
    fn text_pinpoint_cursor_is_odd_and_centered_across_scales() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let (dim, c, bgra) = text_pinpoint_bgra(scale);
            assert_eq!(dim % 2, 1);
            assert_eq!(c, dim / 2);
            let px = |x: u32, y: u32| -> [u8; 4] {
                let i = ((y * dim + x) * 4) as usize;
                bgra[i..i + 4].try_into().unwrap()
            };
            assert!(px(c, c)[3] >= 240);
            assert_eq!(px(c - 1, c), px(c + 1, c));
            assert_eq!(px(c, c - 1), px(c, c + 1));
            assert_eq!(px(0, 0)[3], 0);
        }
    }

    #[test]
    fn single_instance_mutex_blocks_second_acquire_until_dropped() {
        let name = format!("Local\\xscreen.test.single_instance.{}", std::process::id());
        let first = SingleInstance::try_acquire_named(&name).unwrap();
        assert!(first.is_some(), "first acquire must succeed");

        let second = SingleInstance::try_acquire_named(&name).unwrap();
        assert!(second.is_none(), "second acquire must detect existing lock");

        drop(first);

        let third = SingleInstance::try_acquire_named(&name).unwrap();
        assert!(third.is_some(), "acquire after drop must succeed");
    }

    #[test]
    fn hotkey_validation_and_labels_cover_arbitrary_keys() {
        assert_eq!(Hotkey::default().label(), "Print Screen");
        assert!(Hotkey::default().is_valid());

        let ctrl_shift_s = Hotkey {
            modifiers: MOD_CONTROL.0 | MOD_SHIFT.0,
            key: 0x53,
        };
        assert!(ctrl_shift_s.is_valid());
        assert_eq!(ctrl_shift_s.label(), "Ctrl+Shift+S");

        let win_shift_f13 = Hotkey {
            modifiers: MOD_WIN.0 | MOD_SHIFT.0,
            key: 0x7C,
        };
        assert!(win_shift_f13.is_valid());
        assert_eq!(win_shift_f13.label(), "Win+Shift+F13");

        let alt_num5 = Hotkey {
            modifiers: MOD_ALT.0,
            key: 0x65,
        };
        assert!(alt_num5.is_valid());
        assert_eq!(alt_num5.label(), "Alt+Num 5");

        let pause = Hotkey {
            modifiers: 0,
            key: 0x13,
        };
        assert!(pause.is_valid());
        assert_eq!(pause.label(), "Pause");

        let oem = Hotkey {
            modifiers: MOD_CONTROL.0,
            key: 0xDB,
        };
        assert!(oem.is_valid());
        assert!(!oem.label().is_empty());

        for bad_vk in [0, 1, 0x07, 0x10, 0x11, 0x12, 0x5B, 0x5C, 0xA0, 0xA5, 0xE7, 0xFF, 0x100] {
            assert!(
                !Hotkey::is_valid_key(bad_vk),
                "expected vk 0x{bad_vk:02X} to be rejected"
            );
        }
        assert!(
            !(Hotkey {
                modifiers: 0x10,
                key: 0x53
            })
            .is_valid()
        );
        assert_eq!(egui_key_to_vk(egui::Key::S), Some(0x53));
        assert_eq!(egui_key_to_vk(egui::Key::F24), Some(0x87));
    }

    #[test]
    fn startup_notification_matches_launch_mode_rules() {
        use crate::update::LaunchMode;
        let primary = StartupHotkey::Primary(Hotkey::default());
        let fallback = StartupHotkey::Fallback(Hotkey {
            modifiers: MOD_CONTROL.0,
            ..Hotkey::default()
        });
        let en = Strings::new(Lang::En);
        let tr = Strings::new(Lang::Tr);

        // Manual launch notifies user with active hotkey
        let manual_en = startup_notification(LaunchMode::Manual, primary, &en, "0.2.4").unwrap();
        assert!(manual_en.contains("Print Screen"));
        let manual_tr = startup_notification(LaunchMode::Manual, primary, &tr, "0.2.4").unwrap();
        assert!(manual_tr.contains("Print Screen"));

        // Windows autostart stays completely silent when hotkey registers normally
        assert_eq!(
            startup_notification(LaunchMode::Autostart, primary, &en, "0.2.4"),
            None
        );
        assert_eq!(
            startup_notification(LaunchMode::Autostart, primary, &tr, "0.2.4"),
            None
        );

        // Post-update restart shows ONLY the updated notification (not the manual launch message)
        let updated_en = startup_notification(LaunchMode::Updated, primary, &en, "0.2.4").unwrap();
        assert!(updated_en.contains("v0.2.4"));
        assert_ne!(updated_en, manual_en);
        let updated_tr = startup_notification(LaunchMode::Updated, primary, &tr, "0.2.4").unwrap();
        assert!(updated_tr.contains("v0.2.4"));
        assert_ne!(updated_tr, manual_tr);

        // Rollback after failed update does not fire a manual launch notification
        assert_eq!(
            startup_notification(LaunchMode::UpdateRollback, primary, &en, "0.2.4"),
            None
        );

        // Hotkey conflict still notifies on fallback/none
        assert!(startup_notification(LaunchMode::Manual, fallback, &en, "0.2.4").is_some());
        assert!(
            startup_notification(LaunchMode::Autostart, StartupHotkey::None, &tr, "0.2.4")
                .is_some()
        );
    }

    #[test]
    fn paste_keydown_filter_and_pending_queue_handle_ctrl_v_and_shift_insert() {
        assert!(is_paste_keydown(VK_V.0 as u32, MOD_CONTROL.0, false));
        assert!(is_paste_keydown(VK_INSERT.0 as u32, MOD_SHIFT.0, false));

        // Key repeats, AltGr (Ctrl+Alt), Ctrl+Shift+V, bare V, and Ctrl+C must be ignored
        assert!(!is_paste_keydown(VK_V.0 as u32, MOD_CONTROL.0, true));
        assert!(!is_paste_keydown(
            VK_V.0 as u32,
            MOD_CONTROL.0 | MOD_ALT.0,
            false
        ));
        assert!(!is_paste_keydown(
            VK_V.0 as u32,
            MOD_CONTROL.0 | MOD_SHIFT.0,
            false
        ));
        assert!(!is_paste_keydown(VK_V.0 as u32, 0, false));
        assert!(!is_paste_keydown(VK_C.0 as u32, MOD_CONTROL.0, false));

        // Per-HWND queue consumes each pending paste once
        let dummy_hwnd = 0x5678isize;
        assert!(!take_paste_shortcut_for_hwnd(dummy_hwnd));
        PASTE_SHORTCUTS.with(|cell| {
            cell.borrow_mut().pending_hwnds.push(dummy_hwnd);
        });
        assert!(take_paste_shortcut_for_hwnd(dummy_hwnd));
        assert!(!take_paste_shortcut_for_hwnd(dummy_hwnd));
    }

    #[test]
    fn tray_menu_label_and_nocheck_style_are_configured() {
        let en = Strings::new(Lang::En);
        let tr = Strings::new(Lang::Tr);
        assert_eq!(
            tray_capture_label(en.tray_capture(), Some(Hotkey::default())),
            "Take screenshot\tPrint Screen"
        );
        assert_eq!(
            tray_capture_label(tr.tray_capture(), Some(Hotkey::default())),
            "Ekran görüntüsü al\tPrint Screen"
        );
        assert_eq!(
            tray_capture_label(en.tray_capture(), None),
            "Take screenshot"
        );

        unsafe {
            let menu = CreatePopupMenu().unwrap();
            configure_popup_menu(menu);
            let mut info = MENUINFO {
                cbSize: size_of::<MENUINFO>() as u32,
                fMask: MIM_STYLE,
                ..Default::default()
            };
            GetMenuInfo(menu, &mut info).unwrap();
            assert_ne!(info.dwStyle.0 & MNS_NOCHECK.0, 0);
            let _ = DestroyMenu(menu);
        }
    }

    #[test]
    fn scroll_hud_position_avoids_overlapping_capture_region() {
        let work = Region {
            x: 0,
            y: 0,
            width: 1920,
            height: 1040,
        };
        let cap = Region {
            x: 400,
            y: 200,
            width: 800,
            height: 600,
        };
        let (hx, hy) = scroll_hud_position(cap, work, 430, 68);
        assert!(hy + 68 <= cap.y, "HUD should sit above capture region when room exists");
        assert!(hx >= work.x && hx + 430 <= work.x + work.width as i32);

        // When region touches top edge, HUD should fall below capture region
        let cap_top = Region {
            x: 400,
            y: 0,
            width: 800,
            height: 600,
        };
        let (_, hy2) = scroll_hud_position(cap_top, work, 430, 68);
        assert!(hy2 >= cap_top.y + cap_top.height as i32);
    }
}
