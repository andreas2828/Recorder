use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

use crate::process::run_bounded;

const PROBE_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_ERROR_CHARACTERS: usize = 4096;
const MISSING_EXECUTABLE: &str = "FFmpeg executable is missing";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifiedFfmpeg {
    pub path: PathBuf,
    pub version: String,
    pub video_sync: crate::ffmpeg_compat::VideoSyncMode,
}

impl VerifiedFfmpeg {
    pub(crate) fn recording_command(&self, arguments: &[std::ffi::OsString]) -> Command {
        let mut arguments = arguments.to_vec();
        self.video_sync.apply_to(&mut arguments);
        let mut command = Command::new(&self.path);
        command.args(arguments);
        command
    }
}

#[derive(Clone, Debug, Default)]
enum ProbeState {
    #[default]
    NotChecked,
    Busy,
    Available(VerifiedFfmpeg),
    Missing(String),
}

type ProbeReply = Result<Option<VerifiedFfmpeg>, String>;

#[derive(Default)]
pub struct FfmpegService {
    state: ProbeState,
    previous_state: Option<ProbeState>,
    pending: Option<Receiver<ProbeReply>>,
    download_pending: bool,
    downloaded: bool,
    download_status: Option<std::sync::Arc<std::sync::Mutex<String>>>,
}

pub fn discovery_candidates(
    application_executable: &Path,
    development_root: Option<&Path>,
) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(directory) = application_executable.parent() {
        candidates.push(directory.join("ffmpeg.exe"));
    }
    if let Some(directory) = development_root {
        let candidate = directory.join("ffmpeg.exe");
        if !candidates.contains(&candidate) {
            candidates.push(candidate);
        }
    }
    candidates
}

fn version_banner(success: bool, stdout: &str, stderr: &str) -> Result<String, String> {
    if !success {
        let details = if stderr.trim().is_empty() {
            stdout
        } else {
            stderr
        };
        return Err(format!(
            "Executable returned an unsuccessful exit status: {}",
            details.chars().take(1024).collect::<String>()
        ));
    }

    for line in stdout.lines().chain(stderr.lines()) {
        let line = line.trim();
        if let Some(version) = line.strip_prefix("ffmpeg version ") {
            if !version.trim().is_empty() {
                return Ok(line.chars().take(512).collect());
            }
        }
    }

    Err("The selected executable did not identify itself as FFmpeg".to_owned())
}

fn executable_access_error(error: std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::NotFound {
        MISSING_EXECUTABLE.to_owned()
    } else {
        format!("Cannot access executable: {error}")
    }
}

pub fn validate_executable(path: &Path) -> Result<VerifiedFfmpeg, String> {
    if !path.is_absolute() {
        return Err("The FFmpeg executable path must be absolute".to_owned());
    }

    #[cfg(windows)]
    if !path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
    {
        return Err("Select an .exe file, not a command script".to_owned());
    }

    let path = path.canonicalize().map_err(executable_access_error)?;
    if !path.is_file() {
        return Err("The selected path is not a file".to_owned());
    }

    let mut command = Command::new(&path);
    command.arg("-version");
    let output = run_bounded(command, PROBE_TIMEOUT)
        .map_err(|error| format!("FFmpeg version check ({}-second limit): {error}", PROBE_TIMEOUT.as_secs()))?;
    let version = version_banner(
        output.status.success(),
        &output.stdout.text,
        &output.stderr.text,
    )?;

    let video_sync = crate::ffmpeg_compat::detect_video_sync(&path)?;
    Ok(VerifiedFfmpeg { path, version, video_sync })
}

fn discover_using(
    candidates: &[PathBuf],
    mut validate: impl FnMut(&Path) -> Result<VerifiedFfmpeg, String>,
) -> Result<VerifiedFfmpeg, String> {
    let mut errors = Vec::new();
    let mut all_missing = !candidates.is_empty();
    for path in candidates {
        match validate(path) {
            Ok(found) => return Ok(found),
            Err(error) => {
                all_missing &= error.as_str() == MISSING_EXECUTABLE;
                errors.push(format!("{}: {error}", path.display()));
            }
        }
    }
    if all_missing {
        return Err(MISSING_EXECUTABLE.to_owned());
    }

    let detail = if errors.is_empty() {
        "No automatic FFmpeg location could be determined.".to_owned()
    } else {
        errors.join(" | ")
    };
    Err(format!(
        "{} Use Browse to select ffmpeg.exe.",
        detail.chars().take(MAX_ERROR_CHARACTERS).collect::<String>()
    ))
}

impl FfmpegService {
    pub fn is_downloading(&self) -> bool {
        self.download_pending && self.is_busy()
    }

    pub fn download_status(&self) -> Option<String> {
        self.download_status.as_ref()?.lock().ok().map(|text| text.clone())
    }

    pub fn take_downloaded(&mut self) -> bool {
        std::mem::take(&mut self.downloaded)
    }

    pub fn download(&mut self) {
        if self.is_busy() {
            return;
        }
        let status = std::sync::Arc::new(std::sync::Mutex::new(
            "Preparing FFmpeg download...".to_owned(),
        ));
        self.download_status = Some(status.clone());
        self.download_pending = true;
        self.downloaded = false;
        self.start_job(move || {
            crate::ffmpeg_download::install_latest(|message| {
                if let Ok(mut text) = status.lock() {
                    *text = message.chars().take(MAX_ERROR_CHARACTERS).collect();
                }
            }).map(Some)
        });
        if !self.is_busy() {
            self.download_pending = false;
        }
    }

    #[cfg(test)]
    pub(crate) fn with_verified(executable: VerifiedFfmpeg) -> Self {
        Self { state: ProbeState::Available(executable), ..Default::default() }
    }

    pub fn is_busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn is_missing(&self) -> bool {
        matches!(self.state, ProbeState::Missing(_))
    }

    pub fn status_text(&self) -> &'static str {
        match self.state {
            ProbeState::NotChecked => "FFmpeg not checked",
            ProbeState::Busy => "Checking or selecting FFmpeg...",
            ProbeState::Available(_) => "FFmpeg found",
            ProbeState::Missing(_) => "FFmpeg NOT found",
        }
    }

    pub fn verified(&self) -> Option<&VerifiedFfmpeg> {
        match &self.state {
            ProbeState::Available(found) => Some(found),
            _ => None,
        }
    }

    pub fn error(&self) -> Option<&str> {
        match &self.state {
            ProbeState::Missing(details) if details.as_str() != MISSING_EXECUTABLE => Some(details),
            _ => None,
        }
    }

    fn start_job(&mut self, job: impl FnOnce() -> ProbeReply + Send + 'static) {
        if self.is_busy() {
            return;
        }

        let (sender, receiver) = mpsc::channel();
        self.previous_state = Some(self.state.clone());
        self.state = ProbeState::Busy;
        self.pending = Some(receiver);

        if let Err(error) = thread::Builder::new()
            .name("ffmpeg-discovery".to_owned())
            .spawn(move || {
                let _ = sender.send(job());
            })
        {
            self.pending = None;
            self.previous_state = None;
            self.state = ProbeState::Missing(format!("Could not start FFmpeg check: {error}"));
        }
    }

    pub fn discover(&mut self) {
        self.start_job(|| {
            let application_executable = std::env::current_exe()
                .map_err(|error| format!("Cannot determine application location: {error}"))?;

            let development_root = if cfg!(debug_assertions) {
                Some(Path::new(env!("CARGO_MANIFEST_DIR")))
            } else {
                None
            };

            let candidates = discovery_candidates(&application_executable, development_root);
            discover_using(&candidates, validate_executable).map(Some)
        });
    }

    pub fn browse(&mut self) {
        self.start_job(|| {
            let selected = rfd::FileDialog::new()
                .set_title("Select ffmpeg.exe")
                .add_filter("Executable", &["exe"])
                .pick_file();

            match selected {
                Some(path) => validate_executable(&path).map(Some),
                None => Ok(None),
            }
        });
    }

    /// Polling never waits for the worker or a native file dialog.
    pub fn poll(&mut self) {
        let result = match self.pending.as_ref() {
            Some(receiver) => match receiver.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => {
                    Some(Err("FFmpeg check ended without a result".to_owned()))
                }
            },
            None => None,
        };

        if let Some(result) = result {
            self.pending = None;
            let downloading = std::mem::take(&mut self.download_pending);
            if downloading {
                self.downloaded = matches!(&result, Ok(Some(_)));
                if let Err(error) = &result {
                    if let Some(status) = &self.download_status {
                        if let Ok(mut text) = status.lock() {
                            *text = format!("Download failed: {error}")
                                .chars().take(MAX_ERROR_CHARACTERS).collect();
                        }
                    }
                    self.previous_state = None;
                    self.state = ProbeState::Missing(
                        format!("FFmpeg download failed; use Recheck or Browse before media work: {error}")
                            .chars().take(MAX_ERROR_CHARACTERS).collect(),
                    );
                    return;
                }
            }
            self.state = match result {
                Ok(Some(found)) => ProbeState::Available(found),
                Ok(None) => self.previous_state.take().unwrap_or_default(),
                Err(error) => {
                    ProbeState::Missing(error.chars().take(MAX_ERROR_CHARACTERS).collect())
                }
            };
            self.previous_state = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn fake_ffmpeg(path: &Path) -> VerifiedFfmpeg {
        let path = path.to_owned();
        let version = "ffmpeg version test".to_owned();
        VerifiedFfmpeg { path, version, video_sync: crate::ffmpeg_compat::VideoSyncMode::FpsMode }
    }

    fn poll_until_ready(service: &mut FfmpegService) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while service.is_busy() {
            service.poll();
            assert!(Instant::now() < deadline, "Worker did not finish");
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn application_directory_has_priority_over_development_root() {
        let root = std::env::temp_dir().join("converter-discovery");
        let executable = root.join("target").join("debug").join("converter.exe");
        let candidates = discovery_candidates(&executable, Some(&root));
        assert_eq!(
            candidates,
            [
                root.join("target").join("debug").join("ffmpeg.exe"),
                root.join("ffmpeg.exe"),
            ]
        );

        let mut attempted = Vec::new();
        let found = discover_using(&candidates, |path| {
            attempted.push(path.to_owned());
            Ok(fake_ffmpeg(path))
        })
        .unwrap();

        assert_eq!(found.path, candidates[0]);
        assert_eq!(attempted.len(), 1);
    }

    #[test]
    fn development_fallback_is_attempted_after_an_unusable_adjacent_binary() {
        let root = std::env::temp_dir().join("converter-fallback");
        let executable = root.join("target").join("converter.exe");
        let candidates = discovery_candidates(&executable, Some(&root));
        let found = discover_using(&candidates, |path| {
            if path == candidates[0] {
                Err("not usable".to_owned())
            } else {
                Ok(fake_ffmpeg(path))
            }
        })
        .unwrap();
        assert_eq!(found.path, root.join("ffmpeg.exe"));
    }

    #[test]
    fn packaged_discovery_does_not_search_working_directory_or_path() {
        let root = std::env::temp_dir().join("converter-package");
        let candidates = discovery_candidates(&root.join("converter.exe"), None);
        assert_eq!(candidates, [root.join("ffmpeg.exe")]);
    }

    #[test]
    fn duplicate_candidate_is_only_checked_once() {
        let root = std::env::temp_dir().join("converter-dedup");
        let candidates = discovery_candidates(&root.join("converter.exe"), Some(&root));
        assert_eq!(candidates.len(), 1);
    }

    #[test]
    fn paths_with_spaces_are_preserved() {
        let root = std::env::temp_dir().join("Converter Test Folder");
        let found = discover_using(
            &discovery_candidates(&root.join("converter.exe"), None),
            |path| Ok(fake_ffmpeg(path)),
        )
        .unwrap();
        assert_eq!(found.path, root.join("ffmpeg.exe"));
    }

    #[test]
    fn a_missing_executable_produces_an_actionable_error() {
        let root = std::env::temp_dir().join("converter-not-installed");
        let result = discover_using(&[root.join("ffmpeg.exe")], |_| {
            Err("file is missing".to_owned())
        });
        let error = result.unwrap_err();
        assert!(error.contains("file is missing"));
        assert!(error.contains("Browse"));
    }

    #[test]
    fn missing_executable_classification_uses_the_io_error_kind() {
        assert_eq!(executable_access_error(
            std::io::Error::from(std::io::ErrorKind::NotFound)), MISSING_EXECUTABLE);
        let denied = executable_access_error(
            std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        assert!(denied.starts_with("Cannot access executable:"));
        assert_ne!(denied, MISSING_EXECUTABLE);
        let service = FfmpegService {
            state: ProbeState::Missing(denied.clone()),
            ..Default::default()
        };
        assert_eq!(service.error(), Some(denied.as_str()));
    }

    #[test]
    fn absent_candidates_keep_not_found_without_a_redundant_error_label() {
        let candidates = [PathBuf::from("missing-a.exe"), PathBuf::from("missing-b.exe")];
        let error = discover_using(&candidates,
            |_| Err(MISSING_EXECUTABLE.to_owned())).unwrap_err();
        assert_eq!(error, MISSING_EXECUTABLE);
        let service = FfmpegService {
            state: ProbeState::Missing(error),
            ..Default::default()
        };
        assert!(service.is_missing());
        assert_eq!(service.status_text(), "FFmpeg NOT found");
        assert!(service.verified().is_none());
        assert!(service.error().is_none());
    }

    #[test]
    fn discovery_and_download_failures_other_than_absence_remain_visible() {
        let candidates = [PathBuf::from("missing.exe"), PathBuf::from("invalid.exe")];
        let error = discover_using(&candidates, |path| {
            if path == candidates[0].as_path() {
                Err(MISSING_EXECUTABLE.to_owned())
            } else {
                Err("FFmpeg version check failed".to_owned())
            }
        }).unwrap_err();
        assert!(error.contains("FFmpeg version check failed"));
        let service = FfmpegService {
            state: ProbeState::Missing(error.clone()),
            ..Default::default()
        };
        assert_eq!(service.error(), Some(error.as_str()));
        let failure = "Cannot install FFmpeg. Recovery files retained.".to_owned();
        let service = FfmpegService {
            state: ProbeState::Missing(failure.clone()),
            ..Default::default()
        };
        assert_eq!(service.error(), Some(failure.as_str()));
    }

    #[test]
    fn invalid_or_unsuccessful_version_output_is_rejected() {
        assert!(version_banner(true, "another program", "").is_err());
        assert!(version_banner(true, "ffmpeg version ", "").is_err());
        assert!(version_banner(false, "ffmpeg version test", "failure").is_err());
    }

    #[test]
    fn valid_ffmpeg_banner_is_accepted_from_either_output_stream() {
        assert_eq!(
            version_banner(true, "ffmpeg version 7.1-test", "").unwrap(),
            "ffmpeg version 7.1-test"
        );
        assert_eq!(
            version_banner(true, "", "ffmpeg version N-test").unwrap(),
            "ffmpeg version N-test"
        );
    }

    #[test]
    fn relative_executable_path_is_rejected_without_starting_it() {
        assert!(validate_executable(Path::new("ffmpeg.exe")).is_err());
    }

    #[test]
    fn a_pending_probe_does_not_block_polling_or_start_another_worker() {
        let (sender, receiver) = mpsc::channel::<()>();
        let mut service = FfmpegService::default();
        let path = std::env::temp_dir().join("test-ffmpeg.exe");
        let worker_path = path.clone();
        service.start_job(move || {
            receiver.recv().unwrap();
            Ok(Some(fake_ffmpeg(&worker_path)))
        });

        assert!(service.is_busy());
        service.poll();
        assert!(service.is_busy());
        service.start_job(|| panic!("A second concurrent worker must not start"));
        sender.send(()).unwrap();
        poll_until_ready(&mut service);

        assert_eq!(service.status_text(), "FFmpeg found");
        assert_eq!(service.verified().unwrap().path, path);
    }

    #[test]
    fn cancelling_selection_restores_the_previous_verified_executable() {
        let path = std::env::temp_dir().join("previous-ffmpeg.exe");
        let mut service = FfmpegService {
            state: ProbeState::Available(fake_ffmpeg(&path)),
            ..Default::default()
        };
        service.start_job(|| Ok(None));
        poll_until_ready(&mut service);
        assert_eq!(service.verified().unwrap().path, path);
    }

    #[test]
    fn probe_failure_clears_availability_and_preserves_the_reason() {
        let mut service = FfmpegService::default();
        service.start_job(|| Err("unsupported executable".to_owned()));
        poll_until_ready(&mut service);
        assert_eq!(service.status_text(), "FFmpeg NOT found");
        assert!(service.is_missing());
        assert!(service.verified().is_none());
        assert_eq!(service.error(), Some("unsupported executable"));
    }
    #[test]
    fn failed_download_clears_proof_and_keeps_a_visible_failure() {
        let path = std::env::temp_dir().join("previous-ffmpeg.exe");
        let mut service = FfmpegService {
            state: ProbeState::Available(fake_ffmpeg(&path)),
            download_pending: true,
            download_status: Some(std::sync::Arc::new(std::sync::Mutex::new(String::new()))),
            ..Default::default()
        };
        service.start_job(|| Err("fixture download failed".to_owned()));
        poll_until_ready(&mut service);
        assert!(service.verified().is_none());
        assert!(service.is_missing());
        assert!(service.download_status().unwrap().contains("fixture download failed"));
        assert!(!service.take_downloaded());
    }

    #[test]
    fn successful_download_requests_one_refresh_even_for_an_unchanged_version() {
        let path = std::env::temp_dir().join("same-ffmpeg.exe");
        let found = fake_ffmpeg(&path);
        let reply = found.clone();
        let mut service = FfmpegService {
            state: ProbeState::Available(found),
            download_pending: true,
            ..Default::default()
        };
        service.start_job(move || Ok(Some(reply)));
        poll_until_ready(&mut service);
        assert_eq!(service.verified().unwrap().path, path);
        assert!(service.take_downloaded());
        assert!(!service.take_downloaded());
        assert!(!service.is_downloading());
    }

    #[test]
    fn download_does_not_start_a_second_worker_or_network_request_while_busy() {
        let (sender, receiver) = mpsc::channel();
        let mut service = FfmpegService::default();
        service.start_job(move || { receiver.recv().unwrap(); Ok(None) });
        service.download();
        assert!(service.download_status().is_none());
        assert!(!service.is_downloading());
        sender.send(()).unwrap();
        poll_until_ready(&mut service);
    }
}