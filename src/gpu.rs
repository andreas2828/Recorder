use std::ffi::OsString;
use std::process::Command;

use crate::ffmpeg::VerifiedFfmpeg;
use crate::media::ProgressSnapshot;
use crate::process::ProcessOutput;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GpuBrand {
    Nvidia,
    Amd,
    Intel,
}

impl GpuBrand {
    pub const ALL: [Self; 3] = [Self::Nvidia, Self::Amd, Self::Intel];

    pub fn label(self) -> &'static str {
        match self {
            Self::Nvidia => "NVIDIA",
            Self::Amd => "AMD",
            Self::Intel => "Intel",
        }
    }

    pub fn encoder(self) -> &'static str {
        match self {
            Self::Nvidia => "h264_nvenc",
            Self::Amd => "h264_amf",
            Self::Intel => "h264_qsv",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct AdapterInventory {
    pub vendors: Vec<GpuBrand>,
    pub adapter_count: usize,
    pub uncertain: bool,
}

fn brand_from_identifier(identifier: &str, name: &str) -> Option<GpuBrand> {
    let identifier = identifier.to_ascii_uppercase();
    if identifier.contains("VEN_10DE") { return Some(GpuBrand::Nvidia); }
    if identifier.contains("VEN_1002") { return Some(GpuBrand::Amd); }
    if identifier.contains("VEN_8086") { return Some(GpuBrand::Intel); }
    let name = name.to_ascii_uppercase();
    if name.contains("NVIDIA") {
        Some(GpuBrand::Nvidia)
    } else if name.contains("AMD") || name.contains("ATI ") {
        Some(GpuBrand::Amd)
    } else if name.contains("INTEL") {
        Some(GpuBrand::Intel)
    } else {
        None
    }
}

#[cfg(windows)]
pub fn adapter_inventory() -> AdapterInventory {
    use std::mem::{size_of, zeroed};
    use std::ptr::null;
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayDevicesW, DISPLAY_DEVICEW, DISPLAY_DEVICE_MIRRORING_DRIVER,
    };

    fn text(wide: &[u16]) -> String {
        let end = wide.iter().position(|unit| *unit == 0).unwrap_or(wide.len());
        String::from_utf16_lossy(&wide[..end])
    }

    let mut inventory = AdapterInventory::default();
    for index in 0..128 {
        let mut device: DISPLAY_DEVICEW = unsafe { zeroed() };
        device.cb = size_of::<DISPLAY_DEVICEW>() as u32;
        if unsafe { EnumDisplayDevicesW(null(), index, &mut device, 0) } == 0 {
            if inventory.adapter_count == 0 { inventory.uncertain = true; }
            return inventory;
        }
        if device.StateFlags & DISPLAY_DEVICE_MIRRORING_DRIVER != 0 { continue; }
        inventory.adapter_count += 1;
        match brand_from_identifier(&text(&device.DeviceID), &text(&device.DeviceString)) {
            Some(brand) => {
                if !inventory.vendors.contains(&brand) { inventory.vendors.push(brand); }
            }
            None => inventory.uncertain = true,
        }
    }
    inventory.uncertain = true;
    inventory
}

#[cfg(not(windows))]
pub fn adapter_inventory() -> AdapterInventory {
    let mut inventory = AdapterInventory::default();
    inventory.uncertain = true;
    inventory
}

#[derive(Clone, Debug)]
pub enum ProbeResult {
    NotIncluded,
    Usable,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct EncoderProbe {
    pub brand: GpuBrand,
    pub result: ProbeResult,
}

#[derive(Clone, Debug)]
pub struct GpuReport {
    pub executable: VerifiedFfmpeg,
    pub inventory: AdapterInventory,
    pub encoders: Vec<EncoderProbe>,
}

impl GpuReport {
    pub fn usable(&self, brand: GpuBrand) -> bool {
        self.encoders.iter().any(|probe| {
            probe.brand == brand && matches!(probe.result, ProbeResult::Usable)
        })
    }
}

fn encoder_in_listing(listing: &str, encoder: &str) -> bool {
    listing.lines().any(|line| {
        let mut fields = line.split_whitespace();
        let flags = fields.next().unwrap_or_default();
        flags.starts_with('V') && fields.next() == Some(encoder)
    })
}

fn bounded_reason(reason: impl AsRef<str>) -> String {
    reason.as_ref().chars().take(2048).collect()
}

fn evaluate_probe(output: Result<ProcessOutput, String>) -> ProbeResult {
    let output = match output {
        Ok(output) => output,
        Err(error) => return ProbeResult::Failed(bounded_reason(error)),
    };
    if !output.status.success() {
        return ProbeResult::Failed(bounded_reason(format!(
            "Encoder test failed ({}): {}", output.status, output.stderr.text,
        )));
    }
    if output.stdout.truncated {
        return ProbeResult::Failed("Encoder progress exceeded its bounded capture".to_owned());
    }
    let mut progress = ProgressSnapshot::default();
    for line in output.stdout.text.lines() { progress.apply_line(line); }
    if !progress.stream_finished || progress.frame.unwrap_or(0) < 1 {
        return ProbeResult::Failed(
            "Encoder exited without evidence of an encoded frame and final progress".to_owned(),
        );
    }
    ProbeResult::Usable
}

pub(crate) fn probe_with_arguments(
    executable: &VerifiedFfmpeg,
    inventory: AdapterInventory,
    mut run: impl FnMut(Command) -> Result<ProcessOutput, String>,
    arguments: impl Fn(GpuBrand) -> Vec<OsString>,
) -> Result<GpuReport, String> {
    if !executable.path.is_absolute() {
        return Err("GPU probing requires a verified absolute FFmpeg path".to_owned());
    }
    let mut command = Command::new(&executable.path);
    command.args(["-hide_banner", "-encoders"]);
    let listing = run(command)?;
    if !listing.status.success() {
        return Err(bounded_reason(format!("Cannot list FFmpeg encoders: {}", listing.stderr.text)));
    }
    if listing.stdout.truncated {
        return Err("FFmpeg encoder list exceeded its bounded capture; availability is unverified".to_owned());
    }
    let mut encoders = Vec::new();
    for brand in GpuBrand::ALL {
        let arguments = arguments(brand);
        let encoder = arguments.windows(2).find(|pair| pair[0] == "-c:v")
            .and_then(|pair| pair[1].to_str());
        let result = match encoder {
            Some(encoder) if encoder_in_listing(&listing.stdout.text, encoder) => {
                evaluate_probe(run(executable.recording_command(&arguments)))
            }
            Some(_) => ProbeResult::NotIncluded,
            None => ProbeResult::Failed("GPU probe has no explicit encoder".to_owned()),
        };
        encoders.push(EncoderProbe { brand, result });
    }
    Ok(GpuReport { executable: executable.clone(), inventory, encoders })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::CapturedOutput;
    use std::path::PathBuf;
    use std::process::ExitStatus;

    fn output(text: &str, success: bool) -> ProcessOutput {
        #[cfg(windows)]
        use std::os::windows::process::ExitStatusExt;
        #[cfg(not(windows))]
        use std::os::unix::process::ExitStatusExt;
        let status = ExitStatus::from_raw(if success { 0 } else { 1 });
        let stdout = CapturedOutput { text: text.to_owned(), truncated: false };
        let stderr = CapturedOutput { text: String::new(), truncated: false };
        ProcessOutput { status, stdout, stderr }
    }

    fn verified() -> VerifiedFfmpeg {
        let path = std::env::current_exe().unwrap();
        let version = "controlled recording probe".to_owned();
        let video_sync = crate::ffmpeg_compat::VideoSyncMode::FpsMode;
        VerifiedFfmpeg { path, version, video_sync }
    }

    #[test]
    fn adapter_identifiers_have_priority_over_friendly_names() {
        assert_eq!(brand_from_identifier("PCI\\VEN_10DE", "Intel"), Some(GpuBrand::Nvidia));
        assert_eq!(brand_from_identifier("PCI\\VEN_1002", "NVIDIA"), Some(GpuBrand::Amd));
        assert_eq!(brand_from_identifier("PCI\\VEN_8086", "AMD"), Some(GpuBrand::Intel));
        assert_eq!(brand_from_identifier("", "NVIDIA display"), Some(GpuBrand::Nvidia));
        assert_eq!(brand_from_identifier("", "Unknown"), None);
    }

    #[test]
    fn encoder_listing_requires_an_exact_video_encoder_token() {
        let listing = " V..... h264_nvenc description\n V..... h264_qsv_extra description\n A..... h264_amf description";
        assert!(encoder_in_listing(listing, "h264_nvenc"));
        assert!(!encoder_in_listing(listing, "h264_qsv"));
        assert!(!encoder_in_listing(listing, "h264_amf"));
    }

    #[test]
    fn usable_probe_requires_success_encoded_frames_final_progress_and_complete_capture() {
        assert!(matches!(evaluate_probe(Ok(output("frame=3\nprogress=end\n", true))), ProbeResult::Usable));
        for (text, success) in [
            ("frame=0\nprogress=end\n", true),
            ("frame=3\nprogress=continue\n", true),
            ("frame=3\nprogress=end\n", false),
        ] {
            assert!(matches!(evaluate_probe(Ok(output(text, success))), ProbeResult::Failed(_)));
        }
        let mut truncated = output("frame=3\nprogress=end\n", true);
        truncated.stdout.truncated = true;
        assert!(matches!(evaluate_probe(Ok(truncated)), ProbeResult::Failed(_)));
    }

    #[test]
    fn actual_recording_arguments_are_probed_once_per_advertised_vendor_in_priority_order() {
        let executable = verified();
        let mut calls = Vec::new();
        let report = probe_with_arguments(&executable, AdapterInventory::default(), |command| {
            let arguments: Vec<_> = command.get_args().map(OsString::from).collect();
            calls.push(arguments.clone());
            if calls.len() == 1 {
                Ok(output(" V..... h264_nvenc NVIDIA\n V..... h264_amf AMD\n V..... h264_qsv Intel\n", true))
            } else {
                assert_eq!(arguments, crate::recording_gpu::probe_arguments(GpuBrand::ALL[calls.len() - 2], 60));
                Ok(output("frame=3\nprogress=end\n", true))
            }
        }, |brand| crate::recording_gpu::probe_arguments(brand, 60)).unwrap();
        assert_eq!(calls.len(), 4);
        for brand in GpuBrand::ALL { assert!(report.usable(brand)); }
        assert_eq!(report.executable, executable);
    }

    #[test]
    fn relative_paths_and_truncated_listings_never_authorize_recording_hardware() {
        let mut executable = verified();
        executable.path = PathBuf::from("relative.exe");
        assert!(probe_with_arguments(&executable, AdapterInventory::default(),
            |_| panic!("Relative executable must not run"),
            |brand| crate::recording_gpu::probe_arguments(brand, 60)).is_err());
        let executable = verified();
        assert!(probe_with_arguments(&executable, AdapterInventory::default(), |_| {
            let mut listing = output(" V..... h264_nvenc", true);
            listing.stdout.truncated = true;
            Ok(listing)
        }, |brand| crate::recording_gpu::probe_arguments(brand, 60)).is_err());
        let report = probe_with_arguments(&executable, AdapterInventory::default(),
            |_| Ok(output("", true)),
            |brand| crate::recording_gpu::probe_arguments(brand, 60)).unwrap();
        for brand in GpuBrand::ALL {
            assert!(matches!(report.encoders.iter().find(|probe| probe.brand == brand).unwrap().result,
                ProbeResult::NotIncluded));
        }
    }
}