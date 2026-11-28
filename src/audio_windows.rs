use windows::Win32::Media::Audio::{
    eCapture, eConsole, IMMDeviceEnumerator, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};

struct ComGuard;

impl Drop for ComGuard {
    fn drop(&mut self) { unsafe { CoUninitialize(); } }
}

/// Query the default capture endpoint, never the default render/playback device.
/// This reads endpoint metadata only and does not initialize an audio stream.
pub(crate) fn default_capture_endpoint() -> Result<String, String> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()
        .map_err(|error| format!("Cannot initialize default recording-device discovery: {error}"))?;
    let _com = ComGuard;
    let enumerator: IMMDeviceEnumerator = unsafe {
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)
    }.map_err(|error| format!("Cannot discover Windows recording endpoints: {error}"))?;
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eCapture, eConsole) }
        .map_err(|error| format!("Windows default recording device is unavailable: {error}"))?;
    let id = unsafe { device.GetId() }
        .map_err(|error| format!("Cannot read default recording-device identity: {error}"))?;
    if id.0.is_null() {
        return Err("Windows returned an empty default recording-device identity".to_owned());
    }
    let result = unsafe { id.to_string() };
    unsafe { CoTaskMemFree(Some(id.0 as *const std::ffi::c_void)); }
    result.map_err(|error| format!("Cannot decode default recording-device identity: {error}"))
}