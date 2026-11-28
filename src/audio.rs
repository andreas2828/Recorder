use std::ffi::OsString;
use std::process::Command;
use std::time::Duration;

use crate::ffmpeg::VerifiedFfmpeg;
use crate::process::{run_bounded, ProcessOutput};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub input_name: String,
}

impl AudioDevice {
    pub fn plan(&self) -> AudioPlan {
        AudioPlan::DirectShow {
            id: self.id.clone(), name: self.name.clone(), input_name: self.input_name.clone(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AudioPlan {
    NoSound,
    DirectShow { id: String, name: String, input_name: String },
}

impl AudioPlan {
    pub fn label(&self) -> &str {
        match self {
            Self::NoSound => "No sound",
            Self::DirectShow { name, .. } => name,
        }
    }

    /// Pass the literal device identity as one argument, without shell quoting.
    /// DirectShow retains quote/backslash characters and splits at ':'.
    /// Reject that separator instead of changing or injecting another source.
    pub fn ffmpeg_input(&self) -> Result<Option<OsString>, String> {
        match self {
            Self::NoSound => Ok(None),
            Self::DirectShow { input_name, .. } => {
                if input_name.is_empty() || input_name.len() > 4096
                    || input_name.chars().any(char::is_control)
                {
                    return Err("Selected audio device has an invalid bounded identity".to_owned());
                }
                if input_name.contains(':') {
                    return Err(
                        "Selected audio identity contains ':' and cannot be represented safely by FFmpeg DirectShow; choose another advertised input or No sound"
                            .to_owned(),
                    );
                }
                Ok(Some(format!("audio={input_name}").into()))
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct AudioReport {
    pub executable: VerifiedFfmpeg,
    pub devices: Vec<AudioDevice>,
    pub default_device_id: Option<String>,
    pub default_endpoint: Option<String>,
    pub default_error: Option<String>,
    pub warnings: Vec<String>,
}

impl AudioReport {
    pub fn default_plan(&self) -> Result<AudioPlan, String> {
        let id = self.default_device_id.as_deref().ok_or_else(|| {
            self.default_error.clone().unwrap_or_else(|| "Default recording device is unavailable".to_owned())
        })?;
        self.device_plan(id)
    }

    pub fn device_plan(&self, id: &str) -> Result<AudioPlan, String> {
        self.devices.iter().find(|device| device.id == id).map(AudioDevice::plan)
            .ok_or_else(|| "Selected audio input is no longer advertised by this FFmpeg".to_owned())
    }
}

struct RawDevice {
    name: String,
    alternative: Option<String>,
}

fn quoted_value(line: &str) -> Option<String> {
    let start = line.find('"')? + 1;
    let end = line.rfind('"')?;
    (end >= start).then(|| line[start..end].to_owned())
}

fn log_body(line: &str) -> &str {
    if line.starts_with('[') {
        if let Some((_, body)) = line.split_once(']') { return body.trim(); }
    }
    line.trim()
}

fn parse_devices(listing: &str) -> Result<(Vec<AudioDevice>, Vec<String>), String> {
    let recognized = listing.contains("(audio)") || listing.contains("DirectShow audio devices")
        || listing.contains("Could not enumerate audio");
    if !recognized {
        return Err("FFmpeg did not return a recognizable DirectShow audio-input inventory".to_owned());
    }
    let mut raw: Vec<RawDevice> = Vec::new();
    let mut audio_section = false;
    let mut current: Option<usize> = None;
    for line in listing.lines() {
        let body = log_body(line);
        if body.contains("DirectShow audio devices") {
            audio_section = true;
            current = None;
            continue;
        }
        if body.contains("DirectShow video devices") {
            audio_section = false;
            current = None;
            continue;
        }
        if body.contains("Alternative name") {
            if let Some(index) = current {
                raw[index].alternative = quoted_value(body);
            }
            continue;
        }
        if body.ends_with("(video)") {
            current = None;
            continue;
        }
        if body.starts_with('"') && (body.ends_with("(audio)") || audio_section) {
            if raw.len() >= 64 {
                return Err("DirectShow audio inventory exceeds the 64-input safety limit".to_owned());
            }
            if let Some(name) = quoted_value(body) {
                raw.push(RawDevice { name, alternative: None });
                current = Some(raw.len() - 1);
            }
        }
    }
    let mut devices = Vec::new();
    let mut warnings = Vec::new();
    for item in &raw {
        let alternative = item.alternative.as_deref().filter(|value| !value.is_empty());
        let input_name = alternative.unwrap_or(&item.name);
        // Friendly-name fallback must be unique across all advertised names.
        let ambiguous = if alternative.is_none() {
            raw.iter().filter(|other| other.name == item.name).count() != 1
        } else {
            raw.iter().filter(|other| {
                other.alternative.as_deref().filter(|value| !value.is_empty()) == alternative
            }).count() != 1
        };
        if input_name.is_empty() || input_name.len() > 4096
            || input_name.chars().any(char::is_control) || ambiguous
        {
            if warnings.len() < 8 {
                warnings.push("An ambiguous or invalid audio input was omitted; no substitute was chosen".to_owned());
            }
            continue;
        }
        let id = format!("{}:{input_name}", if alternative.is_some() { "alt" } else { "name" });
        if devices.iter().any(|device: &AudioDevice| device.id == id) { continue; }
        devices.push(AudioDevice {
            id, name: item.name.chars().take(512).collect(), input_name: input_name.to_owned(),
        });
    }
    Ok((devices, warnings))
}

fn endpoint_guid(endpoint: &str) -> Option<String> {
    let suffix = &endpoint[endpoint.rfind('{')?..];
    let inside = suffix.strip_prefix('{')?.strip_suffix('}')?;
    if inside.len() != 36 || !inside.bytes().enumerate().all(|(index, byte)| {
        if [8, 13, 18, 23].contains(&index) { byte == b'-' } else { byte.is_ascii_hexdigit() }
    }) {
        return None;
    }
    Some(suffix.to_ascii_uppercase())
}

fn discover_with(
    executable: &VerifiedFfmpeg,
    run: impl FnOnce(Command) -> Result<ProcessOutput, String>,
    default_endpoint: impl FnOnce() -> Result<String, String>,
) -> Result<AudioReport, String> {
    if !executable.path.is_absolute() {
        return Err("Audio discovery requires a verified absolute FFmpeg path".to_owned());
    }
    let mut command = Command::new(&executable.path);
    command.args(["-hide_banner", "-list_devices", "true", "-f", "dshow", "-i", "dummy"]);
    let output = run(command)?;
    // Listing intentionally ends with an invalid dummy input and may exit nonzero.
    if output.stderr.truncated || output.stdout.truncated {
        return Err("Audio device listing exceeded bounded capture; identities remain unverified".to_owned());
    }
    let listing = format!("{}\n{}", output.stderr.text, output.stdout.text);
    let (devices, warnings) = parse_devices(&listing)?;
    let mut report = AudioReport {
        executable: executable.clone(), devices, warnings,
        default_device_id: None, default_endpoint: None, default_error: None,
    };
    match default_endpoint() {
        Ok(endpoint) => {
            if let Some(guid) = endpoint_guid(&endpoint) {
                let matches: Vec<_> = report.devices.iter().filter(|device| {
                    device.id.starts_with("alt:") && device.input_name.to_ascii_uppercase().contains(&guid)
                }).collect();
                if matches.len() == 1 {
                    report.default_device_id = Some(matches[0].id.clone());
                } else {
                    report.default_error = Some(
                        "Windows default recording endpoint could not be uniquely mapped; choose a listed input or No sound".to_owned(),
                    );
                }
            } else {
                report.default_error = Some("Windows default recording endpoint identity is unrecognized".to_owned());
            }
            report.default_endpoint = Some(endpoint);
        }
        Err(error) => report.default_error = Some(error.chars().take(2048).collect()),
    }
    Ok(report)
}

pub fn discover_audio(executable: &VerifiedFfmpeg) -> Result<AudioReport, String> {
    discover_with(executable, |command| {
        run_bounded(command, Duration::from_secs(8)).map_err(|error| error.to_string())
    }, || {
        #[cfg(windows)]
        { crate::audio_windows::default_capture_endpoint() }
        #[cfg(not(windows))]
        { Err("Windows default recording endpoints are unavailable on this platform".to_owned()) }
    })
}

#[cfg(test)]
#[path = "audio_tests.rs"]
mod tests;