use std::fs;
use std::path::Path;
use std::time::Duration;

pub const TEMPORARY_PREFIX: &str = ".recorder-";
pub const EVEN_CANVAS_FILTER: &str =
    "pad=width=ceil(iw/2)*2:height=ceil(ih/2)*2:x=0:y=0:color=black";

pub fn is_internal_temporary(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        name.to_string_lossy().to_ascii_lowercase().starts_with(TEMPORARY_PREFIX)
    })
}

/// Every existing directory entry, including a dangling link, occupies a name.
pub fn destination_exists(output: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(output) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!(
            "Cannot inspect output destination {}: {error}", output.display(),
        )),
    }
}

#[derive(Clone, Debug, Default)]
pub struct ProgressSnapshot {
    pub frame: Option<u64>,
    pub output_time: Option<Duration>,
    pub speed: Option<f64>,
    pub stream_finished: bool,
}

impl ProgressSnapshot {
    /// A final progress record never substitutes for exit and finalization checks.
    pub fn apply_line(&mut self, line: &str) -> bool {
        let Some((key, value)) = line.trim().split_once('=') else { return false; };
        match key {
            "frame" => {
                if let Ok(frame) = value.trim().parse::<u64>() {
                    self.frame = Some(frame);
                    return true;
                }
            }
            "out_time_us" => {
                if let Ok(microseconds) = value.trim().parse::<u64>() {
                    self.output_time = Some(Duration::from_micros(microseconds));
                    return true;
                }
            }
            "out_time" => {
                if let Some(time) = parse_media_time(value) {
                    self.output_time = Some(time);
                    return true;
                }
            }
            "speed" => {
                if let Some(speed) = value.trim().trim_end_matches('x').parse::<f64>()
                    .ok().filter(|speed| speed.is_finite() && *speed >= 0.0)
                {
                    self.speed = Some(speed);
                    return true;
                }
            }
            "progress" => match value.trim() {
                "end" => { self.stream_finished = true; return true; }
                "continue" => { self.stream_finished = false; return true; }
                _ => {}
            },
            _ => {}
        }
        false
    }
}

pub fn parse_media_time(value: &str) -> Option<Duration> {
    let mut parts = value.trim().split(':');
    let hours = parts.next()?.parse::<u64>().ok()?;
    let minutes = parts.next()?.parse::<u64>().ok()?;
    let seconds = parts.next()?.parse::<f64>().ok()?;
    if parts.next().is_some() || minutes >= 60
        || !seconds.is_finite() || !(0.0..60.0).contains(&seconds)
    {
        return None;
    }
    Duration::try_from_secs_f64(hours as f64 * 3600.0 + minutes as f64 * 60.0 + seconds).ok()
}

pub fn duration_from_diagnostic(line: &str) -> Option<Duration> {
    let (_, remainder) = line.split_once("Duration:")?;
    parse_media_time(remainder.split(',').next()?.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_times_retain_fractional_seconds_and_reject_invalid_values() {
        assert_eq!(parse_media_time("00:01:23.250").unwrap().as_micros(), 83_250_000);
        for value in ["N/A", "-00:00:01", "00:60:00", "00:00:60", "00:00:NaN", "1:2:3:4"] {
            assert!(parse_media_time(value).is_none(), "{value}");
        }
    }

    #[test]
    fn progress_retains_microseconds_and_end_is_only_a_stream_record() {
        let mut progress = ProgressSnapshot::default();
        for line in ["frame=42", "out_time_us=1500000", "speed=2.5x", "progress=end"] {
            assert!(progress.apply_line(line));
        }
        assert_eq!(progress.frame, Some(42));
        assert_eq!(progress.output_time, Some(Duration::from_millis(1500)));
        assert_eq!(progress.speed, Some(2.5));
        assert!(progress.stream_finished);
        assert!(progress.apply_line("progress=continue"));
        assert!(!progress.stream_finished);
    }

    #[test]
    fn invalid_progress_does_not_poison_later_valid_records() {
        let mut progress = ProgressSnapshot::default();
        for line in ["speed=NaNx", "speed=infx", "out_time_us=-1",
            "out_time_ms=1500000", "unrelated diagnostic"] {
            assert!(!progress.apply_line(line));
        }
        assert_eq!(progress.speed, None);
        assert_eq!(progress.output_time, None);
        assert!(progress.apply_line("out_time=00:00:01.250"));
        assert_eq!(progress.output_time, Some(Duration::from_millis(1250)));
    }

    #[test]
    fn diagnostic_duration_handles_unknown_and_fractional_input() {
        assert_eq!(duration_from_diagnostic(" Duration: 00:02:03.500, start: 0.0"),
            Some(Duration::from_millis(123500)));
        assert!(duration_from_diagnostic("Duration: N/A, start: 0.0").is_none());
        assert!(duration_from_diagnostic("unrelated diagnostic").is_none());
    }

    #[test]
    fn only_recorder_temporary_names_are_admitted_and_padding_does_not_resize() {
        assert!(is_internal_temporary(Path::new(".recorder-owned.partial.mp4")));
        assert!(is_internal_temporary(Path::new(".RECORDER-owned.partial.mp4")));
        assert!(!is_internal_temporary(Path::new("Recording-example.mp4")));
        assert!(!is_internal_temporary(Path::new(".converter-other.partial.mp4")));
        assert_eq!(EVEN_CANVAS_FILTER,
            "pad=width=ceil(iw/2)*2:height=ceil(ih/2)*2:x=0:y=0:color=black");
    }
}