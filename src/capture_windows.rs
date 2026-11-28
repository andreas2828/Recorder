use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::Graphics::Gdi::{
    ClientToScreen, EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW,
    MonitorFromWindow, DEVMODEW, ENUM_CURRENT_SETTINGS, HDC, HMONITOR,
    MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::UI::HiDpi::{
    SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetClientRect, GetDesktopWindow, GetShellWindow,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible,
};

use crate::capture::{CaptureInventory, CaptureRect, MonitorInfo, WindowInfo};

struct DpiGuard(*mut std::ffi::c_void);

impl DpiGuard {
    fn enter() -> Result<Self, String> {
        let previous = unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
        };
        if previous.is_null() {
            return Err(format!("Cannot establish physical-pixel capture coordinates: {}", std::io::Error::last_os_error()));
        }
        Ok(Self(previous))
    }
}

impl Drop for DpiGuard {
    fn drop(&mut self) {
        unsafe { SetThreadDpiAwarenessContext(self.0); }
    }
}

fn text(wide: &[u16]) -> String {
    let end = wide.iter().position(|unit| *unit == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}

fn rect(rect: RECT) -> Result<CaptureRect, String> {
    CaptureRect::new(rect.left, rect.top, rect.right, rect.bottom)
}

fn monitor_info(handle: HMONITOR) -> Result<MonitorInfo, String> {
    let mut info: MONITORINFOEXW = unsafe { zeroed() };
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if unsafe { GetMonitorInfoW(handle, &mut info as *mut _ as *mut _) } == 0 {
        return Err(format!("Cannot read monitor information: {}", std::io::Error::last_os_error()));
    }
    let mut mode: DEVMODEW = unsafe { zeroed() };
    mode.dmSize = size_of::<DEVMODEW>() as u16;
    let refresh_rate = if unsafe {
        EnumDisplaySettingsW(info.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode)
    } != 0 && (2..=1000).contains(&mode.dmDisplayFrequency) {
        Some(mode.dmDisplayFrequency)
    } else {
        None
    };
    Ok(MonitorInfo {
        id: text(&info.szDevice),
        bounds: rect(info.monitorInfo.rcMonitor)?,
        refresh_rate,
        // MONITORINFOF_PRIMARY is the Win32 flag value 0x00000001.
        primary: info.monitorInfo.dwFlags & 1 != 0,
    })
}

struct MonitorContext {
    monitors: Vec<MonitorInfo>,
    warnings: Vec<String>,
    limited: bool,
}

unsafe extern "system" fn collect_monitor(
    handle: HMONITOR,
    _dc: HDC,
    _bounds: *mut RECT,
    parameter: LPARAM,
) -> BOOL {
    let context = unsafe { &mut *(parameter as *mut MonitorContext) };
    if context.monitors.len() >= 16 {
        context.limited = true;
        return 0;
    }
    match monitor_info(handle) {
        Ok(monitor) => context.monitors.push(monitor),
        Err(error) if context.warnings.len() < 8 => context.warnings.push(error),
        Err(_) => {}
    }
    1
}

fn monitors() -> Result<MonitorContext, String> {
    let mut context = MonitorContext { monitors: Vec::new(), warnings: Vec::new(), limited: false };
    let succeeded = unsafe {
        EnumDisplayMonitors(null_mut(), null(), Some(collect_monitor), &mut context as *mut _ as LPARAM)
    };
    if succeeded == 0 && !context.limited {
        return Err(format!("Cannot enumerate monitors: {}", std::io::Error::last_os_error()));
    }
    if context.limited {
        context.warnings.push("Monitor list is limited to 16 entries".to_owned());
    }
    if context.monitors.is_empty() {
        return Err("No recordable monitor geometry was discovered".to_owned());
    }
    Ok(context)
}

pub(crate) fn monitor_by_id(id: &str) -> Result<MonitorInfo, String> {
    let _dpi = DpiGuard::enter()?;
    monitors()?.monitors.into_iter().find(|monitor| monitor.id == id)
        .ok_or_else(|| "Selected monitor is no longer available".to_owned())
}

fn read_window(handle: HWND) -> Result<WindowInfo, String> {
    if unsafe { IsWindow(handle) } == 0 || unsafe { IsWindowVisible(handle) } == 0 {
        return Err("Selected window is closed or no longer visible".to_owned());
    }
    if unsafe { IsIconic(handle) } != 0 {
        return Err("Selected window is minimized; recording must stop".to_owned());
    }
    let mut cloaked = 0_u32;
    let status = unsafe {
        DwmGetWindowAttribute(handle, DWMWA_CLOAKED as u32,
            &mut cloaked as *mut _ as *mut _, size_of::<u32>() as u32)
    };
    if status < 0 || cloaked != 0 {
        return Err("Selected window is cloaked or its visibility cannot be verified".to_owned());
    }
    let mut process_id = 0_u32;
    let thread_id = unsafe { GetWindowThreadProcessId(handle, &mut process_id) };
    if thread_id == 0 || process_id == 0 {
        return Err("Selected window process is no longer available".to_owned());
    }
    let mut bounds: RECT = unsafe { zeroed() };
    if unsafe { GetClientRect(handle, &mut bounds) } == 0 {
        return Err("Cannot read selected window dimensions".to_owned());
    }
    let mut origin = POINT { x: 0, y: 0 };
    if unsafe { ClientToScreen(handle, &mut origin) } == 0 {
        return Err("Cannot resolve selected window physical coordinates".to_owned());
    }
    let right = i64::from(origin.x) + i64::from(bounds.right) - i64::from(bounds.left);
    let bottom = i64::from(origin.y) + i64::from(bounds.bottom) - i64::from(bounds.top);
    let bounds = CaptureRect::new(
        origin.x, origin.y,
        i32::try_from(right).map_err(|_| "Window coordinates overflow")?,
        i32::try_from(bottom).map_err(|_| "Window coordinates overflow")?,
    )?;
    let mut title = [0_u16; 513];
    let title_length = unsafe { GetWindowTextW(handle, title.as_mut_ptr(), title.len() as i32) };
    let mut class_name = [0_u16; 257];
    let class_length = unsafe { GetClassNameW(handle, class_name.as_mut_ptr(), class_name.len() as i32) };
    if class_length <= 0 {
        return Err("Cannot identify the selected window class".to_owned());
    }
    let monitor = monitor_info(unsafe { MonitorFromWindow(handle, MONITOR_DEFAULTTONEAREST) })?;
    Ok(WindowInfo {
        handle: handle as usize,
        process_id,
        thread_id,
        class_name: text(&class_name[..class_length as usize]),
        title: if title_length > 0 { text(&title[..title_length as usize]) } else { String::new() },
        bounds,
        monitor_id: monitor.id,
        refresh_rate: monitor.refresh_rate,
    })
}

pub(crate) fn window_info(handle: usize) -> Result<WindowInfo, String> {
    let _dpi = DpiGuard::enter()?;
    read_window(handle as HWND)
}

struct WindowContext {
    windows: Vec<WindowInfo>,
    limited: bool,
}

unsafe extern "system" fn collect_window(handle: HWND, parameter: LPARAM) -> BOOL {
    let context = unsafe { &mut *(parameter as *mut WindowContext) };
    if context.windows.len() >= 128 {
        context.limited = true;
        return 0;
    }
    if handle == unsafe { GetDesktopWindow() } || handle == unsafe { GetShellWindow() } {
        return 1;
    }
    if let Ok(window) = read_window(handle) {
        if window.process_id != std::process::id() {
            context.windows.push(window);
        }
    }
    1
}

/// A bounded local screenshot, performed only on an explicit area-preview request.
pub(crate) fn preview(
    monitor: &MonitorInfo,
) -> Result<crate::capture::DesktopPreview, String> {
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush,
        GetDC, ReleaseDC, SelectObject, SetBrushOrgEx, SetStretchBltMode, StretchBlt,
        BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS,
        HALFTONE, HBITMAP, HGDIOBJ, SRCCOPY,
    };
    use crate::capture::{thumbnail_size, DesktopPreview};

    struct ScreenDc(HDC);
    impl Drop for ScreenDc {
        fn drop(&mut self) { unsafe { ReleaseDC(null_mut(), self.0); } }
    }
    struct MemoryDc(HDC);
    impl Drop for MemoryDc {
        fn drop(&mut self) { unsafe { DeleteDC(self.0); } }
    }
    struct Bitmap(HBITMAP);
    impl Drop for Bitmap {
        fn drop(&mut self) { unsafe { DeleteObject(self.0); } }
    }
    struct SelectedBitmap { dc: HDC, previous: HGDIOBJ }
    impl Drop for SelectedBitmap {
        fn drop(&mut self) { unsafe { SelectObject(self.dc, self.previous); } }
    }

    let _dpi = DpiGuard::enter()?;
    let current = monitor_by_id(&monitor.id)?;
    if current.bounds != monitor.bounds {
        return Err("Monitor layout changed; refresh capture targets before selecting an area".to_owned());
    }
    let [width, height] = thumbnail_size(current.bounds)?;
    let bytes = (width as usize).checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "Preview dimensions overflow".to_owned())?;
    let screen = ScreenDc(unsafe { GetDC(null_mut()) });
    if screen.0.is_null() {
        return Err(format!("Cannot read the selected monitor: {}", std::io::Error::last_os_error()));
    }
    let memory = MemoryDc(unsafe { CreateCompatibleDC(screen.0) });
    if memory.0.is_null() {
        return Err(format!("Cannot allocate preview context: {}", std::io::Error::last_os_error()));
    }
    let mut info: BITMAPINFO = unsafe { zeroed() };
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = width as i32;
    info.bmiHeader.biHeight = -(height as i32);
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    let mut bits: *mut std::ffi::c_void = null_mut();
    let bitmap = Bitmap(unsafe {
        CreateDIBSection(memory.0, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0)
    });
    if bitmap.0.is_null() || bits.is_null() {
        return Err(format!("Cannot allocate preview pixels: {}", std::io::Error::last_os_error()));
    }
    let previous = unsafe { SelectObject(memory.0, bitmap.0) };
    if previous.is_null() || previous as isize == -1 {
        return Err("Cannot select the preview bitmap".to_owned());
    }
    let _selected = SelectedBitmap { dc: memory.0, previous };
    if unsafe { SetStretchBltMode(memory.0, HALFTONE) } == 0 {
        return Err("Cannot establish preview scaling".to_owned());
    }
    unsafe { SetBrushOrgEx(memory.0, 0, 0, null_mut()); }
    let copied = unsafe {
        StretchBlt(memory.0, 0, 0, width as i32, height as i32, screen.0,
            current.bounds.x, current.bounds.y, current.bounds.width as i32,
            current.bounds.height as i32, SRCCOPY | CAPTUREBLT)
    };
    if copied == 0 || unsafe { GdiFlush() } == 0 {
        return Err(format!("Cannot prepare local monitor preview: {}", std::io::Error::last_os_error()));
    }
    // DIB memory is valid until Bitmap drops; copy after GDI completion.
    let mut rgba = unsafe { std::slice::from_raw_parts(bits as *const u8, bytes) }.to_vec();
    for pixel in rgba.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    Ok(DesktopPreview { monitor: current, width, height, rgba })
}

pub(crate) fn inventory() -> Result<CaptureInventory, String> {
    let _dpi = DpiGuard::enter()?;
    let monitors = monitors()?;
    let mut context = WindowContext { windows: Vec::new(), limited: false };
    let succeeded = unsafe { EnumWindows(Some(collect_window), &mut context as *mut _ as LPARAM) };
    let mut warnings = monitors.warnings;
    if context.limited {
        warnings.push("Window list is limited to 128 entries".to_owned());
    } else if succeeded == 0 {
        warnings.push(format!("Window enumeration failed: {}", std::io::Error::last_os_error()));
    }
    context.windows.sort_by(|left, right| left.title.cmp(&right.title).then(left.handle.cmp(&right.handle)));
    Ok(CaptureInventory { monitors: monitors.monitors, windows: context.windows, warnings })
}