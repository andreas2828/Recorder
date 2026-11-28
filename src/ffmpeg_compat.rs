use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::process::run_bounded;

const CAPABILITY_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VideoSyncMode {
    FpsMode,
    Vsync,
}

impl VideoSyncMode {
    pub fn arguments(self) -> (&'static str, &'static str) {
        match self {
            Self::FpsMode => ("-fps_mode", "passthrough"),
            Self::Vsync => ("-vsync", "0"),
        }
    }

    /// Change only an existing passthrough timing pair.
    /// Encoder, filter, audio, frame-rate, and output settings remain unchanged.
    pub fn apply_to(self, arguments: &mut [OsString]) {
        for index in 0..arguments.len().saturating_sub(1) {
            let passthrough = (arguments[index] == "-fps_mode"
                && arguments[index + 1] == "passthrough")
                || (arguments[index] == "-vsync" && arguments[index + 1] == "0");
            if passthrough {
                let (option, value) = self.arguments();
                arguments[index] = OsString::from(option);
                arguments[index + 1] = OsString::from(value);
            }
        }
    }
}

fn advertised(text: &str, option: &str) -> bool {
    text.lines().any(|line| {
        line.split_whitespace().next().is_some_and(|token| {
            token.split(|character| character == '[' || character == ':')
                .next() == Some(option)
        })
    })
}

fn parse_video_sync(success: bool, stdout: &str, stderr: &str) -> Result<VideoSyncMode, String> {
    if !success {
        let detail: String = stderr.chars().take(1024).collect();
        return Err(format!("FFmpeg timestamp capability query failed: {detail}"));
    }
    let supports = |option| advertised(stdout, option) || advertised(stderr, option);
    if supports("-fps_mode") {
        Ok(VideoSyncMode::FpsMode)
    } else if supports("-vsync") {
        Ok(VideoSyncMode::Vsync)
    } else {
        Err("FFmpeg help advertises neither fps_mode nor vsync; timestamp support is unverified".to_owned())
    }
}

/// Query the selected executable's CLI options, not its version/date string.
/// The caller runs this on the existing FFmpeg validation worker.
pub fn detect_video_sync(path: &Path) -> Result<VideoSyncMode, String> {
    if !path.is_absolute() {
        return Err("Timestamp capability detection requires an absolute FFmpeg path".to_owned());
    }
    let mut command = Command::new(path);
    command.args(["-hide_banner", "-nostdin", "-h", "long"]);
    let output = run_bounded(command, CAPABILITY_TIMEOUT)
        .map_err(|error| format!("FFmpeg timestamp capability check (60-second limit): {error}"))?;
    if output.stdout.truncated || output.stderr.truncated {
        return Err("FFmpeg option help exceeded bounded capture; timestamp support is unverified".to_owned());
    }
    parse_video_sync(output.status.success(), &output.stdout.text, &output.stderr.text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(values: &[&str]) -> Vec<OsString> {
        values.iter().map(OsString::from).collect()
    }

    #[test]
    fn modern_option_is_preferred_when_both_are_advertised() {
        let help = "Advanced options:\n  -vsync method legacy timing\n  -fps_mode mode output timing\n";
        assert_eq!(parse_video_sync(true, help, "").unwrap(), VideoSyncMode::FpsMode);
    }

    #[test]
    fn legacy_option_is_selected_from_advertised_support() {
        assert_eq!(
            parse_video_sync(true, "  -vsync method video sync method\n", "").unwrap(),
            VideoSyncMode::Vsync,
        );
    }

    #[test]
    fn stream_specifier_suffix_and_stderr_help_are_supported() {
        assert_eq!(
            parse_video_sync(true, "", " -fps_mode[:stream_specifier] mode\n").unwrap(),
            VideoSyncMode::FpsMode,
        );
    }

    #[test]
    fn similar_names_and_version_dates_do_not_authorize_options() {
        assert!(parse_video_sync(true,
            "ffmpeg version 2026\n -fps_mode_extra something\n -vsync_extra something\n", ""
        ).is_err());
        assert_eq!(
            parse_video_sync(true, "-fps_mode_extra something\n-vsync method\n", "").unwrap(),
            VideoSyncMode::Vsync,
        );
    }

    #[test]
    fn unsuccessful_or_empty_help_is_not_capability_proof() {
        assert!(parse_video_sync(false, "-fps_mode mode\n", "fixture failure").is_err());
        assert!(parse_video_sync(true, "", "").is_err());
    }

    #[test]
    fn legacy_normalization_changes_only_passthrough_timing() {
        let mut actual = arguments(&[
            "-c:v", "h264_nvenc", "-fps_mode", "passthrough",
            "-qp", "28", "-vf", "format=nv12", "-r", "120", "output.mp4",
        ]);
        VideoSyncMode::Vsync.apply_to(&mut actual);
        assert_eq!(actual, arguments(&[
            "-c:v", "h264_nvenc", "-vsync", "0",
            "-qp", "28", "-vf", "format=nv12", "-r", "120", "output.mp4",
        ]));
    }

    #[test]
    fn modern_normalization_preserves_passthrough_without_legacy_options() {
        let mut actual = arguments(&["-c:v", "h264_nvenc", "-vsync", "0", "-qp", "28"]);
        VideoSyncMode::FpsMode.apply_to(&mut actual);
        assert_eq!(actual, arguments(&[
            "-c:v", "h264_nvenc", "-fps_mode", "passthrough", "-qp", "28",
        ]));
    }

    #[test]
    fn unrelated_timing_and_cpu_arguments_are_not_reinterpreted() {
        let original = arguments(&["-c:v", "libx264", "-vsync", "1", "-r", "30", "clip-fps_mode.mov"]);
        for mode in [VideoSyncMode::FpsMode, VideoSyncMode::Vsync] {
            let mut actual = original.clone();
            mode.apply_to(&mut actual);
            assert_eq!(actual, original);
        }
    }

    #[test]
    fn relative_paths_fail_without_starting_a_process() {
        assert!(detect_video_sync(Path::new("relative-ffmpeg.exe")).is_err());
    }
}