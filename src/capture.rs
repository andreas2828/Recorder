use std::ffi::OsString;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CaptureRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl CaptureRect {
    pub fn new(left: i32, top: i32, right: i32, bottom: i32) -> Result<Self, String> {
        let width = i64::from(right) - i64::from(left);
        let height = i64::from(bottom) - i64::from(top);
        if !(2..=16_384).contains(&width) || !(2..=16_384).contains(&height)
            || width * height > 128_000_000
        {
            return Err("Capture region must be at least 2x2, at most 16384 pixels per side, and at most 128 million pixels".to_owned());
        }
        Ok(Self { x: left, y: top, width: width as u32, height: height as u32 })
    }

    pub fn validate(self) -> Result<Self, String> {
        let right = i32::try_from(i64::from(self.x) + i64::from(self.width))
            .map_err(|_| "Capture coordinates overflow".to_owned())?;
        let bottom = i32::try_from(i64::from(self.y) + i64::from(self.height))
            .map_err(|_| "Capture coordinates overflow".to_owned())?;
        Self::new(self.x, self.y, right, bottom)
    }

    pub fn contains(self, region: Self) -> bool {
        region.x >= self.x && region.y >= self.y
            && i64::from(region.x) + i64::from(region.width) <= i64::from(self.x) + i64::from(self.width)
            && i64::from(region.y) + i64::from(region.height) <= i64::from(self.y) + i64::from(self.height)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MonitorInfo {
    pub id: String,
    pub bounds: CaptureRect,
    pub refresh_rate: Option<u32>,
    pub primary: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WindowInfo {
    pub handle: usize,
    pub process_id: u32,
    pub thread_id: u32,
    pub class_name: String,
    pub title: String,
    pub bounds: CaptureRect,
    pub monitor_id: String,
    pub refresh_rate: Option<u32>,
}

pub const WINDOW_RESIZED_STOP_REASON: &str =
    "Selected window was resized; stop and select the target again";

impl WindowInfo {
    pub fn validate_current(&self, current: &Self, lock_monitor_rate: bool) -> Result<(), String> {
        if self.handle != current.handle || self.process_id != current.process_id
            || self.thread_id != current.thread_id || self.class_name != current.class_name
        {
            return Err("Selected window identity changed; recording must stop".to_owned());
        }
        if self.bounds.width != current.bounds.width || self.bounds.height != current.bounds.height {
            return Err(WINDOW_RESIZED_STOP_REASON.to_owned());
        }
        if lock_monitor_rate && (self.monitor_id != current.monitor_id || self.refresh_rate != current.refresh_rate) {
            return Err("Selected window monitor or refresh rate changed during automatic-FPS recording".to_owned());
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub enum CaptureTarget {
    Screen { monitor: MonitorInfo, region: CaptureRect },
    Window(WindowInfo),
}

impl CaptureTarget {
    pub fn bounds(&self) -> CaptureRect {
        match self {
            Self::Screen { region, .. } => *region,
            Self::Window(window) => window.bounds,
        }
    }

    pub fn refresh_rate(&self) -> Option<u32> {
        match self {
            Self::Screen { monitor, .. } => monitor.refresh_rate,
            Self::Window(window) => window.refresh_rate,
        }
    }

    pub fn window_name(&self) -> Option<&str> {
        match self {
            Self::Window(window) if !window.title.trim().is_empty() => Some(&window.title),
            _ => None,
        }
    }

    pub fn gdigrab_arguments(&self, fps: u32, show_mouse: bool) -> Result<Vec<OsString>, String> {
        self.bounds().validate()?;
        if !(1..=1000).contains(&fps) {
            return Err("Recording frame rate must be between 1 and 1000 FPS".to_owned());
        }
        let mut arguments: Vec<OsString> = ["-f", "gdigrab", "-framerate"]
            .into_iter().map(OsString::from).collect();
        arguments.push(fps.to_string().into());
        arguments.extend(["-draw_mouse", if show_mouse { "1" } else { "0" }]
            .into_iter().map(OsString::from));
        match self {
            Self::Screen { monitor, region } => {
                if !monitor.bounds.contains(*region) {
                    return Err("Selected recording area is outside its monitor".to_owned());
                }
                arguments.extend(["-offset_x".into(), region.x.to_string().into(),
                    "-offset_y".into(), region.y.to_string().into(), "-video_size".into(),
                    format!("{}x{}", region.width, region.height).into(),
                    "-i".into(), "desktop".into()]);
            }
            Self::Window(window) => {
                if window.handle == 0 {
                    return Err("Selected window handle is invalid".to_owned());
                }
                arguments.extend(["-i".into(), format!("hwnd=0x{:x}", window.handle).into()]);
            }
        }
        Ok(arguments)
    }

    pub fn validate_live(&self, lock_monitor_rate: bool) -> Result<(), String> {
        #[cfg(windows)]
        {
            match self {
                Self::Screen { monitor, region } => {
                    let current = crate::capture_windows::monitor_by_id(&monitor.id)?;
                    if current.bounds != monitor.bounds || !current.bounds.contains(*region) {
                        return Err("Selected monitor layout changed; recording must stop".to_owned());
                    }
                    if lock_monitor_rate && current.refresh_rate != monitor.refresh_rate {
                        return Err("Selected monitor refresh rate changed; recording must stop".to_owned());
                    }
                    Ok(())
                }
                Self::Window(window) => {
                    let current = crate::capture_windows::window_info(window.handle)?;
                    window.validate_current(&current, lock_monitor_rate)
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = lock_monitor_rate;
            Err("Native capture is supported only on Windows".to_owned())
        }
    }
}

/// Coordinates are normalized against the displayed preview image, not window
/// coordinates or assumed DPI. Physical monitor offsets may be negative.
pub fn preview_selection(
    monitor: CaptureRect,
    start: [f64; 2],
    end: [f64; 2],
) -> Result<CaptureRect, String> {
    monitor.validate()?;
    if !start.iter().chain(end.iter()).all(|value| value.is_finite()) {
        return Err("Area selection coordinates must be finite".to_owned());
    }
    let left = start[0].min(end[0]).clamp(0.0, 1.0);
    let right = start[0].max(end[0]).clamp(0.0, 1.0);
    let top = start[1].min(end[1]).clamp(0.0, 1.0);
    let bottom = start[1].max(end[1]).clamp(0.0, 1.0);
    let x1 = i64::from(monitor.x) + (left * f64::from(monitor.width)).floor() as i64;
    let x2 = i64::from(monitor.x) + (right * f64::from(monitor.width)).ceil() as i64;
    let y1 = i64::from(monitor.y) + (top * f64::from(monitor.height)).floor() as i64;
    let y2 = i64::from(monitor.y) + (bottom * f64::from(monitor.height)).ceil() as i64;
    let convert = |value| i32::try_from(value).map_err(|_| "Capture coordinates overflow".to_owned());
    CaptureRect::new(convert(x1)?, convert(y1)?, convert(x2)?, convert(y2)?)
}

pub struct DesktopPreview {
    pub monitor: MonitorInfo,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub fn thumbnail_size(bounds: CaptureRect) -> Result<[u32; 2], String> {
    bounds.validate()?;
    let scale = (960.0 / f64::from(bounds.width))
        .min(600.0 / f64::from(bounds.height)).min(1.0);
    Ok([
        (f64::from(bounds.width) * scale).floor().max(1.0) as u32,
        (f64::from(bounds.height) * scale).floor().max(1.0) as u32,
    ])
}

#[derive(Default)]
pub struct PreviewService {
    pending: Option < Receiver < Result < DesktopPreview, String > > >,
}

impl PreviewService {
    pub fn is_busy(&self) -> bool { self.pending.is_some() }

    /// Call only after the user explicitly requests Set record area.
    /// Pixels remain local and are not written to a file.
    pub fn request(&mut self, monitor: MonitorInfo) -> Result<(), String> {
        if self.is_busy() {
            return Err("An area-selection preview is already being prepared".to_owned());
        }
        let (sender, receiver) = mpsc::sync_channel(1);
        thread::Builder::new().name("record-area-preview".to_owned()).spawn(move || {
            #[cfg(windows)]
            let result = std::panic::catch_unwind(|| crate::capture_windows::preview(&monitor))
                .unwrap_or_else(|_| Err("Local preview preparation stopped unexpectedly".to_owned()));
            #[cfg(not(windows))]
            let result = {
                let _ = monitor;
                Err("Monitor previews are supported only on Windows".to_owned())
            };
            let _ = sender.send(result);
        }).map_err(|error| format!("Cannot prepare local area preview: {error}"))?;
        self.pending = Some(receiver);
        Ok(())
    }

    pub fn poll(&mut self) -> Option<Result<DesktopPreview, String>> {
        let receiver = self.pending.as_ref()?;
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("Local preview worker disconnected".to_owned()),
        };
        self.pending = None;
        Some(result)
    }
}

#[derive(Clone, Debug, Default)]
pub struct CaptureInventory {
    pub monitors: Vec<MonitorInfo>,
    pub windows: Vec<WindowInfo>,
    pub warnings: Vec<String>,
}

pub fn inventory() -> Result<CaptureInventory, String> {
    #[cfg(windows)]
    { crate::capture_windows::inventory() }
    #[cfg(not(windows))]
    { Err("Capture target discovery is supported only on Windows".to_owned()) }
}

#[derive(Default)]
pub struct CaptureService {
    pending: Option < Receiver < Result < CaptureInventory, String > > >,
    inventory: Option < CaptureInventory >,
    error: Option < String >,
}

impl CaptureService {
    pub fn is_busy(&self) -> bool { self.pending.is_some() }
    pub fn inventory(&self) -> Option<&CaptureInventory> { self.inventory.as_ref() }
    pub fn error(&self) -> Option<&str> { self.error.as_deref() }

    #[cfg(test)]
    pub(crate) fn with_inventory(inventory: CaptureInventory) -> Self {
        Self { pending: None, inventory: Some(inventory), error: None }
    }

    pub fn refresh(&mut self) -> Result<(), String> {
        if self.is_busy() { return Ok(()); }
        let (sender, receiver) = mpsc::sync_channel(1);
        thread::Builder::new().name("capture-targets".to_owned()).spawn(move || {
            let result = std::panic::catch_unwind(inventory)
                .unwrap_or_else(|_| Err("Capture target discovery stopped unexpectedly".to_owned()));
            let _ = sender.send(result);
        }).map_err(|error| format!("Cannot start target discovery: {error}"))?;
        self.pending = Some(receiver);
        self.error = None;
        Ok(())
    }

    pub fn poll(&mut self) {
        let Some(receiver) = &self.pending else { return };
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("Capture target discovery disconnected".to_owned()),
        };
        self.pending = None;
        match result {
            Ok(inventory) => { self.inventory = Some(inventory); self.error = None; }
            Err(error) => self.error = Some(error.chars().take(2048).collect()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor() -> MonitorInfo {
        MonitorInfo {
            id: "left monitor".to_owned(),
            bounds: CaptureRect::new(-1920, 0, 0, 1080).unwrap(),
            refresh_rate: Some(144),
            primary: false,
        }
    }

    fn window() -> WindowInfo {
        WindowInfo {
            handle: 0x1234, process_id: 42, thread_id: 24, class_name: "fixture".to_owned(),
            title: "Selected window".to_owned(),
            bounds: CaptureRect::new(-1800, 50, -1000, 650).unwrap(),
            monitor_id: "left monitor".to_owned(), refresh_rate: Some(144),
        }
    }

    #[test]
    fn preview_drag_maps_to_physical_pixels_on_negative_origin_monitors() {
        let bounds = monitor().bounds;
        let expected = CaptureRect::new(-1440, 270, -480, 810).unwrap();
        assert_eq!(preview_selection(bounds, [0.25, 0.25], [0.75, 0.75]).unwrap(), expected);
        assert_eq!(preview_selection(bounds, [0.75, 0.75], [0.25, 0.25]).unwrap(), expected);
        assert_eq!(preview_selection(bounds, [-1.0, -1.0], [2.0, 2.0]).unwrap(), bounds);
    }

    #[test]
    fn tiny_nonfinite_and_unreasonably_large_regions_are_rejected() {
        assert!(preview_selection(monitor().bounds, [0.5, 0.5], [0.5, 0.5]).is_err());
        assert!(preview_selection(monitor().bounds, [f64::NAN, 0.0], [1.0, 1.0]).is_err());
        assert!(CaptureRect::new(0, 0, 20_000, 100).is_err());
        assert!(CaptureRect::new(i32::MIN, 0, i32::MAX, 100).is_err());
    }

    #[test]
    fn preview_sizes_are_bounded_preserve_orientation_and_do_not_upscale() {
        assert_eq!(thumbnail_size(CaptureRect::new(0, 0, 3840, 2160).unwrap()).unwrap(), [960, 540]);
        assert_eq!(thumbnail_size(CaptureRect::new(0, 0, 1080, 1920).unwrap()).unwrap(), [337, 600]);
        assert_eq!(thumbnail_size(CaptureRect::new(0, 0, 160, 120).unwrap()).unwrap(), [160, 120]);
        let invalid = CaptureRect { x: 0, y: 0, width: 0, height: 0 };
        assert!(thumbnail_size(invalid).is_err());
        assert!(!PreviewService::default().is_busy());
    }

    #[test]
    fn screen_arguments_preserve_negative_offsets_frame_rate_and_pointer_policy() {
        let monitor = monitor();
        let target = CaptureTarget::Screen { region: monitor.bounds, monitor };
        let args = target.gdigrab_arguments(144, false).unwrap();
        assert!(args.windows(2).any(|pair| pair == ["-offset_x", "-1920"]));
        assert!(args.windows(2).any(|pair| pair == ["-framerate", "144"]));
        assert!(args.windows(2).any(|pair| pair == ["-draw_mouse", "0"]));
        assert_eq!(args.last().unwrap(), "desktop");
    }

    #[test]
    fn selected_window_arguments_use_a_handle_not_title_matching_or_desktop_fallback() {
        let target = CaptureTarget::Window(window());
        let args = target.gdigrab_arguments(60, true).unwrap();
        assert_eq!(args.last().unwrap(), "hwnd=0x1234");
        assert!(!args.iter().any(|arg| arg == "desktop" || arg.to_string_lossy().starts_with("title=")));
    }

    #[test]
    fn moving_a_window_is_allowed_but_resize_identity_or_auto_rate_changes_stop_it() {
        let selected = window();
        let mut current = selected.clone();
        current.bounds.x += 100;
        current.title = "Renamed while recording".to_owned();
        assert!(selected.validate_current(&current, true).is_ok());
        current.bounds.width += 2;
        assert!(selected.validate_current(&current, false).is_err());
        current = selected.clone();
        current.process_id += 1;
        assert!(selected.validate_current(&current, false).is_err());
        current = selected.clone();
        current.refresh_rate = Some(60);
        assert!(selected.validate_current(&current, true).is_err());
        assert!(selected.validate_current(&current, false).is_ok());
    }
}